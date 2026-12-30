//! The App Loader inside the firmware: `wp2apps build` puts its package at the very end of app.bin (`loader` in
//! firmware.toml), and the stub writes it to the loader's slot at boot when that has none or an older version. So a
//! firmware is one install. Ember and Cinder on the Watch Pro 2 have theirs in res_e instead (wp2-stub nand2.rs).
//!
//! ```text
//! package  loader.wp2app, zero padded to a multiple of 4
//! trailer  "WP2L", u32 size of the package
//! ```
//! Found from the image's own length in its header (ACTH +0x18, without the 0x200 bytes before it), so no stub header
//! field points at it.

pub const MAGIC: [u8; 4] = *b"WP2L";
const TRAILER: usize = 8;

/// The loader's package at the end of `app`; None when the firmware has none.
pub fn find(app: &[u8]) -> Option<&[u8]> {
    let (body, trailer) = app.split_at(app.len().checked_sub(TRAILER)?);
    let size = u32::from_le_bytes(trailer[4..].try_into().unwrap()) as usize;
    if trailer[..4] != MAGIC {
        return None;
    }
    let padded = size.checked_add(3)? & !3;
    body.get(body.len().checked_sub(padded)?..)?.get(..size)
}

#[cfg(target_os = "none")]
pub use target::install;

#[cfg(target_os = "none")]
mod target {
    use super::find;
    use crate::layout::{slot_path, DIR, LOADER_SLOT};
    use crate::model::Model;
    use crate::pkg::{parse_header, HEADER_SIZE};
    use crate::port::{self, File, CREATE, READ, WRITE};

    const APP: usize = 0x1000_0000;
    const APP_HEAD: usize = 0x200;

    fn version(m: &Model, raw: &[u8]) -> Option<u32> {
        let raw = port::loader_model_ok(m, raw.get(..HEADER_SIZE)?.try_into().ok()?)?;
        parse_header(&raw).ok().map(|h| h.version)
    }

    /// At boot, once /NAND: is mounted and before anything reads the loader. The new file takes the old one's place only
    /// when it is whole; a reset in between leaves no loader, and the next boot writes it again.
    pub fn install(m: &Model) {
        let size = unsafe { ((APP + 0x18) as *const u32).read() } as usize;
        let app = unsafe { core::slice::from_raw_parts(APP as *const u8, APP_HEAD + size) };
        let Some(new) = find(app) else { return };
        let (pkg, tmp) = (slot_path(LOADER_SLOT, false), slot_path(LOADER_SLOT, true));
        let mut file: File = [0; 0x2C];
        let mut head = [0u8; HEADER_SIZE];
        let mut old = None;
        if port::open(m, &mut file, &pkg, READ) >= 0 {
            if port::read_exact(m, &mut file, &mut head) {
                old = version(m, &head);
            }
            port::close(m, &mut file);
        }
        // the same or a newer one, from the store, stays
        let new_version = version(m, new);
        if new_version.is_none() || old >= new_version {
            return;
        }
        port::mkdir(m, DIR);
        port::unlink(m, &tmp);
        if port::open(m, &mut file, &tmp, WRITE | CREATE) < 0 {
            return;
        }
        // through RAM: whole sectors go to the NAND's DMA straight from the caller's buffer, and `new` is in flash
        let mut buf = [0u8; 512];
        let ok = new.chunks(buf.len()).all(|part| {
            buf[..part.len()].copy_from_slice(part);
            port::write(m, &mut file, &buf[..part.len()]) == part.len() as i32
        });
        let ok = port::sync(m, &mut file) >= 0 && ok;
        if port::close(m, &mut file) >= 0 && ok {
            port::unlink(m, &pkg);
            port::rename(m, &tmp, &pkg);
        } else {
            port::unlink(m, &tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(package: &[u8]) -> Vec<u8> {
        let mut app = vec![0xAA; 16];
        app.extend(package);
        app.resize(app.len().next_multiple_of(4), 0);
        app.extend(MAGIC);
        app.extend((package.len() as u32).to_le_bytes());
        app
    }

    #[test]
    fn finds_the_package() {
        for package in [&b"12345678"[..], b"123456789", b"1234567"] {
            assert_eq!(find(&app(package)), Some(package));
        }
    }

    #[test]
    fn no_package() {
        assert_eq!(find(&[]), None);
        assert_eq!(find(&[0xAA; 64]), None);
        for size in [25u32, 1000, u32::MAX] {
            let mut bad = app(b"12345678");
            let at = bad.len() - 4;
            bad[at..].copy_from_slice(&size.to_le_bytes());
            assert_eq!(find(&bad), None, "a size past the image's start");
        }
    }
}
