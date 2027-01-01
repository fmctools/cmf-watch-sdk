#![no_std]
#![no_main]

use wp2_stub::{accent, activity, applist, card, charge, font, frame, fx, icon_menu, music, music_widget, ppg, scrollbar, settings, shade, swipe, StubHeader};

// Stock apps that stay, by their index in the stock table (docs/firmwares.md, "Stock app list"):
// 0 Exercise, 1 Exercise Records, 2 Heart Rate, 3 Blood Oxygen, 4 Active Score, 5 Activity, 6 Sleep, 7 Stress,
// 11 Phone Call, 12 Music, 17 Stopwatch, 18 Timers, 19 Alarms, 23 Find My Phone, 24 Settings
const KEEP: [u8; 15] = [0, 1, 2, 3, 4, 5, 6, 7, 11, 12, 17, 18, 19, 23, 24];

#[unsafe(link_section = ".header")]
#[used]
static HEADER: StubHeader = StubHeader {
    applist_layout: layout,
    applist_grid_layout: grid,
    // "Hidden apps" in the stock Settings: the apps a long press in the list hid (wp2_core::hidden)
    // and "Activity", how our Activity looks
    settings_layout: Some(settings::wp2_settings_layout_activity),
    // the cards drop the widgets and views of the deleted stock apps (firmware.toml drop_views, keep_widgets)
    cards_read: Some(card::wp2_cards_read),
    gone_view: Some(icon_menu::wp2_icon_gone_view),
    // a right drag from the left edge moves the stock view with the finger (docs/recon.md "Cinder: interactive back
    // swipe")
    gesture: Some(&swipe::GESTURE),
    // screens slide in and out (docs/recon.md "Transitions on the composer")
    push: Some(fx::wp2_push),
    pop: Some(fx::wp2_pop),
    de: Some(fx::wp2_de),
    boxes: Some(fx::wp2_box),
    heap: Some(fx::wp2_heap),
    // page dots while the face's pages move (docs/recon.md "Page dots")
    post: Some(fx::wp2_post),
    // our quick settings in place of the control centre, and Google Sans Flex in the stock UI, both after figOS
    shade: Some(shade::wp2_shade),
    font_open: Some(font::wp2_font_open),
    // the stock's orange is the user's accent (docs/accent-color.md)
    accent: Some(&accent::HOOKS),
    face_color: Some(accent::wp2_face_color),
    // figOS's scroll bar in every list
    scroll_bar: Some(&scrollbar::HOOKS),
    // figOS's dashes around a slot in the watch face editor
    slot_frame: Some(frame::wp2_slot_frame),
    // and its player in place of the stock music screen and widget
    music: Some(music::wp2_music),
    music_widget: Some(&music_widget::WIDGET),
    // the Watch 3 Pro's Activity rings
    activity: Some(activity::wp2_activity),
    ring_widget: Some(activity::wp2_ring_widget),
    // the charging screen by @krtkygpta
    charge: Some(charge::wp2_charge),
    // Settings > Continuous tracking (docs/recon-health.md "Beat intervals")
    ppg: Some(ppg::wp2_ppg),
    ..wp2_stub::HEADER
};

extern "C" fn layout(view: *mut u8) -> i32 {
    let rc = applist::stock_layout(view);
    if rc == 0 {
        applist::app_rows(unsafe { *(view.add(0x14) as *const *mut u8) }, &KEEP);
    }
    rc
}

extern "C" fn grid(view: *mut u8) -> i32 {
    let rc = applist::grid_stock_layout(view);
    if rc == 0 {
        applist::grid_apps(unsafe { *(view.add(0x14) as *const *mut u8) }, &KEEP);
    }
    rc
}
