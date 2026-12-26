//! Stock apps the user hid from the app list (stub 43, Cinder and Ember; docs/firmwares.md "Hidden stock apps"): a bit per
//! stock row (docs/firmwares.md "Stock app list") in a u32, little-endian, in PATH; no file = none. Written by the
//! loader (the sheet of a long press, the "Hidden apps" screen), read by the stub at every layout of the list.
#[cfg(any(target_os = "none", test))]
use crate::fs;

pub const PATH: &[u8] = b"/NAND:/wp2apps/hide.cfg\0";
pub const ROWS: u8 = 25;
/// Settings has the way back ("Hidden apps"), so it always shows
pub const SETTINGS: u8 = 24;

pub fn can_hide(row: u8) -> bool {
    row < ROWS && row != SETTINGS
}

/// The mask in the file's bytes, without the rows that cannot be hidden.
pub fn mask(raw: [u8; 4]) -> u32 {
    u32::from_le_bytes(raw) & ((1 << ROWS) - 1) & !(1 << SETTINGS)
}

/// `mask` with `row` hidden or shown
pub fn with(mask: u32, row: u8, hide: bool) -> u32 {
    match (can_hide(row), hide) {
        (false, _) => mask,
        (_, true) => mask | 1 << row,
        (_, false) => mask & !(1 << row),
    }
}

#[cfg(any(target_os = "none", test))]
/// Watch Pro 2 only, as `fs`. A short file (a reset in the write) hides nothing.
pub fn read() -> u32 {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, PATH, fs::READ) < 0 {
        return 0;
    }
    let mut raw = [0u8; 4];
    let ok = fs::read_exact(&mut f, &mut raw);
    fs::close(&mut f);
    if ok { mask(raw) } else { 0 }
}

#[cfg(any(target_os = "none", test))]
pub fn write(mask: u32) {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, PATH, fs::WRITE | fs::CREATE) >= 0 {
        fs::write(&mut f, &mask.to_le_bytes());
        fs::close(&mut f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_never_hides() {
        assert_eq!(mask([0xFF; 4]), 0x00FF_FFFF);
        let m = with(with(0, 12, true), 3, true);
        assert_eq!(m, 1 << 12 | 1 << 3);
        assert_eq!(mask(m.to_le_bytes()), m);
        assert_eq!(with(m, 12, false), 1 << 3);
        assert_eq!((with(m, SETTINGS, true), with(m, 200, true)), (m, m));
    }
}
