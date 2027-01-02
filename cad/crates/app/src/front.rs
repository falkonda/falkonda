//! Where the program, its look and its input meet. The window and the pictures for checking both use it, so what is
//! checked in a picture is what the window shows.
use ecad_say::{Said, say};
use crate::app::{App, Want};
use crate::guest::{Input, Press};
use crate::kit::Act;
use crate::num::N;
use crate::set::{Homes, Settings};
use crate::theme::T;
use crate::view::{V, home, root, stage};
use crate::work::Work;
use app_draw::{Behind, Draw, Size};
use app_ui::el::{Cursor, Mods};
use app_ui::font::Fonts;
use app_ui::geom::{Pt, Rect, pt};
use app_ui::scene::{Icons, PIC, Pic, Quad, Studio};
use app_ui::ui::{Clipboard, Key, Look, Ui};
use std::path::PathBuf;
use std::time::Instant;

/// The program brings its letters along, so it looks the same on every computer. Signs they lack come from the computer.
const LETTERS: &[&[u8]] = &[include_bytes!("../assets/fonts/UbuntuSans.ttf"), include_bytes!("../assets/fonts/UbuntuSansMono.ttf")];
const TEXT: &[&str] = &["Ubuntu Sans"];
const CODE: &[&str] = &["Ubuntu Sans Mono"];

pub struct Front {
    pub ui: Ui<Act>, pub app: App,
    quads: Vec<Quad>,
    start: Instant,
    /// Milliseconds added by a script that lets time pass at once.
    pub ahead: f64,
    /// While it is filmed, time only goes on from picture to picture.
    pub frozen: Option<f64>,
    /// A computer that stands still for longer than this between two beats has not used up the time, in milliseconds. For tests,
    /// where a message would be gone before anybody could read it.
    pub stall: Option<f64>,
    beat: f64,
    /// The stage in screen pixels as it was drawn last, and of which part.
    drawn: (Size, Option<u32>),
    /// The last frame showed something other than now.
    pub stale: bool,
    /// What lies on the glass, and what two fingers on a trackpad did last.
    pub(crate) glass: crate::fingers::Glass, pub(crate) pad: crate::fingers::Pad,
    /// What the keyboard holds, as a hand holds something with the button down.
    pub held: Option<u64>,
}

/// The smallest window in which every page has room, in the size of things at 100 %.
pub const LEAST: (f64, f64) = (960.0, 540.0);

fn look(t: T) -> Look { Look { ink: t.ink, new: t.blue, gone: t.orange, focus: t.blue, thumb: t.ink3.fade(0.5), chosen: t.blue_soft } }

impl Front {
    pub fn new(set: Settings, homes: Homes, clip: Box<dyn Clipboard>) -> Result<Self, Said> {
        let icons = Icons::parse(include_str!("../assets/icons.txt"))?;
        let studio = Studio::new(Fonts::new(LETTERS, TEXT, CODE), icons);
        let mut app = App::new(set, homes);
        app.shade();
        app.sweep();
        Ok(Self { ui: Ui::new(studio, look(app.t), clip), app, quads: vec![], start: Instant::now(), ahead: 0.0, frozen: None, stall: None, beat: 0.0, drawn: Default::default(), stale: true, held: None, glass: Default::default(), pad: Default::default() })
    }
    pub fn now(&self) -> f64 { if let Some(t) = self.frozen { return t; } self.start.elapsed().as_secs_f64() * 1e3 + self.ahead }

    /// The window has this many pixels, and the screen asks for this size of things.
    pub fn resize(&mut self, s: Size, scale: f64) {
        // everything stays as large as it was asked for, as long as the window has room for it
        self.app.room = (s.w as f64 / LEAST.0).min(s.h as f64 / LEAST.1) / scale;
        let k = (scale * self.app.set.scale.min(self.app.room.max(1.0))) as f32;
        let size = pt(s.w as f32 / k, s.h as f32 / k);
        if self.app.size == size && self.ui.size == (size.x, size.y) && self.ui.scale == k { return; }
        (self.ui.scale, self.ui.size, self.app.size) = (k, (size.x, size.y), size);
        self.app.sized();
        if let Some(w) = self.app.work_mut() { w.moved = true; }
        self.app.guests_sized(k);
    }

    // ---- input ----
    pub(crate) fn run(&mut self, acts: Vec<Act>) { for a in acts { self.app.run(&a); } self.stale |= self.app.dirty || self.app.work().is_some_and(|w| w.moved); }
    pub fn moved(&mut self, p: Pt) { self.app.pointer = p; let v = self.ui.moved(p); self.run(v); self.guest_moved(p); }
    pub fn left(&mut self) { self.guest_left(); let v = self.ui.left(); self.run(v); }
    pub fn down(&mut self, button: u8) {
        // a press ends a film; on the stage it does nothing else
        self.app.hands = false;
        if self.app.film_off() && self.app.stage().has(self.ui.at) && button == 0 { self.stale = true; return; }
        self.up_to_date();
        if self.guest_down(button) { let v = self.ui.finish(); self.run(v.into_iter().collect()); return; }
        let v = self.ui.down(button);
        self.run(v);
    }
    pub fn release(&mut self, button: u8) { if self.guest_up(button) { return; } let v = self.ui.release(button); self.run(v); }
    pub fn wheel(&mut self, by: f32) { if self.guest_wheel(Input::Wheel(-by as f64 / 100.0)) { return; } let v = self.ui.wheel(by); self.run(v); }
    /// A key as the menus write it, pressed and let go, with nothing else held down.
    pub fn press(&mut self, name: &str) {
        if self.reach(name) { return; }
        if matches!(name, "F1" | "F2" | "F6") && !self.guest_open() { return self.plain(name); }
        if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse().ok()) { return self.guest(Input::Key(Press::F(n))); }
        let Some((k, m, t)) = crate::shot::key_of(name) else { return };
        let was = self.ui.mods;
        self.mods(m);
        self.key(Some(k), Some(&t[..]).filter(|t| !t.is_empty()));
        self.mods(was);
    }
    /// Hands can be faster than pictures: a press or a key always meets what the one before it brought about.
    pub(crate) fn up_to_date(&mut self) { if self.app.dirty { self.view(); } }
    pub fn mods(&mut self, m: Mods) {
        // the page with the keys shows what they do with Shift while it is held
        if m.shift != self.app.mods.shift && matches!(self.app.sheet, Some(crate::app::Sheet::Keys)) { self.app.dirty = true; }
        (self.ui.mods, self.app.mods) = (m, m);
        self.guest(Input::Mods(m));
    }
    /// The window lost the keyboard: whatever was held down is let go.
    pub fn away(&mut self) { self.mods(Mods::default()); self.guest_let_go(); let v = self.ui.stop(); self.run(v); }

    /// A key, with the letters it types. Fields take it first, then the program.
    pub fn key(&mut self, k: Option<Key>, text: Option<&str>) {
        if self.guest_key(k.map(Press::Key), text) { return; }
        if self.app.film_off() && k == Some(Key::Escape) { self.stale = true; return; }
        self.up_to_date();
        if let Some(k) = k && self.stage_key(k) { return; }
        let mut out = vec![];
        let was = self.ui.focused();
        let mut used = false;
        // while something is drawn, Tab goes on to its next number
        let m = self.ui.mods;
        // the line below the script knows what was typed before, and finishes words
        if was == Some(app_ui::el::key("cmd")) && self.ui.typing() && !(m.shift || m.ctrl || m.alt) && let Some(n) = match k { Some(Key::Up) => Some("Up"), Some(Key::Down) => Some("Down"), Some(Key::Tab) => Some("Tab"), _ => None } && self.app.line_key(n) { self.stale = true; return; }
        if k == Some(Key::Tab) && !(m.shift || m.ctrl || m.alt) && self.app.takes_tab() { let was = self.app.in_field(); let v = self.ui.finish(); self.run(v.into_iter().collect()); self.app.next_field(was); self.stale = true; return; }
        // the arrows walk through an open list
        if (self.app.menu.is_some() || self.app.ring.is_some()) && !self.ui.typing() && !(m.ctrl || m.alt) && let Some(back) = match k { Some(Key::Down) => Some(false), Some(Key::Up) => Some(true), _ => None } { let v = self.ui.walk(back); self.run(v); self.stale = true; return; }
        // with a tool open or something picked, it goes through what can be changed about it
        if k == Some(Key::Tab) && !(m.ctrl || m.alt) && self.on_the_right(m.shift) { return; }
        // from any other open number it goes on to the next one beside it
        if k == Some(Key::Tab) && !(m.ctrl || m.alt) && self.next_number(m.shift) { return; }
        // Enter is the OK of the tool, wherever the keyboard stands on its card. Space presses what has the ring
        if k == Some(Key::Enter) && self.app.tool().is_some() && self.ui.walked() && !self.ui.typing() && self.ui.focused().is_some_and(|f| f != app_ui::el::key("tool back")) && self.app.menu.is_none() && self.app.find.is_none() && self.app.sheet.is_none() { self.plain("Enter"); return; }
        // on a part the Tab key belongs to the panels, as long as nothing is typed or asked
        if k == Some(Key::Tab) && !self.ui.typing() && (m.ctrl || !self.ui.walked() && !self.app.tab_walks()) && (self.ui.mods.ctrl || !self.app.at_home()) && self.app.sheet.is_none() && self.app.menu.is_none() && self.app.find.is_none() { self.plain(if self.ui.mods.ctrl && self.ui.mods.shift { "Ctrl Shift Tab" } else if self.ui.mods.ctrl { "Ctrl Tab" } else if self.ui.mods.shift { "Shift Tab" } else { "Tab" }); return; }
        // a number that has the keyboard takes a digit at once, and up and down
        if !self.ui.typing() && !m.ctrl && let Some(f) = self.ui.focused() && let Some(n) = self.app.number_at(f) {
            let digit = text.filter(|t| t.len() == 1 && t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-'));
            let step = match k { Some(Key::Up) => Some("Up"), Some(Key::Down) => Some("Down"), _ => None };
            if digit.is_some() || step.is_some() {
                self.app.type_into(n, f, digit.map(str::to_string));
                if let Some(s) = step { self.app.nudge(&format!("{}{}{s}", if m.alt { "Alt " } else { "" }, if m.shift { "Shift " } else { "" })); }
                self.stale = true;
                return;
            }
        }
        if k == Some(Key::Escape) && self.ui.pressed() { out.extend(self.ui.stop()); used = true; }
        // words go back one by one while they are typed; an open number has a way of its own
        if !used && m.ctrl && !m.alt && self.app.typing.is_none() && let Some(back) = match k { Some(Key::Char('z' | 'Z')) => Some(!m.shift), Some(Key::Char('y' | 'Y')) => Some(false), _ => None } { used = self.ui.retype(back, &mut out); }
        // a table from a spreadsheet goes into the table of sizes, also while one of its numbers is open
        if !used && m.ctrl && !m.alt && !m.shift && self.app.takes_table() {
            let typing = self.ui.typing();
            match k {
                Some(Key::Char('v' | 'V')) => if let Some(t) = self.ui.pasted().filter(|t| !typing || t.contains(['\t', '\n'])) { self.app.paste_sizes(&t); if typing { self.ui.set_focus(None); } (used, self.stale) = (true, true); },
                Some(Key::Char('c' | 'C')) if !typing => { self.app.copy_table(); (used, self.stale) = (true, true); }
                _ => {}
            }
        }
        if !used && let Some(k) = k { used = self.ui.key(k, &mut out); }
        if !used && let Some(t) = text { used = self.ui.typed(t, &mut out); }
        self.run(out);
        if used { return; }
        if let Some(n) = k.and_then(|k| self.name(k, text)) {
            // a field that lets a key through keeps what was typed so far
            if self.app.key(&n) && was.is_some() && was == self.ui.focused() && self.app.find.is_none() { let m = self.ui.finish(); self.run(m.into_iter().collect()); }
            self.stale = true;
        }
    }
    /// Tab beside the part, while a tool is open or something is picked: first through everything that can be typed, then through what can be pressed,
    /// and round again. So the numbers follow each other quickly, and still nothing needs the mouse.
    fn on_the_right(&mut self, back: bool) -> bool {
        let a = &self.app;
        let about = a.work().is_some_and(|w| w.tool.is_some() || !w.sel.is_empty() || w.sketch.as_ref().is_some_and(|s| !s.sel.is_empty()) || w.form.as_ref().is_some_and(|s| !s.sel.is_empty()));
        if !about || !a.right || a.sheet.is_some() || a.menu.is_some() || a.find.is_some() || a.ring.is_some() { return false; }
        let (s, now) = (a.stage(), self.ui.focused());
        let mut typed: Vec<(u64, Option<N>)> = vec![];
        let mut pressed: Vec<(u64, Option<N>)> = vec![];
        // which of them has the keyboard, and how many that can be typed stand above it
        let (mut at, mut above) = (None, 0);
        for e in self.ui.tree.n.iter().filter(|e| e.r.x >= s.right() && e.r.y >= s.y - 1.0 && e.r.bottom() <= s.bottom() + 1.0 && !e.r.meet(e.seen).is_empty()) {
            let n = a.number_at(e.key);
            let types = n.is_some() || matches!(e.kind, app_ui::el::Kind::Field(_));
            if !types && !e.on.focus && !e.on.keys { continue; }
            let l = if types { &mut typed } else { &mut pressed };
            if now == Some(e.key) { at = Some((types, l.len())); }
            l.push((e.key, n));
            if at.is_none() { above = typed.len(); }
        }
        // it is somewhere else, and not only because something was clicked there
        if at.is_none() && (self.ui.typing() || self.ui.walked()) { return false; }
        let (n, m) = (typed.len(), typed.len() + pressed.len());
        if m == 0 { return false; }
        let i = match at {
            // a click on a button leads to the number below it
            Some((false, _)) if n > 0 && !self.ui.walked() => if back { (above + n - 1) % n } else { above % n },
            Some((types, i)) => (if types { i } else { n + i } + if back { m - 1 } else { 1 }) % m,
            None => if back { m - 1 } else { 0 },
        };
        let (k, num) = if i < n { typed[i].clone() } else { pressed[i - n].clone() };
        let v = self.ui.finish();
        self.run(v.into_iter().collect());
        match num { Some(q) => self.app.type_into(q, k, None), None if i < n => { self.app.focus = Some(k); self.app.dirty = true; } None => self.ui.walk_to(k) }
        self.stale = true;
        true
    }
    /// Leaves the open number, keeps what was typed, and opens the next one in the same panel. False if none is open.
    fn next_number(&mut self, back: bool) -> bool {
        let Some(now) = self.app.typing.as_ref().map(|q| q.place).filter(|_| self.ui.typing()) else { return false };
        let stage = self.app.stage();
        let side = |r: Rect| if r.mid().x < stage.x { 0 } else if r.mid().x > stage.right() { 2 } else { 1 };
        let Some(here) = self.ui.rect(now).map(side) else { return false };
        let list: Vec<(u64, N)> = self.ui.tree.n.iter().filter(|e| !e.r.meet(e.seen).is_empty() && side(e.r) == here).filter_map(|e| self.app.number_at(e.key).map(|n| (e.key, n))).collect();
        let Some(i) = list.iter().position(|q| q.0 == now) else { return false };
        let v = self.ui.finish();
        self.run(v.into_iter().collect());
        let (k, n) = list[(i + if back { list.len() - 1 } else { 1 }) % list.len()].clone();
        self.app.type_into(n, k, None);
        self.stale = true;
        true
    }
    /// A key as the menus write it: "Ctrl Shift Z", "E", "?".
    fn name(&self, k: Key, text: Option<&str>) -> Option<String> {
        let m = self.ui.mods;
        let (n, letter) = match k {
            Key::Enter => ("Enter".into(), false), Key::Escape => ("Esc".into(), false), Key::Tab => ("Tab".into(), false), Key::Left => ("Left".into(), false), Key::Right => ("Right".into(), false), Key::Up => ("Up".into(), false), Key::Down => ("Down".into(), false),
            Key::Home => ("Home".into(), false), Key::End => ("End".into(), false), Key::PageUp => ("PageUp".into(), false), Key::PageDown => ("PageDown".into(), false), Key::Backspace => ("Backspace".into(), false), Key::Delete => ("Del".into(), false), Key::Space => ("Space".into(), false),
            Key::Char(c) => (if m.ctrl { c.to_uppercase().collect::<String>() } else { text.filter(|t| !t.is_empty()).map_or_else(|| c.to_string(), str::to_string).to_uppercase() }, true),
        };
        // signs that need Shift on some keyboards are named by themselves
        let shift = m.shift && (!letter || n.chars().all(char::is_alphabetic));
        Some(format!("{}{}{}{n}", if m.ctrl { "Ctrl " } else { "" }, if m.alt { "Alt " } else { "" }, if shift { "Shift " } else { "" }))
    }
    pub fn plain(&mut self, name: &str) { self.app.key(name); self.stale = true; }

    // ---- time ----
    /// Lets time go on and makes the view again if something changed. True while something moves by itself.
    pub fn tick(&mut self) -> bool {
        if let Some(most) = self.stall {
            let t = self.start.elapsed().as_secs_f64() * 1e3;
            self.ahead -= (t - self.beat - most).max(0.0);
            self.beat = t;
        }
        let now = self.now();
        self.app.dots = self.ui.scale;
        self.glass_tick();
        let busy = self.app.tick(now);
        for k in std::mem::take(&mut self.app.puck.pressed) { self.press(&k); }
        let owed = self.app.rec_tick(self.ui.pressed(), self.ui.scale);
        if self.ui.tick() { self.app.dirty = true; }
        self.tip();
        if self.app.dirty || self.app.list.misses(self.scrolled(), self.app.size.y) || self.rows_missing() { self.view(); }
        self.stale |= owed || busy || self.ui.dirty || self.app.work().is_some_and(|w| w.moved);
        busy
    }
    /// When to look again although nothing happened, in milliseconds since the start.
    pub fn wake(&self) -> Option<f64> {
        let ui = self.ui.wake().map(|t| t.saturating_duration_since(self.start).as_secs_f64() * 1e3 + self.ahead);
        [ui, self.app.wake(), self.glass_wake()].into_iter().flatten().reduce(f64::min)
    }
    fn tip(&mut self) {
        let now = self.ui.tip();
        if now.as_ref().map(|t| t.1) != self.app.tip.as_ref().map(|t| t.1) { self.app.tip = now; self.app.dirty = true; }
    }

    /// The table of sizes was scrolled to rows that are not made yet.
    fn rows_missing(&self) -> bool { self.app.work().is_some_and(|w| w.table.open && (self.ui.scrolls.get(&app_ui::el::key("sizes")).copied().unwrap_or(0.0) - w.table.at).abs() > crate::variants::ROW * 4.0) }
    /// How far the list on the left is scrolled.
    fn scrolled(&self) -> f32 { self.ui.scrolls.get(&app_ui::el::key("left")).copied().unwrap_or(0.0) }
    /// Scrolls a long list to a row that is not made yet.
    fn row_in_sight(&mut self, k: u64) {
        let Some(b) = self.ui.rect(app_ui::el::key("left")) else { return };
        let Some(y) = self.app.asm().and_then(|a| crate::asm::left::row_at(a, k)) else { return };
        let at = self.scrolled();
        if y < at + 4.0 || y + 32.0 > at + b.h - 4.0 { self.ui.scrolls.insert(app_ui::el::key("left"), (y - b.h / 2.0).max(0.0)); }
    }
    /// Makes the view of what is now. Acts that a new view brings about can change it again, but not for ever.
    pub fn view(&mut self) {
        for _ in 0..4 {
            self.app.dirty = false;
            self.app.sketch_ready();
            self.app.form_ready();
            if let Some(w) = self.app.work_mut() { w.bar_ready(); w.open_up(false); }
            self.app.nets_ready();
            (self.ui.look, self.ui.calm) = (look(self.app.t), self.app.calm());
            self.ui.lit = self.app.menu.as_ref().map(|m| m.of);
            self.app.nums.borrow_mut().clear();
            if let Some(k) = self.app.reveal && self.app.list.misses(f32::MAX, 0.0) && self.ui.rect(k).is_none() { self.row_in_sight(k); }
            let at = self.scrolled();
            self.app.list.begin(at);
            if let Some(w) = self.app.work_mut() {
                let k = app_ui::el::key("sizes");
                if let Some(i) = w.table.to.take() { let b = self.ui.rect(k).map_or(0.0, |r| r.h).max(crate::variants::ROW); let (top, s) = (i as f32 * crate::variants::ROW, self.ui.scrolls.entry(k).or_default()); *s = s.clamp((top + crate::variants::ROW - b).max(0.0), top); }
                w.table.at = self.ui.scrolls.get(&k).copied().unwrap_or(0.0);
            }
            let e = root(&mut V { a: &self.app, t: self.app.t, f: &mut self.ui.studio.fonts });
            let mut acts = self.ui.show(e);
            if let Some(k) = self.app.focus.take() { acts.extend(self.ui.finish()); self.ui.set_focus(Some(k)); }
            if std::mem::take(&mut self.app.refill) && let Some(s) = self.app.typing.as_ref().map(|q| &q.now).or(self.app.find.as_ref().map(|f| &f.text)).or(self.app.as_script().then_some(&self.app.typed.now)) { self.ui.set_text(s.clone()); }
            if let Some((k, s)) = self.app.insert.take() { acts.extend(self.ui.insert(k, &s)); }
            if let Some(k) = self.app.reveal.take() { self.ui.reveal(k); }
            if let Some(s) = self.app.clip.take() { self.ui.copy(s); }
            if std::mem::take(&mut self.app.paste) { match self.ui.pasted() { Some(t) => self.app.paste_sizes(&t), None => self.app.tell(say!("There is nothing to paste. Copy the cells in the spreadsheet first"), None) } }
            self.run(acts);
            if !self.app.dirty { break; }
        }
        self.back_to_stage();
        self.stale = true;
    }
    /// A file was dropped on the window. A guest in front takes what is not a file of this program.
    pub fn dropped(&mut self, p: PathBuf) {
        self.guest(Input::Over(false));
        if self.app.guests.here.is_some() && !self.app.own_file(&p) { self.guest(Input::File(p)); } else if !self.app.differ_drop(&p) { self.app.open_path(p); }
    }
    /// Letters go into something, here or in a guest.
    pub fn typing(&self) -> bool { self.ui.typing() || !self.app.guest_covered() && self.app.guests.here().is_some_and(|s| s.guest.typing()) }
    pub fn cursor(&self) -> Cursor { match self.app.guests.here() { Some(s) if self.app.guest_inside() => s.guest.cursor(), _ => self.ui.cursor() } }
    pub fn wants(&mut self) -> Vec<Want> { std::mem::take(&mut self.app.wants) }

    // ---- drawing ----
    /// The quads of the next frame, with the pictures that came. Those that are missing are fetched.
    fn flat(&mut self) {
        for (id, p) in std::mem::take(&mut self.app.shelf.fresh) { self.ui.studio.atlas.pics.lend(id, p); }
        if (self.app.wearing.is_some() || self.app.stock.is_some()) && !std::mem::replace(&mut self.app.balls, true) && let Some(p) = crate::picture::balls().and_then(Pic::new) { self.ui.studio.atlas.pics.put(crate::picture::BALLS, p); }
        if let Some(p) = &mut self.app.page {
            for (id, px) in std::mem::take(&mut p.sheets) { if let Some(p) = Pic::new(px) { self.ui.studio.atlas.pics.put(id, p); } }
            if std::mem::take(&mut p.fresh) { self.ui.studio.atlas.pics.set_photo(p.photo.clone()); }
        }
        self.ui.paint(&mut self.quads);
        self.app.fetch_pictures(self.ui.studio.atlas.pics.missed());
    }
    /// For pictures without a window: whether some of the page are still on their way.
    pub fn waits(&mut self) -> bool { self.flat(); self.app.shelf.waits() }
    /// Everything that has to be ready before a frame: the quads, new pictures, flat shapes in the scene.
    fn ready(&mut self) -> Option<(Size, bool)> {
        self.flat();
        let (t, k) = (self.app.t, self.ui.scale);
        let here = self.app.here;
        let w = self.app.work_mut()?;
        let s = Size { w: (w.room.w * k).round().max(1.0) as u32, h: (w.room.h * k).round().max(1.0) as u32 };
        w.scene.scale = k as f64;
        stage::fills(w, t);
        let changed = std::mem::take(&mut w.moved) || self.drawn != (s, here);
        self.drawn = (s, here);
        Some((s, changed))
    }
    pub fn draw(&mut self, d: &mut Draw, to: &wgpu::TextureView, size: Size) {
        let r = self.ready();
        let guest = self.guest_picture(&d.gpu);
        let scene = r.and_then(|(s, c)| self.app.work().map(|w| (&w.scene, s, c)));
        d.frame(to, size, &self.quads, &mut self.ui.studio.atlas, guest.as_ref().map_or(Behind::of(scene), Behind::Ready));
        self.done(d);
    }
    pub fn picture(&mut self, d: &mut Draw, size: Size) -> Result<Vec<u8>, Said> {
        let r = self.ready();
        let guest = self.guest_picture(&d.gpu);
        let scene = r.and_then(|(s, c)| self.app.work().map(|w| (&w.scene, s, c)));
        let px = d.picture(size, &self.quads, &mut self.ui.studio.atlas, guest.as_ref().map_or(Behind::of(scene), Behind::Ready));
        self.done(d);
        px.map_err(Said::from)
    }
    /// The window as it is, but without one thing that lies on it.
    pub fn picture_without(&mut self, d: &mut Draw, size: Size, thing: u64) -> Result<Vec<u8>, Said> {
        let r = self.ready();
        let k = self.ui.scale;
        if let Some(q) = self.ui.rect(thing) { let q = app_ui::geom::rect(q.x * k - 4.0, q.y * k - 4.0, q.w * k + 8.0, q.h * k + 8.0); self.quads.retain(|v| !(v[0] >= q.x && v[1] >= q.y && v[0] + v[2] <= q.right() && v[1] + v[3] <= q.bottom())); }
        let guest = self.guest_picture(&d.gpu);
        let scene = r.and_then(|(s, c)| self.app.work().map(|w| (&w.scene, s, c)));
        let px = d.picture(size, &self.quads, &mut self.ui.studio.atlas, guest.as_ref().map_or(Behind::of(scene), Behind::Ready));
        self.done(d);
        px
    }
    fn done(&mut self, d: &mut Draw) {
        self.stale = false;
        let keep: std::collections::HashSet<u64> = self.app.works.iter().flat_map(|w| w.scene.items.iter().chain(w.bed.iter().flat_map(|b| &b.items)).map(|i| i.mesh.kin.0)).collect();
        d.forget(&keep);
    }

    /// Makes the small picture of the open project, if there is time and it shows something old.
    pub fn portrait(&mut self, d: &mut Draw) -> bool {
        let Some(q) = self.app.picture_due() else { return false };
        for dark in [false, true] {
            let t = if dark { &crate::theme::DARK } else { &crate::theme::LIGHT };
            let Some(w) = self.app.works.iter().find(|w| w.id == q.1) else { return false };
            if let Ok(px) = alone(&mut self.ui.studio, d, w, t) { self.app.took_picture(q.clone(), dark, px); }
        }
        // the stage has been used for something else
        self.drawn = Default::default();
        if let Some(w) = self.app.work_mut() { w.moved = true; }
        self.stale = true;
        true
    }
    /// The part as it stands on the stage, twice as large and without anything above it.
    pub fn stage_picture(&mut self, d: &mut Draw) -> Result<(Size, Vec<u8>), Said> {
        let k = self.ui.scale * 2.0;
        let t = self.app.t;
        let w = self.app.work_mut().ok_or(say!("nothing is open"))?;
        let s = Size { w: (w.room.w * k) as u32, h: (w.room.h * k) as u32 };
        let sel = std::mem::take(&mut w.sel);
        w.paint(t, true);
        let old = std::mem::replace(&mut w.scene.scale, k as f64);
        w.scene.tris.clear();
        let px = flat(&mut self.ui.studio, d, &w.scene, s);
        w.scene.scale = old;
        w.sel = sel;
        w.paint(t, true);
        w.moved = true;
        self.drawn = Default::default();
        self.stale = true;
        Ok((s, px?))
    }
    /// Another card draws from now on: it has none of the letters and pictures yet.
    pub fn fresh_card(&mut self) { self.guest_fresh_card(); self.ui.studio.atlas.again(); self.app.balls = false; self.app.shelf.again(); self.app.pic_again(); self.app.look_at_shelf(); self.drawn = Default::default(); self.stale = true; }

}

/// Only the 3D picture, filling the whole.
pub fn flat(studio: &mut Studio, d: &mut Draw, scene: &app_stage::Scene, s: Size) -> Result<Vec<u8>, Said> {
    let mut q = vec![];
    app_ui::scene::Brush::new(&mut q, studio, 1.0).stage(app_ui::geom::rect(0.0, 0.0, s.w as f32, s.h as f32), 0.0);
    d.picture(s, &q, &mut studio.atlas, Behind::Scene(scene, s, true)).map_err(Said::from)
}
fn alone(studio: &mut Studio, d: &mut Draw, w: &Work, t: T) -> Result<Vec<u8>, Said> { let mut s = w.portrait(t); s.scale = 1.6; flat(studio, d, &s, Size { w: PIC.0 as u32, h: PIC.1 as u32 }) }
pub use home::png;
