//! Exercise records and the forecast (docs/abi-1.4.md, "Exercise" and "Weather"). It shows how many workouts the watch keeps
//! and the types of the two newest, never a time or a place. A tap stores a made-up run: it stays in Exercise Records and
//! goes to the phone, so tap in the emulator only. BUTTON returns.
#![no_std]
#![no_main]

use cmf_wp2_app::{Api, Exercise, BUTTON, TOUCH_DOWN};

cmf_wp2_app::entry!(main);

/// read by tests/test_exercise_e2e.py: the count, the distances of records 0 and 1, whether one past the end is None, the
/// last write's result, the degrees (999 = no forecast)
#[unsafe(no_mangle)]
static mut PROBE: [i32; 6] = [0; 6];

fn run(n: u32) -> Exercise {
    let mut r = Exercise::default();
    r.0[..4].copy_from_slice(&1_798_700_400u32.to_le_bytes()); // start
    r.0[4..8].copy_from_slice(&600u32.to_le_bytes()); // duration
    r.0[8] = 1; // type
    r.0[0xA..0xC].copy_from_slice(&1003u16.to_le_bytes()); // its algorithm
    r.0[0xE..0x10].copy_from_slice(&72u16.to_le_bytes()); // kcal
    r.0[0x30..0x34].copy_from_slice(&(1000 * n).to_le_bytes()); // distance
    r
}

fn distance(e: &Exercise) -> i32 {
    i32::from_le_bytes([e.0[0x30], e.0[0x31], e.0[0x32], e.0[0x33]])
}

fn show(api: &Api, wrote: i32) {
    let count = api.exercise_count();
    let read = |i| api.exercise_read(i);
    let (a, b) = (read(0), read(1));
    let n = count.unwrap_or(0);
    let past = read(n as u8).is_none();
    let weather = api.weather();
    let of = |e: &Option<Exercise>| e.as_ref().map_or(-1, distance);
    let probe = [count.map_or(-1, |c| c as i32), of(&a), of(&b), past as i32, wrote, weather.as_ref().map_or(999, |w| w.temp_c())];
    unsafe { core::ptr::write_volatile(&raw mut PROBE, probe) };
    api.rect(60, 120, 346, 230, 0);
    let digits = [b'0' + (n / 10 % 10) as u8, b'0' + (n % 10) as u8];
    api.text(80, 140, "WORKOUTS", 0xFFFF);
    api.text(280, 140, core::str::from_utf8(&digits).unwrap_or("?"), 0xFFFF);
    for (i, e) in [a, b].iter().enumerate() {
        let t = e.as_ref().map_or(0, |e| e.sport_type());
        let digits = [b'0' + t / 100, b'0' + t / 10 % 10, b'0' + t % 10];
        api.text(80, 180 + 40 * i as i16, "TYPE", 0xFFFF);
        api.text(280, 180 + 40 * i as i16, if e.is_some() { core::str::from_utf8(&digits).unwrap_or("?") } else { "-" }, 0xFFFF);
    }
    api.text(80, 260, if wrote == 0 { "WRITE OK" } else { "WRITE FAILED" }, 0xFFFF);
    api.text(80, 300, if weather.is_some() { "FORECAST" } else { "NO FORECAST" }, 0xFFFF);
    api.show();
}

fn main(api: &'static Api) -> i32 {
    show(api, 0);
    loop {
        match api.event(u32::MAX) {
            Some(e) if e.kind == TOUCH_DOWN => {
                let n = api.exercise_count().unwrap_or(0) + 1;
                show(api, api.exercise_write(&run(n)));
            }
            Some(e) if e.kind == BUTTON => return 0,
            _ => {}
        }
    }
}
