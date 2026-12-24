//! crash-probe: takes a CPU fault half a second after its start, on purpose (tests/test_crash_e2e.py), or resets the
//! watch when its file "reset" exists. Never install it on a watch: as the face it reboots an older loader for ever.
#![no_std]
#![no_main]

use cmf_wp2_app::Api;

cmf_wp2_app::entry!(main);
cmf_wp2_app::app_features!(cmf_wp2_app::PAGE | cmf_wp2_app::FACE);

fn main(api: &'static Api) -> i32 {
    api.rect(0, 0, 466, 466, 0xF800);
    api.show();
    let start = api.now();
    while api.now().wrapping_sub(start) < 500 {
        let _ = api.event(100);
    }
    if api.file_read("reset", 0, &mut [0u8; 1]) > 0 {
        // SCB.AIRCR: VECTKEY | SYSRESETREQ, what no fault handler can catch
        unsafe { (0xE000_ED0C as *mut u32).write_volatile(0x05FA_0004) };
    }
    unsafe { core::arch::asm!("udf #0") };
    0
}
