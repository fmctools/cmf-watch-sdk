//! The screens, in the Storage look (docs/ui-style.md).

use crate::model::{self, Config, Message, APPS, PATTERNS};
use cmf_wp2_app::lv::*;
use cmf_wp2_app::{stock, Event};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    /// skips that many of the newest messages
    List(u32),
    Message(u32),
    Apps,
    Pattern(usize),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Open(Page),
    Archive,
    Choose(usize, u8),
    Clear,
}

/// messages on one page: LVGL objects are 192 per app
pub const CHUNK: u32 = 10;
const ROW_H: i32 = 112;
const W: i32 = 418;
const SMALL: i32 = 1;
/// text x of a row with a glyph
const GLYPH: i16 = 98;
/// ms per pixel of a pattern's picture
const MS_PX: u16 = 5;

pub struct Ui {
    lv: Lv,
    b: Batch,
    root: Option<Obj>,
    rows: [(Obj, Act); 16],
    n: usize,
    /// the "Archive" row's second line
    state: Obj,
    /// a pattern row's bars: the first one, how many
    bars: [(Obj, u16); PATTERNS.len()],
}

impl Ui {
    pub fn new(lv: Lv, b: Batch) -> Ui {
        Ui { lv, b, root: None, rows: [(ROOT, Act::Clear); 16], n: 0, state: ROOT, bars: [(ROOT, 0); PATTERNS.len()] }
    }

    pub fn action(&self, e: &Event) -> Option<Act> {
        const CLICKED: i16 = 7;
        let hit = e.kind == cmf_wp2_app::LV && e.y == CLICKED;
        self.rows[..self.n].iter().find(|(o, _)| hit && o.0 == e.x as u16).map(|(_, a)| *a)
    }

    fn start(&mut self, title: &str, home: bool) -> Result<Obj, LvError> {
        if let Some(old) = self.root.take() {
            self.b.del(old)?;
            self.b.submit(&self.lv)?;
        }
        self.n = 0;
        let b = &mut self.b;
        stock::theme(b)?;
        let (root, _) = stock::page(b)?;
        b.style(root, Prop::PadLeft, 0, 24)?;
        b.style(root, Prop::PadRight, 0, 24)?;
        b.style(root, Prop::PadRow, 0, 10)?;
        b.style(root, Prop::PadBottom, 0, (466 - ROW_H) / 2)?;
        b.flex(root, Flow::Column, FlexAlign::Start, FlexAlign::Start, FlexAlign::Start)?;
        self.root = Some(root);
        let t = b.create(Class::Label, root)?;
        b.size(t, W, 46)?;
        b.text(t, title)?;
        b.long_mode(t, LongMode::Dot)?;
        b.style(t, Prop::TextAlign, 0, 2)?;
        b.style(t, Prop::TextColor, 0, if home { stock::ACCENT } else { stock::WHITE })?;
        Ok(root)
    }

    /// A pill, its text at `x`; `line` in the accent when `on`. Returns (row, second line).
    fn row(&mut self, x: i16, title: &str, line: &str, on: bool, act: Act) -> Result<(Obj, Obj), LvError> {
        let b = &mut self.b;
        let r = shape(b, self.root.unwrap_or(ROOT), (0, 0, W as i16, ROW_H as i16), stock::ROW_BG, ROW_H / 2)?;
        b.flags(r, &[Flag::Clickable], &[])?;
        b.style(r, Prop::BgColor, stock::PRESSED, stock::ROW_PRESSED)?;
        b.events(r, &[Ev::Clicked])?;
        self.rows[self.n] = (r, act);
        self.n += 1;
        let w = W - i32::from(x) - 40;
        label(b, r, title, (x, 18, w, 42), 0, stock::WHITE)?;
        let l = label(b, r, line, (x, 60, w, 32), SMALL, if on { stock::ACCENT } else { stock::GREY })?;
        Ok((r, l))
    }

    /// The 44 px letter circle of an app.
    fn letter(&mut self, row: Obj, name: &str) -> Result<(), LvError> {
        let c = shape(&mut self.b, row, (34, 34, 44, 44), stock::LETTER_BG, 22)?;
        let l = label(&mut self.b, c, name.get(..1).unwrap_or(""), (0, 7, 44, 32), SMALL, stock::WHITE)?;
        self.b.style(l, Prop::TextAlign, 0, 2)
    }

    /// `count` messages, `read(i)` gives the i-th newest.
    pub fn list(&mut self, skip: u32, count: u32, on: bool, mut read: impl FnMut(u32) -> Option<Message>)
        -> Result<(), LvError> {
        self.start("Notifications", true)?;
        self.b.submit(&self.lv)?;
        for m in (skip..count.min(skip + CHUNK)).filter_map(&mut read) {
            let title = if m.title().is_empty() { model::app(m.kind()) } else { m.title() };
            let (r, _) = self.row(GLYPH, title, model::split(m.text(), 80).0, false, Act::Open(Page::Message(m.seq())))?;
            self.letter(r, model::app(m.kind()))?;
            self.b.submit(&self.lv)?;
        }
        if count == 0 {
            self.note(if on { "New messages will show here." } else { "The archive is off." })?;
        }
        if skip + CHUNK < count {
            let (r, _) = self.row(GLYPH, "Older", "More messages", false, Act::Open(Page::List(skip + CHUNK)))?;
            for i in 0..3 {
                shape(&mut self.b, r, (34 + 16 * i, 50, 12, 12), stock::WHITE, 6)?;
            }
        }
        if skip == 0 {
            let (r, _) = self.row(GLYPH, "Vibration", "For each app", false, Act::Open(Page::Apps))?;
            // a watch between two waves
            shape(&mut self.b, r, (46, 36, 20, 40), stock::WHITE, 6)?;
            shape(&mut self.b, r, (36, 46, 5, 20), stock::GREY, 2)?;
            shape(&mut self.b, r, (71, 46, 5, 20), stock::GREY, 2)?;
            self.b.submit(&self.lv)?;
            let (r, l) = self.row(GLYPH, "Archive", archive(on), on, Act::Archive)?;
            self.state = l;
            // a box and its lid
            shape(&mut self.b, r, (34, 38, 44, 12), stock::WHITE, 4)?;
            shape(&mut self.b, r, (38, 53, 36, 23), stock::WHITE, 4)?;
            shape(&mut self.b, r, (49, 58, 14, 4), stock::ROW_BG, 2)?;
            if count > 0 {
                let (r, _) = self.row(GLYPH, "Clear", "All messages", false, Act::Open(Page::Clear))?;
                self.bin(r)?;
            }
        }
        self.b.submit(&self.lv)
    }

    pub fn archive(&mut self, on: bool) -> Result<(), LvError> {
        self.b.text(self.state, archive(on))?;
        self.b.style(self.state, Prop::TextColor, 0, if on { stock::ACCENT } else { stock::GREY })?;
        self.b.submit(&self.lv)
    }

    pub fn message(&mut self, m: &Message) -> Result<(), LvError> {
        let app = model::app(m.kind());
        let root = self.start(if m.title().is_empty() { app } else { m.title() }, false)?;
        let b = &mut self.b;
        let from = label(b, root, app, (0, 0, W, 32), SMALL, stock::GREY)?;
        b.style(from, Prop::TextAlign, 0, 2)?;
        let time = label(b, root, model::when(m.time(), &mut [0; 13]), (0, 0, W, 40), SMALL, stock::GREY)?;
        b.style(time, Prop::TextAlign, 0, 2)?;
        // one label takes 128 bytes of the message's 180
        let (first, rest) = model::split(m.text(), 128);
        for part in [first, rest] {
            let text = label(b, root, part, (0, 0, W, CONTENT), 0, stock::WHITE)?;
            b.long_mode(text, LongMode::Wrap)?;
            // the panel is round: the text keeps clear of its edge
            b.style(text, Prop::PadLeft, 0, 22)?;
            b.style(text, Prop::PadRight, 0, 22)?;
        }
        self.b.submit(&self.lv)
    }

    pub fn apps(&mut self, cfg: &Config) -> Result<(), LvError> {
        self.start("Vibration", false)?;
        for (i, (_, name)) in APPS.iter().enumerate() {
            let (r, _) = self.row(GLYPH, name, cfg.pattern(i), cfg.choice[i] > 0, Act::Open(Page::Pattern(i)))?;
            self.letter(r, name)?;
            self.b.submit(&self.lv)?;
        }
        Ok(())
    }

    /// The patterns, each drawn as its pulses; the chosen one in the accent.
    pub fn patterns(&mut self, app: usize, choice: u8) -> Result<(), LvError> {
        self.start(APPS[app].1, false)?;
        let (_, l) = self.row(40, "Default", "As the watch does", choice == 0, Act::Choose(app, 0))?;
        self.state = l;
        self.b.submit(&self.lv)?;
        for (i, p) in PATTERNS.iter().enumerate() {
            let on = usize::from(choice) == i + 1;
            let silent = p.ms[4] == 0;
            let (r, line) = self.row(40, p.name, if silent { "No vibration" } else { "" }, on, Act::Choose(app, i as u8 + 1))?;
            self.bars[i] = (line, 1);
            for (at, len) in (0..).map_while(|k| model::pulse(&p.ms, k)) {
                let at = (40 + at / MS_PX) as i16;
                let o = shape(&mut self.b, r, (at, 70, (len / MS_PX) as i16, 12), if on { stock::ACCENT } else { stock::GREY }, 6)?;
                if self.bars[i].0 == line { self.bars[i] = (o, 1) } else { self.bars[i].1 += 1 }
            }
            self.b.submit(&self.lv)?;
        }
        Ok(())
    }

    pub fn choose(&mut self, choice: u8) -> Result<(), LvError> {
        let color = |on: bool| if on { stock::ACCENT } else { stock::GREY };
        self.b.style(self.state, Prop::TextColor, 0, color(choice == 0))?;
        for (i, &(first, n)) in self.bars.iter().enumerate() {
            let on = usize::from(choice) == i + 1;
            let prop = if PATTERNS[i].ms[4] == 0 { Prop::TextColor } else { Prop::BgColor };
            // a row's bars were created one after another: their handles count up
            for k in 0..n {
                self.b.style(Obj(first.0 + k), prop, 0, color(on))?;
            }
        }
        self.b.submit(&self.lv)
    }

    pub fn clear(&mut self) -> Result<(), LvError> {
        self.start("Clear the archive?", false)?;
        let (r, _) = self.row(GLYPH, "Clear", "All messages", false, Act::Clear)?;
        self.bin(r)?;
        self.b.submit(&self.lv)
    }

    fn bin(&mut self, r: Obj) -> Result<(), LvError> {
        // the loader's bin (docs/ui-style.md "Glyphs")
        for (x, y, w, h, color) in [(50, 35, 12, 5, stock::ACCENT), (38, 40, 36, 5, stock::ACCENT),
            (42, 48, 28, 29, stock::ACCENT), (50, 53, 3, 18, stock::ROW_BG), (59, 53, 3, 18, stock::ROW_BG)] {
            shape(&mut self.b, r, (x, y, w, h), color, 2)?;
        }
        Ok(())
    }

    fn note(&mut self, text: &str) -> Result<(), LvError> {
        let l = label(&mut self.b, self.root.unwrap_or(ROOT), text, (0, 0, W, 72), SMALL, stock::GREY)?;
        self.b.style(l, Prop::TextAlign, 0, 2)?;
        self.b.style(l, Prop::PadTop, 0, 20)
    }
}

fn archive(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

fn shape(b: &mut Batch, parent: Obj, (x, y, w, h): (i16, i16, i16, i16), color: i32, radius: i32) -> Result<Obj, LvError> {
    let o = b.create(Class::Obj, parent)?;
    b.size(o, w.into(), h.into())?;
    b.align(o, Align::TopLeft, x, y)?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth] {
        b.style(o, p, 0, 0)?;
    }
    b.style(o, Prop::BgColor, 0, color)?;
    b.style(o, Prop::BgOpa, 0, 255)?;
    b.style(o, Prop::Radius, 0, radius)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    Ok(o)
}

fn label(b: &mut Batch, parent: Obj, text: &str, (x, y, w, h): (i16, i16, i32, i32), font: i32, color: i32) -> Result<Obj, LvError> {
    let o = b.create(Class::Label, parent)?;
    b.size(o, w, h)?;
    b.align(o, Align::TopLeft, x, y)?;
    b.text(o, text)?;
    b.long_mode(o, LongMode::Dot)?;
    b.style(o, Prop::TextFont, 0, font)?;
    b.style(o, Prop::TextColor, 0, color)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use wp2_core::lvcmd::{self, Table};

    thread_local!(static STATE: RefCell<(Table, usize)> = RefCell::new((Table::new(), 0)));

    extern "C" fn submit(p: *const u8, n: usize) -> i32 {
        let bytes = unsafe { std::slice::from_raw_parts(p, n) };
        STATE.with_borrow_mut(|(table, peak)| {
            if let Err(e) = lvcmd::validate(bytes, table, 0b11) {
                return e.code();
            }
            for r in lvcmd::records(bytes) {
                lvcmd::apply(table, &r.unwrap());
                *peak = (1..=192).filter(|&i| table.class(i).is_some()).count().max(*peak);
            }
            0
        })
    }

    #[test]
    fn every_screen_fits() {
        // Lv's field is private: Api::lv makes it on the watch
        let lv = unsafe { std::mem::transmute::<extern "C" fn(*const u8, usize) -> i32, Lv>(submit) };
        let mut ui = Ui::new(lv, Batch::with_buf(Box::leak(Box::new([0; BUF]))));
        let mut m = [b'x'; model::REC];
        (m[71], m[255]) = (0, 0);
        let mut cfg = Config { archive: true, choice: [0; APPS.len()] };
        cfg.choice[2] = 3;
        ui.list(0, 512, true, |_| Some(Message(m))).unwrap();
        assert_eq!(ui.n, CHUNK as usize + 4);
        ui.archive(false).unwrap();
        ui.list(510, 512, true, |_| Some(Message(m))).unwrap();
        assert_eq!(ui.n, 2);
        ui.list(0, 0, false, |_| None).unwrap();
        ui.message(&Message(m)).unwrap();
        ui.apps(&cfg).unwrap();
        for choice in 0..=PATTERNS.len() as u8 {
            ui.patterns(2, choice).unwrap();
            ui.choose(1).unwrap();
        }
        ui.clear().unwrap();
        let peak = STATE.with_borrow(|s| s.1);
        assert!(peak <= 192, "{peak} objects");
    }
}
