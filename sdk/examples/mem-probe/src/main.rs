#![no_std]
#![no_main]

// e2e probe for the memory service (tests/test_memory_e2e.py): takes the largest arena, then uses the loader
// services that allocate from the same heap while it is held. Results land in R, read by the test.
use core::ptr::{addr_of_mut, write_volatile};

use cmf_wp2_app::memory::{Memory, MemoryError};
use cmf_wp2_app::storage::Storage;
use cmf_wp2_app::{Api, BUTTON};

cmf_wp2_app::entry!(main);

// [done, open, free, largest, grantable, arena len, blit, audio open, audio close, scan begin, scan step,
//  free after, largest after, release, audio write]
#[unsafe(no_mangle)]
static mut R: [i32; 16] = [0; 16];
static mut PCM: [u8; 64] = [0; 64];
static mut BLIT: [u8; 16] = [0x1B, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn set(i: usize, v: i32) {
    unsafe { write_volatile(addr_of_mut!(R[i]), v) };
}

fn code(e: MemoryError) -> i32 {
    match e {
        MemoryError::Unsupported => -95,
        MemoryError::InvalidArgument => -22,
        MemoryError::OutOfMemory => -12,
        MemoryError::AlreadyAllocated => -16,
        MemoryError::TemporarilyUnavailable => -11,
        MemoryError::InvalidResponse => -1000,
        MemoryError::Backend(c) => c,
    }
}

fn main(api: &'static Api) -> i32 {
    let memory = match Memory::open(api) {
        Ok(m) => m,
        Err(e) => {
            set(1, code(e));
            set(0, 1);
            return idle(api);
        }
    };
    if let Ok(s) = memory.stats() {
        (set(2, s.free_bytes as i32), set(3, s.largest_free_block as i32), set(4, s.grantable_bytes as i32));
    }
    let mut arena = match memory.take(16 * 1024..=usize::MAX >> 1) {
        Ok(a) => a,
        Err(e) => {
            set(5, code(e));
            set(0, 1);
            return idle(api);
        }
    };
    set(5, arena.len() as i32);

    // BLIT straight from the arena: 64x64 red, the raw record so the SDK's rect fallback cannot hide a refusal
    let px = arena.as_mut_slice();
    for c in px[..64 * 64 * 2].chunks_exact_mut(2) {
        c.copy_from_slice(&0xF800u16.to_le_bytes());
    }
    let buf = unsafe { &mut *addr_of_mut!(BLIT) };
    buf[4..8].copy_from_slice(&(px.as_ptr() as u32).to_le_bytes());
    buf[8..16].copy_from_slice(&[200, 0, 200, 0, 64, 0, 64, 0]);
    set(6, (api.lv_submit)(buf.as_ptr(), buf.len()));
    api.show();

    set(7, api.audio_open(16));
    let _ = api.event(200); // the ring is taken on the UI tick
    set(14, api.audio_write(unsafe { &*core::ptr::addr_of!(PCM) }));
    set(8, api.audio_close());
    match Storage::open(api) {
        Ok(storage) => {
            set(9, storage.begin_scan().err().unwrap_or(0));
            set(10, storage.scan_step().err().unwrap_or(0));
            let _ = storage.cancel_scan();
        }
        Err(e) => set(9, e),
    }
    if let Ok(s) = memory.stats() {
        (set(11, s.free_bytes as i32), set(12, s.largest_free_block as i32));
    }
    drop(arena);
    set(13, memory.stats().map_or(-1, |s| s.arena_bytes as i32));
    set(0, 1);
    idle(api)
}

fn idle(api: &Api) -> i32 {
    loop {
        if let Some(e) = api.event(u32::MAX) {
            if e.kind == BUTTON {
                return 0;
            }
        }
    }
}
