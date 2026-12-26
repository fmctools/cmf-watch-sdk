//! Cinder's interactive back swipe (docs/recon.md "Cinder: interactive back swipe"): a right drag that starts at the
//! left edge moves the focused stock view with the finger. The stub's gesture callbacks (fw/wp2-stub/src/swipe.rs)
//! drive it; this is the math.

/// the gesture callbacks see a drag first after about 50 px of travel (the stock's gesture limit), so "starts at the
/// edge" is checked on that first point
pub const EDGE: i32 = 120;
/// lv_timer period of the drag (ms), below the panel's 18
pub const TICK_MS: u32 = 10;
/// ticks the view may stay off screen after the back key before it slides back (the view took the key itself)
pub const WAIT_TICKS: u8 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum State {
    Idle = 0,
    /// the view follows the finger
    Drag = 1,
    /// it slides out
    Out = 2,
    /// out: the back key is sent
    Wait = 3,
}

impl State {
    pub fn from(b: u8) -> State {
        match b {
            1 => State::Drag,
            2 => State::Out,
            3 => State::Wait,
            _ => State::Idle,
        }
    }
}

/// the view's offset for a finger at `x` that started at `start`: never left of its place
pub fn offset(start: i32, x: i32) -> i32 {
    (x - start).max(0)
}

/// px/s after `dx` px in `dt` ms: half the new one, half the history, so one jittery read does not flick
pub fn speed(was: i32, dx: i32, dt: u32) -> i32 {
    ((was + dx * 1000 / dt.max(1) as i32) / 2).clamp(-9999, 9999)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finger() {
        assert_eq!((offset(60, 40), offset(60, 200)), (0, 140));
        let mut v = 0;
        for _ in 0..6 {
            v = speed(v, 20, 10);
        }
        assert!(v > 1900 && v <= 2000);
        assert_eq!(speed(0, 400, 0), 9999);
        assert_eq!((State::from(3), State::from(9)), (State::Wait, State::Idle));
    }
}
