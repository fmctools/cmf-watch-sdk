// A broken app must not take the watch with it (docs/recon.md, "App crashes").
// - `catch`/`release`: while an app runs, the fault vectors point here. A CPU fault of the app thread ends the app
//   (exit code menu::CRASHED), any other fault goes on to the stock handler, which reboots the watch.
// - `guard`: an app that starts by itself with the watch (the face, a page next to it) and hangs or reboots it anyway
//   would do so on every boot. The same flag and rules as the stock faces' guard (wp2_core::wfguard).
use core::ptr::{addr_of, addr_of_mut};

const SCB_VTOR: *const u32 = 0xE000_ED08 as *const u32;
const SCB_CFSR: *mut u32 = 0xE000_ED28 as *mut u32;
const SCB_HFSR: *mut u32 = 0xE000_ED2C as *mut u32;
const FPCCR: *mut u32 = 0xE000_EF34 as *mut u32;
// HardFault, MemManage, BusFault, UsageFault
const FIRST: usize = 3;
const FAULTS: usize = 4;

static mut STOCK: [u32; FAULTS] = [0; FAULTS];
/// The app thread's buffer while the vectors are ours: {start, end}, and where it goes on after a fault.
static mut THREAD: [u32; 2] = [0; 2];
static mut RESUME: u32 = 0;

// Zephyr keeps the vector table in SRAM on both models; a table in flash (not seen) leaves the faults to the stock.
fn table() -> Option<*mut u32> {
    let t = unsafe { SCB_VTOR.read_volatile() };
    (0x2000_0000..0x4000_0000).contains(&t).then_some((t as usize + 4 * FIRST) as *mut u32)
}

/// Before the app thread is created. `buf` = its k_thread and stack; after a fault it runs `resume` on a fresh stack.
pub fn catch(buf: *mut u8, len: usize, resume: extern "C" fn() -> !) {
    let Some(t) = table() else { return };
    unsafe {
        addr_of_mut!(THREAD).write([buf as u32, buf as u32 + len as u32]);
        addr_of_mut!(RESUME).write(resume as usize as u32);
        let ours = fault as *const () as usize as u32 | 1;
        for i in 0..FAULTS {
            let was = t.add(i).read_volatile();
            if was != ours {
                (addr_of_mut!(STOCK) as *mut u32).add(i).write(was);
            }
        }
        core::arch::asm!("dsb sy", options(nostack));
        for i in 0..FAULTS {
            t.add(i).write_volatile(ours);
        }
        core::arch::asm!("dsb sy", "isb sy", options(nostack));
    }
}

/// After the app thread is gone; this block's code may be freed next.
pub fn release() {
    let Some(t) = table() else { return };
    let ours = fault as *const () as usize as u32 | 1;
    for i in 0..FAULTS {
        unsafe {
            if t.add(i).read_volatile() == ours {
                t.add(i).write_volatile((addr_of!(STOCK) as *const u32).add(i).read());
            }
        }
    }
    unsafe { core::arch::asm!("dsb sy", "isb sy", options(nostack)) };
}

// The stock handler reads MSP, PSP and LR as they are at the exception's entry: all restored before the jump to it.
#[unsafe(naked)]
unsafe extern "C" fn fault() {
    core::arch::naked_asm!(
        "mrs r0, psp",
        "mov r1, lr",
        "push {{r1, lr}}",
        "bl {caught}",
        "pop {{r1, lr}}",
        "cbz r0, 2f",
        "bx r0",
        // the fresh frame has no FP part
        "2: orr lr, lr, #0x10",
        "bx lr",
        caught = sym caught,
    )
}

/// 0 = the app thread's fault, its PSP is now a frame that runs RESUME; else the stock handler to go on with.
extern "C" fn caught(psp: u32, exc_return: u32) -> u32 {
    let (ipsr, basepri): (u32, u32);
    unsafe {
        core::arch::asm!("mrs {}, ipsr", "mrs {}, basepri", out(reg) ipsr, out(reg) basepri, options(nomem, nostack));
        let stock = (addr_of!(STOCK) as *const u32).add((ipsr as usize - FIRST).min(FAULTS - 1)).read();
        let [start, end] = addr_of!(THREAD).read();
        // thread mode on the process stack, inside the app's buffer; not in an irq_lock of the stock's
        if exc_return & 0xC != 0xC || !(start..=end).contains(&psp) || basepri != 0 {
            return stock;
        }
        // write 1 to clear; a lazy FP save still pending belongs to the frame that is dropped
        SCB_CFSR.write_volatile(SCB_CFSR.read_volatile());
        SCB_HFSR.write_volatile(SCB_HFSR.read_volatile());
        FPCCR.write_volatile(FPCCR.read_volatile() & !1);
        let frame = ((end & !7) - 0x20) as *mut u32;
        for i in 0..6 {
            frame.add(i).write(0); // r0..r3, r12, lr
        }
        frame.add(6).write(addr_of!(RESUME).read() & !1);
        frame.add(7).write(0x0100_0000); // xPSR: Thumb
        core::arch::asm!("msr psp, {}", "dsb sy", "isb sy", in(reg) frame, options(nostack));
    }
    0
}

#[cfg(not(feature = "wp3"))]
pub mod guard {
    use crate::app::millis;
    use wp2_core::fs;
    use wp2_core::layout::slot_path;
    use wp2_core::pkg::{parse_header, HEADER_SIZE};
    use wp2_core::wfguard::{at_boot, Stage, Watch, LOADED_MS, SURVIVED_MS};

    // Only a start with the watch can loop, so later ones cost no NAND writes. A face or page picked just now that
    // takes the watch down is started once more by the boot, under watch.
    const BOOT_MS: u32 = 120_000;
    /// Crashes this close to the start count; the third in a row gives up.
    pub const CRASHES: u8 = 3;

    #[derive(Clone, Copy)]
    pub struct Guard {
        path: &'static [u8],
        watch: Option<Watch>,
        armed: bool,
        started: u32,
        crashes: u8,
    }

    pub const NONE: Guard = Guard { path: &[], watch: None, armed: false, started: 0, crashes: 0 };
    static mut GUARD: Guard = NONE;

    fn st() -> &'static mut Guard {
        unsafe { &mut *core::ptr::addr_of_mut!(GUARD) }
    }

    // two files: with a face app and a page app both start at boot, and one flag would hide the other's
    pub fn path(face: bool) -> &'static [u8] {
        if face { b"/NAND:/wp2apps/face.grd\0" } else { b"/NAND:/wp2apps/page.grd\0" }
    }

    fn read<const N: usize>(path: &[u8]) -> Option<[u8; N]> {
        let mut f: fs::File = [0; 0x2C];
        if fs::open(&mut f, path, fs::READ) < 0 {
            return None;
        }
        let mut b = [0u8; N];
        let ok = fs::read_exact(&mut f, &mut b);
        fs::close(&mut f);
        ok.then_some(b)
    }

    fn write(path: &[u8], w: Watch) {
        let mut f: fs::File = [0; 0x2C];
        if fs::open(&mut f, path, fs::WRITE | fs::CREATE) >= 0 {
            fs::write(&mut f, &w.encode());
            fs::close(&mut f);
        }
    }

    /// PRELOAD of the face or a page with an app: false = this package took the watch down on the last boots, do not
    /// run it. The flag's id is the package's checksum: an update of the app gets a new chance.
    pub fn allows(slot: u8, face: bool) -> bool {
        let g = st();
        *g = Guard { path: path(face), ..NONE };
        let Some(h) = read::<HEADER_SIZE>(&slot_path(slot, false)).and_then(|raw| parse_header(&raw).ok()) else {
            return true;
        };
        g.watch = at_boot(read::<8>(g.path).and_then(|b| Watch::decode(&b)), h.body_crc);
        g.watch.is_some()
    }

    /// The app is about to start.
    pub fn arm() {
        let g = st();
        g.started = millis();
        if let Some(w) = g.watch.filter(|_| !g.armed && g.started < BOOT_MS) {
            write(g.path, w);
            g.armed = true;
        }
    }

    /// The app ended with an error: false = it does so again and again.
    pub fn retry() -> bool {
        let g = st();
        g.crashes = if millis().wrapping_sub(g.started) < SURVIVED_MS { g.crashes + 1 } else { 1 };
        g.crashes < CRASHES
    }

    pub fn tick() {
        let g = st();
        let Some(w) = g.watch.as_mut().filter(|_| g.armed) else { return };
        let up = millis().wrapping_sub(g.started);
        if up >= SURVIVED_MS {
            disarm();
        } else if up >= LOADED_MS && w.stage == Stage::Loading {
            w.stage = Stage::Loaded;
            write(g.path, *w);
        }
    }

    /// The app got through, or the view goes away in an orderly way.
    pub fn disarm() {
        let g = st();
        if core::mem::take(&mut g.armed) {
            fs::unlink(g.path);
        }
    }
}
