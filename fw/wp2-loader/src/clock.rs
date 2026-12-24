//! The stock preference controls presentation only. RTC hours remain in 0..24.
#[cfg(target_os = "none")]
pub fn twelve_hour() -> Option<bool> {
    use crate::plat::{stock::UX2SYS_GET, PROP_12H};
    let mut value = u32::MAX;
    // The dispatcher returns a non-null pointer on success. Read only our own output.
    let get = stock!(UX2SYS_GET, fn(u32, *mut u32) -> u32);
    match (get(PROP_12H, &mut value) != 0, value) {
        (true, 0) => Some(false),
        (true, 1) => Some(true),
        _ => None,
    }
}

/// Compact NUL-terminated WP2 status label. Unknown preference keeps the old 12-hour display.
pub fn label(time: Option<(u8, u8)>, twelve: Option<bool>) -> [u8; 6] {
    let Some((h @ 0..=23, m @ 0..=59)) = time else { return *b"--:--\0" };
    let twelve = twelve.unwrap_or(true);
    let h = if twelve { (h + 11) % 12 + 1 } else { h };
    if twelve && h < 10 {
        [b'0' + h, b':', b'0' + m / 10, b'0' + m % 10, 0, 0]
    } else {
        [b'0' + h / 10, b'0' + h % 10, b':', b'0' + m / 10, b'0' + m % 10, 0]
    }
}

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn status_clock() {
        for h in 0..24 {
            for m in 0..60 {
                let time = Some((h, m));
                let hour = match h % 12 { 0 => 12, n => n };
                for (mode, expected) in [
                    (Some(true), format!("{hour}:{m:02}")),
                    (Some(false), format!("{h:02}:{m:02}")),
                ] {
                    let buf = label(time, mode);
                    assert_eq!(&buf[..expected.len()], expected.as_bytes());
                    assert_eq!(buf[expected.len()], 0);
                }
                assert_eq!(label(time, None), label(time, Some(true)));
            }
        }
        for invalid in [None, Some((24, 0)), Some((0, 60))] {
            assert_eq!(label(invalid, None), *b"--:--\0");
        }
    }
}
