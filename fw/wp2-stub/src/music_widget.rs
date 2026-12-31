//! Ember's music widget on the cards next to the face (header version 24, `music_widget`), in place of the stock's 0x5C:
//! the player (music.rs) in 344 x 166 without the volume. A tap past the buttons opens the player. The Watch 3 Pro has no
//! such widget, its music card is a view (docs/recon.md "Music screen").

use wp2_core::lvcmd::{MEDIA_NEXT, MEDIA_PLAY, MEDIA_PREV};

use crate::font::ICONS64;
use crate::music::{build, close, refresh, Button, Look, State, NEXT_ICON, PLAY_ICON, PREVIOUS_ICON};
use crate::shade::{style, Obj};
use crate::stock::LV_STYLE_BG_COLOR;

const VIEW: u32 = 0x90;
/// as the other stock cards (card.rs)
const CARD_BG: u32 = 0x2966;

const fn button(cmd: u8, x: i32, w: i32, icon: &'static [u8]) -> Button {
    Button { cmd, x, y: 123, w, h: 62, icon, font: &ICONS64 }
}

static CARD: Look = Look {
    w: 344,
    h: 166,
    empty: (18, 100, None),
    title: (11, 296),
    artist: (47, 296),
    buttons: &[
        button(MEDIA_PREV, 62, 92, PREVIOUS_ICON),
        button(MEDIA_PLAY, 172, 108, PLAY_ICON),
        button(MEDIA_NEXT, 282, 92, NEXT_ICON),
    ],
    // M3 Expressive morph: pill (31) -> squircle (16) playing -> compact soft-square (10) pressed
    corners: (16, 10),
    level: None,
};

/// The card view's record of a widget (card.rs `Ctx`), with our state.
#[repr(C)]
struct Ctx {
    presenter: [u32; 4],
    obj: Obj,
    state: *mut State,
}

/// A wgt_reg entry (card.rs `WgtReg`) whose tap opens a view.
#[repr(C)]
pub struct Widget {
    id: u8,
    class: u8,
    state: u16,
    scene: u32,
    tap: u32,
    delete: extern "C" fn(*mut Ctx) -> i32,
    create: extern "C" fn(*mut Ctx) -> i32,
    update: extern "C" fn(*mut Ctx) -> i32,
    focus: extern "C" fn(*mut Ctx, u32) -> i32,
    reload: extern "C" fn(*mut Ctx, u32) -> i32,
}

pub static WIDGET: Widget = Widget {
    id: 0x5C,
    class: 3, // 344 x 166
    state: size_of::<State>() as u16,
    scene: 0,
    tap: VIEW,
    delete,
    create,
    update,
    focus: nothing,
    reload: nothing,
};

extern "C" fn create(ctx: *mut Ctx) -> i32 {
    let ctx = unsafe { &*ctx };
    if !ctx.obj.is_null() && !ctx.state.is_null() {
        style(ctx.obj, LV_STYLE_BG_COLOR, CARD_BG, 0);
        build(ctx.state, ctx.obj, &CARD);
    }
    0
}

/// Right after `create`, then every second while the card shows.
extern "C" fn update(ctx: *mut Ctx) -> i32 {
    if let Some(s) = unsafe { (*ctx).state.as_mut() } {
        refresh(s);
    }
    0
}

/// The card view then frees the state.
extern "C" fn delete(ctx: *mut Ctx) -> i32 {
    if let Some(s) = unsafe { (*ctx).state.as_mut() } {
        close(s);
    }
    0
}

extern "C" fn nothing(_: *mut Ctx, _: u32) -> i32 {
    0
}
