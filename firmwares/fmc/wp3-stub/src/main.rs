#![no_std]
#![no_main]
//! The Watch 3 Pro's FMC stub: the library's hooks, then FMC's own (header versions 5 to 0xF; 0x10 on is Ember's,
//! firmwares/ember/wp3-stub, which adds its own hooks to the library's instead).
//!
//! Version 5 adds goal buzz (goal.rs): type 5's create and destroy in the widget type table, and its tap handler.
//! Version 6 clears the crown's leftover vertical scroll sum, so a crown click back after a finger scroll is not lost
//! (crown.rs).

use fmc_wp3_stub::{crown, goal, Header};

/// In the order src/wp2apps/firmware.py reads them (WP3_HEADERS 5 on).
#[repr(C)]
struct Fmc {
    header: Header,
    /// version 5: goal buzz (goal.rs): type 5's create and destroy in the widget type table, and its tap handler
    goal_create: extern "C" fn(*mut u8) -> i32,
    goal_destroy: extern "C" fn(*mut u8) -> i32,
    goal_click: extern "C" fn(*mut u8),
    /// version 6: replaces `strd r2, r1, [r4, #0x34]` in the indev proc's vertical crown branch (crown.rs)
    crown: unsafe extern "C" fn(),
}
unsafe impl Sync for Fmc {}

#[used]
#[unsafe(link_section = ".header")]
static HEADER: Fmc = Fmc {
    header: Header { version: 6, ..fmc_wp3_stub::HEADER },
    goal_create: goal::wp3_goal_create,
    goal_destroy: goal::wp3_goal_destroy,
    goal_click: goal::wp3_goal_click,
    crown: crown::wp3_crown_vertical,
};
