//! inbox: the watch's notifications beyond the stock's last ten (stub 36 keeps up to 512 in this app's file), and a
//! vibration of its own for each messenger. docs/abi-1.4.md "Notifications" has the two files; nothing leaves the
//! watch, and deleting the app deletes them.
#![cfg_attr(target_os = "none", no_std, no_main)]
#![cfg_attr(not(target_os = "none"), allow(dead_code))]

mod model;
mod ui;

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
mod device {
    use crate::model::{self, Config, Message, APPS, CFG, CFG_LEN, LOG, PATTERNS, REC, RECS};
    use crate::ui::{Act, Page, Ui};
    use cmf_wp2_app::lv::{Batch, LvError, StockFont};
    use cmf_wp2_app::{stock, Api, BUTTON, PAUSE, RESUME};

    cmf_wp2_app::entry!(main);
    cmf_wp2_app::app_icon!();

    fn read(api: &Api, at: usize) -> Option<Message> {
        let mut m = Message([0; REC]);
        (api.file_read(LOG, at, &mut m.0) == REC as i32).then_some(m)
    }

    /// The first start turns the archive on: that is what the app is for.
    fn load(api: &Api) -> Config {
        let mut b = [0; CFG_LEN];
        let n = api.file_read(CFG, 0, &mut b).max(0) as usize;
        Config::read(&b[..n]).unwrap_or_else(|| {
            let c = Config { archive: true, choice: [0; APPS.len()] };
            save(api, &c);
            c
        })
    }

    fn save(api: &Api, c: &Config) {
        let mut b = [0; CFG_LEN];
        let n = c.write(&mut b);
        api.file_write(CFG, &b[..n], false);
    }

    /// Plays pattern `p` as a notification would sound.
    fn play(api: &Api, p: usize) {
        let from = api.now();
        let wait = |until: u32| loop {
            let left = from.wrapping_add(until).wrapping_sub(api.now()) as i32;
            if left <= 0 {
                break;
            }
            api.event(left as u32);
        };
        for (at, on) in (0..).map_while(|i| model::pulse(&PATTERNS[p].ms, i)) {
            wait(at.into());
            api.vibrate(1000, 150);
            wait(u32::from(at) + u32::from(on));
            api.vibrate(0, 150);
        }
    }

    fn main(api: &'static Api) -> i32 {
        let (Some(lv), Some(mut b)) = (api.lv(), Batch::new()) else { return -95 };
        let fonts = |b: &mut Batch| {
            stock::font(b)?;
            b.font(1, StockFont::F24M)?;
            b.submit(&lv)
        };
        if fonts(&mut b).is_err() {
            return -1;
        }
        api.own_back(true);
        let r = run(api, &mut Ui::new(lv, b));
        api.own_back(false);
        match r {
            Ok(()) => 0,
            Err(LvError::Code(c)) => c,
            Err(_) => -2,
        }
    }

    fn show(api: &Api, ui: &mut Ui, page: Page, cfg: &Config) -> Result<(), LvError> {
        match page {
            Page::List(skip) => {
                // another file first: the loader keeps the last one open, and with it its old length
                api.file_read(CFG, 0, &mut [0; 1]);
                let last = model::newest(|i| {
                    let mut b = [0; 4];
                    if api.file_read(LOG, i as usize * REC, &mut b) == 4 { u32::from_le_bytes(b) } else { 0 }
                });
                ui.list(skip, last.min(RECS), cfg.archive, |i| read(api, model::offset(last - i)))
            }
            Page::Message(seq) => match read(api, model::offset(seq)).filter(|m| m.seq() == seq) {
                Some(m) => ui.message(&m),
                None => Ok(()), // overwritten or cleared meanwhile
            },
            Page::Apps => ui.apps(cfg),
            Page::Pattern(app) => ui.patterns(app, cfg.choice[app]),
            Page::Clear => ui.clear(),
        }
    }

    fn run(api: &Api, ui: &mut Ui) -> Result<(), LvError> {
        let mut cfg = load(api);
        let mut page = Page::List(0);
        // the list's page a message or a setting was opened from
        let mut from = 0;
        show(api, ui, page, &cfg)?;
        let mut paused = false;
        loop {
            let Some(e) = api.event(u32::MAX) else { continue };
            let next = match e.kind {
                PAUSE => {
                    paused = true;
                    continue;
                }
                RESUME => {
                    // a notification covered us: it is in the archive now
                    if !core::mem::take(&mut paused) || page != Page::List(0) {
                        continue;
                    }
                    page
                }
                BUTTON => match page {
                    Page::List(0) => return Ok(()),
                    Page::List(_) => Page::List(0),
                    Page::Pattern(_) => Page::Apps,
                    _ => Page::List(from),
                },
                _ => match ui.action(&e) {
                    None => continue,
                    Some(Act::Open(p)) => p,
                    Some(Act::Archive) => {
                        cfg.archive = !cfg.archive;
                        save(api, &cfg);
                        ui.archive(cfg.archive)?;
                        continue;
                    }
                    Some(Act::Choose(app, choice)) => {
                        cfg.choice[app] = choice;
                        save(api, &cfg);
                        ui.choose(choice)?;
                        if choice > 0 {
                            play(api, usize::from(choice) - 1);
                        }
                        continue;
                    }
                    Some(Act::Clear) => {
                        api.file_delete(LOG);
                        Page::List(0)
                    }
                },
            };
            if let Page::List(skip) = page {
                from = skip;
            }
            if let Page::List(skip) = next {
                from = skip;
            }
            page = next;
            show(api, ui, page, &cfg)?;
        }
    }
}
