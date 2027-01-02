//! Ember's Material 3 Expressive (Wear OS 6) music screen (header version 24, `music`): the proc of view 0x90 in place
//! of the stock presenter, in the app list and as a page next to the face alike, and of the Watch 3 Pro's card 0x10A.
//! Signature M3 Expressive touches: 138x138 hero Play/Pause button morphing between an 8-lobed scalloped `Cookie8`
//! (vivid primary) while playing and a 4-leaf `Clover4` (primaryContainer) while paused, a 12-lobed `SoftBurst` empty
//! state medallion, asymmetric tonal Prev/Next capsules, two-tone title/artist typography, and a tonal volume dock.

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::lvcmd::{media_info, volume_knob, MEDIA_NEXT, MEDIA_PAUSE, MEDIA_PLAY, MEDIA_PREV, MEDIA_VOLUME_DOWN, MEDIA_VOLUME_UP};
use wp2_core::shapes::Shape;

use crate::font::{Font, ICONS36, ICONS44, ICONS64, TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

const KEY: u32 = 13;
const KNOB: u32 = 0x2D;
const HIDDEN: u32 = 1;
const SCROLL_CIRCULAR: u32 = 3;
const SCROLL_SPEED: u32 = 20;
const SIZE_CONTENT: i32 = 0x2000_07D1;
const INFO: usize = 0x82;

// the root's children
const EMPTY: i32 = 0;
const PLAYER: i32 = 1;
// the player's: title, artist, then the buttons, then the optional level track
const TITLE: i32 = 0;
const ARTIST: i32 = 1;
const FIRST_BUTTON: i32 = 2;

pub struct Button {
    pub cmd: u8,
    /// of the middle
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub icon: &'static [u8],
    pub font: &'static Font,
}

/// Where things are, in the screen or in the widget. The buttons begin with previous, play, next.
pub struct Look {
    pub w: i32,
    pub h: i32,
    /// tops: the note, its title and the text below it
    pub empty: (i32, i32, Option<i32>),
    /// top and width
    pub title: (i32, i32),
    pub artist: (i32, i32),
    pub buttons: &'static [Button],
    /// of a button that is on, and of a pressed one
    pub corners: (u32, u32),
    /// its top (Some on full screen -> enables M3E scalloped ShapeBox hero & SoftBurst empty medallion)
    pub level: Option<i32>,
}
unsafe impl Sync for Look {}

const fn button(cmd: u8, at: (i32, i32), size: (i32, i32), icon: &'static [u8], font: &'static Font) -> Button {
    Button { cmd, x: at.0, y: at.1, w: size.0, h: size.1, icon, font }
}

/// Material 3 Expressive player layout: 138x138 Cookie8/Clover4 hero Play button flanked by tall tonal transport
/// capsules (106x92) and rounded-pill volume controls above an animated primary volume bar.
static SCREEN: Look = Look {
    w: 466,
    h: 466,
    empty: (78, 198, Some(244)),
    title: (58, 288),
    artist: (102, 316),
    buttons: &[
        button(MEDIA_PREV, (96, 236), (106, 92), PREVIOUS_ICON, &ICONS64),
        button(MEDIA_PLAY, (233, 236), (138, 138), PLAY_ICON, &ICONS64),
        button(MEDIA_NEXT, (370, 236), (106, 92), NEXT_ICON, &ICONS64),
        button(MEDIA_VOLUME_DOWN, (175, 356), (100, 68), "\u{E006}\0".as_bytes(), &ICONS44),
        button(MEDIA_VOLUME_UP, (291, 356), (100, 68), "\u{E007}\0".as_bytes(), &ICONS44),
    ],
    corners: (30, 18),
    level: Some(412),
};
pub const PREVIOUS_ICON: &[u8] = "\u{E200}\0".as_bytes();
pub const PLAY_ICON: &[u8] = "\u{E201}\0".as_bytes();
const PAUSE_ICON: &[u8] = "\u{E202}\0".as_bytes();
pub const NEXT_ICON: &[u8] = "\u{E203}\0".as_bytes();
const LEVEL_W: i32 = 152;
const LEVEL_H: i32 = 12;

/// The stock's fonts the track is in, opened when a text needs them: the title's, the artist's, and the one with every
/// script for both.
const FONTS: usize = 3;
const WIDE: usize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Nothing,
    NoPhone,
    NoMedia,
    Player,
}

/// One player on a screen: a view's, on our heap and in the list from StubRam.music, or a widget's.
pub struct State {
    next: *mut State,
    view: u32,
    look: &'static Look,
    root: Obj,
    fonts: [[u32; 8]; FONTS],
    open: [bool; FONTS],
    shown: Shown,
    /// the track shown; the first byte 0xFF = none yet
    info: [u8; INFO],
    playing: Option<bool>,
    volume: Option<(u8, u8)>,
    accent: Option<(u16, u16)>,
    knob: (u8, u8),
}

/// The laid out view's: 0x90 and a card with it can both be there.
fn state(view: u32) -> Option<&'static mut State> {
    let mut at = stub_ram().music as *mut State;
    while let Some(s) = unsafe { at.as_mut() } {
        if s.view == view {
            return Some(s);
        }
        at = s.next;
    }
    None
}

/// The start of a property; the stock reads every one into 504 bytes. Not inlined: one such buffer on the stack at a time.
#[inline(never)]
fn read<const N: usize>(id: u32) -> [u8; N] {
    let mut out = [0u32; 126];
    stock!(UX2SYS_GET, fn(u32, *mut u32) -> i32)(id, out.as_mut_ptr());
    const { assert!(N <= 504) };
    unsafe { *(out.as_ptr() as *const [u8; N]) }
}

fn is(id: u32) -> bool {
    read::<4>(id) != [0; 4]
}

fn have_media() -> bool {
    is(PROP_PHONE_LINK) && is(PROP_MEDIA_AVAILABLE)
}

/// (most, now); (0, 0) when the phone does not say.
fn volume() -> (u8, u8) {
    let [max, now] = read(PROP_VOLUME);
    (max, now.min(max))
}

fn hide(o: Obj, on: bool) {
    stock!(if on { LV_OBJ_ADD_FLAG } else { LV_OBJ_CLEAR_FLAG }, fn(Obj, u32))(o, HIDDEN);
}

/// Lays a player out in `parent` and fills it. `at` is not read, only written.
pub fn build(at: *mut State, parent: Obj, look: &'static Look) -> &'static mut State {
    let s = unsafe {
        at.write(State {
            next: core::ptr::null_mut(), view: 0, look, root: layout(parent, look, at), fonts: [[0; 8]; FONTS],
            open: [false; FONTS], shown: Shown::Nothing, info: [0xFF; INFO], playing: None, volume: None, accent: None,
            knob: (0, 0),
        });
        &mut *at
    };
    refresh(s);
    // only from here on: a page moves in as it is, without its buttons changing on the way
    for i in 0..look.buttons.len() {
        if !(look.level.is_some() && i == PLAY) {
            moving(button_of(s, i));
        }
    }
    s
}

/// Everything `build` and `refresh` made but the state's own memory.
pub fn close(s: &mut State) {
    stock!(LV_OBJ_DEL, fn(Obj))(s.root);
    for (font, open) in s.fonts.iter_mut().zip(s.open) {
        if open {
            stock!(LVGL_BITMAP_FONT_CLOSE, fn(*mut u32))(font.as_mut_ptr());
        }
    }
}

/// The view's messages, all on ui_service.
pub extern "C" fn wp2_music(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    match (msg, state(view_id)) {
        (PRELOAD, _) => return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id),
        (LAYOUT, None) if !data.is_null() => {
            let block = alloc(core::mem::size_of::<State>() as u32) as *mut State;
            if block.is_null() {
                return -1;
            }
            let s = build(block, stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) }), &SCREEN);
            // the filter makes it the crown's object
            stock!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(
                s.root, turned, KNOB, block as usize);
            s.view = view_id;
            s.next = stub_ram().music as *mut State;
            stub_ram().music = block as u32;
        }
        (FOCUS | PAINT, Some(s)) => {
            refresh(s);
            if msg == FOCUS {
                enter_anim(s);
                ask_frame(view_id);
            }
        }
        // the stock's Quick Gestures; its presenter answers in the byte after the key
        (KEY, Some(s)) if !data.is_null() => {
            if let Some(cmd) = quick_gesture(unsafe { *(data as *const u32) }) {
                send(s, cmd);
                unsafe { *(data as *mut u8).add(4) = 1 };
            }
        }
        (DELETE, Some(s)) => {
            close(s);
            let gone = s as *mut State;
            match gone as u32 == stub_ram().music {
                true => stub_ram().music = s.next as u32,
                // ponytail: two music views at most, so the other one is the head
                false => unsafe { (*(stub_ram().music as *mut State)).next = s.next },
            }
            free(gone);
        }
        _ => {}
    }
    0
}

fn text(parent: Obj, font: &'static Font, y: i32, w: i32, color: u32) -> Obj {
    let o = label(parent, font, b"\0");
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(o, w, SIZE_CONTENT);
    style(o, LV_STYLE_TEXT_ALIGN, 2, 0);
    style(o, LV_STYLE_TEXT_COLOR, color, 0);
    align(o, TOP_MID, 0, y);
    o
}

fn layout(parent: Obj, look: &'static Look, state: *mut State) -> Obj {
    let p = palette();
    let clear = |parent| {
        let o = boxed(parent, look.w, look.h, 0, 0);
        style(o, LV_STYLE_BG_OPA, 0, 0);
        o
    };
    let root = clear(parent);

    let empty = clear(root);
    let (note, title, body) = look.empty;
    // Full screen: 108x108 SoftBurst (12-lobed M3E starburst medallion); widget: 74x74 Clover4 badge
    let badge = if look.level.is_some() {
        shape_box(empty, 108, 108, Shape::SoftBurst, p.primary_container)
    } else {
        shape_box(empty, 74, 74, Shape::Clover4, p.primary_container)
    };
    align(badge, TOP_MID, 0, note);
    align(label(badge, &ICONS36, "\u{E100}\0".as_bytes()), CENTER, 0, 0);
    text(empty, &TEXT32, title, look.w - 60, ON_SURFACE);
    if let Some(y) = body {
        text(empty, &TEXT28, y, 340, ON_SURFACE_VARIANT);
    }

    let player = clear(root);
    for (font, (y, w), color) in [(&TEXT32, look.title, ON_SURFACE), (&TEXT28, look.artist, u32::from(p.primary))] {
        let o = text(player, font, y, w, color);
        stock!(LV_LABEL_SET_LONG_MODE, fn(Obj, u32))(o, SCROLL_CIRCULAR);
        style(o, LV_STYLE_ANIM_SPEED, SCROLL_SPEED, 0);
    }
    for (i, b) in look.buttons.iter().enumerate() {
        let o = if look.level.is_some() && i == PLAY {
            // Hero Play/Pause: real scalloped M3E ShapeBox (Clover4 paused <-> Cookie8 playing)
            let s = shape_box(player, b.w, b.h, Shape::Clover4, p.primary_container);
            style(s, LV_STYLE_TEXT_OPA, 185, PRESSED);
            s
        } else {
            let s = boxed(player, b.w, b.h, b.h as u32 / 2, SURFACE);
            style(s, LV_STYLE_RADIUS, look.corners.0, CHECKED);
            style(s, LV_STYLE_RADIUS, look.corners.1, PRESSED);
            style(s, LV_STYLE_RADIUS, look.corners.1, PRESSED | CHECKED);
            s
        };
        align(o, CENTER, b.x - look.w / 2, b.y - look.h / 2);
        align(label(o, b.font, b.icon), CENTER, 0, 0);
        style(o, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
        on_click(o, tapped, state as usize);
    }
    if let Some(y) = look.level {
        let level = boxed(player, LEVEL_W, LEVEL_H, LEVEL_H as u32 / 2, p.surface.into());
        align(level, TOP_MID, 0, y);
        align(boxed(level, 0, LEVEL_H, LEVEL_H as u32 / 2, p.primary.into()), LEFT_MID, 0, 0);
    }
    root
}

/// Choreographed Wear OS 6 spring entrance when opening the Music player.
fn enter_anim(s: &State) {
    if s.look.level.is_none() {
        return;
    }
    if s.shown != Shown::Player {
        let empty = child(s.root, EMPTY);
        pop_in(child(empty, 0), -26, 0);
        pop_in(child(empty, 1), 18, 60);
        if s.look.empty.2.is_some() {
            pop_in(child(empty, 2), 18, 110);
        }
        return;
    }
    let player = child(s.root, PLAYER);
    pop_in(child(player, TITLE), -16, 0);
    pop_in(child(player, ARTIST), -14, 30);
    pop_in(button_of(s, PLAY), 22, 45);
    slide_in_x(button_of(s, PLAY - 1), 24, 75);
    slide_in_x(button_of(s, PLAY + 1), -24, 75);
    for i in (PLAY + 2)..s.look.buttons.len() {
        pop_in(button_of(s, i), 24, 110 + (i - PLAY - 2) as i32 * 30);
    }
}

/// The button of the look, by its place in it.
fn button_of(s: &State, i: usize) -> Obj {
    child(child(s.root, PLAYER), FIRST_BUTTON + i as i32)
}
const PLAY: usize = 1;

/// Everything shown, from the stock's own state. Only what changed is touched: a widget is asked every second, and each
/// touch draws it again.
pub fn refresh(s: &mut State) {
    let (empty, player) = (child(s.root, EMPTY), child(s.root, PLAYER));
    let now = match (is(PROP_PHONE_LINK), is(PROP_MEDIA_AVAILABLE)) {
        (false, _) => Shown::NoPhone,
        (_, false) => Shown::NoMedia,
        _ => Shown::Player,
    };
    colors(s);
    if now != s.shown {
        s.shown = now;
        hide(empty, now == Shown::Player);
        hide(player, now != Shown::Player);
        let (title, body): (&[u8], &[u8]) = if now == Shown::NoMedia {
            (b"Nothing playing\0", b"Play something on\nyour phone and\ncontrol it here.\0")
        } else {
            (b"No phone\0", b"Connect your phone\nto control its music.\0")
        };
        set_text(child(empty, 1), title);
        if s.look.empty.2.is_some() {
            set_text(child(empty, 2), body);
        }
    }
    if now != Shown::Player {
        return;
    }
    set_playing(s, is(PROP_MEDIA_PLAYING));
    show_level(s);

    let info = read::<INFO>(PROP_MEDIA_INFO);
    if info == s.info {
        return; // (a text set again scrolls from its start)
    }
    s.info = info;
    let (title, artist) = media_info(&info);
    for (i, words) in [(TITLE, title), (ARTIST, artist)] {
        let mut z = [0u8; 0x41];
        z[..words.len()].copy_from_slice(words);
        let o = child(player, i);
        style(o, LV_STYLE_TEXT_FONT, font(s, if common(words) { i as usize } else { WIDE }, i), 0);
        set_text(o, &z);
    }
}

/// font32M and font28M have the letters up to the Thai ones and the usual punctuation (scripts/font-bake ALL); the rest,
/// Chinese for one, is in the stock's sans only, which is a coarser 2 bits a pixel.
fn common(words: &[u8]) -> bool {
    words.iter().all(|&b| b < 0xD6 || b == 0xE2)
}

/// Font `i` of the stock's, for lv_style's font; the baked one when it does not open.
fn font(s: &mut State, i: usize, line: i32) -> u32 {
    if !s.open[i] {
        let path = [FONT_TITLE, FONT_ARTIST, FONT_WIDE][i];
        s.open[i] = stock!(FONT_OPEN_STOCK, fn(*mut u32, *const u8) -> i32)(s.fonts[i].as_mut_ptr(), path.as_ptr().cast()) == 0;
    }
    match s.open[i] {
        true => s.fonts[i].as_ptr() as u32,
        false => (if line == TITLE { &TEXT32 } else { &TEXT28 }) as *const Font as u32,
    }
}

fn sync_play_shape(s: &State, on: bool, p: wp2_core::accent::M3Palette) {
    let button = button_of(s, PLAY);
    if s.look.level.is_some() {
        let (shape, bg, fg) = if on {
            (Shape::Cookie8, p.primary, p.on_primary)
        } else {
            (Shape::Clover4, p.primary_container, p.on_primary_container)
        };
        shape_set(button, shape, bg);
        style(button, LV_STYLE_TEXT_COLOR, fg.into(), 0);
    } else {
        style(button, LV_STYLE_BG_COLOR, p.primary.into(), 0);
        style(button, LV_STYLE_TEXT_COLOR, p.on_primary.into(), 0);
    }
}

fn colors(s: &mut State) {
    let now = crate::accent::system();
    if s.accent == Some(now) {
        return;
    }
    s.accent = Some(now);
    let p = wp2_core::accent::m3_palette(now);

    // Empty-state medallion (SoftBurst on screen, Clover4 on widget)
    let badge = child(child(s.root, EMPTY), 0);
    shape_set(badge, if s.look.level.is_some() { Shape::SoftBurst } else { Shape::Clover4 }, p.primary_container);
    style(badge, LV_STYLE_TEXT_COLOR, p.on_primary_container.into(), 0);

    // Expressive two-tone artist line in primary accent
    style(child(child(s.root, PLAYER), ARTIST), LV_STYLE_TEXT_COLOR, p.primary.into(), 0);

    // Transport Prev / Next in secondaryContainer
    for i in [PLAY - 1, PLAY + 1] {
        let o = button_of(s, i);
        style(o, LV_STYLE_BG_COLOR, p.secondary_container.into(), 0);
        style(o, LV_STYLE_TEXT_COLOR, p.on_secondary_container.into(), 0);
        style(o, LV_STYLE_BG_COLOR, p.primary_container.into(), PRESSED);
    }
    sync_play_shape(s, s.playing.unwrap_or(false), p);

    // Volume controls in tertiaryContainer pills + primary fill level bar
    for i in (PLAY + 2)..s.look.buttons.len() {
        let o = button_of(s, i);
        style(o, LV_STYLE_BG_COLOR, p.tertiary_container.into(), 0);
        style(o, LV_STYLE_TEXT_COLOR, p.on_tertiary_container.into(), 0);
        style(o, LV_STYLE_BG_COLOR, p.primary_container.into(), PRESSED);
    }
    if s.look.level.is_some() {
        let level = button_of(s, s.look.buttons.len());
        style(level, LV_STYLE_BG_COLOR, p.surface.into(), 0);
        style(child(level, 0), LV_STYLE_BG_COLOR, p.primary.into(), 0);
    }
}

fn set_playing(s: &mut State, on: bool) {
    if s.playing != Some(on) {
        s.playing = Some(on);
        let button = button_of(s, PLAY);
        set_state(button, CHECKED, on);
        set_text(child(button, 0), if on { PAUSE_ICON } else { PLAY_ICON });
        sync_play_shape(s, on, palette());
    }
}

fn show_level(s: &mut State) {
    if s.look.level.is_none() {
        return;
    }
    let volume @ (max, now) = volume();
    if s.volume == Some(volume) {
        return;
    }
    let first = s.volume.replace(volume).is_none();
    let level = button_of(s, s.look.buttons.len());
    hide(level, max == 0);
    if max != 0 {
        let fill = child(level, 0);
        let width = stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> i32)(fill, 0, LV_STYLE_WIDTH);
        let to = LEVEL_W * i32::from(now) / i32::from(max);
        if first {
            set_width(fill, to);
        } else {
            animate_ex(fill, set_width, width, to, 0, 300, true);
        }
    }
}

/// A command to the phone; MEDIA_PLAY plays or pauses, 0 is none.
fn send(s: &mut State, cmd: u8) {
    if cmd == 0 || !have_media() {
        return;
    }
    let cmd = if cmd == MEDIA_PLAY && s.playing == Some(true) { MEDIA_PAUSE } else { cmd };
    set(PROP_MEDIA_CMD, cmd.into());
    if matches!(cmd, MEDIA_PLAY | MEDIA_PAUSE) {
        set_playing(s, cmd == MEDIA_PLAY);
    }
}

/// The state an event's callback was added with.
fn state_of(e: *mut u8) -> &'static mut State {
    let state = stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) as *mut State;
    unsafe { &mut *state }
}

extern "C" fn tapped(e: *mut u8) {
    let s = state_of(e);
    let target = unsafe { *(e as *const Obj) };
    if let Some(i) = (0..s.look.buttons.len()).find(|&i| button_of(s, i) == target) {
        let cmd = s.look.buttons[i].cmd;
        match cmd {
            MEDIA_PLAY => kick_y(target, -10),
            MEDIA_PREV => kick_x(target, -12),
            MEDIA_NEXT => kick_x(target, 12),
            MEDIA_VOLUME_DOWN | MEDIA_VOLUME_UP => kick_y(target, -6),
            _ => {}
        }
        send(s, cmd);
    }
}

/// The crown, in the stock popup's steps: six of its events a step of volume, felt while there is somewhere to go.
extern "C" fn turned(e: *mut u8) {
    let step = stock!(LV_EVENT_GET_PARAM, fn(*mut u8) -> *const i32)(e);
    let s = state_of(e);
    if step.is_null() {
        return;
    }
    let (max, now) = volume();
    if let Some((cmd, buzz)) = volume_knob(&mut s.knob, unsafe { *step }, now, max) {
        if buzz {
            set(PROP_VIBRATE, 8);
        }
        send(s, cmd);
    }
}
