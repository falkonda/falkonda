//! What the tool in the hand gets from the pointer and the keys, and the numbers that stand at it.
use ecad_say::{Said, say};
use super::alter::{Changer, Job, Measure, Mirror, Offset, Trim};
use super::draw::{Ctx, Drawer, FULL, FULL_FROM, FULL_TO, Taken, What};
use super::hand::Hand;
use super::rules::Rule;
use super::{Thing, Tone, Tool};
use crate::app::App;
use crate::num::{Info, N, Typing};
use app_doc::steps::Kind;
use app_doc::sums::plain;
use app_ui::el::Mods;
use app_ui::geom::Pt;

/// The numbers of a drawing tool, in the order in which Tab goes through them.
pub const FIELDS: [&str; 4] = [ecad_say::code("sk 0"), ecad_say::code("sk 1"), ecad_say::code("sk 2"), ecad_say::code("sk 3")];
pub const SIDES: &str = "sk sides";

impl App {
    // ---- drawing ----
    /// The tool steps out of the sketch while it looks at it.
    fn with_drawer<R>(&mut self, f: impl FnOnce(&mut Drawer, &Ctx<'_>) -> R) -> Option<R> {
        let (flat, typing) = (self.flat()?, self.field_open());
        let s = self.session_mut()?;
        let mut d = match s.tool.take() { Some(Tool::Draw(d)) => d, o => { s.tool = o; return None } };
        let r = { let s = self.session()?; f(&mut d, &Ctx { sk: &s.sk, names: &s.know.names, f: &flat, h: &self.habits, help: s.help, typing }) };
        self.session_mut()?.tool = Some(Tool::Draw(d));
        self.dirty = true;
        Some(r)
    }
    /// Ends a curve that was still growing and keeps it. False if there is none.
    fn end_curve(&mut self) -> bool {
        if self.see_drawer(|d, _| d.grows()) != Some(true) { return false; }
        let r = self.with_drawer(|d, c| d.finish(c, false));
        self.took(r);
        true
    }
    /// Lets someone look at the drawing tool with everything it needs.
    pub fn see_drawer<R>(&self, f: impl FnOnce(&Drawer, &Ctx<'_>) -> R) -> Option<R> {
        let (flat, s) = (self.flat()?, self.session()?);
        let Some(Tool::Draw(d)) = &s.tool else { return None };
        Some(f(d, &Ctx { sk: &s.sk, names: &s.know.names, f: &flat, h: &self.habits, help: s.help, typing: self.field_open() }))
    }
    /// Which number of the tool is being typed.
    fn field_open(&self) -> Option<usize> { if let Some(Typing { n: N::Own(k), .. }) = &self.typing { FIELDS.iter().position(|f| f == k) } else { None } }
    fn took(&mut self, r: Option<Taken>) {
        match r {
            Some(Taken::Made { sk, fresh, say }) => { self.commit(sk, true); self.show_fresh(fresh); if let Some(w) = say { self.tell(&w, None); } self.with_drawer(|d, c| d.again(c)); }
            Some(Taken::No(why)) => self.tell(&why, None),
            _ => {}
        }
    }

    // ---- taking a tool, putting it down ----
    /// Takes a tool, or puts down what is in the hand.
    pub fn pencil(&mut self, id: Option<&'static str>) {
        if id == Some("helper") { self.flip_helper(); return; }
        if self.session().is_none() { return; }
        self.put_down();
        let Some(id) = id else { return };
        if let Some(w) = self.session().and_then(|s| super::waits(id, s)) { self.tell(w, None); return; }
        let Some(s) = self.session_mut() else { return };
        let picked = s.sel.clone();
        if !matches!(id, "mirror" | "move" | "repeat") { s.sel.clear(); }
        s.hot = None;
        if let Some(w) = What::ALL.into_iter().find(|w| w.id() == id) {
            let d = Drawer::new(w, &self.habits);
            if let Some(s) = self.session_mut() { s.tool = Some(Tool::Draw(d)); }
            // it begins where the pointer is already
            if let Some(p) = self.session().and_then(|s| s.mouse) { self.with_drawer(|d, c| d.look_at(c, p, false)); }
            return;
        }
        let c = match id { "round" | "chamfer" => Changer::round(self, id == "chamfer"), "extend" => Changer::new(Job::Reach(Default::default())), "split" => Changer::new(Job::Halve(Default::default())), "text" => Changer::new(Job::Write(Default::default())), "repeat" => Changer::new(Job::Repeat(super::many::Choose)), "move" => Changer::new(Job::Move(Default::default())), "trim" => Changer::new(Job::Trim(Trim::default())), "offset" => Changer::new(Job::Offset(Offset::default())), "mirror" => Changer::new(Job::Mirror(Mirror::default())), "edges" => Changer::new(Job::Edges(super::edges::Edges::new(self))), "bring" => Changer::new(Job::Bring(Default::default())), _ => Changer::new(Job::Size(Measure::default())) };
        self.take_changer(c, &picked);
    }
    /// A rule first, then the things it is for.
    pub fn rule_tool(&mut self, r: Rule) { self.menu = None; self.put_down(); if let Some(s) = self.session_mut() { s.sel.clear(); } self.take_changer(Changer::new(Job::Ask(r)), &[]); }
    fn take_changer(&mut self, c: Changer, picked: &[Thing]) {
        if let Some(s) = self.session_mut() { s.tool = Some(Tool::Alter(c)); }
        self.with_changer(|c, a| c.begin(a, picked));
        if let Some(p) = self.session().and_then(|s| s.mouse) && picked.is_empty() { self.with_changer(|c, a| c.moved(a, p)); }
    }

    /// Keeps what a tool still tries out and lets go of it.
    pub fn put_down(&mut self) {
        self.typing = None;
        self.dirty = true;
        self.with_changer(|c, a| c.keep(a));
        self.end_curve();
        let Some(s) = self.session_mut() else { return };
        s.ways.stop();
        (s.tool, s.hot, s.fight, s.slip, s.ghost, s.word, s.naming) = (None, None, None, None, None, None, None);
        s.hand = Hand::Free;
        s.sel.retain(|q| q.shape().is_none());
    }

    // ---- the pointer ----
    pub fn tool_move(&mut self, p: Pt, m: Mods) -> bool {
        if self.session().is_none_or(|s| s.tool.is_none()) { return false; }
        self.with_drawer(|d, c| d.look_at(c, p, m.alt));
        self.with_changer(|c, a| c.moved(a, p));
        true
    }
    pub fn tool_away(&mut self) { self.with_drawer(|d, _| d.away()); self.with_changer(|c, a| c.away(a)); }
    pub fn pen_down(&mut self, p: Pt, m: Mods, double: bool) {
        // the second click at the same place ends a free curve, and a row of lines
        if double && self.end_curve() { if let Some(s) = self.session_mut() { s.hand = Hand::Idle; } return; }
        if double && self.session().and_then(|s| s.tool.as_ref()).is_some_and(|t| t.id() == "line" && if let Tool::Draw(d) = t { d.begun() } else { false }) {
            self.with_drawer(|d, c| { d.clear(c.h); d.look_at(c, p, m.alt); });
            if let Some(s) = self.session_mut() { s.hand = Hand::Idle; }
            return;
        }
        let r = self.with_drawer(|d, c| d.down(c, p, m.alt));
        self.took(r);
        self.with_changer(|c, a| c.down(a, p));
    }
    pub fn tool_drag_to(&mut self, p: Pt, m: Mods) { self.with_drawer(|d, c| d.look_at(c, p, m.alt)); self.with_changer(|c, a| c.drag(a, p)); }
    pub fn pen_up(&mut self, p: Pt, m: Mods, went: bool) {
        let r = self.with_drawer(|d, c| d.up(c, p, m.alt, went));
        self.took(r);
        self.with_changer(|c, a| c.up(a, p, went));
    }
    /// The press was taken away in the middle of it.
    pub fn tool_stop(&mut self) { self.with_drawer(|d, c| { if !d.grows() { d.clear(c.h); } d.again(c); }); self.with_changer(|c, a| { c.escape(a); }); }
    /// The right button ends what is being drawn, or keeps what waits. True if that was all it was for.
    pub fn tool_right(&mut self) -> bool {
        if self.end_curve() { return true; }
        if self.with_drawer(|d, c| { let on = d.begun(); if on { d.clear(c.h); d.again(c); } on }) == Some(true) { self.typing = None; return true; }
        self.with_changer(|c, a| { let on = c.got.is_some(); if on { c.keep(a); } on }) == Some(true)
    }

    // ---- the keys ----
    /// Takes the place the pointer shows, keeps what waits, and else puts the tool down.
    pub fn tool_enter(&mut self) {
        self.typing = None;
        if self.with_drawer(|d, _| d.ready()) == Some(true) { let r = self.with_drawer(|d, c| d.enter(c)); self.took(r); return; }
        if self.with_changer(|c, a| c.enter(a)) == Some(true) { return; }
        self.pencil(None);
    }
    /// Drops the last thing that was begun. False if nothing was, so the tool itself can go.
    pub fn tool_escape(&mut self) -> bool {
        self.typing = None;
        if self.end_curve() { return true; }
        if let Some(r) = self.with_drawer(|d, c| { let on = d.ready(); if on { d.clear(c.h); d.again(c); } on }) { return r; }
        self.with_changer(|c, a| c.escape(a)).unwrap_or(false)
    }
    pub fn tool_undo(&mut self) -> bool {
        if let Some(r) = self.with_drawer(|d, c| !d.in_a_row() && d.back(c)) { return r; }
        self.with_changer(|c, a| c.waits() && c.escape(a)).unwrap_or(false)
    }
    pub fn tool_undone(&mut self, back: bool) { self.with_drawer(|d, c| d.undone(c, back)); self.with_changer(|c, a| c.kept(a)); }
    /// The number that waits is another one now.
    pub fn tool_changed(&mut self, v: f64) { let mut h = self.habits.clone(); if let Some(Tool::Alter(c)) = self.session().and_then(|s| s.tool.as_ref()) { c.changed(&mut h, v); } self.habits = h; }
    pub fn sketch_tool_key(&mut self, k: &str) -> bool {
        let Some(Tool::Draw(d)) = self.session().and_then(|s| s.tool.as_ref()) else { return false };
        match (d.what, k) {
            (What::Line, "A") if d.begun() => { self.typing = None; if self.with_drawer(|d, c| d.flip_bend(c)) != Some(true) { self.tell(say!("An arc runs on from a line. Draw one first, or take the tool Arc."), None); } true }
            (What::Polygon, "Up" | "Down") => { let n = self.habits.sides; self.set_sides(if k == "Up" { n + 1 } else { n.saturating_sub(1) }); true }
            _ => false,
        }
    }
    pub fn set_sides(&mut self, n: u32) { self.habits.sides = n.clamp(3, 64); self.tool_renew(); }
    /// A setting of the tool changed.
    pub fn tool_renew(&mut self) { self.with_drawer(|d, c| d.renew(c)); self.dirty = true; }
    /// A digit goes into the number whose turn it is.
    pub fn tool_type(&mut self, c: Option<char>) {
        if self.moving_type(c) { return; }
        if let Some(Some(i)) = self.see_drawer(|d, _| (!d.fields.is_empty()).then_some(d.turn)) { self.type_own(FIELDS[i.min(3)], "sketch", c); return; }
        if let Some(id) = self.session().and_then(|s| s.tool.as_ref()).and_then(Tool::got) { self.type_size(id, c); }
    }
    /// Tab goes from number to number while something is drawn, before it hides the panels.
    pub fn takes_tab(&self) -> bool { self.see_drawer(|d, _| !d.fields.is_empty()) == Some(true) }
    pub fn in_field(&self) -> bool { self.field_open().is_some() }
    /// `was`: one of them was typed in just now, so it is the turn of the one after it.
    pub fn next_field(&mut self, was: bool) {
        let Some(Some(i)) = self.with_drawer(|d, _| { let n = d.fields.len(); if n == 0 { return None; } if was { d.turn = (d.turn + 1) % n; } let i = d.turn; d.fields[i].open = true; Some(i) }) else { return };
        self.type_own(FIELDS[i.min(3)], "sketch", None);
    }

    // ---- the numbers at the line ----
    pub fn field_info(&self, k: &str) -> Option<Info> {
        let i = |value: f64, sign, kind, min, max, sum, name: Said| Info { value, sign, kind, min, max, sum, drives: None, name: name.into() };
        if k == SIDES { return self.see_drawer(|d, c| (d.what == What::Polygon).then(|| i(c.h.sides as f64, "", Kind::Count, 3.0, 64.0, None, say!("Sides"))))?; }
        if let Some(i) = self.bring_info(k).or_else(|| self.slant_info(k)).or_else(|| self.moving_info(k)) { return Some(i); }
        let n = FIELDS.iter().position(|f| *f == k)?;
        self.see_drawer(|d, c| { let f = d.fields.get(n)?; let (lo, hi) = if f.name == FULL { (FULL_FROM, FULL_TO) } else { (0.0, if f.angle { 360.0 } else { 10000.0 }) }; Some(i(d.value(c, n), f.sign, if f.angle { Kind::Angle } else { Kind::Length }, lo, hi, f.lock.as_ref().and_then(|l| l.1.clone()), f.name.clone())) })?
    }
    /// Locks a number of the tool. False if it is not one of its numbers.
    pub fn field_set(&mut self, k: &str, v: f64, text: Option<&str>, _done: bool) -> bool {
        if k == SIDES { self.set_sides(v.round().max(3.0) as u32); return true; }
        if self.bring_set(k, v) || self.slant_set(k, v) || self.moving_set(k, v) { return true; }
        let Some(n) = FIELDS.iter().position(|f| *f == k) else { return false };
        let lock = Some((v, text.map(|t| t.trim().to_string())));
        self.with_drawer(|d, c| { if let Some(f) = d.fields.get_mut(n) { f.lock = lock; } d.again(c); }) == Some(())
    }
    /// What is being typed counts at once, so the line follows with every digit.
    pub fn sync_fields(&mut self) {
        let Some(n) = self.field_open() else { return };
        let Some(t) = &self.typing else { return };
        if t.now.trim() == t.old.trim() || t.now.trim().is_empty() { return; }
        let text = t.now.trim().to_string();
        let Some(Ok(v)) = self.typed_value() else { return };
        let lock = Some((v, (!plain(&text)).then_some(text)));
        if self.see_drawer(|d, _| d.fields.get(n).is_some_and(|f| f.lock == lock)) == Some(false) { self.with_drawer(|d, c| { d.fields[n].lock = lock; d.again(c); }); }
    }
    /// A number that belongs to the open sketch: one of its sizes, one that a tool shows, or one that nothing holds yet.
    pub fn sk_is(&self, n: &N) -> bool { self.session().is_some() && match n { N::Own(k) => k.starts_with("sk "), N::Asm(_) | N::Trial(..) => false, N::Doc(_) => self.sk_num(n).is_some() } }
    /// Typing in such a number is over.
    pub fn sk_left(&mut self, t: Typing, keep: bool, enter: bool) {
        self.dirty = true;
        let field = if let N::Own(k) = &t.n { FIELDS.iter().position(|f| f == k) } else { None };
        // a number of the drawing that comes in is not the last word: one still wants to see it
        let enter = enter && !matches!(&t.n, N::Own(k) if App::stays(k));
        let waits = self.sk_num(&t.n).is_some_and(|id| self.session().and_then(|s| s.tool.as_ref()).and_then(Tool::got) == Some(id));
        if !keep {
            // Esc: the pointer has this number again, or what waited for it goes
            if let Some(n) = field { self.with_drawer(|d, c| { if let Some(f) = d.fields.get_mut(n) { f.lock = None; } d.again(c); }); } else if waits { self.tool_escape(); }
            return;
        }
        let text = t.now.trim().to_string();
        if text == t.old.trim() || matches!(text.as_str(), "" | "-") { if enter && self.session().is_some_and(|s| s.tool.is_some()) { self.tool_enter(); } return; }
        self.typing = Some(t.clone());
        let v = self.typed_value();
        self.typing = None;
        let r = match v { Some(Ok(v)) => self.sk_typed(&t.n, v, &text), Some(Err(_)) if enter => { self.keep_typing(t); return; } Some(Err(e)) => Err(e), None => Ok(()) };
        if let Err(e) = r { if enter { self.keep_typing(t); } self.tell(&e, None); return; }
        // Enter behind the number of a tool keeps what the tool has made
        if enter && self.session().is_some_and(|s| s.slip.is_none() && s.tool.is_some()) { self.tool_enter(); }
    }
    /// The words at the pointer: what a tool snaps to, or what was said last.
    pub fn pointer_word(&self) -> Option<(Said, Tone)> {
        let s = self.session()?;
        if let Some(w) = &s.word { return Some((w.text.clone(), w.mood)); }
        let w = self.see_drawer(|d, _| d.cur.as_ref().map(|c| c.s.words()))??;
        (!w.is_empty()).then_some((w, Tone::Plain))
    }
}
