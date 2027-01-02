//! Tables on a sheet that stand where there is room: all holes with their places, lists that the app brings, and what has changed.

use ecad_say::{Said, plain, say, word};
use crate::draw::slab;
use crate::drawing::{Dash, Draw, Item, Layer, Tag, Text};
use crate::frame::{Pen, ROW};
use crate::letters::text_width;
use crate::propose::Wish;
use crate::refs::{Ref, Spot};
use crate::room::{Room, Sort};
use crate::sheet::{Sheet, SizeId, TableId, ViewId, What};
use crate::size::{Measure, Size, Tolerance};
use crate::solids::{Lay, Solids};
use crate::stand::{Stand, Trouble};
use crate::told::{hole_of, hole_rows, say};
use crate::trace::{Rect, Trace, polar};
use crate::words::num;
use kern_math::{Vec2, Vec3};

/// A table that stands free on the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: TableId,
    pub what: Lists,
    /// Its upper left corner on the paper. Without one the sheet finds a place each time it is drawn.
    pub at: Option<Vec2>,
    /// In how many blocks beside each other its rows stand; with 0 the sheet decides.
    pub across: u32,
    /// Somebody put it there, so it stays.
    pub held: bool,
}

/// What is in a table.
#[derive(Clone, Debug, PartialEq)]
pub enum Lists {
    /// The holes one looks into in a view. `each` gives every hole a row with its place, without it equal ones are counted in one.
    /// Places are told from `zero`: the lower left corner of the part, the axis of a turned one, or what was clicked.
    Holes { view: ViewId, zero: Vec<Ref>, each: bool },
    /// The bends of a view that shows sheet metal flat.
    Bends { view: ViewId },
    /// What has changed, by the letters of the drawing.
    Changes,
    /// A list of this name that came with the part, see [`Solids::with_list`].
    Own(String),
}

impl Lists {
    /// The view a table is about.
    pub fn view(&self) -> Option<ViewId> { match self { Lists::Holes { view, .. } | Lists::Bends { view } => Some(*view), _ => None } }
}

/// A list the app knows about a part, such as the lengths of its profiles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List { pub name: String, pub head: Vec<String>, pub rows: Vec<Vec<Value>> }

/// What stands in a list. Numbers are written in the units of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum Value { Text(String), Count(u32), /** In millimetres. */ Length(f64), /** In degrees. */ Angle(f64), /** In grams. */ Mass(f64) }

/// One change of the drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change { pub letter: String, pub what: String, pub date: String, pub by: String }

/// Where a table stands on a drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed { pub table: TableId, pub on: Rect }

/// A place in a view that a table has a row for.
struct Entry { view: ViewId, at: Vec2, r: f64, name: String }
/// What stands in a table, before anybody knows where.
#[derive(Default)]
struct Made { name: String, head: Vec<String>, right: Vec<bool>, rows: Vec<Vec<String>>, entries: Vec<Entry>, /** The view, the place in it, and whether it is a corner of the part. */ zero: Option<(ViewId, Vec2, bool)> }
/// A table in its place.
pub(crate) struct Laid { pub id: TableId, pub on: Rect, pub across: u32, pub items: Vec<Item>, entries: Vec<(Vec2, f64, String)>, zero: Option<(Vec2, bool)> }

impl Laid { /** Whether something in a view has a name from it. */ pub(crate) fn named(&self) -> bool { !self.entries.is_empty() } }

/// A hole or a slot that a view looks into.
struct Opening { body: usize, /** Its place in the list of holes, or of slots. */ hole: Result<usize, usize>, at: Vec2, r: f64, text: String }

/// The widest a column with words gets, before they go on in the next row.
const WIDE: f64 = 74.0;
/// So many changes a list shows, the last ones.
const LATEST: usize = 10;

impl Tolerance { fn plain(&self) -> bool { matches!(self, Tolerance::None) } }

impl Sheet {
    pub fn table(&self, id: TableId) -> Option<&Table> { self.tables.iter().find(|t| t.id == id) }
    pub fn table_mut(&mut self, id: TableId) -> Option<&mut Table> { self.tables.iter_mut().find(|t| t.id == id) }
    pub fn remove_table(&mut self, id: TableId) { self.tables.retain(|t| t.id != id); }

    /// Everything one looks into in a view, by its size and then from left to right.
    fn openings(&self, all: &Solids, s: &Stand) -> Vec<Opening> {
        let (l, sty) = (&s.look, self.style());
        let along = |d: Vec3| d.cross(l.to).norm() < 1e-6;
        let shown = |p: Vec2| s.round.is_none_or(|(c, r)| p.dist(c) <= r);
        let mut out = vec![];
        for body in 0..all.len() {
            let f = all.features(body);
            for (i, h) in f.holes.iter().enumerate() {
                if !along(h.axis) || !(h.through || h.axis.dot(l.to) > 0.0) || !shown(l.at(h.o)) { continue; }
                let own = self.sizes.iter().find(|q| !(q.tolerance.plain() && q.before.is_empty() && q.after.is_empty()) && self.tells(all, q, body, i));
                let plain = Size { id: SizeId(0), view: s.id, what: Measure::Note { of: None, text: String::new() }, tolerance: Tolerance::None, before: String::new(), after: String::new(), all: false, at: None, held: false, changed: None, places: None };
                let mut text = say(&hole_rows(f, h, 1, own.unwrap_or(&plain), &own.map_or(sty, |q| self.style_of(q))));
                if h.steps.len() > 1 && h.axis.dot(l.to) < 0.0 { text.push_str(", from behind"); }
                out.push(Opening { body, hole: Ok(i), at: l.at(h.o), r: h.steps.iter().map(|s| 0.5 * s.d.max(s.e)).fold(0.0, f64::max), text });
            }
            for (i, t) in f.slots.iter().enumerate() {
                let (a, b) = (l.at(t.o[0]), l.at(t.o[1]));
                if !t.hollow || !along(t.axis) || !shown((a + b) * 0.5) { continue; }
                let w = &f.walls[t.walls[0]];
                let mut text = format!("{} × {} slot{}", sty.told(2.0 * t.r), sty.told(a.dist(b) + 2.0 * t.r), if t.through { ", through".to_string() } else { format!(" ↧ {}", sty.told(w.hi - w.lo)) });
                let turn = (b - a).y.atan2((b - a).x).to_degrees().rem_euclid(180.0);
                if [0.0, 90.0, 180.0].iter().all(|x| (turn - x).abs() > 1e-3) { text.push_str(&plain!(", at {}°", num(turn, 2))); }
                out.push(Opening { body, hole: Err(i), at: (a + b) * 0.5, r: t.r, text });
            }
        }
        let order = |a: &Vec2, b: &Vec2| if (a.x - b.x).abs() > 1e-6 { a.x.total_cmp(&b.x) } else { a.y.total_cmp(&b.y) };
        out.sort_by(|a, b| order(&a.at, &b.at));
        // equal ones together, in the order in which their first ones come; slots after all holes
        let mut kinds: Vec<(bool, String)> = vec![];
        for o in &out { let k = (o.hole.is_err(), o.text.clone()); if !kinds.contains(&k) { kinds.push(k); } }
        kinds.sort_by_key(|k| k.0);
        out.sort_by_key(|o| kinds.iter().position(|k| k.1 == o.text && k.0 == o.hole.is_err()));
        out
    }
    /// Whether a size is the note at this hole.
    fn tells(&self, all: &Solids, q: &Size, body: usize, hole: usize) -> bool {
        let Measure::Hole { of } = &q.what else { return false };
        all.find(of).and_then(|r| hole_of(all, r)).is_some_and(|(b, h)| b == body && (h == hole || q.all && all.features(b).alike(h, hole)))
    }

    /// Where the places of a hole table are counted from, in the view, and whether that is the corner of the part.
    fn zero_of(&self, all: &Solids, s: &Stand, zero: &[Ref]) -> (Vec2, bool) {
        let l = &s.look;
        let axis = if all.len() == 1 { all.features(0).turned.filter(|t| t.1.cross(l.to).norm() < 1e-6).map(|t| l.at(t.0)) } else { None };
        let (mut at, mut corner) = (axis.unwrap_or_else(|| Vec2::new(-all.reach(-l.right), -all.reach(-l.up))), axis.is_none());
        for r in zero {
            match all.spot(l, r) {
                Ok(Spot::Point(p)) | Ok(Spot::Round { c: p, .. }) => (at, corner) = (p, false),
                Ok(Spot::Line { a, b } | Spot::Axis { a, b, .. }) => { if (a.x - b.x).abs() < 1e-6 { at.x = a.x; } else if (a.y - b.y).abs() < 1e-6 { at.y = a.y; } corner = false; }
                Err(_) => {}
            }
        }
        (at, corner)
    }

    /// Counts the places in a hole table from something that was clicked: a hole for both ways, a straight edge for the one across it.
    pub fn zero_at(&mut self, all: &Solids, id: TableId, on: Ref) -> Result<(), Said> {
        let Some(Table { what: Lists::Holes { view, zero, .. }, .. }) = self.table(id) else { return Err(say!("This is no hole table.")) };
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == *view).ok_or(say!("The view of this table is gone."))?;
        let all = all.at(s.lay);
        // 0 for something level, 1 for something upright
        let way = |r: &Ref| match all.spot(&s.look, r) { Ok(Spot::Line { a, b } | Spot::Axis { a, b, .. }) => if (a.x - b.x).abs() < 1e-6 { Ok(Some(1)) } else if (a.y - b.y).abs() < 1e-6 { Ok(Some(0)) } else { Err(say!("This line leans. Click a level or an upright edge, or a hole.")) }, Ok(_) => Ok(None), Err(e) => Err(e) };
        let own = way(&on)?;
        let mut new: Vec<Ref> = if own.is_none() { vec![] } else { zero.iter().filter(|r| way(r) != Ok(own)).copied().collect() };
        new.push(on);
        if let Some(Table { what: Lists::Holes { zero, .. }, .. }) = self.table_mut(id) { *zero = new; }
        Ok(())
    }

    /// What the places of a hole table are counted from while nothing was clicked.
    pub fn zero_name(&self, all: &Solids, id: TableId) -> &'static str {
        let own = self.table(id).and_then(|t| if let Lists::Holes { view, .. } = &t.what { self.stands(all).into_iter().find(|s| s.id == *view) } else { None }).is_none_or(|s| self.zero_of(all, &s, &[]).1);
        if own { word!("Its corner") } else { word!("Its axis") }
    }

    /// What stands in a table; `None` where there is nothing to fill it with.
    fn made(&self, all: &Solids, stands: &[Stand], t: &Table) -> Option<Made> {
        let sty = self.style();
        let words = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let out = match &t.what {
            Lists::Holes { view, zero, each } => {
                let s = stands.iter().find(|s| s.id == *view)?;
                let all = all.at(s.lay);
                let open = self.openings(all, s);
                let (o, corner) = self.zero_of(all, s, zero);
                let mut m = Made { name: "Holes".into(), zero: each.then_some((*view, o, corner)), ..Made::default() };
                (m.head, m.right) = if *each { (words(&["Hole", "X", "Y", "Size"]), vec![false, true, true, false]) } else { (words(&["Hole", "Count", "Size"]), vec![false, true, false]) };
                let (mut kind, mut n) = (0, 0);
                for (i, h) in open.iter().enumerate() {
                    if i > 0 && (open[i - 1].text != h.text || open[i - 1].hole.is_err() != h.hole.is_err()) { (kind, n) = (kind + 1, 0); }
                    n += 1;
                    let letter = letters_of(kind);
                    let name = if *each { format!("{letter}{n}") } else { letter.clone() };
                    if *each { let p = h.at - o; m.rows.push(vec![name.clone(), sty.len(p.x).replace('-', "−"), sty.len(p.y).replace('-', "−"), h.text.clone()]); }
                    else if n > 1 { if let Some(r) = m.rows.last_mut() { r[1] = n.to_string(); } } else { m.rows.push(vec![letter, "1".into(), h.text.clone()]); }
                    m.entries.push(Entry { view: *view, at: h.at, r: h.r, name });
                }
                m
            }
            Lists::Bends { view } => {
                let s = stands.iter().find(|s| s.id == *view && s.lay == Lay::Flat && s.look.to.cross(Vec3::Z).norm() < 1e-9)?;
                let all = all.at(s.lay);
                let (o, _) = self.zero_of(all, s, &[]);
                let mut m = Made { name: "Bends".into(), head: words(&["Bend", "Place", "Direction", "Angle", "Inner radius", "Length"]), right: vec![false, false, false, true, true, true], ..Made::default() };
                for (i, c) in all.creases.iter().filter(|c| !c.at.is_empty()).enumerate() {
                    let at = |p: Vec2| s.look.at(Vec3::new(p.x, p.y, 0.0));
                    let l: Vec<(Vec2, Vec2)> = c.at.iter().map(|(a, b)| (at(*a), at(*b))).collect();
                    let on = |f: fn(Vec2) -> f64| { let x = f(l[0].0); l.iter().all(|(a, b)| (f(*a) - x).abs() < 1e-4 && (f(*b) - x).abs() < 1e-4) };
                    let place = if on(|p| p.x) { format!("X {}", sty.len(l[0].0.x - o.x)) } else if on(|p| p.y) { format!("Y {}", sty.len(l[0].0.y - o.y)) } else { String::new() };
                    let name = (i + 1).to_string();
                    let up = c.up == (s.look.to.z > 0.0);
                    m.rows.push(vec![name.clone(), place, if up { "Up" } else { "Down" }.into(), format!("{}°", num(c.angle, 2)), sty.len(c.r), sty.len(l.iter().map(|(a, b)| a.dist(*b)).sum())]);
                    // its name stands at the longest piece of it
                    if let Some((a, b)) = l.iter().rev().max_by(|a, b| a.0.dist(a.1).total_cmp(&b.0.dist(b.1))) { m.entries.push(Entry { view: *view, at: (*a + *b) * 0.5, r: 0.0, name: plain!("Bend {name}") }); }
                }
                for (i, q) in all.forms.iter().enumerate() {
                    let c = q.mid();
                    let at = s.look.at(Vec3::new(c.x, c.y, 0.0));
                    let name = format!("{} {}", q.name, all.forms[..i].iter().filter(|p| p.name == q.name).count() + 1);
                    m.rows.push(vec![name.clone(), format!("X {}  Y {}", sty.len(at.x - o.x), sty.len(at.y - o.y)), if q.up == (s.look.to.z > 0.0) { "Up" } else { "Down" }.into(), String::new(), String::new(), String::new()]);
                    m.entries.push(Entry { view: *view, at, r: 0.0, name });
                }
                m
            }
            Lists::Changes => Made { name: "Changes".into(), head: words(&["Rev.", "Change", "Date", "By"]), right: vec![false; 4], rows: self.changes[self.changes.len().saturating_sub(LATEST)..].iter().map(|c| vec![c.letter.clone(), c.what.clone(), c.date.clone(), c.by.clone()]).collect(), ..Made::default() },
            Lists::Own(name) => {
                let l = all.lists.iter().find(|l| l.name == *name)?;
                let n = l.head.len();
                let right = (0..n).map(|i| l.rows.iter().any(|r| r.get(i).is_some_and(|v| !matches!(v, Value::Text(_))))).collect();
                let rows = l.rows.iter().map(|r| (0..n).map(|i| r.get(i).map_or(String::new(), |v| match v { Value::Text(t) => t.clone(), Value::Count(n) => n.to_string(), Value::Length(v) => sty.len(*v), Value::Angle(v) => format!("{}°", num(*v, 2)), Value::Mass(g) => sty.mass(*g) })).collect()).collect();
                Made { name: l.name.clone(), head: l.head.clone(), right, rows, ..Made::default() }
            }
        };
        (!out.rows.is_empty()).then_some(out)
    }

    /// What stands in a table, its headings first.
    pub fn table_rows(&self, all: &Solids, id: TableId) -> Vec<Vec<String>> {
        let Some(m) = self.table(id).and_then(|t| self.made(all, &self.stands(all), t)) else { return vec![] };
        std::iter::once(m.head).chain(m.rows).collect()
    }
    /// What a table is called on the sheet.
    pub fn table_name(&self, id: TableId) -> Said { match self.table(id).map(|t| &t.what) { Some(Lists::Holes { .. }) => say!("Holes"), Some(Lists::Bends { .. }) => say!("Bends"), Some(Lists::Changes) => say!("Changes"), Some(Lists::Own(n)) => Said::name(n.clone()), None => Said::default() } }

    /// All tables in their places. `keep` is what they must not stand on; what one gets a place in only when things are put in order
    /// is told by `free`: all that nobody holds, or those that are in the way.
    pub(crate) fn lay_tables(&self, all: &Solids, stands: &[Stand], keep: &[Rect], arrange: Option<crate::draw::Arrange>, troubles: &mut Vec<Trouble>) -> Vec<Laid> {
        let mut out: Vec<Laid> = vec![];
        let views: Vec<Rect> = stands.iter().filter(|s| !s.on.is_empty()).map(|s| self.names(s).iter().map(slab).fold(s.on, |r, t| r.with(&Rect::of(t.corners())))).collect();
        // those that have a place first, so that the others keep away from them
        let mut order: Vec<&Table> = self.tables.iter().collect();
        let stays = |t: &Table| t.at.is_some_and(|p| self.made(all, stands, t).is_some_and(|m| { let (w, h) = Shape::new(&m).size(t.across.max(1) as usize); let r = Rect::new(p.x, p.y, w, h); self.inner().grown(0.01).has(r.max) && !keep.iter().chain(&views).any(|k| overlap(k, &r) > 0.01) }));
        order.sort_by_cached_key(|t| (!t.held, !stays(t), !matches!(t.what, Lists::Changes)));
        for t in order {
            let mut say = |why: Said| troubles.push(Trouble { view: None, size: None, table: Some(t.id), why });
            let Some(m) = self.made(all, stands, t) else {
                match &t.what {
                    Lists::Holes { .. } => say(say!("The hole table is empty: no hole is seen from the front in its view any more.")),
                    Lists::Bends { .. } => say(say!("The bend table is empty: its view shows no bends any more.")),
                    Lists::Changes => {}
                    Lists::Own(n) => say(say!("The table {n} is empty: this part has no such list any more.")),
                }
                continue;
            };
            let taken: Vec<Rect> = keep.iter().copied().chain(out.iter().map(|l| l.on)).collect();
            let inner = self.inner();
            let clear = |r: &Rect| inner.grown(0.01).has(r.min) && inner.grown(0.01).has(r.max) && !taken.iter().any(|k| overlap(k, r) > 0.01) && !views.iter().any(|v| overlap(v, r) > 0.01);
            let shape = Shape::new(&m);
            let there = t.at.map(|p| (p, t.across.max(1))).filter(|(p, n)| t.held || match arrange { None => { let (w, h) = shape.size(*n as usize); let r = Rect::new(p.x, p.y, w, h); inner.grown(0.01).has(r.min) && inner.grown(0.01).has(r.max) } Some(crate::draw::Arrange::All) => false, Some(crate::draw::Arrange::New) => { let (w, h) = shape.size(*n as usize); clear(&Rect::new(p.x, p.y, w, h)) } });
            let (at, across) = there.unwrap_or_else(|| {
                let choices: Vec<u32> = if t.across > 0 && t.at.is_none() { vec![t.across] } else { (1..=8).filter(|n| *n as usize <= m.rows.len()).collect() };
                let mut best: Option<(f64, Vec2, u32)> = None;
                for n in choices {
                    let (w, h) = shape.size(n as usize);
                    let (c, p) = seat(w, h, &inner, &taken, &views, 14.0 * self.k(), matches!(t.what, Lists::Changes));
                    if best.is_none_or(|b| c + 2.0 * f64::from(n) < b.0) { best = Some((c + 2.0 * f64::from(n), p, n)); }
                    if c < 5.0 { break; }
                }
                best.map_or((inner.min, 1), |b| (b.1, b.2))
            });
            let mut l = Laid { id: t.id, on: Rect::EMPTY, across, items: vec![], entries: vec![], zero: None };
            l.on = shape.draw(&m, at, across as usize, Tag::Table(t.id), self.k(), &mut l.items);
            for e in &m.entries { if let Some(s) = stands.iter().find(|s| s.id == e.view) { l.entries.push((s.fold.on(e.at), e.r * s.scale(), e.name.clone())); } }
            l.zero = m.zero.and_then(|(v, p, c)| Some((stands.iter().find(|s| s.id == v)?.fold.on(p), c)));
            if !clear(&l.on) {
                let name = self.table_name(t.id);
                say(if views.iter().any(|v| overlap(v, &l.on) > 0.01) { say!("The table {name} stands on a view. Drag it to a free place, or take larger paper.") } else if taken.iter().any(|v| overlap(v, &l.on) > 0.01) { say!("The table {name} stands on another table or on the title block. Drag it to a free place, or take larger paper.") } else { say!("The table {name} reaches out of the frame. Drag it to a free place, or take larger paper.") });
            }
            out.push(l);
        }
        out
    }

    /// The sign for where the places of holes are counted from. Sizes keep away from it.
    pub(crate) fn zero_signs(&self, laid: &[Laid], room: &mut Room) -> Vec<Item> { self.signs(laid, room, false) }
    /// The names of the holes beside them. They find a place nearly everywhere, so they come after all sizes.
    pub(crate) fn hole_names(&self, laid: &[Laid], room: &mut Room) -> Vec<Item> { self.signs(laid, room, true) }
    fn signs(&self, laid: &[Laid], room: &mut Room, names: bool) -> Vec<Item> {
        let (k, h, pen) = (self.k(), self.letters(), 0.5 * self.pen);
        let mut out = vec![];
        for l in laid {
            let put = |out: &mut Vec<Item>, draw: Draw| out.push(Item { of: Tag::Table(l.id), layer: Layer::Sizes, draw });
            let line = |room: &mut Room, out: &mut Vec<Item>, a: Vec2, b: Vec2| { room.line(a, b, Sort::Mark); put(out, Draw::Line { trace: Trace::line(a, b), pen, dash: Dash::None }); };
            let word = |room: &mut Room, out: &mut Vec<Item>, c: Vec2, t: &str| { let t = Text::new(c + Vec2::new(-0.5 * text_width(t, h), 0.5 * h), t, h); room.word(slab(&t)); put(out, Draw::Text(t)); };
            if let Some((o, corner)) = l.zero.filter(|_| !names) {
                // outside of the corner of a part, so that it does not stand on its lines
                let (x, y) = (Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0));
                for (d, side, t) in [(x, y, "X"), (y, x, "Y")] {
                    let end = |off: f64, long: f64| o - side * off + d * (long + 1.2 * k + if d.x > 0.5 { 0.5 * text_width(t, h) } else { 0.5 * h });
                    // closer or further away, shorter or longer: where its letter can be read
                    let ways = [(5.0, 11.0), (5.0, 7.0), (5.0, 15.0), (9.0, 11.0), (9.0, 7.0), (13.0, 11.0), (13.0, 7.0), (5.0, 20.0), (9.0, 15.0)].map(|(a, b)| (if corner { a * k } else { 0.0 }, b * k));
                    let bad = |w: &(f64, f64)| { let t = Text::new(end(w.0, w.1) + Vec2::new(-0.5 * text_width(t, h), 0.5 * h), t, h); room.letter(&slab(&t)) + 0.3 * room.touches(o - side * w.0, o - side * w.0 + d * w.1) };
                    let (off, long) = ways.iter().copied().min_by(|a, b| bad(a).total_cmp(&bad(b))).unwrap_or(ways[0]);
                    if corner { line(room, &mut out, o - side * k, o - side * (off + 1.5 * k)); }
                    let (from, tip) = (o - side * off, o - side * off + d * long);
                    line(room, &mut out, from, tip);
                    put(&mut out, crate::draw::head(tip, d, k));
                    word(room, &mut out, end(off, long), t);
                }
                put(&mut out, Draw::Line { trace: Trace::circle(o, 1.2 * k), pen, dash: Dash::None });
            }
            for (c, r, name) in l.entries.iter().filter(|_| names) {
                // around the hole at the corners first, and further away only where nothing closer is free
                const TURNS: [f64; 16] = [-2.0, 2.0, -6.0, 6.0, -1.0, 1.0, -3.0, 3.0, 0.0, 8.0, -4.0, 4.0, -5.0, 5.0, -7.0, 7.0];
                let (w, up) = (0.5 * text_width(name, h) + 0.5 * k, 0.5 * h + 0.5 * k);
                let at = |i: usize| { let d = polar(1.0, TURNS[i % 16] * std::f64::consts::PI / 8.0); *c + d * (r.max(1.2 * k) + (0.6 + 3.5 * (i / 16) as f64) * k) + Vec2::new(d.x * w, d.y * up) };
                let slab = |p: Vec2| crate::figure::Slab { c: p, w, h: up, turn: 0.0 };
                let cost = |i: usize| room.letter(&slab(at(i))) + 0.05 * (i % 16) as f64 + 2.5 * (i / 16) as f64;
                let i = (0..80).map(|i| (cost(i), i)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1);
                let p = at(i);
                // one that stands further away has a line to its hole
                if i >= 16 && let Some(d) = (p - *c).normalized() { let near = (w / d.x.abs().max(1e-9)).min(up / d.y.abs().max(1e-9)); line(room, &mut out, *c + d * *r, p - d * near); }
                word(room, &mut out, p, name);
            }
        }
        out
    }

    /// Adds a table where there is room for it. The answer also tells whether there was enough.
    fn add_table(&mut self, all: &Solids, what: Lists) -> (TableId, bool) {
        let id = TableId(self.next());
        self.tables.push(Table { id, what, at: None, across: 0, held: false });
        self.arrange(all, crate::draw::Arrange::New);
        (id, !self.draw(all).troubles.iter().any(|t| t.table == Some(id)))
    }

    /// A table with all holes one looks into in a view, instead of the sizes that say the same. Those with a tolerance or words stay.
    pub fn hole_table(&mut self, all: &Solids, view: ViewId) -> Result<(TableId, bool), Said> {
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == view).ok_or(say!("This view is gone."))?;
        if s.lay == Lay::Apart { return Err(say!("The parts are pulled apart in this view, so that places in it say nothing. Take a view where they are together.")); }
        if self.tables.iter().any(|t| matches!(&t.what, Lists::Holes { view: v, .. } if *v == view)) { return Err(say!("This view has its hole table already.")); }
        let open = self.openings(all.at(s.lay), s);
        if open.is_empty() { return Err(say!("No hole is seen from the front in this view. Take the view that looks into the holes.")); }
        let before = self.missing(all).len();
        let whole = all;
        let (all, lay) = (all.at(s.lay), s.lay);
        let has = |r: &Ref| all.find(r).is_some_and(|f| hole_of(all, f).is_some_and(|(b, h)| open.iter().any(|o| o.body == b && o.hole == Ok(h)))
            || matches!(f, crate::refs::Found::Face(b, i) if all.features(b).slots.iter().enumerate().any(|(n, t)| open.iter().any(|o| o.body == b && o.hole == Err(n)) && t.walls.iter().any(|w| all.features(b).walls[*w].faces.contains(&(i as u32))))));
        // a size with a frame or a datum below it is still needed
        let hosts: Vec<Ref> = self.sizes.iter().filter_map(|q| match &q.what { Measure::Frame { of, .. } | Measure::Datum { of, .. } => Some(*of), _ => None }).collect();
        let says: Vec<SizeId> = self.sizes.iter().filter(|q| self.lay(q.view) == lay && q.tolerance.plain() && !q.held && q.after.is_empty() && match &q.what {
            Measure::Hole { of } => q.before.is_empty() && has(of) && !hosts.iter().any(|h| all.find(h).and_then(|f| hole_of(all, f)).is_some_and(|(b, h)| self.tells(all, q, b, h))),
            Measure::Circle { of } | Measure::Turn { of } | Measure::Diameter { of } => q.before.is_empty() && has(of),
            Measure::Distance { a, b, .. } | Measure::Coordinate { of: a, zero: b, .. } => has(a) || has(b),
            _ => false,
        }).map(|q| q.id).collect();
        let all = whole;
        let mut t = self.clone();
        let (id, _) = t.add_table(all, Lists::Holes { view, zero: vec![], each: true });
        // only what nobody misses goes
        let bare = |t: &Sheet, l: &[SizeId]| { let mut t = t.clone(); t.sizes.retain(|q| !l.contains(&q.id)); (t.missing(all).len() <= before).then_some(t) };
        match bare(&t, &says) { Some(b) => t = b, None => for q in says { if let Some(b) = bare(&t, &[q]) { t = b; } } }
        t.arrange(all, crate::draw::Arrange::New);
        // with fewer sizes the others may stand better, so where one is hard to read all find new places
        let tight = |t: &Sheet| t.draw(all).sizes.iter().filter(|q| q.tight).count();
        if tight(&t) > 0 { let mut u = t.clone(); u.arrange(all, crate::draw::Arrange::All); if tight(&u) < tight(&t) { t = u; } }
        let room = !t.draw(all).troubles.iter().any(|q| q.table == Some(id));
        *self = t;
        Ok((id, room))
    }
    /// The view into which most holes open that have no table yet.
    pub fn hole_view(&self, all: &Solids) -> Option<ViewId> {
        let stands = self.stands(all);
        let free = |s: &&Stand| s.lay != Lay::Apart && s.round.is_none() && !self.tables.iter().any(|t| matches!(&t.what, Lists::Holes { view, .. } if *view == s.id));
        stands.iter().filter(free).map(|s| (s.lay == Lay::Whole, self.openings(all.at(s.lay), s).len(), s.id)).filter(|n| n.1 > 0).rev().max_by_key(|n| (n.0, n.1)).map(|n| n.2)
    }
    /// A table of all bends in a view that shows sheet metal flat.
    pub fn bend_table(&mut self, all: &Solids, view: ViewId) -> Result<(TableId, bool), Said> {
        if self.view(view).is_none() { return Err(say!("This view is gone.")); }
        if self.lay(view) != Lay::Flat { return Err(say!("The part is bent in this view. Take the one that shows it flat.")); }
        if self.tables.iter().any(|t| t.what == Lists::Bends { view }) { return Err(say!("This view has its bend table already.")); }
        let what = Lists::Bends { view };
        let t = Table { id: TableId(0), what: what.clone(), at: None, across: 0, held: false };
        if self.made(all, &self.stands(all), &t).is_none() { return Err(say!("This view shows no bends from above.")); }
        Ok(self.add_table(all, what))
    }
    /// The view with bends that has no table yet.
    pub fn bend_view(&self) -> Option<ViewId> { self.views.iter().find(|v| self.lay(v.id) == Lay::Flat && matches!(v.what, What::From(_)) && !self.tables.iter().any(|t| t.what == Lists::Bends { view: v.id })).map(|v| v.id) }
    /// This sheet laid out anew. What somebody wrote stays: the title block, the changes, and which tables there are.
    pub fn anew(&self, all: &Solids, wish: &Wish) -> Sheet {
        let same = self.changed(all).is_empty();
        let mut n = self.again(all, &Wish { unit: self.unit, template: self.template.clone(), rules: self.rules.clone(), ..wish.clone() });
        (n.both, n.places) = (self.both, self.places);
        if n.both || n.places.is_some() { n.arrange(all, crate::draw::Arrange::New); }
        (n.title, n.general, n.changes) = (self.title.clone(), self.general, self.changes.clone());
        // the flat pattern comes along with its table, or without it if somebody took that away
        let bent = |s: &Sheet| s.views.iter().any(|v| v.flat);
        if bent(self) && !bent(&n) { let _ = n.roomy(all, |n| n.put_flat(all)); }
        if !self.tables.iter().any(|t| matches!(t.what, Lists::Bends { .. })) { n.tables.retain(|t| !matches!(t.what, Lists::Bends { .. })); }
        for t in &self.tables {
            let what = &t.what;
            let _ = n.roomy(all, |n| match what {
                Lists::Bends { .. } => n.bend_table(all, n.bend_view().ok_or(say!("It is there already."))?),
                Lists::Changes => Ok(n.list_changes(all)),
                Lists::Own(name) => n.own_table(all, name),
                Lists::Holes { each, .. } => { let v = n.hole_view(all).ok_or(say!("No hole is seen from the front."))?; let (id, room) = n.hole_table(all, v)?; if let Some(Table { what: Lists::Holes { each: e, .. }, .. }) = n.table_mut(id) { *e = *each; } Ok((id, room)) }
            });
        }
        // it says the same as before, only elsewhere
        n.known = if same && !n.changes.is_empty() { n.says(all) } else { self.known.clone() };
        n
    }
    /// A list that came with the part.
    pub fn own_table(&mut self, all: &Solids, name: &str) -> Result<(TableId, bool), Said> {
        if !all.lists.iter().any(|l| l.name == name) { return Err(say!("There is no list called {name} for this part.")); }
        if self.tables.iter().any(|t| matches!(&t.what, Lists::Own(n) if n == name)) { return Err(say!("The table {name} is on this sheet already.")); }
        Ok(self.add_table(all, Lists::Own(name.into())))
    }

    /// Puts the upper left corner of a table at a place of the paper. It stays there until [`Sheet::free_table`].
    pub fn move_table(&mut self, all: &Solids, id: TableId, to: Vec2) {
        // it keeps the shape it has
        if self.table(id).is_some_and(|t| t.at.is_none()) { self.arrange(all, crate::draw::Arrange::New); }
        if let Some(t) = self.table_mut(id) && to.is_finite() { (t.at, t.held) = (Some(to), true); }
    }
    /// Lets the sheet find a place for a table again.
    pub fn free_table(&mut self, all: &Solids, id: TableId) {
        if let Some(t) = self.table_mut(id) { (t.at, t.held, t.across) = (None, false, 0); }
        self.arrange(all, crate::draw::Arrange::New);
    }

    /// What the hole tables tell for [`Sheet::missing`]: holes with their size, and ways along a direction from the zero to each.
    pub(crate) fn table_tells(&self, all: &Solids, stands: &[Stand]) -> (Vec<(usize, usize)>, Vec<(Vec3, f64, f64, usize)>) {
        let (mut told, mut spans) = (vec![], vec![]);
        for t in &self.tables {
            let Lists::Holes { view, zero, each } = &t.what else { continue };
            let Some(s) = stands.iter().find(|s| s.id == *view && s.lay == Lay::Whole) else { continue };
            let (o, _) = self.zero_of(all, s, zero);
            for h in self.openings(all.at(s.lay), s) {
                let ends = match h.hole { Ok(i) => { told.push((h.body, i)); vec![h.at] } Err(i) => all.features(h.body).slots[i].o.iter().map(|p| s.look.at(*p)).collect() };
                if *each { for p in ends { spans.push((s.look.right, o.x, p.x, 1)); spans.push((s.look.up, o.y, p.y, 1)); } }
            }
        }
        (told, spans)
    }

    // ---- what has changed ----

    /// The letter of the next change, or its number where the drawing counts in numbers. Letters that look like figures or like each
    /// other are left out, as ASME Y14.35 asks for.
    pub fn next_change(&self) -> String {
        const ABC: &str = "ABCDEFGHJKLMNPRTUVWY";
        let now = if self.title.revision.trim().is_empty() { self.changes.last().map_or("", |c| c.letter.trim()) } else { self.title.revision.trim() };
        let head = now.trim_end_matches(|c: char| c.is_ascii_digit());
        let tail = &now[head.len()..];
        if let Ok(n) = tail.parse::<u64>() { return format!("{head}{:0w$}", n.saturating_add(1), w = tail.len()); }
        let up = now.to_uppercase();
        if up.is_empty() || up.chars().count() > 2 || !up.chars().all(|c| c.is_ascii_uppercase()) { return "A".into(); }
        let mut l: Vec<char> = up.chars().collect();
        let mut i = l.len();
        while i > 0 {
            i -= 1;
            if let Some(c) = ABC.chars().find(|c| *c > l[i]) { l[i] = c; return l.into_iter().collect(); }
            l[i] = 'A';
        }
        format!("A{}", l.into_iter().collect::<String>())
    }

    /// What every size and every row of a hole table says now.
    fn says(&self, all: &Solids) -> Vec<(u32, String)> {
        let stands = self.stands(all);
        let mut out: Vec<(u32, String)> = self.sizes.iter().filter_map(|q| { let s = stands.iter().find(|s| s.id == q.view)?; Some((q.id.0, say(&self.told(all.at(s.lay), s, &[], q).ok()?.1))) }).collect();
        for t in &self.tables { if t.what.view().is_some() && let Some(m) = self.made(all, &stands, t) { out.push((t.id.0, std::iter::once(&m.head).chain(&m.rows).map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"))); } }
        out
    }
    /// What says something else than when the last change was written, with the number of its size.
    fn differs(&self, all: &Solids) -> Vec<(Option<u32>, String)> {
        if self.changes.is_empty() { return vec![]; }
        let now = self.says(all);
        // a sheet that came to a drawing that has changes already
        if self.known.is_empty() { return if now.is_empty() { vec![] } else { vec![(None, "new sheet".into())] }; }
        // a size that was deleted and taken once more says nothing new
        let mut twins: Vec<&(u32, String)> = self.known.iter().filter(|k| !now.iter().any(|n| n.0 == k.0)).collect();
        let mut out = vec![];
        for (id, t) in &now {
            let was = self.known.iter().find(|k| k.0 == *id).map(|k| &k.1);
            match was {
                Some(w) if w == t => {}
                Some(w) if t.contains('\n') => {
                    let rows = |t: &str| t.lines().map(|r| r.split('\t').map(str::to_string).collect::<Vec<_>>()).collect::<Vec<_>>();
                    let (new, old) = (rows(t), rows(w));
                    let head = &new[0];
                    if *head != old[0] { continue; }
                    let name = |r: &str| if head[0] == "Bend" { plain!("Bend {r}") } else { r.to_string() };
                    for r in &new[1..] { match old[1..].iter().find(|o| o[0] == r[0]) {
                        Some(o) => for i in 1..r.len().min(o.len()) { if r[i] != o[i] { out.push((None, if head[i] == "Size" { plain!("{} {} was {}", name(&r[0]), r[i], o[i]) } else { plain!("{} {} {} was {}", name(&r[0]), head[i], r[i], o[i]) })); } },
                        None => out.push((None, plain!("{}{} added", if head[0] == "Bend" { "Bend " } else { "" }, r.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" ")))),
                    } }
                    for o in &old[1..] { if !new[1..].iter().any(|r| r[0] == o[0]) { out.push((None, plain!("{} removed", name(&o[0])))); } }
                }
                Some(w) => out.push((Some(*id), plain!("{t} was {w}"))),
                None if t.contains('\n') => {}
                None => if let Some(i) = twins.iter().position(|k| k.1 == *t) { twins.remove(i); } else { out.push((Some(*id), plain!("{t} added"))); },
            }
        }
        for (_, w) in twins { if !w.contains('\n') { out.push((None, plain!("{w} removed"))); } }
        out
    }
    /// Does something that changes how sizes are written and not what they say. It is no change of the drawing.
    pub(crate) fn keep_known(&mut self, all: &Solids, f: impl FnOnce(&mut Self)) {
        let was = if self.known.is_empty() { vec![] } else { self.says(all) };
        f(self);
        if was.is_empty() { return; }
        let now = self.says(all);
        for k in &mut self.known { if was.contains(k) && let Some(n) = now.iter().find(|n| n.0 == k.0) { k.1.clone_from(&n.1); } }
    }
    /// What has changed on this sheet since the last change was written down, in the words that would be written.
    pub fn changed(&self, all: &Solids) -> Vec<String> { self.differs(all).into_iter().map(|d| d.1).collect() }

    /// Writes a change down on this sheet: it gets its letter in the title block and at every size that says something else now.
    pub fn note_change(&mut self, all: &Solids, change: &Change) {
        let own: Vec<u32> = self.differs(all).into_iter().filter_map(|d| d.0).collect();
        for q in &mut self.sizes { q.changed = own.contains(&q.id.0).then(|| change.letter.clone()); }
        self.changes.push(change.clone());
        self.title.revision = String::new();
        self.known = self.says(all);
    }
    /// The same with the list of all changes on this sheet. Without words it says what is different by itself.
    pub fn write_change(&mut self, all: &Solids, what: &str, date: &str, by: &str) -> Result<(TableId, bool), Said> {
        let what = if what.trim().is_empty() { self.changed(all).join(", ") } else { what.trim().to_string() };
        if what.is_empty() { return Err(say!("Write what has changed.")); }
        let change = Change { letter: self.next_change(), what, date: date.into(), by: by.into() };
        self.note_change(all, &change);
        Ok(self.list_changes(all))
    }
    /// The list of all changes, where it is not on the sheet yet.
    pub fn list_changes(&mut self, all: &Solids) -> (TableId, bool) {
        let Some(id) = self.tables.iter().find(|t| t.what == Lists::Changes).map(|t| t.id) else { return self.add_table(all, Lists::Changes) };
        self.arrange(all, crate::draw::Arrange::New);
        (id, !self.draw(all).troubles.iter().any(|t| t.table == Some(id)))
    }
}

/// A, B … Z without the letters that look like figures, then AA, AB …
fn letters_of(i: usize) -> String {
    const ABC: &[u8] = b"ABCDEFGHJKLMNPRSTUVWXYZ";
    let one = |i: usize| ABC[i % ABC.len()] as char;
    if i < ABC.len() { one(i).to_string() } else { format!("{}{}", letters_of(i / ABC.len() - 1), one(i)) }
}

/// How much of a box lies in another one.
fn overlap(a: &Rect, b: &Rect) -> f64 { let (w, h) = (a.max.x.min(b.max.x) - a.min.x.max(b.min.x), a.max.y.min(b.max.y) - a.min.y.max(b.min.y)); if w > 0.0 && h > 0.0 { w * h } else { 0.0 } }

/// The best place for something of this size: along the frame where it can, away from the views, and on nothing.
fn seat(w: f64, h: f64, inner: &Rect, taken: &[Rect], views: &[Rect], air: f64, corner: bool) -> (f64, Vec2) {
    let run = |from: f64, to: f64| { let to = to.max(from); let n = ((to - from) / 4.0).ceil().max(1.0) as usize; (0..=n).map(move |i| from + (to - from) * i as f64 / n as f64) };
    let mut best = (f64::INFINITY, inner.min);
    let far: Vec<Rect> = views.iter().map(|v| v.grown(air)).collect();
    for y in run(inner.min.y, inner.max.y - h) { for x in run(inner.min.x, inner.max.x - w) {
        let r = Rect::new(x, y, w, h);
        let hard: f64 = taken.iter().chain(views).map(|k| overlap(k, &r)).sum::<f64>() + (r.max.x - inner.max.x).max(0.0) * h + (r.max.y - inner.max.y).max(0.0) * w;
        let near: f64 = far.iter().map(|k| overlap(k, &r)).sum();
        // the upper right corner is where such lists are looked for
        let (dx, dy) = (inner.max.x - r.max.x, r.min.y - inner.min.y);
        let edge = dx.min(x - inner.min.x).min(dy).min(inner.max.y - r.max.y).max(0.0);
        let c = 10.0 * hard + 0.2 * near + if corner { 0.05 } else { 0.004 } * (dx.max(0.0) + dy) + 0.02 * edge;
        if c < best.0 { best = (c, Vec2::new(x, y)); }
    } }
    best
}

/// How wide the columns of a table are and how its words are broken into rows.
struct Shape { wide: Vec<f64>, rows: Vec<Vec<Vec<String>>>, high: Vec<f64> }

/// Letters in a table, those of its headings, and from one row of words to the next.
const H: f64 = 3.5;
const HEAD: f64 = 2.5;
const NEXT: f64 = 5.0;

impl Shape {
    fn new(m: &Made) -> Self {
        let rows: Vec<Vec<Vec<String>>> = m.rows.iter().map(|r| r.iter().map(|t| broken(t, WIDE)).collect()).collect();
        let wide = (0..m.head.len()).map(|i| rows.iter().flat_map(|r| &r[i]).map(|t| text_width(t, H)).fold(text_width(&m.head[i], HEAD), f64::max).min(WIDE).max(6.0) + 4.0).collect::<Vec<_>>();
        let high = rows.iter().map(|r| ROW + NEXT * (r.iter().map(Vec::len).max().unwrap_or(1).max(1) - 1) as f64).collect();
        let mut out = Self { wide, rows, high };
        // the name of the table needs its room as well
        let more = text_width(&m.name, H) + 4.0 - out.w();
        if more > 0.0 && let Some(w) = out.wide.last_mut() { *w += more; }
        out
    }
    fn w(&self) -> f64 { self.wide.iter().sum() }
    /// From which row to which one every block goes, all about equally high.
    fn blocks(&self, n: usize) -> Vec<(usize, usize)> {
        let all: f64 = self.high.iter().sum();
        let fits = |most: f64| { let (mut out, mut from, mut h) = (vec![], 0, 0.0); for (i, x) in self.high.iter().enumerate() { if i > from && h + x > most + 1e-6 { out.push((from, i)); (from, h) = (i, 0.0); } h += x; } out.push((from, self.high.len())); out };
        let mut most = all / n.max(1) as f64;
        loop { let b = fits(most); if b.len() <= n.max(1) { return b; } most += 0.5 * ROW; }
    }
    fn size(&self, n: usize) -> (f64, f64) {
        let b = self.blocks(n);
        (self.w() * b.len() as f64, 2.0 * ROW + b.iter().map(|(a, z)| self.high[*a..*z].iter().sum::<f64>()).fold(0.0, f64::max))
    }
    fn draw(&self, m: &Made, at: Vec2, n: usize, of: Tag, k: f64, out: &mut Vec<Item>) -> Rect {
        let (w, h) = self.size(n);
        let on = Rect::new(at.x, at.y, w, h);
        let mut p = Pen { out, thin: 0.25 * k };
        let thick = 0.5 * k;
        p.rect(of, &on, thick);
        p.text(of, Vec2::new(at.x + 2.0, at.y + ROW - 1.9), &m.name, H);
        for (b, (from, to)) in self.blocks(n).into_iter().enumerate() {
            let (left, top) = (at.x + b as f64 * self.w(), at.y + ROW);
            let bottom = top + ROW + self.high[from..to].iter().sum::<f64>();
            if b > 0 { p.line(of, Vec2::new(left, top), Vec2::new(left, on.max.y), thick); }
            for y in [top, top + ROW] { p.line(of, Vec2::new(left, y), Vec2::new(left + self.w(), y), thick); }
            let mut x = left;
            for (i, w) in self.wide.iter().enumerate() {
                if i > 0 { p.line(of, Vec2::new(x, top), Vec2::new(x, bottom), p.thin); }
                let put = |t: &str, h: f64| if m.right[i] { x + w - 2.0 - text_width(t, h) } else { x + 2.0 };
                p.text(of, Vec2::new(put(&m.head[i], HEAD), top + 4.7), &m.head[i], HEAD);
                let mut y = top + ROW;
                for r in from..to {
                    for (j, t) in self.rows[r][i].iter().enumerate() { p.text(of, Vec2::new(put(t, H), y + ROW - 1.9 + NEXT * j as f64), t, H); }
                    y += self.high[r];
                }
                x += w;
            }
            let mut y = top + ROW;
            for r in from..to { y += self.high[r]; if (y - on.max.y).abs() > 0.01 { p.line(of, Vec2::new(left, y), Vec2::new(left + self.w(), y), p.thin); } }
        }
        on
    }
}

/// Words in rows that are not wider than this.
fn broken(t: &str, room: f64) -> Vec<String> {
    let mut out = vec![];
    for line in t.split('\n') {
        let mut now = String::new();
        for w in line.split(' ') {
            let with = if now.is_empty() { w.to_string() } else { format!("{now} {w}") };
            if text_width(&with, H) <= room || now.is_empty() { now = with; } else { out.push(std::mem::replace(&mut now, w.to_string())); }
            // a word that is too long by itself is cut
            while text_width(&now, H) > room && now.chars().count() > 1 {
                let mut n = now.chars().count() - 1;
                while n > 1 && text_width(&now.chars().take(n).collect::<String>(), H) > room { n -= 1; }
                let rest = now.chars().skip(n).collect();
                out.push(std::mem::replace(&mut now, rest).chars().take(n).collect());
            }
        }
        out.push(now);
    }
    out
}
