//! Apps the user hid from the app list (stub 43 the stock ones, 48 the installed ones too; Cinder and Ember,
//! docs/firmwares.md "Hidden apps"): a u64, little-endian, in PATH; no file = none. Bit i < ROWS is a stock row
//! (docs/firmwares.md "Stock app list"), bit `slot(n)` the app in slot n; stubs 43..47 know only the first four bytes. Written
//! by the loader (the sheet of a long press, the "Hidden apps" screen) and, when the slot's app goes, by the stub; read by the
//! stub at every layout of the list.
//!
//! The Watch 3 Pro's list has 30 entries (model.rs WP3 applist_entries, Settings at 28), so its stock bits are
//! 0..30 — bits 25..29 sit where the Watch Pro 2 has nothing, and bit 28 is its Settings. The two models never
//! share a watch, so one file serves both: `mask` keeps every bit either model can hide and each reader drops
//! the other's. `is_hidden`/`can_hide` take the model's row count and Settings row; the Watch Pro 2 forms below
//! (`ROWS`/`SETTINGS`) stay for its stub and loader.
#[cfg(any(target_os = "none", test))]
use crate::fs;
use crate::layout::SLOTS_MAX;

pub const PATH: &[u8] = b"/NAND:/wp2apps/hide.cfg\0";
/// Watch Pro 2 stock rows; the Watch 3 Pro has 30 (`model::WP3.applist_entries`), Settings at 28.
pub const ROWS: u8 = 25;
/// Settings has the way back ("Hidden apps"), so it always shows. Watch Pro 2 row 24; Watch 3 Pro row 28.
pub const SETTINGS: u8 = 24;
const SLOT0: u8 = 32;
/// The most apps that can be hidden on the Watch Pro 2: every slot's and every stock row but Settings
pub const MOST: usize = (SLOTS_MAX + ROWS - 1) as usize;
/// The most on the Watch 3 Pro: every slot's and every stock row but Settings (30 rows)
pub const MOST_WP3: usize = (SLOTS_MAX + 30 - 1) as usize;

/// The bit of the app in slot `n`; for the loader's and the other special slots one that cannot be hidden.
pub fn slot(n: u8) -> u8 {
    n.saturating_add(SLOT0)
}

pub fn can_hide(bit: u8) -> bool {
    can_hide_m(bit, ROWS, SETTINGS)
}

/// Whether stock row `bit` of a model with `rows` entries (Settings at `settings`) can be hidden, or an app slot.
pub fn can_hide_m(bit: u8, rows: u8, settings: u8) -> bool {
    (bit < rows && bit != settings) || (SLOT0..SLOT0 + SLOTS_MAX).contains(&bit)
}

pub fn is_hidden(mask: u64, bit: u8) -> bool {
    can_hide(bit) && mask >> bit & 1 != 0
}

pub fn is_hidden_m(mask: u64, bit: u8, rows: u8, settings: u8) -> bool {
    can_hide_m(bit, rows, settings) && mask >> bit & 1 != 0
}

/// The mask in the file's bytes, without the bits that cannot be hidden on either model.
pub fn mask(raw: [u8; 8]) -> u64 {
    let stock = ((1u64 << ROWS) - 1) & !(1u64 << SETTINGS) | ((1u64 << 30) - 1) & !(1u64 << 28);
    u64::from_le_bytes(raw) & (stock | ((1u64 << SLOTS_MAX) - 1) << SLOT0)
}

/// `mask` with `bit` hidden or shown
pub fn with(mask: u64, bit: u8, hide: bool) -> u64 {
    with_m(mask, bit, hide, ROWS, SETTINGS)
}

/// `mask` with row `bit` of a model with `rows` entries (Settings at `settings`) hidden or shown
pub fn with_m(mask: u64, bit: u8, hide: bool, rows: u8, settings: u8) -> u64 {
    match (can_hide_m(bit, rows, settings), hide) {
        (false, _) => mask,
        (_, true) => mask | 1 << bit,
        (_, false) => mask & !(1 << bit),
    }
}

/// "None", "1 app", "12 apps": the Settings row's subtitle, NUL-terminated (n <= MOST)
pub const fn count_text(n: usize) -> [u8; 8] {
    if n == 0 {
        return *b"None\0\0\0\0";
    }
    let mut t = [0; 8];
    let mut at = 0;
    if n >= 10 {
        t[0] = b'0' + (n / 10) as u8;
        at = 1;
    }
    t[at] = b'0' + (n % 10) as u8;
    let word = b" apps";
    let len = if n == 1 { 4 } else { 5 };
    let mut i = 0;
    while i < len {
        t[at + 1 + i] = word[i];
        i += 1;
    }
    t
}

#[cfg(any(target_os = "none", test))]
/// Watch Pro 2 only, as `fs`. A file of four bytes is a stub 43..47 one: stock rows alone; a shorter one (a reset in
/// the write) hides nothing.
pub fn read() -> u64 {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, PATH, fs::READ) < 0 {
        return 0;
    }
    let mut raw = [0u8; 8];
    let n = fs::read(&mut f, &mut raw);
    fs::close(&mut f);
    if n >= 4 { mask(raw) } else { 0 }
}

#[cfg(any(target_os = "none", test))]
/// Hides or shows `bit`; no write when it is so already.
pub fn set(bit: u8, hide: bool) {
    set_m(bit, hide, ROWS, SETTINGS)
}

#[cfg(any(target_os = "none", test))]
/// As `set`, for a model with `rows` entries (Settings at `settings`).
pub fn set_m(bit: u8, hide: bool, rows: u8, settings: u8) {
    let was = read();
    let now = with_m(was, bit, hide, rows, settings);
    let mut f: fs::File = [0; 0x2C];
    if now != was && fs::open(&mut f, PATH, fs::WRITE | fs::CREATE) >= 0 {
        fs::write(&mut f, &now.to_le_bytes());
        fs::close(&mut f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_never_hides() {
        // both models' stock bits: WP2 0..24 minus 24, WP3 0..30 minus 28, plus the 24 slot bits
        assert_eq!(mask([0xFF; 8]), 0x00FF_FFFF_2FFF_FFFF);
        assert_eq!((0..30).filter(|&i| is_hidden_m(mask([0xFF; 8]), i, 30, 28)).count(), 29);
        assert_eq!((0..25).filter(|&i| is_hidden(mask([0xFF; 8]), i)).count(), 24);
        let m = with(with(0, 12, true), 3, true);
        assert_eq!(m, 1 << 12 | 1 << 3);
        assert_eq!(mask(m.to_le_bytes()), m);
        assert_eq!(with(m, 12, false), 1 << 3);
        assert_eq!((with(m, SETTINGS, true), with(m, 200, true)), (m, m));
        // the Watch 3 Pro's Settings (28) never hides; its row 24 (Calculator) does, and vice versa
        assert!(!can_hide_m(28, 30, 28) && can_hide_m(24, 30, 28));
        assert!(!can_hide(24) && can_hide(28) == false);
        assert_eq!(with_m(m, 28, true, 30, 28), m);
        assert_eq!(with_m(0, 28, true, 30, 28), 0);
        assert_eq!(MOST_WP3, 53);
    }

    #[test]
    fn slots_beside_the_stock_rows() {
        let m = with(with(0, 3, true), slot(0), true);
        assert_eq!(m.to_le_bytes(), [8, 0, 0, 0, 1, 0, 0, 0], "stubs 43..47 read the first four bytes");
        assert!(is_hidden(m, slot(0)) && is_hidden(m, 3) && !is_hidden(m, slot(3)) && !is_hidden(m, 0));
        assert!(can_hide(slot(SLOTS_MAX - 1)) && !can_hide(slot(SLOTS_MAX)));
        for special in 0xF0..=0xFF {
            assert!(!can_hide(slot(special)), "{special:#x}");
        }
        assert_eq!(with(m, slot(0), false), 8);
    }

    #[test]
    fn counts() {
        let text = |n| { let t = count_text(n); String::from_utf8(t[..t.iter().position(|&b| b == 0).unwrap()].to_vec()).unwrap() };
        assert_eq!([0, 1, 2, 9, 10, MOST].map(text), ["None", "1 app", "2 apps", "9 apps", "10 apps", "48 apps"]);
    }
}
