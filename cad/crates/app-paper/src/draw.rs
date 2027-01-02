//! From a sheet and the bodies to what is on the paper.

use ecad_say::{Said, plain, say};
use crate::balloon::{Balloon, RADIUS, balloons};
use crate::drawing::{Dash, Draw, Drawing, Item, Layer, Tag, Text};
use crate::figure::{Figure, Ready, Slab};
use crate::hatch::hatch;
use crate::letters::text_width;
use crate::marks::{CutLine, Mark, Pointer, breaks, centres, cut_line, pointer, threads, torn};
use crate::see::Stays;
use crate::once::{Kind, Of};
use crate::room::{CLASH, Room, Sort, place};
use crate::sheet::{Sheet, SizeId, ViewId, What, scale_name};
use crate::solids::{Lay, Solids};
use crate::space::Look;
use crate::tables::Placed;
use crate::refs::Spot;
use crate::told::hole_of;
use crate::stand::{Fold, Stand, facing, Trouble, around, sane, section_name};
use crate::trace::{Rect, Trace, polar};
use kern_math::Vec2;

/// Where a view stands on a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown { pub view: ViewId, pub look: Look, /** The box around its lines. */ pub on: Rect, fold: Fold, /** The planes of a section that is unfolded: each looks another way, and stands somewhere else. */ parts: Vec<(Look, Vec2, f64, f64, f64)> }
impl Shown {
    /// Where a place of the view is on the paper. A place in space gets into the view by [`Look::at`].
    pub fn paper(&self, p: Vec2) -> Vec2 { self.fold.on(p) }
    /// The other way around.
    pub fn view(&self, q: Vec2) -> Vec2 { self.fold.back(q) }
    pub fn scale(&self) -> f64 { self.fold.scale }
    /// Where one looks from at a place of the paper, and which place that is there. A section along several planes looks at each of them its own way.
    pub fn there(&self, q: Vec2) -> (Look, Vec2) {
        let p = self.view(q);
        self.parts.iter().map(|(l, d, lo, hi, by)| (*l, p - *d * *by, *d, *lo, *hi)).find(|(_, p, d, lo, hi)| (*lo..=*hi).contains(&p.dot(*d))).map_or((self.look, p), |x| (x.0, x.1))
    }
}

/// A size as the part has it now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub size: SizeId,
    /// In millimetres, or in degrees for an angle.
    pub value: f64,
    /// The middle of its text on the paper, and how far that is from where it belongs, as [`crate::Size::at`] tells it.
    pub on: Vec2,
    pub at: Vec2,
    /// There was no free place for it: a line runs through its text, or it stands on something else or outside of the frame.
    pub tight: bool,
}

/// What [`Sheet::arrange`] may move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange { /** Only sizes that have no place yet or that touch something. */ New, /** All that nobody put where they are. */ All }

/// Everything of a sheet that is worked out before it is drawn.
struct Built { stands: Vec<Stand>, marks: Vec<Vec<Mark>>, /** Threads, where something is broken out, and the circle around a detail. */ thin: Vec<Vec<Trace>>, hatches: Vec<Vec<Trace>>, cuts: Vec<(usize, usize, CutLine)>, /** Arrows for views from the side: whose, and in which view. */ pointers: Vec<(usize, usize, Pointer)>, rings: Vec<(ViewId, Vec2, f64, Text)>, numbers: Vec<Balloon>, ready: Vec<Ready>, places: Vec<(Vec2, f64)>, troubles: Vec<Trouble>, frame: Vec<Item>, tables: Vec<(Placed, u32)> }

fn line(of: Tag, layer: Layer, trace: Trace, pen: f64, dash: Dash) -> Item { Item { of, layer, draw: Draw::Line { trace, pen, dash } } }
fn run(l: Vec<Vec2>) -> Trace { if let [a, b] = l[..] { Trace::line(a, b) } else { Trace::Run(l) } }

impl Sheet {
    fn build(&self, all: &Solids, arrange: Option<Arrange>) -> Built {
        let k = self.k();
        let stands = self.stands(all);
        let mut troubles: Vec<Trouble> = stands.iter().filter_map(|s| Some(Trouble { view: Some(s.id), size: None, table: None, why: s.trouble.clone()? })).collect();
        let marks: Vec<Vec<Mark>> = stands.iter().map(|s| if self.views[s.no].marks { centres(all, s) } else { vec![] }).collect();
        let thin: Vec<Vec<Trace>> = stands.iter().map(|s| threads(all, s).into_iter().chain(breaks(s).into_iter().map(run)).chain(torn(all, s)).chain(s.round.map(|(c, r)| Trace::circle(s.fold.on(c), r * s.scale()))).chain(crate::marks::creases(all, s)).collect()).collect();
        let hatches: Vec<Vec<Trace>> = stands.iter().map(|s| {
            // the same body has the same lines in every section, and steps of one section are half a row apart
            let cut: Vec<u32> = { let mut l: Vec<u32> = s.flat.cuts.iter().map(|c| c.body).collect(); l.dedup(); l };
            let on = s.field();
            s.flat.cuts.iter().flat_map(|c| {
                let step = s.plan.as_ref().and_then(|p| c.part.and_then(|(_, from, _)| p.runs.iter().position(|r| r.from == from))).unwrap_or(0);
                let no = cut.iter().position(|b| *b == c.body).unwrap_or(0);
                hatch(c, no, step, s.scale(), 0.5 * self.pen, &on).into_iter().flat_map(|(a, b)| s.lay(&Trace::line(a, b))).collect::<Vec<_>>()
            }).collect()
        }).collect();
        let mut cuts = vec![];
        for (i, s) in stands.iter().enumerate() {
            if let Some(p) = &s.plan && let Some(j) = stands.iter().position(|o| o.id == p.of) && let Some(c) = cut_line(&stands[j], p, k) { cuts.push((i, j, c)); }
        }
        let mut pointers: Vec<(usize, usize, Pointer)> = vec![];
        for (i, s) in stands.iter().enumerate() {
            let What::Beside { of, from, onto } = &self.views[s.no].what else { continue };
            if !self.views[s.no].pointed() { continue; }
            let Some(j) = stands.iter().position(|o| o.id == *of) else { continue };
            let p = &stands[j];
            let own = all.at(p.lay);
            let d = onto.as_ref().and_then(|r| facing(own, r)).map(|n| p.look.at(n)).unwrap_or(*from).normalized().unwrap_or(Vec2::new(1.0, 0.0));
            // the line the face is seen as, or the mouth of a hole
            let at = onto.as_ref().and_then(|r| own.find(r)).and_then(|f| match own.spot_of(&p.look, f) { Ok(Spot::Line { a, b }) if (b - a).normalized().is_some_and(|e| e.dot(d).abs() < 1e-6) => Some((a, b)), Ok(_) => hole_of(own, f).map(|(b, h)| { let h = &own.features(b).holes[h]; let (c, r) = (p.look.at(h.o), h.steps.iter().map(|s| 0.5 * s.d.max(s.e)).fold(0.0, f64::max)); (c - d.perp() * r, c + d.perp() * r) }), _ => None });
            if let Some(c) = pointer(p, p.fold.dir(d), at.map(|(a, b)| (p.fold.on(a), p.fold.on(b))), k) { pointers.push((i, j, c)); }
        }
        let lines: Vec<Vec<Mark>> = marks.iter().enumerate().map(|(i, m)| m.iter().cloned().chain(cuts.iter().filter(|c| c.1 == i).flat_map(|c| c.2.whole())).collect()).collect();
        let (ready, lost) = self.readies(all, &stands, &lines);
        troubles.extend(lost);
        let values: Vec<(SizeId, f64)> = ready.iter().map(|r| (r.id, r.value)).collect();
        if self.parts && self.list == 0 {
            let (n, fits) = (Self::rows(all).len(), self.list_room());
            if n > fits { troubles.push(Trouble { view: None, size: None, table: None, why: say!("The parts list is too long for this sheet: {n} part has no row. Put it on a sheet of its own.|The parts list is too long for this sheet: {n} parts have no row. Put it on a sheet of its own.", n = n - fits) }); }
        }
        let mut frame = vec![];
        let mut keep = self.frame(all, &values, &mut frame);
        let tables = self.lay_tables(all, &stands, &keep, arrange, &mut troubles);
        keep.extend(tables.iter().map(|t| t.on));
        self.middles(&keep, &mut frame);
        frame.extend(tables.iter().flat_map(|t| t.items.iter().cloned()));

        // what is on the paper already
        let mut room = Room::new(self.size(), self.inner().grown(-2.0), keep, k);
        for (i, s) in stands.iter().enumerate() {
            for l in &s.flat.lines { if l.kind == Kind::Thin && !self.views[s.no].smooth { continue; } let sort = if l.kind == Kind::Thin { Sort::Soft } else { Sort::Hard }; for t in s.lay(&l.trace) { for w in t.points(0.1).windows(2) { room.line(w[0], w[1], sort); } } }
            for t in &hatches[i] { let [a, b] = t.ends(); room.line(a, b, Sort::Fill); }
            for t in marks[i].iter().map(|m| &m.trace).chain(&thin[i]) { for w in t.points(0.1).windows(2) { room.line(w[0], w[1], Sort::Soft); } }
            for t in self.names(s) { room.word(slab(&t)); }
            if let Some((c, r)) = self.ring(&stands, s) { for w in Trace::circle(c, r).points(0.1).windows(2) { room.line(w[0], w[1], Sort::Mark); } }
        }
        for (_, _, c) in &cuts {
            for (a, b) in c.thick.iter().chain(&c.arrows) { room.line(*a, *b, Sort::Mark); }
            for (a, b) in &c.thin { room.line(*a, *b, Sort::Soft); }
        }
        room.close();
        // the letter of a detail stands beside its ring
        let mut rings = vec![];
        for s in &stands { if let Some((c, r)) = self.ring(&stands, s) {
            let (name, h) = (self.views[s.no].name.clone(), 10.0 * self.pen);
            // around the ring at the corners first, then between them, and further away only where nothing closer is free
            const TURNS: [f64; 24] = [-3.0, 3.0, -9.0, 9.0, 0.0, 12.0, -6.0, 6.0, -1.0, 1.0, -2.0, 2.0, -4.0, 4.0, -5.0, 5.0, -7.0, 7.0, -8.0, 8.0, -10.0, 10.0, -11.0, 11.0];
            let at = |i: usize| { let d = polar(1.0, TURNS[i % 24] * std::f64::consts::PI / 12.0); let l = self.letter_box(&name, Vec2::ZERO); c + d * (r + (0.4 + 3.0 * (i / 24) as f64) * k) + Vec2::new(d.x * l.w, d.y * l.h) };
            let cost = |i: usize| { let p = at(i); room.letter(&self.letter_box(&name, p)) + if room.over(p) { 6.0 } else { 0.0 } + 0.05 * (i % 24) as f64 + 1.3 * (i / 24) as f64 };
            let i = (0..120).map(|i| (cost(i), i)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1);
            room.word(self.letter_box(&name, at(i)));
            rings.push((s.id, c, r, Text::new(at(i) + Vec2::new(-0.5 * text_width(&name, h), 0.5 * h), name, h)));
        } }
        // the letters of a section stand by its arrows, both in the same place at their end if that is free, and sizes keep away from them
        for (i, _, c) in &mut cuts {
            let name = &self.views[stands[*i].no].name;
            let bad = |p: Vec2| room.letter(&self.letter_box(name, p));
            let score: Vec<[f64; 2]> = c.letters[0].iter().zip(&c.letters[1]).map(|(a, b)| [bad(*a), bad(*b)]).collect();
            c.at = match score.iter().position(|s| s[0] + s[1] == 0.0) { Some(i) => [i; 2], None => [0, 1].map(|e| (0..score.len()).min_by(|a, b| score[*a][e].total_cmp(&score[*b][e])).unwrap_or(0)) };
            for (l, i) in c.letters.iter().zip(c.at) { if let Some(p) = l.get(i) { let b = self.letter_box(name, *p); room.word(b);
                // sizes stay a little further away where they can
                let (x, y) = (b.w + 1.2 * k, b.h + 1.2 * k);
                let c = [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| b.c + Vec2::new(x, y));
                for i in 0..4 { room.line(c[i], c[(i + 1) % 4], Sort::Soft); }
            } }
        }
        for (i, _, c) in &mut pointers {
            let name = &self.views[stands[*i].no].name;
            let bad = |i: usize| { let (a, b) = c.ways[i]; room.letter(&self.letter_box(name, c.letters[i])) + room.touches(a, b) + 0.2 * i as f64 };
            c.at = (0..c.ways.len()).map(|i| (bad(i), i)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1);
            let (a, b) = c.ways[c.at];
            room.line(a, b, Sort::Mark);
            room.word(self.letter_box(name, c.letters[c.at]));
        }
        frame.extend(self.zero_signs(&tables, &mut room));
        let mut numbers = vec![];
        // every part has its number once, in a section if one shows it
        let mut told: Vec<usize> = vec![];
        let mut with: Vec<&Stand> = stands.iter().filter(|s| self.views[s.no].numbers).collect();
        with.sort_by_key(|s| s.plan.is_none());
        for s in with {
            let spots: Vec<(usize, Vec2)> = self.spots_of(all, s).into_iter().filter(|p| !told.contains(&p.0)).collect();
            told.extend(spots.iter().map(|p| p.0));
            let l = balloons(spots, &s.on, k, &room);
            for b in &l { let (p, q) = b.line(k); room.line(p, q, Sort::Mark); room.word(b.slab(k)); }
            numbers.extend(l);
        }
        let on: Vec<Rect> = ready.iter().map(|r| stands.iter().find(|s| s.id == r.view).map_or(Rect::EMPTY, |s| s.on)).collect();
        let sizes: Vec<_> = ready.iter().map(|r| self.get(r.id)).collect();
        let old: Vec<Option<Vec2>> = sizes.iter().map(|q| q.and_then(|q| q.at)).collect();
        // while something is drawn, what has a place keeps it; only when things are put in order may it move
        let fixed: Vec<bool> = sizes.iter().map(|q| q.is_some_and(|q| q.at.is_some() && (q.held || arrange.is_none()))).collect();
        let mut places = if arrange == Some(Arrange::New) {
            let still: Vec<bool> = sizes.iter().map(|q| q.is_some_and(|q| q.at.is_some())).collect();
            let first = place(&room, &ready, &on, &still, &old);
            let free: Vec<bool> = first.iter().zip(&fixed).map(|(p, f)| *f || p.1 < CLASH).collect();
            let now: Vec<Option<Vec2>> = first.iter().map(|p| Some(p.0)).collect();
            if free.iter().all(|f| *f) { first } else { place(&room, &ready, &on, &free, &now) }
        } else { place(&room, &ready, &on, &fixed, &if arrange == Some(Arrange::All) { sizes.iter().map(|q| q.and_then(|q| q.at.filter(|_| q.held))).collect() } else { old }) };
        for (p, r) in places.iter_mut().zip(&ready) { if !p.0.is_finite() { p.0 = r.seats(&Rect::EMPTY, false).first().copied().unwrap_or_default(); } }
        if tables.iter().any(|t| t.named()) {
            for (r, p) in ready.iter().zip(&places) { let f = r.figure(p.0); for s in &f.slabs { room.word(*s); } for (a, b) in f.ways() { room.line(a, b, Sort::Mark); } }
            frame.extend(self.hole_names(&tables, &mut room));
        }
        Built { stands, marks, thin, hatches, cuts, pointers, rings, numbers, ready, places, troubles, frame, tables: tables.into_iter().map(|t| (Placed { table: t.id, on: t.on }, t.across)).collect() }
    }

    /// The sheet as it is printed.
    pub fn draw(&self, all: &Solids) -> Drawing {
        let b = self.build(all, None);
        let (pen, thin, k) = (self.pen, 0.5 * self.pen, self.k());
        let size = self.size();
        let mut out = Drawing { w: size.x, h: size.y, name: [&self.title.number, &self.title.title].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "), coats: self.rules.as_ref().map_or(vec![], |r| r.coats.clone()), ..Drawing::default() };
        let items = &mut out.items;
        let figures: Vec<Figure> = b.ready.iter().zip(&b.places).map(|(r, p)| r.figure(p.0)).collect();
        for (i, s) in b.stands.iter().enumerate() {
            let v = &self.views[s.no];
            let own = Tag::View(s.id);
            if v.shade && s.plan.is_none() && s.round.is_none() && !s.clipped() && !v.only && s.fold.x.is_empty() && s.fold.y.is_empty() {
                for t in crate::shade::paints(all.at(s.lay), &s.look, 0.02 / s.scale()) {
                    let c = [(150.0, 246.0), (157.0, 248.0), (168.0, 251.0)].map(|(a, z): (f64, f64)| (a + (z - a) * t.light).round() as u8);
                    items.push(Item { of: own, layer: Layer::Shade, draw: Draw::Fill { edge: t.edge.into_iter().map(|p| s.fold.on(p)).collect(), color: c } });
                }
            }
            // hatching is left out around words
            let words: Vec<Slab> = figures.iter().zip(&b.ready).filter(|(_, r)| r.view == s.id).flat_map(|(f, _)| f.slabs.iter().copied()).collect();
            for t in &b.hatches[i] { let [p, q] = t.ends(); for (p, q) in Slab::around(&words, p, q) { items.push(line(own, Layer::Hatch, Trace::line(p, q), thin, Dash::None)); } }
            for l in &s.flat.lines {
                let (layer, w, dash) = match l.kind { Kind::Visible => (Layer::Visible, pen, Dash::None), Kind::Hidden => (Layer::Hidden, thin, Dash::Hidden), Kind::Thin if v.smooth => (Layer::Thin, thin, Dash::None), Kind::Thin => continue };
                let of = Tag::Line { view: s.id, of: l.of.first().copied().unwrap_or(Of::Outline { body: 0, face: 0 }) };
                for t in s.lay(&l.trace) { items.push(line(of, layer, if l.kind == Kind::Thin { short_of(t, k) } else { t }, w, dash)); }
            }
            for t in &b.thin[i] { items.push(line(own, Layer::Thin, t.clone(), thin, Dash::None)); }
            for m in &b.marks[i] { items.push(line(own, Layer::Centre, m.trace.clone(), thin, m.dash)); }
            for t in self.names(s) { items.push(Item { of: own, layer: Layer::Sizes, draw: Draw::Text(t) }); }
        }
        for (id, c, r, t) in &b.rings {
            items.push(line(Tag::From(*id), Layer::Sizes, Trace::circle(*c, *r), thin, Dash::None));
            items.push(Item { of: Tag::From(*id), layer: Layer::Sizes, draw: Draw::Text(t.clone()) });
        }
        for (i, _, c) in &b.cuts { self.cutting(items, b.stands[*i].id, &self.views[b.stands[*i].no].name, c); }
        for (i, _, c) in &b.pointers {
            let (of, name, h) = (Tag::From(b.stands[*i].id), self.views[b.stands[*i].no].name.clone(), 10.0 * pen);
            let ((from, tip), p) = (c.ways[c.at], c.letters[c.at]);
            items.push(line(of, Layer::Sizes, Trace::line(from, tip), thin, Dash::None));
            items.push(Item { of, layer: Layer::Sizes, draw: head(tip, (tip - from).normalized().unwrap_or_default(), 1.25 * k) });
            items.push(Item { of, layer: Layer::Sizes, draw: Draw::Text(Text::new(Vec2::new(p.x - 0.5 * text_width(&name, h), p.y + 0.5 * h), name, h)) });
        }
        for n in &b.numbers {
            let (of, name, h) = (Tag::Part(n.no as u32), (n.no + 1).to_string(), 10.0 * pen);
            let (p, q) = n.line(k);
            items.push(line(of, Layer::Sizes, Trace::circle(n.at, RADIUS * k), thin, Dash::None));
            items.push(line(of, Layer::Sizes, Trace::line(p, q), thin, Dash::None));
            items.push(Item { of, layer: Layer::Sizes, draw: dot(q, k) });
            items.push(Item { of, layer: Layer::Sizes, draw: Draw::Text(Text::new(Vec2::new(n.at.x - 0.5 * text_width(&name, h), n.at.y + 0.5 * h), name, h)) });
        }
        for (r, f) in b.ready.iter().zip(figures) { paint(items, r.id, f, thin, k); }
        items.extend(b.frame);
        items.retain(|i| i.is_finite());
        // what reaches far beyond the paper ends there
        let far = around(size);
        let mut more = vec![];
        items.retain(|i| {
            let Draw::Line { trace, pen, dash } = &i.draw else { return true };
            let b = trace.bounds();
            if far.has(b.min) && far.has(b.max) { return true; }
            let dash = if let Dash::Chain(_) = dash { Dash::Chain(1) } else { *dash };
            more.extend(trace.inside(&far).into_iter().map(|t| line(i.of, i.layer, t, *pen, dash)));
            false
        });
        items.extend(more);
        out.sizes = b.ready.iter().zip(&b.places).map(|(r, p)| Measured { size: r.id, value: r.value, on: r.anchor() + p.0, at: p.0, tight: p.1 >= CLASH }).collect();
        out.views = b.stands.into_iter().map(|s| Shown { view: s.id, look: s.look, on: s.on, parts: s.parts.iter().filter_map(|p| p.strip.map(|(d, lo, hi)| (p.look, d, lo, hi, p.shift))).collect(), fold: s.fold }).collect();
        out.tables = b.tables.into_iter().map(|t| t.0).collect();
        out.troubles = b.troubles;
        out
    }

    /// Gives every size a place where it is in nobody's way. Sizes that were moved by hand stay.
    pub fn arrange(&mut self, all: &Solids, what: Arrange) {
        let b = self.build(all, Some(what));
        for (r, p) in b.ready.iter().zip(&b.places) { if let Some(q) = self.get_mut(r.id) && !q.held { q.at = Some(p.0); } }
        for (p, n) in &b.tables { if let Some(t) = self.table_mut(p.table) && !t.held { (t.at, t.across) = (Some(p.on.min), *n); } }
    }

    /// Puts the text of a size at a place of the paper. It stays there, seen from what it is taken from, until [`Sheet::free_size`].
    pub fn move_size(&mut self, all: &Solids, id: SizeId, to: Vec2) -> Result<(), Said> {
        let Some(q) = self.get(id) else { return Err(say!("This size is gone.")) };
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == q.view).ok_or(say!("The view of this size is gone."))?;
        let marks = if self.views[s.no].marks { centres(all, s) } else { vec![] };
        let r = self.ready(all, s, &marks, q)?;
        let at = r.drop(to - r.anchor());
        if let Some(q) = self.get_mut(id) && at.is_finite() { (q.at, q.held) = (Some(at), true); }
        Ok(())
    }
    /// Lets the sheet find a place for a size again.
    pub fn free_size(&mut self, id: SizeId) { if let Some(q) = self.get_mut(id) { (q.at, q.held) = (None, false); } }

    /// Moves a view so that its middle comes to a place. One that is in line with another view only moves along that line and stays on
    /// its side; what is made from it moves with it.
    pub fn move_view(&mut self, id: ViewId, to: Vec2) {
        let Some(v) = self.view(id) else { return };
        if !to.is_finite() { return; }
        let (mut to, old) = (to, v.at);
        if let What::Beside { of, from, .. } | What::Section { of, from, .. } = &v.what && !v.loose && let Some(p) = self.view(*of) {
            let d = from.normalized().unwrap_or(Vec2::new(1.0, 0.0));
            let d = Vec2::new(d.x, -d.y) * if self.third { 1.0 } else { -1.0 };
            to = p.at + d * (to - p.at).dot(d).max(5.0);
        }
        let kids = self.kids(id);
        for v in &mut self.views { if v.id == id { v.at = to; } else if kids.contains(&v.id) && !matches!(v.what, What::Detail { .. }) { v.at = v.at + (to - old); } }
    }

    /// After the part has changed: remembers where everything is now, and tells what is gone.
    pub fn follow(&mut self, all: &Solids) -> Vec<Trouble> {
        let lay: Vec<Lay> = self.views.iter().map(|v| self.lay(v.id)).collect();
        // what looks straight onto something looks from where that is now
        for s in self.stands(all) {
            let What::Beside { of, onto: Some(r), .. } = &self.views[s.no].what else { continue };
            let Some(d) = self.stands_look(all, *of).zip(facing(all.at(s.lay), r)).filter(|(l, n)| n.dot(l.to).abs() < 1e-6).and_then(|(l, n)| l.at(n).normalized()) else { continue };
            if let What::Beside { from, .. } = &mut self.views[s.no].what && from.normalized().is_none_or(|f| f.dist(d) > 1e-12) { *from = d; }
        }
        for (v, lay) in self.views.iter_mut().zip(lay) {
            let all = all.at(lay);
            match &mut v.what {
                What::Section { cut, .. } => { for p in &mut cut.way { all.follow(p); } for p in &mut cut.through { all.follow(&mut p.at); if let Some(u) = &mut p.until { all.follow(u); } } }
                What::Beside { onto: Some(r), .. } => { all.follow(r); }
                What::Detail { at, .. } => { all.follow(at); }
                _ => {}
            }
        }
        let lay: Vec<Lay> = self.sizes.iter().map(|s| self.lay(s.view)).collect();
        for (s, lay) in self.sizes.iter_mut().zip(lay) { for r in s.what.refs_mut() { all.at(lay).follow(r); } }
        let lay: Vec<Lay> = self.tables.iter().map(|t| t.what.view().map_or(Lay::Whole, |v| self.lay(v))).collect();
        for (t, lay) in self.tables.iter_mut().zip(lay) { if let crate::tables::Lists::Holes { zero, .. } = &mut t.what { for r in zero { all.at(lay).follow(r); } } }
        self.troubles(all)
    }

    /// What stands above a view.
    pub(crate) fn names(&self, s: &Stand) -> Vec<Text> {
        let v = &self.views[s.no];
        let own = (s.scale() / sane(self.scale) - 1.0).abs() > 1e-9;
        let mut name = match v.what { What::Section { .. } => section_name(&v.name), _ => v.name.clone() };
        // two planes show it by themselves, more of them say so
        if s.parts.len() > 2 && matches!(v.what, What::Section { .. }) { name = plain!("{name}, unfolded"); }
        // turned on the sheet: the way it was turned, and how far
        if s.turn != 0.0 && matches!(v.what, What::Beside { .. }) { name = format!("{}{} {}°", if name.is_empty() { String::new() } else { format!("{name} ") }, if s.turn > 0.0 { "↶" } else { "↷" }, crate::words::num(s.turn.abs().to_degrees(), 1)); }
        // whoever cuts the sheet has to know how thick it is
        if v.flat && let Some(t) = s.thick && !name.is_empty() { name = plain!("{name}, {} {} thick", self.style().told(t), self.unit.name()); }
        let k = self.k();
        // the name stands above, and a scale without a name below
        let (t, h, low) = match (name.is_empty(), own) { (true, false) => return vec![], (true, true) => (format!("({})", scale_name(s.scale())), self.letters(), true), (false, false) => (name, 10.0 * self.pen, false), (false, true) => (format!("{name} ({})", scale_name(s.scale())), 10.0 * self.pen, false) };
        vec![Text::new(Vec2::new(s.on.mid().x - 0.5 * text_width(&t, h), if low { s.on.max.y + 6.0 * k + h } else { s.on.min.y - 9.0 * k }), t, h)]
    }

    /// The ring around what a detail shows, in the view it is taken from.
    fn ring(&self, stands: &[Stand], s: &Stand) -> Option<(Vec2, f64)> {
        let (c, r) = s.round?;
        let p = stands.iter().find(|o| Some(o.id) == self.views[s.no].what.of())?;
        Some((p.fold.on(c), r * p.scale()))
    }

    /// The box around the letter of a section, with some air.
    fn letter_box(&self, name: &str, p: Vec2) -> Slab { let (k, h) = (self.k(), 10.0 * self.pen); Slab { c: p, w: 0.5 * text_width(name, h) + 0.8 * k, h: 0.5 * h + 0.8 * k, turn: 0.0 } }

    /// The line of a section, with its arrows and letters.
    fn cutting(&self, items: &mut Vec<Item>, id: ViewId, name: &str, c: &CutLine) {
        let (of, k, h) = (Tag::From(id), self.k(), 10.0 * self.pen);
        for (a, b) in &c.thin { items.push(line(of, Layer::Centre, Trace::line(*a, *b), 0.5 * self.pen, Dash::Chain(1))); }
        for (a, b) in &c.thick { items.push(line(of, Layer::Sizes, Trace::line(*a, *b), 1.4 * self.pen, Dash::None)); }
        let w = text_width(name, h);
        for (e, (from, tip)) in c.arrows.iter().enumerate() {
            items.push(line(of, Layer::Sizes, Trace::line(*from, *tip), 0.5 * self.pen, Dash::None));
            items.push(Item { of, layer: Layer::Sizes, draw: head(*tip, (*tip - *from).normalized().unwrap_or_default(), 1.25 * k) });
            if let Some(p) = c.letters[e].get(c.at[e]) { items.push(Item { of, layer: Layer::Sizes, draw: Draw::Text(Text::new(Vec2::new(p.x - 0.5 * w, p.y + 0.5 * h), name, h)) }); }
        }
    }

    /// The parts a section runs through, by their place in the list: their name, and whether they are left whole there.
    pub fn cut_parts(&self, all: &Solids, id: ViewId) -> Vec<(usize, String, bool)> {
        let stands = self.stands(all);
        let Some(s) = stands.iter().find(|s| s.id == id) else { return vec![] };
        Self::rows(all).iter().enumerate().filter_map(|(no, (part, _))| {
            let own = |b: usize| all.all.get(b).is_some_and(|x| x.part == *part);
            let whole = s.flat.stays.iter().enumerate().any(|(b, s)| own(b) && *s == Stays::Whole);
            (whole || s.flat.cuts.iter().any(|c| own(c.body as usize))).then(|| (no, all.all.iter().find(|x| x.part == *part).map(|x| x.name.clone()).unwrap_or_default(), whole))
        }).collect()
    }
    /// Cuts all copies of a part in a section, or leaves them whole.
    pub fn leave_whole(&mut self, all: &Solids, id: ViewId, no: usize, whole: bool) {
        let look = self.stands(all).iter().find(|s| s.id == id).map(|s| s.look);
        let (Some(look), Some((part, _)), Some(v)) = (look, Self::rows(all).get(no).copied(), self.view_mut(id)) else { return };
        for s in all.all.iter().filter(|s| s.part == part) { v.turned.retain(|b| *b != s.id); if s.stays(&look) != whole { v.turned.push(s.id); } }
    }

    /// Where one sees every part in a view, with its number: in its hatching, else in the middle of something that looks at the eye.
    pub(crate) fn spots_of(&self, all: &Solids, s: &Stand) -> Vec<(usize, Vec2)> {
        let all = all.at(s.lay);
        let front = if s.plan.is_none() { all.fronts(&s.look) } else { Default::default() };
        Self::rows(all).iter().enumerate().filter_map(|(no, (part, _))| {
            let own = |b: u32| all.all.get(b as usize).is_some_and(|x| x.part == *part);
            let cut = s.flat.cuts.iter().filter(|c| own(c.body)).flat_map(|c| hatch(c, 0, 0, s.scale(), 0.25, &s.field())).max_by(|a, b| a.0.dist(a.1).total_cmp(&b.0.dist(b.1))).map(|(a, b)| (a + b) * 0.5);
            // not a line that it shares with another part, as that points at both
            let seen = || s.flat.lines.iter().filter(|i| i.kind == Kind::Visible && !i.of.is_empty() && i.of.iter().all(|o| own(match *o { Of::Edge { body, .. } | Of::Outline { body, .. } | Of::Cut { body, .. } => body }))).max_by(|a, b| a.trace.len().total_cmp(&b.trace.len())).map(|i| i.trace.at(0.5));
            // of what stays whole in a section, the middle of the one that shows most
            let long = |b: usize| s.flat.lines.iter().filter(|i| i.kind == Kind::Visible && i.of.iter().any(|o| matches!(*o, Of::Edge { body, .. } | Of::Outline { body, .. } if body as usize == b))).map(|i| i.trace.len()).sum::<f64>();
            let whole = || all.all.iter().enumerate().filter(|(b, x)| x.part == *part && s.flat.stays.get(*b).is_some_and(|s| *s != Stays::Cut)).map(|(b, x)| (long(b), x)).filter(|x| x.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| s.look.at(x.1.bounds.center()));
            let p = cut.or_else(whole).or_else(|| front.iter().find(|f| f.0 == *part).map(|f| f.1)).or_else(seen)?;
            Some((no, s.fold.on(p)))
        }).collect()
    }
}

/// Thin lines tell of a border that is not one, so they end a little before the others.
fn short_of(t: Trace, k: f64) -> Trace {
    let l = t.len();
    if t.is_closed() || !(l > 8.0 * k) { return t; }
    let cut = 1.0 * k / l;
    t.part(cut, 1.0 - cut)
}

/// The box around a text.
pub(crate) fn slab(t: &Text) -> Slab { let r = Rect::of(t.frame()); Slab { c: r.mid(), w: 0.5 * r.w() + 1.0, h: 0.5 * r.h() + 1.0, turn: 0.0 } }

/// An arrow with its tip at a place.
pub(crate) fn head(tip: Vec2, d: Vec2, k: f64) -> Draw { let (l, w) = (d * (3.0 * k), d.perp() * (0.55 * k)); Draw::Fill { edge: vec![tip, tip - l + w, tip - l - w], color: [0; 3] } }

/// The dot at the end of a line on a face.
fn dot(p: Vec2, k: f64) -> Draw { Draw::Fill { edge: Trace::circle(p, 0.7 * k).points(0.05), color: [0; 3] } }

fn paint(items: &mut Vec<Item>, id: SizeId, f: Figure, pen: f64, k: f64) {
    let of = Tag::Size(id);
    let mut put = |draw: Draw| items.push(Item { of, layer: Layer::Sizes, draw });
    for (a, b) in f.lines { put(Draw::Line { trace: Trace::line(a, b), pen, dash: Dash::None }); }
    for t in f.arcs { put(Draw::Line { trace: t, pen, dash: Dash::None }); }
    for l in f.frames { put(Draw::Line { trace: run(l), pen, dash: Dash::None }); }
    for (t, d) in f.arrows { put(head(t, d, k)); }
    for e in f.fills { put(Draw::Fill { edge: e, color: [0; 3] }); }
    for p in f.dots { put(dot(p, k)); }
    for t in f.words { put(Draw::Text(t)); }
}
