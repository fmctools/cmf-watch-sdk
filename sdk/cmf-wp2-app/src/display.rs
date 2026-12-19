//! Direct, double-buffered RGB565 drawing on loaders that support it.
use crate::Api;
use core::marker::PhantomData;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, Ordering};

const OPEN: u8 = 0;
const ACQUIRE: u8 = 1;
const TRY_ACQUIRE: u8 = 2;
const PRESENT: u8 = 3;
const DISCARD: u8 = 4;
const PRESENT_RGB: u8 = 5;
const AGAIN: i32 = -11;

static DISPLAY_TAKEN: AtomicBool = AtomicBool::new(false);
static REQUEST_BUSY: AtomicBool = AtomicBool::new(false);
// The loader requires command buffers to be inside the app image.
static mut REQUEST: [u8; 20] = [0; 20];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayError {
    /// The loader or watch model lacks direct display support.
    Unsupported,
    /// A Display handle already exists or this run has created an LVGL screen.
    Busy,
    /// The app is covered or the screen is suspended. Resume through the normal event loop.
    Paused,
    /// The loader could not allocate a second framebuffer.
    OutOfMemory,
    /// Another loader error.
    Loader(i32),
}

impl From<i32> for DisplayError {
    fn from(code: i32) -> Self {
        match code {
            -95 => Self::Unsupported,
            -16 => Self::Busy,
            -3 => Self::Paused,
            -12 => Self::OutOfMemory,
            code => Self::Loader(code),
        }
    }
}

/// Exclusive access to the direct display on the app's thread.
pub struct Display<'a> {
    api: &'a Api,
    _app_thread: PhantomData<*mut ()>,
}

/// A writable back buffer. Dropping it without presenting releases the lease.
#[must_use]
pub struct Frame<'a> {
    api: &'a Api,
    pixels: NonNull<u16>,
    queued: bool,
    _lease: PhantomData<&'a mut ()>,
}

impl Api {
    /// Switches this app run to direct RGB565 drawing. The loader keeps the two
    /// buffers until the app exits. Drop the handle to allow another `display()`.
    /// On [`DisplayError::Paused`], retry from the event loop with a finite timeout.
    /// Screen suspend starts producing `PAUSE` and `RESUME` after a successful open.
    pub fn display(&self) -> Result<Display<'_>, DisplayError> {
        if self.abi_minor < 2
            || (self.width, self.height) != (466, 466)
            || !crate::api().is_some_and(|api| core::ptr::eq(self, api))
        {
            return Err(DisplayError::Unsupported);
        }
        if DISPLAY_TAKEN.swap(true, Ordering::Acquire) {
            return Err(DisplayError::Busy);
        }
        if let Err(code) = request(self, OPEN) {
            DISPLAY_TAKEN.store(false, Ordering::Release);
            return Err(if code == -22 {
                DisplayError::Unsupported
            } else {
                code.into()
            });
        }
        Ok(Display {
            api: self,
            _app_thread: PhantomData,
        })
    }
}

impl Display<'_> {
    /// Waits for a writable buffer without consuming app events.
    pub fn acquire(&mut self) -> Result<Frame<'_>, DisplayError> {
        let address = request(self.api, ACQUIRE)?;
        self.frame(address)
    }

    /// Returns `Ok(None)` if a queued frame still owns the other buffer.
    pub fn try_acquire(&mut self) -> Result<Option<Frame<'_>>, DisplayError> {
        match request(self.api, TRY_ACQUIRE) {
            Ok(address) => self.frame(address).map(Some),
            Err(AGAIN) => Ok(None),
            Err(code) => Err(code.into()),
        }
    }

    fn frame(&mut self, address: u32) -> Result<Frame<'_>, DisplayError> {
        let Some(pixels) = NonNull::new(address as usize as *mut u16).filter(|p| p.is_aligned())
        else {
            let _ = request(self.api, DISCARD);
            return Err(DisplayError::Loader(-22));
        };
        Ok(Frame {
            api: self.api,
            pixels,
            queued: false,
            _lease: PhantomData,
        })
    }
}

impl Display<'_> {
    /// The figOS shell only: posts `area` (x0, y0, x1, y1, inclusive) of a 466 × 466 RGB888 frame at `rgb` (R, G, B
    /// bytes, a firmware built with `rgb888`) as is. `Ok(false)`: the last one is still on its way, try again. The
    /// pixels stay the loader's to read until [`Display::rgb_busy`] says false.
    pub fn present_rgb(&mut self, rgb: *const u8, area: [i16; 4]) -> Result<bool, DisplayError> {
        let mut tail = [0u8; 12];
        tail[..4].copy_from_slice(&(rgb as usize as u32).to_le_bytes());
        for (k, v) in area.iter().enumerate() {
            tail[4 + 2 * k..6 + 2 * k].copy_from_slice(&v.to_le_bytes());
        }
        match request_rgb(self.api, tail) {
            Ok(_) => Ok(true),
            Err(AGAIN) => Ok(false),
            Err(code) => Err(code.into()),
        }
    }

    /// Whether the frame [`Display::present_rgb`] posted is still being read.
    pub fn rgb_busy(&mut self) -> bool {
        request_rgb(self.api, [0; 12]) == Err(AGAIN)
    }
}

impl Drop for Display<'_> {
    fn drop(&mut self) {
        // Also releases a lease if the app forgot its Frame.
        let _ = request(self.api, DISCARD);
        DISPLAY_TAKEN.store(false, Ordering::Release);
    }
}

impl Frame<'_> {
    pub fn width(&self) -> usize {
        usize::from(self.api.width)
    }

    pub fn height(&self) -> usize {
        usize::from(self.api.height)
    }

    /// Writable RGB565 pixels in row order, with no padding between rows.
    /// Draw the whole frame. The buffer may contain an earlier frame from this run.
    pub fn pixels(&mut self) -> &mut [u16] {
        let len = self.width() * self.height();
        // The loader has leased an initialized back buffer. The borrow cannot
        // outlive this Frame or overlap a presentation of it.
        unsafe { core::slice::from_raw_parts_mut(self.pixels.as_ptr(), len) }
    }

    /// Queues the frame and ends the write lease. The next acquisition waits
    /// until the old front buffer is writable.
    pub fn present(mut self) -> Result<(), DisplayError> {
        request(self.api, PRESENT)?;
        self.queued = true;
        Ok(())
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if !self.queued {
            let _ = request(self.api, DISCARD);
        }
    }
}

fn request(api: &Api, command: u8) -> Result<u32, i32> {
    if REQUEST_BUSY.swap(true, Ordering::Acquire) {
        return Err(-16);
    }
    let p = core::ptr::addr_of_mut!(REQUEST);
    // Protocol version 1 returns the framebuffer address in the status word.
    unsafe { p.write([0x1c, 8, 0, 0, command, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]) };
    let rc = (api.lv_submit)(p.cast(), 12);
    REQUEST_BUSY.store(false, Ordering::Release);
    if rc >= 0 {
        Ok(rc as u32)
    } else {
        Err(rc)
    }
}

// the same request record (the loader ties the lease to its address), 20 bytes long
fn request_rgb(api: &Api, tail: [u8; 12]) -> Result<u32, i32> {
    if REQUEST_BUSY.swap(true, Ordering::Acquire) {
        return Err(-16);
    }
    let p = core::ptr::addr_of_mut!(REQUEST);
    let mut req = [0x1c, 20, 0, 0, PRESENT_RGB, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    req[8..].copy_from_slice(&tail);
    unsafe { p.write(req) };
    let rc = (api.lv_submit)(p.cast(), 20);
    REQUEST_BUSY.store(false, Ordering::Release);
    if rc >= 0 { Ok(rc as u32) } else { Err(rc) }
}
