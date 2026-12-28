//! timer: a kitchen timer that runs while the app is closed and the watch sleeps (`Api::alarm`, docs/abi-1.4.md
//! "Alarms"). At zero the watch opens it and it buzzes until a tap or the crown; after RING_MS it stops and leaves a
//! notification. Meanwhile the watch face shows it as a chip whose ring runs out (`Api::ongoing`).
#![no_std]
#![no_main]

use cmf_wp2_app::lv::{Align, Batch, Class, Ev, Lv, LvError, Obj, Prop, ROOT};
use cmf_wp2_app::{stock, Api, Ongoing, Time, ALARM, BUTTON, LV, PAUSE, RESUME};

cmf_wp2_app::entry!(main);
cmf_wp2_app::app_icon!();

const MINUTES: [(u8, &str); 7] =
    [(1, "1 min"), (3, "3 min"), (5, "5 min"), (10, "10 min"), (15, "15 min"), (30, "30 min"), (60, "1 hour")];
const RING_MS: u32 = 120_000;
const BUZZ_MS: u32 = 500;
const BUZZ: (u16, u16) = (850, 150);

struct Ui {
    lv: Lv,
    b: Batch,
    page: Option<Obj>,
}

/// The running timer, kept in the app's data for the countdown, and because a stub before 45 loses the alarm at a reboot:
/// it is set again when the app is opened.
#[derive(Clone, Copy)]
struct Run {
    minutes: u8,
    end: u32,
}

// ponytail: seconds since the month began; a timer over the end of a month still rings, only its countdown is lost
fn seconds(t: &Time) -> u32 {
    ((u32::from(t.day) * 24 + u32::from(t.hour)) * 60 + u32::from(t.minute)) * 60 + u32::from(t.second)
}

fn left(api: &Api, run: Run) -> Option<u32> {
    let left = run.end.wrapping_sub(seconds(&api.time()?));
    (1..=u32::from(run.minutes) * 60).contains(&left).then_some(left)
}

/// The chip on the watch face; without it (an older firmware) the timer rings all the same.
fn chip(api: &Api, run: Run, left: u32) {
    api.ongoing(Some(Ongoing::Countdown { total_ms: u32::from(run.minutes) * 60_000, left_ms: left * 1000 }));
}

/// Cancelled or rung.
fn stop(api: &Api) {
    api.alarm(0); // when it rang: one set again in `run`, if the clock was moved meanwhile
    api.ongoing(None);
    api.save(&[]);
}

fn load(api: &Api) -> Option<Run> {
    let mut d = [0u8; 5];
    let run = (api.load(&mut d) == 5).then(|| Run { minutes: d[0], end: u32::from_le_bytes([d[1], d[2], d[3], d[4]]) })?;
    left(api, run).map(|_| run)
}

fn start(api: &Api, minutes: u8) -> Option<Run> {
    let run = Run { minutes, end: seconds(&api.time()?) + u32::from(minutes) * 60 };
    let e = run.end.to_le_bytes();
    if api.alarm(u32::from(minutes) * 60_000) != 0 {
        return None;
    }
    api.save(&[minutes, e[0], e[1], e[2], e[3]]);
    chip(api, run, u32::from(minutes) * 60);
    Some(run)
}

/// "m:ss"
fn clock(buf: &mut [u8; 5], s: u32) -> &str {
    let (m, s) = ((s / 60) as u8, (s % 60) as u8);
    *buf = [b'0' + m / 10, b'0' + m % 10, b':', b'0' + s / 10, b'0' + s % 10];
    core::str::from_utf8(&buf[usize::from(m < 10)..]).unwrap_or("")
}

impl Ui {
    fn show(&mut self, build: impl FnOnce(&mut Batch, &Lv) -> Result<Obj, LvError>) -> Result<(), LvError> {
        if let Some(p) = self.page.take() {
            self.b.del(p)?;
        }
        stock::theme(&mut self.b)?;
        self.page = Some(build(&mut self.b, &self.lv)?);
        self.b.submit(&self.lv)
    }

    /// The rows; returns the first one's handle.
    fn list(&mut self) -> Result<Obj, LvError> {
        let mut first = ROOT;
        self.show(|b, lv| {
            let (page, _) = stock::page(b)?;
            stock::title(b, page, "Timer")?;
            for (i, (m, name)) in MINUTES.iter().enumerate() {
                let digits = [b'0' + m / 10, b'0' + m % 10];
                let letter = core::str::from_utf8(&digits[usize::from(*m < 10)..]).unwrap_or("");
                let row = stock::row(b, page, letter, name, "")?;
                if i == 0 {
                    first = row;
                }
                b.submit(lv)?; // the rows do not fit in one batch
            }
            Ok(page)
        })?;
        Ok(first)
    }

    /// The countdown; returns (its label, the Cancel row).
    fn countdown(&mut self) -> Result<(Obj, Obj), LvError> {
        let mut out = (ROOT, ROOT);
        self.show(|b, _| {
            let (page, _) = stock::page(b)?;
            out.0 = stock::title(b, page, "")?;
            out.1 = stock::row(b, page, "X", "Cancel", "")?;
            Ok(page)
        })?;
        Ok(out)
    }

    /// The alert: the whole screen is the button.
    fn ring(&mut self) -> Result<(), LvError> {
        self.show(|b, _| {
            let page = b.create(Class::Obj, ROOT)?;
            b.size(page, 466, 466)?;
            for p in [Prop::BorderWidth, Prop::Radius, Prop::BgOpa] {
                b.style(page, p, 0, 0)?;
            }
            b.events(page, &[Ev::Clicked])?;
            for (text, color, y) in [("Time is up", stock::ACCENT, -24), ("Tap to stop", stock::GREY, 24)] {
                let l = b.create(Class::Label, page)?;
                b.text(l, text)?;
                b.style(l, Prop::TextColor, 0, color)?;
                b.align(l, Align::Center, 0, y)?;
            }
            Ok(page)
        })
    }
}

/// Buzzes until a tap or the crown; true = nobody came.
fn ring(api: &Api) -> bool {
    api.keep_screen_on(true);
    let (from, mut on, mut missed) = (api.now(), false, true);
    let mut next = from;
    while api.now().wrapping_sub(from) < RING_MS {
        let wait = next.wrapping_sub(api.now()) as i32;
        if wait <= 0 {
            on = !on;
            api.vibrate(if on { BUZZ.0 } else { 0 }, BUZZ.1); // refused under a popup: tried again at the next turn
            next = api.now().wrapping_add(BUZZ_MS);
            continue;
        }
        if let Some(e) = api.event(wait as u32)
            && matches!(e.kind, BUTTON | LV)
        {
            missed = false;
            break;
        }
    }
    api.vibrate(0, BUZZ.1);
    api.keep_screen_on(false);
    missed
}

fn main(api: &'static Api) -> i32 {
    let (Some(lv), Some(mut b)) = (api.lv(), Batch::new()) else { return -95 };
    if stock::font(&mut b).and_then(|_| b.submit(&lv)).is_err() {
        return -1;
    }
    let mut ui = Ui { lv, b, page: None };
    run(api, &mut ui).unwrap_or(-2)
}

fn run(api: &Api, ui: &mut Ui) -> Result<i32, LvError> {
    let mut timer = load(api);
    if let Some((t, s)) = timer.and_then(|t| Some((t, left(api, t)?))) {
        api.alarm(s * 1000);
        chip(api, t, s);
    }
    'screen: loop {
        let (label, first) = if timer.is_some() { ui.countdown()? } else { (ROOT, ui.list()?) };
        let mut paused = false;
        loop {
            if let Some(s) = timer.filter(|_| !paused).map(|t| left(api, t).unwrap_or(0)) {
                ui.b.text(label, clock(&mut [0; 5], s))?;
                ui.b.submit(&ui.lv)?;
            }
            let Some(e) = api.event(if timer.is_some() && !paused { 1000 } else { u32::MAX }) else { continue };
            match e.kind {
                BUTTON => return Ok(0),
                PAUSE => paused = true,
                RESUME => paused = false,
                ALARM => {
                    let told = e.x == 1; // it rang over another app already
                    if !told {
                        ui.ring()?;
                        if ring(api) {
                            api.notify("Timer", "Time is up");
                        }
                    }
                    stop(api);
                    if !told {
                        return Ok(0);
                    }
                    timer = None;
                    continue 'screen;
                }
                LV if timer.is_some() && e.x as u16 == first.0 => {
                    stop(api);
                    timer = None;
                    continue 'screen;
                }
                LV if timer.is_none() => {
                    // a row and its four children take five handles in a row
                    let i = (e.x as u16).wrapping_sub(first.0) / 5;
                    if let Some(&(m, _)) = MINUTES.get(usize::from(i)) {
                        timer = start(api, m);
                        if timer.is_none() {
                            return Ok(-95); // no alarms here: an older stub
                        }
                        continue 'screen;
                    }
                }
                _ => {}
            }
        }
    }
}
