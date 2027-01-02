#![no_std]
#![no_main]
//! The Watch 3 Pro's FMC stub: the library's hooks, then FMC's own (header versions 5 to 0xF; 0x10 on is Ember's,
//! firmwares/ember/wp3-stub, which adds its own hooks to the library's instead).
//!
//! Version 5 adds goal buzz (goal.rs): type 5's create and destroy in the widget type table, and its tap handler.

use fmc_wp3_stub::{goal, Header};

/// In the order src/wp2apps/firmware.py reads them (WP3_HEADERS 5 on).
#[repr(C)]
struct Fmc {
    header: Header,
    /// version 5: goal buzz (goal.rs): type 5's create and destroy in the widget type table, and its tap handler
    goal_create: extern "C" fn(*mut u8) -> i32,
    goal_destroy: extern "C" fn(*mut u8) -> i32,
    goal_click: extern "C" fn(*mut u8),
}
unsafe impl Sync for Fmc {}

#[used]
#[unsafe(link_section = ".header")]
static HEADER: Fmc = Fmc {
    header: Header { version: 5, ..fmc_wp3_stub::HEADER },
    goal_create: goal::wp3_goal_create,
    goal_destroy: goal::wp3_goal_destroy,
    goal_click: goal::wp3_goal_click,
};
