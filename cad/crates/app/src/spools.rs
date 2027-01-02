//! What is on the plate of the printer and in which colours, the places where something is different, and the small prints that set up a filament.
use ecad_say::{Said, Word, say, word};
use crate::app::App;
use crate::kit::{Entry, act, divider, entry, fmt};
use crate::num::Info;
use crate::print::{Form, Key, settings, widen};
use crate::work::Work;
use app_doc::names::Body as Name;
use app_doc::print::{Band, Change, Here, Mate, Print as Asked, Spot};
use app_doc::steps::Kind as Is;
use app_print::{Learned, Settings, Tower, Trial, Tune};
use app_ui::geom::{Color, Pt};
use std::sync::Arc;

/// So many rows of each kind at most.
pub const MOST: usize = 12;
/// Colours that filaments are sold in.
pub const COLORS: [(&str, [u8; 3]); 12] = [(word!("White"), [0xf2, 0xf1, 0xec]), (word!("Light grey"), [0xb4, 0xb8, 0xba]), (word!("Black"), [0x2b, 0x2d, 0x30]), (word!("Red"), [0xc4, 0x3a, 0x33]), (word!("Orange"), [0xe5, 0x7f, 0x2b]), (word!("Yellow"), [0xe9, 0xc2, 0x3b]), (word!("Green"), [0x4c, 0x94, 0x56]), (word!("Teal"), [0x2f, 0x93, 0x95]), (word!("Blue"), [0x2f, 0x66, 0xb0]), (word!("Purple"), [0x7d, 0x55, 0x9f]), (word!("Pink"), [0xdb, 0x86, 0xa4]), (word!("Brown"), [0x7b, 0x55, 0x3b])];
pub fn light(v: u8) -> f32 { f32::from(v) / 255.0 }
pub fn color(c: [u8; 3]) -> Color { let [r, g, b] = c.map(light); Color([r, g, b, 1.0]) }
fn hex(c: [u8; 3]) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }
fn rgb(s: &str) -> Option<[u8; 3]> { let s = s.strip_prefix('#').filter(|s| s.len() == 6 && s.is_ascii())?; let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok(); Some([p(0)?, p(2)?, p(4)?]) }

/// The filaments of a print by their number, and who takes which.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spools { pub rgb: Vec<[u8; 3]>, pub bodies: Vec<(Name, u8)>, /** From a height on with another one. */ pub change: Vec<(f64, u8)> }
impl Spools {
    pub fn of(&self, b: Name) -> u8 { self.bodies.iter().find(|q| q.0 == b).map_or(0, |q| q.1) }
    fn number(&mut self, c: [u8; 3]) -> u8 { let i = self.rgb.iter().position(|q| *q == c).unwrap_or_else(|| { self.rgb.push(c); self.rgb.len() - 1 }); i as u8 }
}

fn prints(w: &Work) -> impl Fn(&crate::worker::Shown) -> bool + '_ { |s| !s.solid.body.sheet && !w.part.look(s.solid.id).hide }
/// The bodies that are printed, as numbers of what shows: first those that are laid down as one, then each that lies by itself.
pub fn wanted(w: &Work) -> Vec<Vec<usize>> {
    let Some(first) = crate::print::body_of(w) else { return vec![] };
    let fits = prints(w);
    let mut mates: Vec<usize> = vec![];
    for m in &w.part.print.mates { if let Some(i) = w.shown.iter().position(|s| s.solid.id == m.body && fits(s)) && i != first && !mates.contains(&i) { mates.push(i); } }
    if w.part.print.apart { std::iter::once(vec![first]).chain(mates.into_iter().map(|i| vec![i])).collect() } else { vec![std::iter::once(first).chain(mates).collect()] }
}

/// A small print that finds out how a filament wants to be printed.
pub struct Test { pub tower: Arc<Tower>, /** What it was made for. */ of: (&'static str, &'static str), /** The floor that looks best, or what was measured. */ pub answer: f64 }
/// What was found out, under the word it is kept with.
pub const FOUND: [(&str, Said, &str); 5] = [("nozzle", say!("Nozzle"), "°C"), ("feed", say!("Plastic"), "%"), ("pull", say!("Pull back"), "mm"), ("press", say!("Pressure"), ""), ("hole", say!("Holes wider by"), "mm")];
fn key_of(t: Trial) -> &'static str { match t { Trial::Heat => "nozzle", Trial::Flow => "feed", Trial::Strings => "pull", Trial::Corners => "press", Trial::Holes => "hole" } }
/// A value as it is read.
pub fn found_say(k: &str, v: f64) -> Said { let u = FOUND.iter().find(|f| f.0 == k).map_or("", |f| f.2); let v = if k == "feed" { v * 100.0 } else { v }; Said::measure(format!("{}{}{u}", fmt(v, if k == "press" { 3 } else if k == "feed" { 1 } else { 2 }), if u.is_empty() { "" } else { " " })) }

/// One name for a number in a row of a list, the same for ever.
pub fn row_key(list: &str, i: usize, what: &str) -> &'static str {
    static ALL: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(vec![]);
    let s = format!("print {list} {i} {what}");
    let mut l = ALL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(k) = l.iter().find(|k| **k == s) { return k; }
    let k: &'static str = Box::leak(s.into_boxed_str());
    l.push(k);
    k
}
fn row_of(k: &str) -> Option<(&str, usize, &str)> { let mut w = k.strip_prefix("print ")?.split(' '); let (a, b, c) = (w.next()?, w.next()?.parse().ok()?, w.next()?); w.next().is_none().then_some((a, b, c)) }

impl App {
    // ---- bodies and colours ----
    fn body_rgb(&self, b: Name, own: &str) -> [u8; 3] { rgb(own).or_else(|| self.work()?.part.look(b).rgb()).unwrap_or_else(|| self.filament().ink.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)) }
    pub fn print_spools(&self) -> Spools {
        let (Some(w), Some(d)) = (self.work(), self.print_doc()) else { return Spools::default() };
        let mut s = Spools::default();
        for (k, i) in wanted(w).into_iter().flatten().enumerate() {
            let id = w.shown[i].solid.id;
            let own = if k == 0 { &d.color } else { d.mates.iter().find(|m| m.body == id).map_or(&d.color, |m| &m.color) };
            let n = s.number(self.body_rgb(id, own));
            s.bodies.push((id, n));
        }
        let mut l: Vec<(f64, [u8; 3])> = d.changes.iter().filter_map(|c| Some((c.at, rgb(&c.color)?))).collect();
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (z, c) in l { let n = s.number(c); s.change.push((z, n)); }
        s
    }
    /// The bodies that could be printed, by name, whether they are, and in which colour.
    pub fn print_bodies(&self) -> Vec<(Name, Said, bool, [u8; 3])> {
        let (Some(w), Some(d)) = (self.work(), self.print_doc()) else { return vec![] };
        let on: Vec<usize> = wanted(w).into_iter().flatten().collect();
        let fits = prints(w);
        w.shown.iter().enumerate().filter(|(_, s)| fits(s)).map(|(i, s)| {
            let id = s.solid.id;
            let own = if on.first() == Some(&i) { &d.color[..] } else { d.mates.iter().find(|m| m.body == id).map_or("", |m| &m.color) };
            (id, w.body_name(id), on.contains(&i), self.body_rgb(id, own))
        }).collect()
    }
    /// Prints these bodies along, or leaves them out if all of them are there. The last one stays.
    pub fn print_with(&mut self, l: &[Name]) {
        let Some(w) = self.work() else { return };
        let on: Vec<Name> = wanted(w).into_iter().flatten().map(|i| w.shown[i].solid.id).collect();
        let Some(first) = on.first().copied() else { return };
        if l.iter().all(|b| on.contains(b)) {
            if on.iter().all(|b| l.contains(b)) { self.tell(say!("One body has to be printed"), None); return; }
            self.print_put(|p| {
                p.mates.retain(|m| on.contains(&m.body) && !l.contains(&m.body));
                if l.contains(&first) && !p.mates.is_empty() { let m = p.mates.remove(0); (p.body, p.color, p.turn) = (Some(m.body), m.color, 0.0); p.lay.clear(); }
            });
            return;
        }
        let new: Vec<Name> = l.iter().filter(|b| !on.contains(b)).copied().collect();
        // those that touch belong together, the others get a place of their own
        let bounds = |n: Name| w.shown.iter().find(|s| s.solid.id == n).map(|s| s.seen.mesh.bounds);
        let meet = on.iter().flat_map(|o| new.iter().map(move |b| (*o, *b))).any(|(o, b)| bounds(o).zip(bounds(b)).is_some_and(|(a, b)| a.min.x <= b.max.x + 0.05 && b.min.x <= a.max.x + 0.05 && a.min.y <= b.max.y + 0.05 && b.min.y <= a.max.y + 0.05 && a.min.z <= b.max.z + 0.05 && b.min.z <= a.max.z + 0.05));
        self.print_put(|p| {
            if on.len() == 1 { (p.body, p.apart) = (Some(first), !meet); }
            p.mates.retain(|m| on.contains(&m.body));
            p.mates.extend(new.iter().map(|b| Mate { body: *b, color: String::new() }));
        });
    }
    pub fn print_dye(&mut self, l: &[Name], c: Option<[u8; 3]>) {
        let Some(w) = self.work() else { return };
        let first = crate::print::body_of(w).map(|i| w.shown[i].solid.id);
        let c = c.map_or(String::new(), hex);
        self.print_put(|p| {
            if first.is_some_and(|f| l.contains(&f)) { p.color.clone_from(&c); }
            for m in p.mates.iter_mut().filter(|m| Some(m.body) != first && l.contains(&m.body)) { m.color.clone_from(&c); }
        });
    }
    /// The colours of filaments to choose from. `own` = what stands at the top instead of a colour.
    fn dye_menu(&mut self, k: u64, now: [u8; 3], own: Option<Said>, put: impl Fn(&mut App, Option<[u8; 3]>) + Clone + 'static) {
        let mut l: Vec<Entry> = vec![];
        if let Some(o) = own { let p = put.clone(); l.push(entry(None, o, act(move |a| p(a, None)))); l.push(divider()); }
        for (n, c) in COLORS { let p = put.clone(); l.push(entry(None, Said::known(n), act(move |a| p(a, Some(c)))).swatch(color(c)).on(c == now)); }
        self.open_menu(app_ui::el::To::Key(k), app_ui::el::Side::Below, l);
    }
    pub fn print_dye_menu(&mut self, k: u64, l: Vec<Name>) {
        let now = self.print_bodies().into_iter().find(|q| l.contains(&q.0)).map_or([0; 3], |q| q.3);
        self.dye_menu(k, now, Some(say!("As it looks in the part")), move |a, c| a.print_dye(&l, c));
    }
    pub fn print_change_menu(&mut self, k: u64, i: usize) {
        let now = self.print_doc().and_then(|d| rgb(&d.changes.get(i)?.color)).unwrap_or([0; 3]);
        self.dye_menu(k, now, None, move |a, c| a.print_put(|p| if let (Some(q), Some(c)) = (p.changes.get_mut(i), c) { q.color = hex(c); }));
    }
    /// The height that is looked at, or the middle when all of it shows.
    fn print_here(&self) -> f64 {
        let Some((p, l)) = self.prints().and_then(|p| Some((p, &p.done.as_ref()?.print.layers))) else { return 5.0 };
        let high = l.last().map_or(10.0, |l| l.z);
        let z = if p.all { high / 2.0 } else { l.get(p.at).map_or(high / 2.0, |l| l.z - l.h) };
        (z * 10.0).round() / 10.0
    }
    pub fn print_recolor(&mut self) {
        let (z, used) = (self.print_here(), self.print_spools().rgb);
        // the first colour that stands out and is not there yet
        let c = COLORS[8..].iter().chain(&COLORS[3..8]).map(|c| c.1).find(|c| !used.contains(c)).unwrap_or(COLORS[0].1);
        self.print_put(|p| if p.changes.len() < MOST { p.changes.push(Change { at: z, color: hex(c) }); p.changes.sort_by(|a, b| a.at.total_cmp(&b.at)); });
    }
    pub fn print_band(&mut self) {
        let (z, all) = (self.print_here(), self.prints().is_none_or(|p| p.all));
        self.print_put(|p| if p.bands.len() < MOST { let (from, to) = if all { (0.0, z) } else { (z, z + 5.0) }; p.bands.push(Band { from, to, layer: if p.layer > 0.15 { 0.1 } else { 0.2 } }); });
    }

    // ---- places ----
    /// The next click on the part makes such a place.
    pub fn print_placing(&mut self, h: Option<Here>) {
        self.print_compare(false);
        let Some(p) = &mut self.print else { return };
        let same = p.placing.map(|q| q.0) == h;
        let was = p.placing.take().map_or(p.plain, |q| q.1);
        (p.ring, p.play, p.strand, p.spot) = (false, None, None, None);
        if let Some(h) = h && !same { (p.placing, p.plain) = (Some((h, was)), true); } else { p.plain = was; }
        self.print_shade();
        self.dirty = true;
    }
    pub fn print_place_at(&mut self, at: Pt) {
        let Some((does, _)) = self.prints().and_then(|p| p.placing) else { return };
        let Some(hit) = self.print_touch(at) else { return };
        // as wide as a good part of it, so that it shows
        let size = self.prints().and_then(|p| p.done.as_ref()).map_or(20.0, |d| (0..3).map(|k| d.print.hi[k] - d.print.lo[k]).fold(f64::INFINITY, f64::min));
        let r = (size * 0.3).clamp(2.0, 12.0).round();
        if self.print_doc().is_some_and(|d| d.spots.len() >= MOST) { self.tell(say!("There are as many places as there can be"), None); return; }
        self.print_placing(None);
        self.print_put(|p| p.spots.push(Spot { at: hit.map(|v| (v * 1000.0).round() / 1000.0), r, does, ..Spot::default() }));
        if does == Here::Support && self.print_doc().is_some_and(|d| !d.support) { self.print_change(|p| p.support = true); self.settle(); }
    }

    // ---- numbers in rows ----
    pub fn spool_info(&self, k: &str) -> Option<Info> {
        let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name });
        if k == "print copies" { return i(f64::from(self.print_doc()?.copies), Is::Count, 1.0, 100.0, say!("Copies")); }
        if k == "print answer" {
            let t = self.prints()?.test.as_ref()?;
            return match t.tower.kind { Trial::Flow => i(t.answer, Is::Length, 0.3, 0.7, say!("Thickness of a wall")), Trial::Holes => i(t.answer, Is::Length, 4.0, 5.3, say!("Width of the hole")), _ => i(t.answer, Is::Count, 1.0, t.tower.floors.len() as f64, say!("Best floor")) };
        }
        let (d, (list, n, what)) = (self.print_doc()?, row_of(k)?);
        match (list, what) {
            ("spot", "r") => i(d.spots.get(n)?.r, Is::Length, 1.0, 200.0, say!("Radius")), ("spot", "fill") => i(d.spots.get(n)?.fill, Is::Percent, 0.0, 100.0, say!("Infill here")),
            ("band", "from") => i(d.bands.get(n)?.from, Is::Length, 0.0, 1000.0, say!("From")), ("band", "to") => i(d.bands.get(n)?.to, Is::Length, 0.0, 1000.0, say!("Up to")), ("band", "layer") => i(d.bands.get(n)?.layer, Is::Length, 0.06, 0.3, say!("Layer height")),
            ("change", "at") => i(d.changes.get(n)?.at, Is::Length, 0.0, 1000.0, say!("From")),
            _ => None,
        }
    }
    pub fn spool_step(&self, k: &str) -> Option<f64> { if k == "print answer" { return self.prints()?.test.as_ref().map(|t| if t.tower.kind.measured() { 0.01 } else { 1.0 }); } Some(match row_of(k)? { (_, _, "r") => 1.0, (_, _, "layer") => 0.02, (_, _, "from" | "to" | "at") => 1.0, _ => return None }) }
    /// True if it was one of these.
    pub fn spool_number(&mut self, k: &str, v: f64) -> bool {
        if k == "print copies" { self.print_change(|p| p.copies = v.round().clamp(1.0, 100.0) as u32); return true; }
        if k == "print answer" { if let Some(t) = self.print.as_mut().and_then(|p| p.test.as_mut()) { t.answer = v; } self.dirty = true; return true; }
        let Some((list, n, what)) = row_of(k) else { return false };
        self.print_change(|p| match (list, what) {
            ("spot", _) => if let Some(s) = p.spots.get_mut(n) { if what == "r" { s.r = v; } else { s.fill = v; } },
            ("band", _) => if let Some(b) = p.bands.get_mut(n) { match what { "from" => b.from = v, "to" => b.to = v, _ => b.layer = v } },
            _ => if let Some(c) = p.changes.get_mut(n) { c.at = v; },
        });
        true
    }

    // ---- what small prints have found ----
    fn found_key(&self, k: &str) -> String { format!("{} {} {k}", self.printer().id, self.filament().id) }
    pub fn print_found(&self, k: &str) -> Option<f64> { let q = self.found_key(k); self.set.found.iter().find(|f| f.0 == q).map(|f| f.1) }
    /// All settings with what was found out about this filament on this printer.
    fn with_found(&self, q: &Asked) -> Settings {
        let mut s = settings(q, self.printer(), self.filament());
        if !self.takes_gcode() { if q.holes { s.hole = self.print_widen_of(q); } return s; }
        if let Some(v) = self.print_found("pull") { s.pull = v; }
        if let Some(v) = self.print_found("feed") { s.feed = v; }
        if let Some(v) = self.print_found("nozzle") { s.tune.push((0.0, Tune::Nozzle(v))); }
        if let Some(v) = self.print_found("press") { s.tune.push((0.0, Tune::Press(v))); }
        if q.holes { s.hole = self.print_widen_of(q); }
        s
    }
    fn print_widen_of(&self, q: &Asked) -> f64 { if q.grow < 0.0 && let Some(v) = self.print_found("hole") { v } else { widen(q, self.printer()) } }
    pub fn print_widen(&self) -> f64 { self.print_doc().map_or(0.0, |q| self.print_widen_of(q)) }
    pub fn print_set(&self) -> Settings { self.print_doc().map_or_else(Settings::default, |d| self.with_found(d)) }
    /// Which small prints say something on this printer.
    pub fn print_tests(&self) -> Vec<Trial> { if self.takes_gcode() { Trial::ALL.to_vec() } else { vec![Trial::Holes] } }
    pub fn print_found_of(&self, t: Trial) -> Option<Said> { let k = key_of(t); self.print_found(k).map(|v| found_say(k, v)) }
    /// Puts a small print on the plate instead of the part, or the part back.
    pub fn print_test(&mut self, t: Option<Trial>) {
        if self.prints().is_none() { return; }
        self.print_compare(false);
        self.print_placing(None);
        let made = t.map(|t| {
            let (p, f) = (self.printer(), self.filament());
            let tower = app_print::trial(t, p, f, &self.with_found(&Asked::default()));
            let n = tower.points.iter().flatten().fold(t as u64 + 1, |a, v| (a ^ u64::from(v.to_bits())).wrapping_mul(0x0000_0100_0000_01b3));
            let key: Key = (Name { step: u32::MAX, piece: t as u32 }, n);
            let answer = match t { Trial::Flow => tower.set.width, Trial::Holes => 5.0 - p.hole, _ => (tower.floors.len() as f64 / 2.0).ceil() };
            (Arc::new(Form::made(key, tower.points.clone(), tower.tri.clone())), Test { tower: Arc::new(tower), of: (p.id, f.id), answer })
        });
        let Some(p) = &mut self.print else { return };
        if made.is_none() && p.test.is_none() { return; }
        p.clear();
        (p.form, p.test) = made.map_or((None, None), |(f, t)| (Some(f), Some(t)));
        (self.left, self.right, self.dirty) = (true, true, true);
        self.sized();
        self.print_tick(0.0);
        self.print_view(false);
    }
    /// The small print goes along with the printer and the filament.
    pub fn print_test_again(&mut self) {
        let Some((of, kind)) = self.prints().and_then(|p| p.test.as_ref()).map(|t| (t.of, t.tower.kind)) else { return };
        if of == (self.printer().id, self.filament().id) { return; }
        self.print_test(Some(if self.print_tests().contains(&kind) { kind } else { Trial::Holes }));
    }
    /// Keeps what the small print has shown.
    pub fn print_learn(&mut self) {
        let Some(t) = self.prints().and_then(|p| p.test.as_ref()) else { return };
        let (kind, tower, answer) = (t.tower.kind, t.tower.clone(), t.answer);
        let Some(l) = app_print::learn(&tower, answer) else { self.tell(say!("This number cannot be right. Measure it once more"), None); return };
        let v = match l { Learned::Nozzle(v) | Learned::Pull(v) | Learned::Press(v) | Learned::Feed(v) | Learned::Hole(v) => v };
        let q = self.found_key(key_of(kind));
        self.set.found.retain(|f| f.0 != q);
        self.set.found.push((q, v));
        self.keep_settings();
        let say = say!("{} prints with {} from now on, on the {}", Word(self.filament().name), found_say(key_of(kind), v), self.printer().short);
        self.tell_done(&say);
        self.dirty = true;
    }
    pub fn print_forget(&mut self, t: Trial) { let q = self.found_key(key_of(t)); self.set.found.retain(|f| f.0 != q); self.keep_settings(); self.dirty = true; }
}
