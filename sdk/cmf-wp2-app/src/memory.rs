//! One optional, additional PSRAM arena per app. Probe support with
//! [`Memory::open`]. Requests use a fixed buffer in the app image.
use crate::Api;
use core::marker::PhantomData;
use core::mem::ManuallyDrop;
use core::ops::RangeInclusive;
use core::ptr::{NonNull, addr_of_mut};
use core::sync::atomic::{AtomicBool, Ordering};

const VERSION: u8 = 1;
const ALIGN: u32 = 64;
const RECORD_LEN: usize = 24;
static BUSY: AtomicBool = AtomicBool::new(false);
static mut REQUEST: [u8; RECORD_LEN] = [0; RECORD_LEN];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryError {
    Unsupported,
    InvalidArgument,
    OutOfMemory,
    AlreadyAllocated,
    TemporarilyUnavailable,
    /// The loader's TAKE response failed the SDK's checks; the block was released.
    InvalidResponse,
    Backend(i32),
}

/// A point-in-time snapshot of the shared stock RES/FB heap, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryStats {
    pub free_bytes: usize,
    pub largest_free_block: usize,
    /// Maximum payload allowed by the loader's stock-reserve policy.
    /// This is zero while the app holds its arena.
    pub grantable_bytes: usize,
    pub arena_bytes: usize,
    pub has_arena: bool,
}

impl MemoryStats {
    fn from_words([free, largest, grantable, arena]: [u32; 4]) -> Self {
        Self {
            free_bytes: free as usize,
            largest_free_block: largest as usize,
            grantable_bytes: grantable as usize,
            arena_bytes: arena as usize,
            has_arena: arena != 0,
        }
    }
}

/// The synchronous memory service for the running app.
pub struct Memory<'app> {
    api: &'app Api,
    _app_thread: PhantomData<*mut ()>,
}

/// Exclusive access to a zeroed, 64-byte-aligned PSRAM block.
/// The loader keeps its address stable through PAUSE and RESUME.
pub struct Arena<'app> {
    memory: Memory<'app>,
    ptr: NonNull<u8>,
    len: usize,
    token: u32,
}

impl<'app> Memory<'app> {
    pub fn open(api: &'app Api) -> Result<Self, MemoryError> {
        // __start is the unsafe boundary that vouches for the loader's table.
        // Only that table can supply pointers for the arena's safe slices.
        if api.abi_minor < 2 || !crate::api().is_some_and(|active| core::ptr::eq(api, active)) {
            return Err(MemoryError::Unsupported);
        }
        let memory = Self {
            api,
            _app_thread: PhantomData,
        };
        match memory.call(0, 0, 0) {
            Ok([1, ALIGN, 0, 0]) => Ok(memory),
            Ok(_) | Err(MemoryError::InvalidArgument | MemoryError::Unsupported) => {
                Err(MemoryError::Unsupported)
            }
            Err(error) => Err(error),
        }
    }

    pub fn stats(&self) -> Result<MemoryStats, MemoryError> {
        self.call(1, 0, 0).map(MemoryStats::from_words)
    }

    /// Requests the largest permitted size in the inclusive range, in bytes.
    /// Use `n..=n` for an exact size. A failed request can be retried.
    pub fn take(&self, bytes: RangeInclusive<usize>) -> Result<Arena<'app>, MemoryError> {
        let (min, preferred) = bytes.into_inner();
        if min == 0 || preferred < min || preferred > isize::MAX as usize {
            return Err(MemoryError::InvalidArgument);
        }
        let preferred = u32::try_from(preferred).map_err(|_| MemoryError::InvalidArgument)?;
        let [token, address, len, _] = self.call(2, min as u32, preferred)?;
        let ptr = NonNull::new(address as usize as *mut u8);
        if token != 0
            && address % ALIGN == 0
            && len as usize >= min
            && len <= preferred
            && address.checked_add(len).is_some()
            && let Some(ptr) = ptr
        {
            return Ok(Arena {
                memory: Self {
                    api: self.api,
                    _app_thread: PhantomData,
                },
                ptr,
                len: len as usize,
                token,
            });
        }
        if token != 0 {
            let _ = self.call(3, token, 0);
        }
        Err(MemoryError::InvalidResponse)
    }

    fn call(&self, op: u8, a: u32, b: u32) -> Result<[u32; 4], MemoryError> {
        if BUSY.swap(true, Ordering::Acquire) {
            return Err(MemoryError::TemporarilyUnavailable);
        }
        let p = addr_of_mut!(REQUEST);
        unsafe {
            p.write([0; RECORD_LEN]);
            (&mut *p)[..8].copy_from_slice(&[0x1d, 20, 0, 0, op, VERSION, 0, 0]);
            (&mut *p)[8..12].copy_from_slice(&a.to_le_bytes());
            (&mut *p)[12..16].copy_from_slice(&b.to_le_bytes());
        }
        let code = (self.api.lv_submit)(p.cast(), RECORD_LEN);
        let out = core::array::from_fn(|i| {
            u32::from_le(unsafe { p.cast::<u32>().add(i + 2).read_unaligned() })
        });
        BUSY.store(false, Ordering::Release);
        match code {
            0 => Ok(out),
            -95 => Err(MemoryError::Unsupported),
            -22 => Err(MemoryError::InvalidArgument),
            -12 => Err(MemoryError::OutOfMemory),
            -16 => Err(MemoryError::AlreadyAllocated),
            -11 => Err(MemoryError::TemporarilyUnavailable),
            code => Err(MemoryError::Backend(code)),
        }
    }
}

impl Arena<'_> {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn as_slice(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }

    /// Transfers the arena to a low-level consumer such as the app's
    /// `GlobalAlloc`. The loader holds the block until the app is unloaded.
    /// Using the returned pointer is subject to that lifetime.
    pub fn into_raw_parts(self) -> (*mut u8, usize) {
        let arena = ManuallyDrop::new(self);
        (arena.ptr.as_ptr(), arena.len)
    }
}

impl Drop for Arena<'_> {
    fn drop(&mut self) {
        let _ = self.memory.call(3, self.token, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_caller_built_api() {
        let api = crate::tests::table(crate::ABI, crate::ABI_MINOR);
        assert!(matches!(Memory::open(api), Err(MemoryError::Unsupported)));
    }

    #[test]
    fn distinguishes_no_headroom_from_a_live_arena() {
        let empty = MemoryStats::from_words([32_768, 16_384, 0, 0]);
        let owned = MemoryStats::from_words([32_768, 16_384, 0, 8_192]);
        assert!(!empty.has_arena);
        assert!(owned.has_arena);
        assert_eq!(owned.arena_bytes, 8_192);
        assert_eq!(owned.largest_free_block, 16_384);
    }
}
