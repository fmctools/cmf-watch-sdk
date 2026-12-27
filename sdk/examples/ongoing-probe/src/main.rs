//! ongoing-probe: an activity of unknown length (`Api::ongoing`): a turning arc round this icon on the watch face; the
//! app may be closed. The crown takes it off and puts it back.
#![no_std]
#![no_main]

use cmf_wp2_app::{Api, Ongoing, BUTTON, CROWN};

cmf_wp2_app::entry!(main);
cmf_wp2_app::app_icon!();

fn main(api: &'static Api) -> i32 {
    let mut on = true;
    loop {
        let rc = api.ongoing(on.then_some(Ongoing::Running));
        api.rect(0, 0, api.width, api.height, 0);
        let text = if rc != 0 { "error" } else if on { "running" } else { "off" };
        api.text(api.width as i16 / 2 - 4 * text.len() as i16, api.height as i16 / 2 - 8, text, 0xFFFF);
        api.show();
        loop {
            match api.event(u32::MAX).map(|e| e.kind) {
                Some(BUTTON) => return 0,
                Some(CROWN) => break,
                _ => {}
            }
        }
        on = !on;
    }
}
