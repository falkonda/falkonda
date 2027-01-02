//! Every number is a caliper: drag it and an engraved scale slides under a fixed line, pull away for finer steps,
//! click to type a number or a sum.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use app_doc::steps::{Key, Kind};
use app_doc::sums::{number, plain};
use app_doc::At;
use app_ui::el::{Cursor, Drag, Field, Phase, col, draw, field, key, row, span, rich, text};
use app_ui::font::Type;
use app_ui::geom::{Color, Rect, pt, rect};
use app_ui::scene::Brush;
use std::rc::Rc;

/// Which number: one of the document, or one that belongs to a tool or a setting.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum N { Doc(At), Own(&'static str), /** One of an assembly. */ Asm(crate::asm::nums::ANum), /** Of what a part is asked: whose, and which one. */ Trial(u32, &'static str) }

#[derive(Clone, Debug)]
pub struct Info { pub value: f64, pub sign: &'static str, pub kind: Kind, pub min: f64, pub max: f64, /** A sum, if it is one. */ pub sum: Option<String>, /** The parameter behind it. */ pub drives: Option<String>, pub name: Said }

/// Width of one division.
const PX: f32 = 13.0;

/// A number that is being slid.
#[derive(Clone, Debug)]
pub struct Live { pub n: N, pub place: u64, raw: f64, pub value: f64, pub step: f64, /** Where the scale stands; it follows. */ pub at: f64, pub r: Rect, /** The scale goes away at this time. */ pub until: Option<f64>, pub moving: bool, bad: Option<Said>, /** The number and the part when the hand took it. */ first: f64, was: Option<app_doc::Part> }
/// A number that is being typed.
#[derive(Clone, Debug)]
pub struct Typing {
    pub n: N, pub place: u64, /** What the field opened with. */ pub first: String, pub now: String, /** What the number said before. */ pub old: String,
    /// What stood in the field at the last look, and since when.
    pub seen: (String, f64),
    /// What the part shows of it already, and the part as it was before that.
    pub tried: String, pub was: Option<app_doc::Part>,
}
/// So long the fingers rest before the part shows what is typed.
const PAUSE: f64 = 220.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum How { /** In a list or a panel. */ Plain, /** On the part. */ Part, /** The number that says most about what is picked. */ Big, /** One of many in a table. */ Cell, /** Among the letters of the script. */ Code }

fn division(kind: Kind, v: f64) -> f64 { match kind { Kind::Plain if v.abs() > 5.0 => 1.0, Kind::Count if v > 1000.0 => 10f64.powf(v.log10().floor() - 2.0), Kind::Count | Kind::Angle | Kind::Percent => 1.0, Kind::Plain => 0.01, Kind::Length => if v.abs() < 2.0 { 0.1 } else if v.abs() < 6.0 { 0.5 } else { 1.0 } } }

/// How it is written out: sign, digits, and the unit where it says something.
pub fn shown(i: &Info) -> (String, &'static str) { (format!("{}{}", i.sign, fmt(i.value, if i.kind == Kind::Count { 0 } else if i.value.abs() < 0.01 { 5 } else if i.value.abs() < 0.1 { 4 } else { 3 })), match i.kind { Kind::Angle => "°", Kind::Percent => "%", _ => "" }) }

pub fn place(at: &'static str, n: &N) -> u64 { key(("num", at, n)) }

impl App {
    /// One division of the scale of a number.
    fn division(&self, n: &N, i: &Info) -> f64 { if let N::Trial(id, k) = n && let Some(s) = self.trial_step(*id, k, i.value) { s } else if let N::Own(k) = n && let Some(s) = self.print_step(k).or_else(|| self.gears_step(k)).or_else(|| self.paper_step(k)).or_else(|| self.mill_number_step(k)) { s } else if let N::Asm(crate::asm::nums::ANum::Duty(..)) = n && i.kind == Kind::Plain { crate::asm::machines::step(i.value) } else { division(i.kind, i.value) } }
    pub fn info(&self, n: &N) -> Option<Info> {
        // the open sketch knows its own numbers, also those that are only tried out so far
        if let Some(id) = self.sk_num(n) { return self.sk_info(id); }
        let at = match n { N::Asm(q) => return self.asm_info(*q), N::Doc(at) => at, N::Own(k) if k.starts_with("sk ") => return self.sk_own_info(k), N::Own(k) => return self.own_info(k), N::Trial(id, k) => return self.trial_info(*id, k) };
        let w = self.work()?;
        // what follows by itself is written nowhere, the engine has worked it out
        if let At::Step(id, k) = at && let Some(app_doc::Does::Plastic(q)) = w.part.step(*id).map(|s| &s.does) && k.1 == 0 && q.has(k.0) && q.own(k.0).is_none() {
            let (name, sign, kind) = q.about(k.0);
            return Some(Info { value: w.worked_by(*id).and_then(|w| w.size(k.0)).unwrap_or(0.0), sign, kind, min: if kind == Kind::Angle { -360.0 } else { 0.0 }, max: if kind == Kind::Count { 24.0 } else { 10000.0 }, sum: None, drives: None, name: name.into() });
        }
        let value = self.vals_of(n)?.of(&w.part.text(at)?).unwrap_or(0.0);
        let sum = w.part.text(at).filter(|t| !plain(t));
        Some(match at {
            At::Param(p) => Info { value, sign: "", kind: Kind::Length, min: -10000.0, max: 10000.0, sum, drives: None, name: Said::name(p.clone()) },
            At::Row(i, p) => Info { value, sign: "", kind: match w.part.named(p) { Some(At::Step(id, k)) if k.0 == "size" => self.size_about(id, k.1).map_or(Kind::Length, |a| a.2), _ => Kind::Length }, min: -10000.0, max: 10000.0, sum, drives: None, name: Said::name(format!("{}, {p}", w.part.variants.get(*i)?.name)) },
            At::Step(id, k) => {
                let s = w.part.step(*id)?;
                // the number that one copy of a pattern has for itself is known by the step it belongs to
                if k.0 == "own" && matches!(s.does, app_doc::Does::Pattern(_)) { let (of, q) = w.instead(*id, k.1)?; let i = self.info(&doc(of, q))?; return Some(Info { value, sum, drives: None, ..i }); }
                let (name, sign, kind) = if k.0 == "size" { self.size_about(*id, k.1)? } else { let a = s.about(*k); (a.0, a.1, a.2) };
                let (min, max) = match (k.0, kind) { ("m", _) if matches!(s.does, app_doc::Does::Gear(_)) => (0.1, 50.0), ("q", _) if matches!(s.does, app_doc::Does::Gear(_)) => (5.0, 30.0), ("shift", _) if matches!(s.does, app_doc::Does::Gear(_)) => (-1.5, 1.5), ("lean", _) if matches!(s.does, app_doc::Does::Gear(_)) => (-45.0, 45.0), ("n", _) if matches!(s.does, app_doc::Does::Plastic(_)) => (0.0, 24.0), ("along", _) => (-10000.0, 10000.0), (_, Kind::Count) if matches!(s.does, app_doc::Does::Meshed(_)) => (4.0, 1e8), (_, Kind::Count) => (1.0, 400.0), ("low" | "high", _) => (-1e6, 1e6), (_, Kind::Plain) => (0.0, 1.0), ("bulge" | "pull" | "pull2", _) => (1.0, 1000.0), ("wide", _) if matches!(s.does, app_doc::Does::Flex(_)) => (1.0, 1000.0), ("turn", _) if matches!(s.does, app_doc::Does::Flex(_)) => (-3600.0, 3600.0), ("more", _) => (-10000.0, 10000.0), ("scale" | "sx" | "sy" | "sz", _) => (0.1, 100000.0), (_, Kind::Percent) => (0.0, 100.0), ("x" | "y" | "z", _) => (-10000.0, 10000.0), ("d", _) if matches!(s.does, app_doc::Does::Plane(_) | app_doc::Does::Sheet(_) | app_doc::Does::Extend(_) | app_doc::Does::Push(_)) => (-10000.0, 10000.0), ("taper", _) if matches!(s.does, app_doc::Does::Hole(_)) => (0.01, 150.0), ("taper", _) => (-60.0, 60.0), ("angle", _) if matches!(s.does, app_doc::Does::Ruled(_)) => (-180.0, 180.0), (_, Kind::Angle) => (-360.0, 360.0), _ => (0.0, 10000.0) };
                Info { value, sign, kind, min, max, sum, drives: w.part.driver(at).map(|d| d.0), name }
            }
        })
    }

    /// What the names in a number stand for: in the table every row has values of its own.
    fn vals_of(&self, n: &N) -> Option<&app_doc::Values> { let w = self.work()?; if let N::Doc(At::Row(i, _)) = n { w.table.vals.get(*i) } else { Some(&w.vals) } }

    /// Writes a value. While a hand still moves, `done` is false and it all stays one step back.
    pub fn set_num(&mut self, n: &N, v: f64, done: bool) -> Result<Option<String>, Said> {
        if let Some(id) = self.sk_num(n) { return self.sk_set(id, v, done); }
        match n {
            N::Own(k) if k.starts_with("sk ") => self.sk_own_set(k, v, None, done),
            N::Own(k) => { self.own_set(k, v); Ok(None) }
            N::Trial(id, k) => { self.trial_number(*id, k, v); Ok(None) }
            N::Asm(q) => { let r = self.asm_set(*q, v); if done { self.settle(); } r.map(|()| None) }
            N::Doc(at) => {
                let at = at.clone();
                let r = self.change(!done, |p| p.set_value(&at, v).map_err(Said::from));
                if done { self.settle(); }
                r
            }
        }
    }

    // ---- sliding ----
    pub fn slide(&mut self, n: N, at: u64, d: Drag) {
        match d.phase {
            Phase::Start => {
                self.stop_typing();
                let Some(i) = self.info(&n) else { return };
                let was = self.work().map(|w| w.part.clone());
                self.live = Some(Live { step: self.division(&n, &i), raw: i.value, value: i.value, at: i.value, n, place: at, r: d.r, until: None, moving: true, bad: None, first: i.value, was });
            }
            Phase::Move => {
                let Some(mut l) = self.live.take() else { return };
                let Some(i) = self.info(&l.n) else { return };
                let fine = if i.kind != Kind::Count && (d.at.y - d.r.mid().y).abs() > 56.0 { 0.1 } else { 1.0 };
                l.raw = (l.raw + (d.by.x / PX) as f64 * l.step * fine).clamp(i.min, i.max);
                let step = l.step * fine;
                let v = app_doc::sums::round4((l.raw / step).round() * step).clamp(i.min, i.max);
                l.r = d.r;
                if (v - l.value).abs() > 1e-9 { match self.set_num(&l.n, v, false) { Ok(_) => { l.value = v; l.bad = None; } Err(e) => { l.bad = Some(e); if self.sk_is(&l.n) && let Some(i) = self.info(&l.n) { l.value = i.value; } } } }
                self.live = Some(l);
            }
            Phase::End => {
                let Some(l) = self.live.take() else { return };
                // in a sketch the last value is the one that counts, and it may be refused
                if self.sk_is(&l.n) && let Err(e) = self.set_num(&l.n, l.value, true) { self.tell(&e, None); }
                self.finish_number(&l.n, l.value);
            }
            Phase::Stop => { if let Some(l) = self.live.take() { match l.n { N::Asm(_) => self.asm_back(), N::Own(k) if !k.starts_with("sk ") => { self.own_set(k, l.first); self.settle(); } N::Trial(id, k) => { self.trial_number(id, k, l.first); self.settle(); } _ => if let Some(p) = l.was { self.give_back(p); } } } }
        }
    }
    /// The hand let go. A parameter that others use as well is told.
    pub fn finish_number(&mut self, n: &N, v: f64) {
        self.settle();
        let N::Doc(at) = n else { return };
        let Some(w) = self.work() else { return };
        let Some((name, At::Param(p))) = w.part.driver(at) else { return };
        let users = w.part.users_of(&p).len();
        if users < 2 { return; }
        let at = at.clone();
        self.tell(&say!("{name} is now {} mm. {users} steps use it.", fmt(v, 3)), Some((say!("Only change it here"), act(move |a| { a.undo(); let at = at.clone(); a.edit(|p| p.set_text(&at, &number(v)).map_err(Said::from)).ok(); }))));
    }

    /// Up and Down in a number: one division, ten with Shift, a tenth with Alt.
    pub fn nudge(&mut self, k: &str) -> bool {
        let Some(q) = &self.typing else { return false };
        let (up, with) = match k.rsplit_once(' ') { Some((w, k)) => (k, w), None => (k, "") };
        if !matches!(up, "Up" | "Down") { return false; }
        let Some(i) = self.info(&q.n) else { return false };
        let now = self.typed_value().and_then(|v| v.ok()).unwrap_or(i.value);
        let step = self.division(&q.n, &Info { value: now, ..i.clone() }) * if with.contains("Shift") { 10.0 } else if with.contains("Alt") && i.kind != Kind::Count { 0.1 } else { 1.0 };
        let v = app_doc::sums::round4(((now / step).round() + if up == "Up" { 1.0 } else { -1.0 }) * step).clamp(i.min, i.max);
        if let Some(q) = &mut self.typing { q.now = number(v); }
        self.refill = true;
        true
    }

    // ---- typing ----
    pub fn type_into(&mut self, n: N, at: u64, start: Option<String>) {
        let Some(i) = self.info(&n) else { return };
        let old = i.sum.clone().unwrap_or_else(|| number(i.value));
        // a first digit stays: the next one comes behind it. A number that is only opened is replaced by what is typed.
        self.refill = start.is_some();
        let first = start.unwrap_or_else(|| old.clone());
        self.stop_typing();
        self.live = None;
        self.focus = Some(at);
        self.typing = Some(Typing { n, place: at, now: first.clone(), first, seen: (String::new(), self.clock), tried: old.clone(), was: None, old });
        self.dirty = true;
    }
    /// What stands in the field so far, and whether it can be used.
    pub fn typed_value(&self) -> Option<Result<f64, Said>> {
        let t = self.typing.as_ref()?;
        let i = self.info(&t.n)?;
        let v = match &t.n { N::Trial(..) => app_doc::sums::evaluate(&t.now, &|_| None), N::Own(k) if !k.starts_with("sk ") => app_doc::sums::evaluate(&t.now, &|_| None), n => self.vals_of(n)?.of(&t.now) };
        let low = if self.turns(&t.n) { -i.max } else { i.min };
        Some(v.map_err(Said::from).and_then(|v| if v < low - 1e-9 { Err(say!("Use {} or more", fmt(i.min, 3))) } else if v > i.max + 1e-9 { Err(say!("Use {} at most", fmt(i.max, 3))) } else { Ok(v) }))
    }
    /// Typing ends without a word, and the part is what it was before.
    pub fn stop_typing(&mut self) { if let Some(was) = self.typing.take().and_then(|t| t.was) { self.typed_back(was); } }
    fn typed_back(&mut self, was: app_doc::Part) { self.give_back(was); self.file.touch(self.clock); self.dirty = true; }
    /// When the part has to show what is typed, if nothing else happens until then.
    pub fn typed_wake(&self) -> Option<f64> { self.typing.as_ref().filter(|t| t.now != t.tried).map(|t| if t.now == t.seen.0 { t.seen.1 + PAUSE + 1.0 } else { self.clock + 1.0 }) }
    /// A number that is being typed shows on the part as soon as the fingers rest. Enter keeps it, Escape puts everything back.
    pub fn typed_tick(&mut self) {
        let clock = self.clock;
        let Some(t) = &mut self.typing else { return };
        if t.now != t.seen.0 { t.seen = (t.now.clone(), clock); }
        if t.now == t.tried || clock - t.seen.1 < PAUSE { return; }
        t.tried.clone_from(&t.now);
        let (n, text, same, was) = (t.n.clone(), t.now.clone(), t.now.trim() == t.old.trim(), t.was.take());
        // a drawing follows its own numbers, and the view needs no preview
        if self.sk_is(&n) || !matches!(n, N::Doc(_)) { return; }
        let v = self.typed_value();
        let Some(Ok(v)) = v.filter(|_| !same) else { if let Some(was) = was { self.typed_back(was); } return };
        let Some(w) = self.work_mut() else { return };
        let had = was.is_some();
        let was = was.unwrap_or_else(|| w.part.clone());
        w.part = was.clone();
        if self.put_typed(&n, v, &text).is_ok() { if let Some(t) = &mut self.typing { t.was = Some(was); } } else if had { self.typed_back(was); }
        self.dirty = true;
    }
    /// Writes what was typed. It stays one step back with what follows, until `settle`.
    fn put_typed(&mut self, n: &N, v: f64, text: &str) -> Result<(), Said> {
        match n {
            N::Own(k) => { self.own_set(k, v); Ok(()) }
            N::Trial(id, k) => { self.trial_number(*id, k, v); Ok(()) }
            N::Asm(q) => self.asm_set(*q, v),
            N::Doc(at) if v < 0.0 && self.turns(n) => { let at = at.clone(); self.push_in(&at, v, text) }
            // a parameter stays behind the number when a plain number is typed
            N::Doc(at) => { let at = at.clone(); self.change(false, |p| if plain(text) { p.set_value(&at, v).map(|_| ()).map_err(Said::from) } else { p.set_text(&at, text).map_err(Said::from) }) }
        }
    }
    /// What was typed stays.
    fn settle_typed(&mut self, t: &Typing, v: f64) { match &t.n { N::Doc(_) if plain(&t.now) && v >= 0.0 => self.finish_number(&t.n, v), N::Doc(_) | N::Asm(_) => self.settle(), N::Trial(..) => self.settle(), N::Own(k) => if k.starts_with("pic ") || k.starts_with("bar ") || k.starts_with("form ") || k.starts_with("paper ") || k.starts_with("print ") || k.starts_with("mill ") { self.settle(); } } }

    /// Typing is over. Unless it was called off, what stands there is taken if it works.
    pub fn typed(&mut self, keep: bool, enter: bool, text: Option<String>) {
        let Some(mut t) = self.typing.take() else { return };
        if let Some(s) = text { t.now = s; }
        self.dirty = true;
        if self.sk_is(&t.n) { self.sk_left(t, keep, enter); return; }
        // the true size of a picture is followed by where it lies, so its card stays
        let enter = enter && t.n != N::Own(crate::base::DIST);
        let done = |a: &mut Self| if enter && a.work().is_some_and(|w| w.holds()) && a.tool_ready() { a.image_done(true); };
        if let Some(was) = t.was.take() {
            // the part shows it already
            if keep && t.tried == t.now { let v = self.info(&t.n).map_or(0.0, |i| i.value); self.settle_typed(&t, v); done(self); return; }
            self.typed_back(was);
        }
        if !keep { return; }
        // an empty field changes nothing
        if t.now.trim() == t.old.trim() || matches!(t.now.trim(), "" | "-") { done(self); return; }
        self.typing = Some(t.clone());
        let v = self.typed_value();
        self.typing = None;
        match v {
            Some(Ok(v)) => {
                match self.put_typed(&t.n, v, &t.now) { Err(e) => { if enter { self.keep_typing(t); } self.tell(&e, None); } Ok(()) => { self.settle_typed(&t, v); done(self); } }
            }
            // while the field stays open the reason stands below it
            Some(Err(e)) => if enter { self.keep_typing(t); } else { self.tell(&e, None); }
            None => {}
        }
    }
    /// The number with this key in the view.
    pub fn number_at(&self, k: u64) -> Option<N> { self.nums.borrow().iter().find(|q| q.0 == k).map(|q| q.1.clone()) }
    /// What was typed cannot be used: the field stays open and still shows it, picked, so that the next key replaces it.
    pub fn keep_typing(&mut self, mut t: Typing) { self.focus = Some(t.place); t.first.clone_from(&t.now); self.typing = Some(t); }

    /// How wide the open field is on a drawing. It grows with what is typed.
    pub fn field_wide(&self) -> f32 { self.typing.as_ref().map_or(58.0, |q| field_wide(&q.now, 15.0, How::Part)) }

    // ---- the control ----
    pub fn num(&self, n: N, at: &'static str, how: How) -> El { self.num_as(n, at, how, None, self.t.ink) }
    /// `say` writes it another way, for example with "× 45°" behind it.
    pub fn num_as(&self, n: N, at: &'static str, how: How, say: Option<&dyn Fn(f64) -> ecad_say::Said>, ink: Color) -> El {
        let t = self.t;
        let Some(i) = self.info(&n) else { return row() };
        let k = place(at, &n);
        self.nums.borrow_mut().push((k, n.clone()));
        let ty = |s: f32, w: u16| if how == How::Code { Type::code(s).weight(w) } else { Type::new(s).weight(w).even() };
        let (fs, weight, h) = match how { How::Plain | How::Part => (15.0, 500, 25.0), How::Big => (20.0, 600, 32.0), How::Cell => (15.0, if ink == t.ink { 500 } else { 400 }, 25.0), How::Code => (13.5, 600, 21.0) };
        if let Some(q) = self.typing.as_ref().filter(|q| q.place == k) {
            let v = self.typed_value();
            let sum = !plain(&q.now);
            let bad = matches!(v, Some(Err(_))) && !matches!(q.now.trim(), "" | "-");
            let f = field(Field {
                text: q.first.clone(), hint: Said::default(), ty: ty(fs, weight), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: app_ui::el::Put::End,
                change: Some(Rc::new(|s| act(move |a| { if let Some(q) = &mut a.typing { q.now = s.clone(); } a.dirty = true; }))),
                enter: Some(Rc::new(|s| act(move |a| a.typed(true, true, Some(s.clone()))))), leave: Some(Rc::new(|s| act(move |a| a.typed(true, false, Some(s.clone()))))), cancel: Some(act(|a| a.typed(false, false, None))),
            }).id(k).named(i.name.clone()).wrong(bad).h(h).pad(if how == How::Code { 4.0 } else { 7.0 }, 0.0).round(R1).fill(t.field).ring(1.5, if bad { t.red } else { t.blue });
            let wide = field_wide(&q.now, fs, how);
            // what a sum comes to, or what is wrong with it, stands right below
            let below = match v { Some(Err(e)) if bad => Some((e, t.red)), Some(Ok(v)) if sum => Some((say!("= {}", fmt(v, 3)), t.ink2)), _ => None };
            return f.w(wide).maybe(below.map(|(s, c)| row().hang(app_ui::el::To::Key(k), app_ui::el::Side::BelowEnd, 5.0).pad(8.0, 4.0).max_w(230.0).round(R2).floats(t).through().kid(para(s, size(14.0), c).loud(app_ui::el::Loud::Soon))));
        }
        let live = self.live.as_ref().is_some_and(|l| l.place == k);
        let (s, unit) = shown(&i);
        let s = say.map_or(s, |f| app_ui::tongue::shown(&f(i.value)));
        let tied = i.sum.is_some();
        // blue says that something else drives it, but not over a colour that says more
        let color = if live || tied && ink == t.ink { t.blue_ink } else { ink };
        let (n1, n2, n3) = (n.clone(), n.clone(), n.clone());
        let mut spans = vec![span(s, ty(fs, weight))];
        if !unit.is_empty() && say.is_none() { spans.push(span(unit, ty(fs, 400))); }
        // in the script there is no field around it, so the marks always show that it can be slid
        let ticks = draw(move |b, w| if w.hover || live { marks(b, w.r, color.fade(0.42)); } else if how == How::Code { marks(b, w.r, color.fade(0.28)); }).cover().through();
        // on the part it is written in drafting letters
        let heard = spans.iter().map(|s| s.text.as_str()).collect::<String>();
        let words = if how == How::Part { crate::letter::write(spans.iter().map(|s| s.text.as_str()).collect(), color) } else { rich(spans).put(app_ui::el::Put::End) };
        let mut e = row().id(k).is(app_ui::el::Is::Number).named(i.name.clone()).holds(heard).number(app_ui::el::Number { now: i.value, least: i.min, most: i.max, step: self.division(&n, &i) }).h(h).justify(app_ui::el::Put::End).round(R1).cursor(Cursor::Slide).ink(color).kid(words).kid(ticks)
            .drag(move |d| { let n = n1.clone(); Some(act(move |a| a.slide(n.clone(), k, d))) }).click(act(move |a| a.type_into(n2.clone(), k, None))).menu(act(move |a| a.number_menu(n3.clone(), k)));
        // a sum says what it is made of
        if let Some(s) = &i.sum { e = e.tip(say!("{} = {s}", i.name), "", ""); }
        match how {
            How::Part => { if live { e.fill(t.blue_soft).ring(1.0, t.blue_line) } else { e.fill(t.halo.fade(0.84)).hover(t.field).hover_ring(1.0, t.blue_line) } }
            // in a table only the one under the pointer looks like a field
            How::Cell => { let e = e.min_w(34.0).pad(7.0, 0.0); if live { e.fill(t.blue_soft).ring(1.5, t.blue) } else { e.hover(t.field).hover_ring(1.0, t.blue_line) } }
            How::Code => { let e = e.pad(3.0, 0.0).margin(0.0, -2.0, 0.0, -2.0); if live { e.fill(t.field).ring(1.5, t.blue) } else { e.hover(t.field).hover_ring(1.0, t.blue_line) } }
            _ => { let e = e.min_w(if how == How::Big { 52.0 } else { 34.0 }).pad(7.0, 0.0).fill(t.field); if live { e.fill(t.blue_soft).ring(1.5, t.blue) } else { e.ring(0.5, t.line).hover_ring(1.0, t.blue_line) } }
        }
    }

    pub fn number_menu(&mut self, n: N, k: u64) {
        if let Some(id) = self.sk_num(&n) { self.size_menu(id, k); return; }
        let N::Doc(at) = &n else { return };
        let Some(w) = self.work() else { return };
        let mut l = vec![{ let n = n.clone(); entry(Some("text"), say!("Type a number or a sum"), act(move |a| a.type_into(n.clone(), k, None))) }];
        if let Some((name, at)) = w.part.driver(at) { l.push(entry(Some("params"), say!("Change {name} everywhere"), act(move |a| { let n = N::Doc(at.clone()); let k = place("param", &n); a.left = true; a.type_into(n, k, None); }))); }
        if w.part.tied(at) { let (at, v) = (at.clone(), self.info(&n).map_or(0.0, |i| i.value)); l.push(entry(Some("close"), say!("Keep only the number"), act(move |a| { let at = at.clone(); a.edit(|p| p.set_text(&at, &number(v)).map_err(Said::from)).ok(); }))); }
        else if !matches!(at, At::Param(_) | At::Row(..)) { let (at, v) = (at.clone(), self.info(&n).map_or(0.0, |i| i.value)); l.push(entry(Some("plus"), say!("Make it a parameter"), act(move |a| a.new_param(Some((at.clone(), v)))))); }
        // from any number of a step to a column of the table
        if !matches!(at, At::Param(_) | At::Row(..)) && !w.part.tied(at) {
            let (name, at, v) = (w.part.driver(at).filter(|d| matches!(d.1, At::Step(..))).map(|d| d.0), at.clone(), self.info(&n).map_or(0.0, |i| i.value));
            if w.part.driver(&at).is_none() || name.is_some() { l.push(entry(Some("table"), say!("Another one in each size"), act(move |a| match &name { Some(n) => a.size_by_row(n.clone()), None => { a.show_table(true); a.new_param(Some((at.clone(), v))); } })).hint(say!("Variants"))); }
        }
        if let At::Row(i, p) = at && w.part.differs(p) { let (i, p) = (*i, p.clone()); l.push(entry(Some("alike"), say!("The same in every variant"), act(move |a| if let Err(e) = a.edit(|q| q.share(i, &p).map_err(Said::from)) { a.tell(&e, None); }))); }
        self.open_menu(app_ui::el::To::Key(k), app_ui::el::Side::Below, l);
    }

    // ---- the engraved scale ----
    pub fn caliper(&self) -> Option<El> {
        let l = self.live.clone()?;
        let i = self.info(&l.n)?;
        let t = self.t;
        let (w, h) = (312f32.min(self.size.x - 16.0), if i.kind == Kind::Angle { 74.0 } else { 62.0 });
        let mid = l.r.mid().x;
        let x = (mid - w / 2.0).clamp(8.0, (self.size.x - w - 8.0).max(8.0));
        let y = if l.r.bottom() + 8.0 + h + 24.0 < self.size.y { l.r.bottom() + 8.0 } else { l.r.y - h - 30.0 };
        let zero = (mid - x).clamp(40.0, w - 40.0);
        let foot = l.bad.clone().unwrap_or_else(|| i.drives.as_ref().map_or_else(|| if i.kind == Kind::Count { Said::default() } else { say!("Pull away for finer steps") }, |d| say!("Changes {d}")));
        let ink = if l.bad.is_some() { t.red } else { t.ink3 };
        let (at, step, kind, min, max) = (l.at, l.step, i.kind, i.min, i.max);
        Some(col().abs(Some(x), Some(y), None, None).w(w).round(R3).floats(t).through()
            .kid(draw(move |b, n| scale(b, n.r, t, zero, at, step, kind, min, max)).h(h))
            .maybe((!foot.is_empty()).then(|| text(foot, size(13.0)).ink(ink).put(app_ui::el::Put::Center).own(app_ui::el::Put::Center).margin(-3.0, 8.0, 6.0, 8.0))))
    }
    /// Lets the scale glide after the number. True while it still moves.
    pub fn glide(&mut self) -> bool {
        let clock = self.clock;
        let Some(l) = &mut self.live else { return false };
        if l.until.is_some_and(|u| clock > u) { self.live = None; return true; }
        let gap = l.value - l.at;
        if gap.abs() > l.step * 0.004 { l.at += gap * 0.42; true } else { let same = l.at == l.value; l.at = l.value; !same || l.until.is_some() }
    }
}

fn field_wide(now: &str, fs: f32, how: How) -> f32 { (now.chars().count() as f32 * fs * 0.62 + if how == How::Code { 14.0 } else { 22.0 }).clamp(match how { How::Big => 84.0, How::Code => 40.0, _ => 58.0 }, 210.0) }

#[allow(clippy::too_many_arguments)]
fn scale(b: &mut Brush<'_>, r: Rect, t: T, zero: f32, at: f64, step: f64, kind: Kind, min: f64, max: f64) {
    let (w, z, ty) = (r.w, zero, Type::new(12.0).even());
    let here = at / step;
    let (n0, n1) = ((here - (z / PX) as f64).floor() as i64 - 1, (here + ((w - z) / PX) as f64).ceil() as i64 + 1);
    let digits = if step < 0.02 { 2 } else if step < 0.2 { 1 } else { 0 };
    let fade = |x: f32| (x.min(w - x) / 34.0).clamp(0.0, 1.0);
    let big = if kind == Kind::Count { 1 } else { 10 };
    let figure = |b: &mut Brush<'_>, s: String, x: f32, y: f32, c: Color| { let l = b.studio.fonts.line(&s, ty); b.text(pt(r.x + x - l.width / 2.0, r.y + y), &l, ty, c); };
    if kind == Kind::Angle {
        // a protractor: divisions on an arc
        let (rr, cy) = (210.0f32, 234.0f32);
        for i in n0..=n1 {
            let a = ((i as f64 - here) * PX as f64) as f32 / rr;
            if a.abs() > 0.75 { continue; }
            let long = if i % 10 == 0 { 15.0 } else if i % 5 == 0 { 10.0 } else { 6.0 };
            let (s, c) = a.sin_cos();
            let (x, y) = (z + s * rr, cy - c * rr);
            let f = fade(x);
            b.line(pt(r.x + x, r.y + y), pt(r.x + x - s * long, r.y + y + c * long), 1.0, if i % 5 == 0 { t.ink } else { t.ink3 }.fade(f));
            if i % 10 == 0 { figure(b, format!("{}°", fmt(i as f64 * step, digits)), x - s * 27.0, y + c * 27.0 + 4.0, t.ink.fade(f)); }
        }
        b.fill(rect(r.x + z - 1.0, r.y + 12.0, 2.0, 29.0), 0.0, t.blue);
        return;
    }
    let y0 = 34.0;
    for i in n0..=n1 {
        let x = (z as f64 + (i as f64 - here) * PX as f64).round() as f32;
        if x < 0.0 || x > w { continue; }
        let v = i as f64 * step;
        let f = fade(x) * if v < min - 1e-9 || v > max + 1e-9 { 0.28 } else { 1.0 };
        let half = kind != Kind::Count && i % 5 == 0;
        let long = if i % big == 0 { 14.0 } else if half { 10.0 } else { 6.0 };
        b.fill(rect(r.x + x, r.y + y0 - long, 1.0, long), 0.0, if half || kind == Kind::Count { t.ink } else { t.ink3 }.fade(f));
        if i % big == 0 { figure(b, fmt(v, digits), x + 0.5, y0 - 19.0, t.ink.fade(f)); }
    }
    let h = r.h;
    if kind != Kind::Count {
        // the vernier: ten divisions as long as nine, the one in line reads the tenths
        let hit = (here.rem_euclid(1.0) * 10.0).round() as i64 % 10;
        for j in 0..=10i64 {
            let x = (z + j as f32 * 0.9 * PX).round();
            if x > w - 6.0 { break; }
            let on = j == hit || (hit == 0 && j == 10);
            b.fill(rect(r.x + x - if on { 0.5 } else { 0.0 }, r.y + y0 + 1.0, if on { 2.0 } else { 1.0 }, if j % 5 == 0 { 11.0 } else { 7.0 }), 0.0, if on { t.blue } else { t.ink3 }.fade(fade(x)));
        }
        b.fill(rect(r.x + 8.0, r.y + y0, w - 16.0, 1.0), 0.0, t.ink3.fade(0.35));
    } else { b.fill(rect(r.x + z - 1.0, r.y + y0 + 2.0, 2.0, h - 14.0 - y0), 0.0, t.blue); }
    b.triangle(pt(r.x + z - 4.5, r.y + h - 6.0), pt(r.x + z + 4.5, r.y + h - 6.0), pt(r.x + z, r.y + h - 13.0), t.blue);
}

pub fn doc(id: u32, k: Key) -> N { N::Doc(At::Step(id, k)) }
pub fn param(id: &str) -> N { N::Doc(At::Param(id.into())) }
