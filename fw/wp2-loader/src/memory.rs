//! One additional RES arena per app. Stock heap operations and the arena
//! record share the heap guard, so forced exit always sees an acquired block.
use crate::plat::HEAP_MODEL;
use core::ptr::{addr_of_mut, null_mut};
use wp2_core::layout::E_NOMEM;
use wp2_core::memory::{self, Command, HeapSnapshot};
use wp2_core::port::{self, heap_snapshot, with_heap_lock};

const E_ARG: i32 = -22;
const E_BUSY: i32 = -16;

struct Arena {
    ptr: *mut u8,
    len: u32,
    token: u32,
    request: u32,
}

static mut ARENA: Arena = Arena {
    ptr: null_mut(),
    len: 0,
    token: 0,
    request: 0,
};

// Access only under with_heap_lock. The token is retained across releases.
fn arena() -> &'static mut Arena {
    unsafe { &mut *addr_of_mut!(ARENA) }
}

impl Arena {
    fn release(&mut self) {
        let ptr = core::mem::replace(&mut self.ptr, null_mut());
        self.len = 0;
        self.request = 0;
        unsafe { port::free(HEAP_MODEL, crate::plat::heap::RES, ptr) };
    }
}

// All callers hold the heap guard through the preflight, allocation and
// postflight. The firmware allocator is never called on a request that fails
// the app's reserve policy or the existing stock allocator fit check.
fn alloc(ty: u32, min: u32, preferred: u32, align: u32, keep: u32) -> Result<(*mut u8, u32), i32> {
    let heap = unsafe { heap_snapshot(HEAP_MODEL) }?;
    let len = grantable(&heap, preferred, align, keep);
    if len == 0 || len < min {
        return Err(E_NOMEM);
    }
    // The guarded snapshot and offer already check both fit conditions and
    // include the allocator's slack. Only the actual remainder needs a walk.
    let ptr = unsafe { port::alloc_unchecked(HEAP_MODEL, ty, len, align) };
    if ptr.is_null() {
        return Err(E_NOMEM);
    }
    match unsafe { heap_snapshot(HEAP_MODEL) } {
        Ok(heap) if heap.keeps_stock_reserve() => Ok((ptr, len)),
        rejected => {
            unsafe { port::free(HEAP_MODEL, ty, ptr) };
            Err(rejected.err().unwrap_or(E_NOMEM))
        }
    }
}

fn grantable(heap: &HeapSnapshot, max_bytes: u32, align: u32, keep: u32) -> u32 {
    let injected = crate::plat::stub_ram().alloc_limit;
    let cap = if injected == 0 {
        max_bytes
    } else {
        max_bytes.min(injected)
    };
    heap.grantable(cap, align, keep)
}

// Later allocations by loader services must preserve the same stock reserve
// while the app holds an arena. Guest apps issue these requests on one thread;
// UI service calls cannot be preempted by that thread to acquire a new arena.
// They may use the SERVICE_HEADROOM a TAKE left above the floor. If the heap
// walk itself fails, None falls back to the plain checked allocator.
pub fn alloc_while_active(ty: u32, size: u32, align: u32) -> Option<*mut u8> {
    with_heap_lock(|| {
        if arena().len == 0 {
            return None;
        }
        match alloc(ty, size, size, align, 0) {
            Ok((ptr, _)) => Some(ptr),
            Err(E_NOMEM) => Some(null_mut()),
            Err(_) => None,
        }
    })
}

/// App thread: whether `[at, at + bytes)` lies inside the held arena. Only for
/// synchronous reads (BLIT): the arena can be released right after the call.
pub fn holds(at: usize, bytes: usize) -> bool {
    with_heap_lock(|| {
        let arena = arena();
        let (base, len) = (arena.ptr as usize, arena.len as usize);
        arena.len != 0 && at >= base && at - base <= len && bytes <= len - (at - base)
    })
}

// The request and response bytes are inside the app image, checked by lv_submit.
// Execution is synchronous even when the UI timer is suspended.
pub fn execute(command: Command, request: u32) -> i32 {
    if matches!(command, Command::Stats | Command::Take { .. }) {
        crate::swipe::room(i32::MAX as u32, memory::ALIGN); // all of them: what is offered is what there is
    }
    let result = match command {
        Command::Caps => Ok([u32::from(memory::VERSION), memory::ALIGN, 0, 0]),
        Command::Stats => with_heap_lock(|| {
            let heap = unsafe { heap_snapshot(HEAP_MODEL) }?;
            let len = arena().len;
            let offer = if len == 0 {
                grantable(&heap, u32::MAX, memory::ALIGN, memory::SERVICE_HEADROOM)
            } else {
                0
            };
            Ok([heap.free, heap.largest, offer, len])
        }),
        Command::Take { min, preferred } => take(request, min, preferred),
        Command::Release(token) => with_heap_lock(|| {
            let arena = arena();
            if arena.len == 0 || arena.token != token || arena.request != request {
                return Err(E_ARG);
            }
            arena.release();
            Ok([0; 4])
        }),
    };
    match result {
        Ok(words) => {
            let out = (request as *mut u8).wrapping_add(8);
            for (i, word) in words.into_iter().enumerate() {
                unsafe { out.add(i * 4).cast::<u32>().write_unaligned(word.to_le()) };
            }
            0
        }
        Err(code) => code,
    }
}

fn take(request: u32, min: u32, preferred: u32) -> Result<[u32; 4], i32> {
    let (ptr, len, token) = with_heap_lock(|| {
        let arena = arena();
        if arena.len != 0 {
            return Err(E_BUSY);
        }
        let (ptr, len) = alloc(crate::plat::heap::RES, min, preferred, memory::ALIGN, memory::SERVICE_HEADROOM)?;
        let token = arena.token.wrapping_add(1).max(1);
        *arena = Arena {
            ptr,
            len,
            token,
            request,
        };
        Ok((ptr, len, token))
    })?;
    // Outside the critical section. If the app is aborted during zeroing, its
    // arena is already registered and stop() will free it after aborting it.
    unsafe { ptr.write_bytes(0, len as usize) };
    Ok([token, ptr as u32, len, 0])
}

/// UI thread, after the app thread has stopped and its UI has been removed.
pub fn stop() {
    with_heap_lock(|| arena().release());
}
