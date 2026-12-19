#![cfg_attr(any(target_os = "none", wp2_sim), no_main, cfg_attr(target_os = "none", no_std))]

#[cfg(not(any(target_os = "none", wp2_sim)))]
fn main() {}

#[cfg(any(target_os = "none", wp2_sim))]
mod device {
    use cmf_wp2_app::{Api, BUTTON, CROWN, PAUSE, RESUME, TOUCH_DOWN};

    cmf_wp2_app::entry!(main);
    cmf_wp2_app::app_features!(cmf_wp2_app::WIDGET);

    const FLAG_FILE: &str = "d_off";

    const BLACK: u16 = 0x0000;
    const WHITE: u16 = 0xFFFF;
    const GREY: u16 = 0x39E7;
    const MUTED: u16 = 0x8410;
    const ACCENT: u16 = 0xFD20; // CMF Orange
    const DARK_BTN: u16 = 0x2104;

    const TOGGLE_X: i16 = 73;
    const TOGGLE_Y: i16 = 148;
    const TOGGLE_W: u16 = 320;
    const TOGGLE_H: u16 = 112;

    const TEST_X: i16 = 113;
    const TEST_Y: i16 = 290;
    const TEST_W: u16 = 240;
    const TEST_H: u16 = 66;

    fn is_enabled(api: &Api) -> bool {
        let mut buf = [0u8; 4];
        api.file_read(FLAG_FILE, 0, &mut buf) < 0
    }

    fn set_enabled(api: &Api, enabled: bool) {
        if enabled {
            let _ = api.file_delete(FLAG_FILE);
        } else {
            let _ = api.file_write(FLAG_FILE, b"1", false);
        }
        update_widget(api, enabled);
    }

    fn update_widget(api: &Api, enabled: bool) {
        api.widget("BLE Alert", if enabled { "ON" } else { "OFF" });
    }

    fn sleep_ms(api: &Api, ms: u32) -> bool {
        let deadline = api.now().wrapping_add(ms);
        loop {
            let left = deadline.wrapping_sub(api.now()) as i32;
            if left <= 0 {
                return true;
            }
            if let Some(ev) = api.event(left as u32) {
                if ev.kind == PAUSE || ev.kind == BUTTON {
                    return false;
                }
            }
        }
    }

    fn buzz_short(api: &Api) {
        let _ = api.vibrate(700, 150);
        let _ = sleep_ms(api, 60);
        let _ = api.vibrate(0, 0);
    }

    fn buzz_double_test(api: &Api) {
        // Mirrors the stub disconnect buzz (150ms ON / 250ms OFF / 150ms ON)
        let _ = api.vibrate(850, 150);
        if !sleep_ms(api, 150) {
            let _ = api.vibrate(0, 0);
            return;
        }
        let _ = api.vibrate(0, 0);
        if !sleep_ms(api, 250) {
            return;
        }
        let _ = api.vibrate(850, 150);
        let _ = sleep_ms(api, 150);
        let _ = api.vibrate(0, 0);
    }

    fn draw(api: &Api, enabled: bool) {
        api.rect(0, 0, api.width, api.height, BLACK);

        // Header
        api.text(165, 62, "BLE Alert", WHITE);
        api.text(105, 98, "Disconnect Vibrate", MUTED);

        // Main ON / OFF toggle button
        let (btn_bg, btn_fg, label) = if enabled {
            (ACCENT, BLACK, "ENABLED  (ON)")
        } else {
            (GREY, WHITE, "DISABLED (OFF)")
        };
        api.rect(TOGGLE_X, TOGGLE_Y, TOGGLE_W, TOGGLE_H, btn_bg);
        api.text(TOGGLE_X + 60, TOGGLE_Y + 46, label, btn_fg);

        // Test vibration button
        api.rect(TEST_X, TEST_Y, TEST_W, TEST_H, DARK_BTN);
        api.text(TEST_X + 42, TEST_Y + 23, "TEST VIBRATE", WHITE);

        // Footer hint
        api.text(122, 382, "Muted during DND", MUTED);

        api.show();
    }

    fn hit(x: i16, y: i16, rx: i16, ry: i16, rw: u16, rh: u16) -> bool {
        x >= rx && x < rx + rw as i16 && y >= ry && y < ry + rh as i16
    }

    fn main(api: &'static Api) -> i32 {
        let mut enabled = is_enabled(api);
        update_widget(api, enabled);
        draw(api, enabled);

        loop {
            let Some(ev) = api.event(500) else { continue };
            match ev.kind {
                BUTTON => {
                    let _ = api.vibrate(0, 0);
                    update_widget(api, enabled);
                    return 0;
                }
                PAUSE => {
                    let _ = api.vibrate(0, 0);
                    while let Some(e) = api.event(5000) {
                        if e.kind == RESUME {
                            enabled = is_enabled(api);
                            draw(api, enabled);
                            break;
                        }
                        if e.kind == BUTTON {
                            return 0;
                        }
                    }
                }
                RESUME => {
                    enabled = is_enabled(api);
                    draw(api, enabled);
                }
                CROWN if ev.delta != 0 => {
                    let want = ev.delta > 0;
                    if want != enabled {
                        enabled = want;
                        set_enabled(api, enabled);
                        draw(api, enabled);
                        buzz_short(api);
                    }
                }
                TOUCH_DOWN => {
                    if hit(ev.x, ev.y, TOGGLE_X, TOGGLE_Y, TOGGLE_W, TOGGLE_H) {
                        enabled = !enabled;
                        set_enabled(api, enabled);
                        draw(api, enabled);
                        buzz_short(api);
                    } else if hit(ev.x, ev.y, TEST_X, TEST_Y, TEST_W, TEST_H) {
                        buzz_double_test(api);
                    }
                }
                _ => {}
            }
        }
    }
}
