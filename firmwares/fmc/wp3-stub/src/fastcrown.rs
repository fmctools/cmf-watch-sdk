// Smart instant crown click for Watch 3 Pro (jx402_08 1.0.1.77):
//   - Stock `input_keypad` waits 350 ms (`0x15E`) after every `KEY_TYPE_SHORT_UP` before sending the key event,
//     purely to wait for a possible second click for a double-click shortcut.
//   - Hooks `b.w thread_timer_start` at 0x10157970: if this is the 350 ms wait for `KEY_TYPE_SHORT_UP` and no
//     active double-click shortcut is configured in `ux2sys[0xBB]` entry 0 (`0x3800DF40`), start with 0 ms delay.
//   - If a double-click shortcut IS configured (or during a BT call with a call shortcut), keep the 350 ms wait.
//   - Long-press (400 ms / 2 s / 6 s) and crown rotation are untouched.
//
// No writable statics (link.ld requires .data + .bss == 0).
use core::mem::transmute;

const STOCK_TIMER_START: usize = 0x101D_BA95;
const BTCALL_STATE: usize = 0x1016_B929;
const KEY_FUNC_DOUBLE: usize = 0x3800_DF40;

const KEYPAD_EVENT_OFF: usize = 0x94;
const KEY_TYPE_SHORT_UP: u32 = 0x0400_0000;
const DOUBLE_WAIT_MS: u32 = 0x15E;

fn has_active_double_click() -> bool {
    let btcall_state: extern "C" fn() -> u32 = unsafe { transmute(BTCALL_STATE) };
    let mut i = 0usize;
    while i < 5 {
        let slot = (KEY_FUNC_DOUBLE + 8 + i * 8) as *const u8;
        let ctx = unsafe { slot.add(1).read_volatile() };
        let act = unsafe { (slot.add(2) as *const u16).read_volatile() };
        if ctx == 0 && (1..=0x12).contains(&act) {
            return true;
        }
        if ctx == 1 && act != 0 && btcall_state() != 0 {
            return true;
        }
        if (2..=4).contains(&ctx) && act != 0 {
            return true;
        }
        i += 1;
    }
    false
}

pub extern "C" fn wp3_key_report_start(keypad: *mut u8, mut delay_ms: u32) -> i32 {
    if !keypad.is_null() && delay_ms == DOUBLE_WAIT_MS {
        let ev = unsafe { (keypad.add(KEYPAD_EVENT_OFF) as *const u32).read_volatile() };
        if ev == KEY_TYPE_SHORT_UP && !has_active_double_click() {
            delay_ms = 0;
        }
    }
    let start: extern "C" fn(*mut u8, u32) -> i32 = unsafe { transmute(STOCK_TIMER_START) };
    start(keypad, delay_ms)
}
