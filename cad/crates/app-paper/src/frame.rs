//! The frame of a sheet, its title block, the list of parts and the table of fits.

use ecad_say::word;
use crate::drawing::{Dash, Draw, Item, Layer, Tag, Text};
use crate::fits::General;
use crate::letters::text_width;
use crate::sheet::{Sheet, SizeId, scale_name};
use crate::size::{Measure, Size, Tolerance};
use crate::units::Unit;
use crate::words::num;
use crate::solids::Solids;
use crate::trace::{Rect, Trace};
use kern_math::Vec2;

/// A field of the title block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cell { Title, Number, Revision, Material, Mass, Scale, By, Date, Tolerances, Surfaces, Edges, Page, Angle }

const W: f64 = 180.0;
const H: f64 = 43.0;
/// How high a row of a table is.
pub(crate) const ROW: f64 = 7.0;

impl crate::sheet::Title {
    /// What was written into a field, if one can write into it.
    pub fn field_mut(&mut self, c: Cell) -> Option<&mut String> { Some(match c { Cell::Title => &mut self.title, Cell::Number => &mut self.number, Cell::Revision => &mut self.revision, Cell::Material => &mut self.material, Cell::Mass => &mut self.mass, Cell::By => &mut self.by, Cell::Date => &mut self.date, Cell::Tolerances => &mut self.tolerances, Cell::Surfaces => &mut self.surfaces, Cell::Edges => &mut self.edges, Cell::Scale | Cell::Page | Cell::Angle => return None }) }
}

impl Cell {
    pub const ALL: [Cell; 13] = [Cell::Title, Cell::Number, Cell::Revision, Cell::Material, Cell::Mass, Cell::Scale, Cell::By, Cell::Date, Cell::Tolerances, Cell::Surfaces, Cell::Edges, Cell::Page, Cell::Angle];
    /// Where it lies in the block, and how high its letters are.
    fn place(self) -> (f64, f64, f64, f64, f64) {
        match self {
            Cell::Title => (0.0, 0.0, 104.0, 17.0, 7.0), Cell::Number => (104.0, 0.0, 50.0, 17.0, 5.0), Cell::Revision => (154.0, 0.0, 26.0, 17.0, 5.0),
            Cell::Material => (0.0, 17.0, 52.0, 12.0, 3.5), Cell::Mass => (52.0, 17.0, 26.0, 12.0, 3.5), Cell::Scale => (78.0, 17.0, 26.0, 12.0, 3.5), Cell::By => (104.0, 17.0, 39.0, 12.0, 3.5), Cell::Date => (143.0, 17.0, 37.0, 12.0, 3.5),
            Cell::Tolerances => (0.0, 29.0, 52.0, 14.0, 3.5), Cell::Surfaces => (52.0, 29.0, 26.0, 14.0, 3.5), Cell::Edges => (78.0, 29.0, 26.0, 14.0, 3.5), Cell::Page => (104.0, 29.0, 39.0, 14.0, 3.5), Cell::Angle => (143.0, 29.0, 37.0, 14.0, 3.5),
        }
    }
    /// What stands small above it.
    pub fn label(self, third: bool) -> &'static str {
        match self {
            Cell::Title => word!("Title"), Cell::Number => word!("Drawing number"), Cell::Revision => word!("Revision"), Cell::Material => word!("Material"), Cell::Mass => word!("Mass"), Cell::Scale => word!("Scale"), Cell::By => word!("Drawn by"), Cell::Date => word!("Date"),
            Cell::Tolerances => word!("General tolerances"), Cell::Surfaces => word!("Other surfaces"), Cell::Edges => word!("Other edges"), Cell::Page => word!("Sheet"), Cell::Angle => if third { word!("Third angle") } else { word!("First angle") },
        }
    }
}

/// Collects what belongs to the frame.
pub(crate) struct Pen<'a> { pub out: &'a mut Vec<Item>, pub thin: f64 }
impl Pen<'_> {
    pub(crate) fn line(&mut self, of: Tag, a: Vec2, b: Vec2, pen: f64) { self.out.push(Item { of, layer: Layer::Frame, draw: Draw::Line { trace: Trace::line(a, b), pen, dash: Dash::None } }); }
    pub(crate) fn rect(&mut self, of: Tag, r: &Rect, pen: f64) { let p = [r.min, Vec2::new(r.max.x, r.min.y), r.max, Vec2::new(r.min.x, r.max.y)]; for i in 0..4 { self.line(of, p[i], p[(i + 1) % 4], pen); } }
    pub(crate) fn text(&mut self, of: Tag, at: Vec2, t: &str, h: f64) { if !t.is_empty() { self.out.push(Item { of, layer: Layer::Frame, draw: Draw::Text(Text::new(at, t, h)) }); } }
    /// Letters that become smaller when there is not enough room.
    pub(crate) fn fitted(&mut self, of: Tag, at: Vec2, t: &str, h: f64, room: f64) { let w = text_width(t, h); self.text(of, at, t, if w > room { h * room / w } else { h }); }
}

impl Sheet {
    /// Inside of the frame.
    pub(crate) fn inner(&self) -> Rect { if let Some(p) = self.page() { return p.inner; } let s = self.size(); Rect::new(20.0, 10.0, s.x - 30.0, s.y - 20.0) }
    /// The title block: in the lower right corner, unless somebody drew the frame.
    pub(crate) fn block(&self) -> Rect { if let Some(b) = self.own_block() { return b; } let (r, h) = (self.inner(), H + self.extra()); Rect::new(r.max.x - W, r.max.y - h, W, h) }
    /// What stands on the sheet before anything is drawn on it.
    pub(crate) fn blocks(&self) -> Vec<Rect> { self.page().map_or_else(|| vec![self.block()], |p| p.keep.clone()) }
    /// The title block with the width that the tables above it have.
    fn below(&self) -> Rect { let b = self.block(); Rect::new(b.max.x - W, b.min.y, W, b.h()) }
    /// Where a field of the title block lies on the paper, for somebody who wants to write in it.
    pub fn cell_box(&self, c: Cell) -> Rect { let (x, y, w, h, _) = c.place(); let b = self.block(); Rect::new(b.min.x + x, b.max.y - H + y, w, h) }

    /// What stands in a field: what was written there, else what the part and the sheet say.
    pub fn cell(&self, c: Cell, all: &Solids) -> String {
        let t = &self.title;
        let own = |s: &str, more: &dyn Fn() -> String| if s.is_empty() { more() } else { s.to_string() };
        match c {
            Cell::Title => own(&t.title, &|| match &all.all[..] { _ if !all.name.is_empty() => all.name.clone(), [one] => one.name.clone(), _ => String::new() }),
            Cell::Number => t.number.clone(),
            Cell::Revision => own(&t.revision, &|| self.changes.last().map_or(String::new(), |c| c.letter.clone())),
            Cell::Material => own(&t.material, &|| match all.all.first() { Some(f) if all.all.iter().all(|s| s.material == f.material) => f.material.clone(), Some(_) => "See list of parts".into(), None => String::new() }),
            Cell::Mass => own(&t.mass, &|| { let m: Option<f64> = all.all.iter().map(|s| s.mass).sum(); m.filter(|m| *m > 0.0).map_or(String::new(), |m| self.style().mass(m)) }),
            Cell::Scale if self.list > 0 => String::new(),
            Cell::Scale => {
                let own = crate::stand::sane(self.scale);
                let mut more: Vec<f64> = self.views.iter().map(|v| self.scale_of(v.id)).filter(|s| (s / own - 1.0).abs() > 1e-9).collect();
                more.sort_by(|a, b| b.total_cmp(a));
                more.dedup();
                let small: Vec<String> = more.iter().map(|s| scale_name(*s)).collect();
                if small.is_empty() { scale_name(own) } else { format!("{} ({})", scale_name(own), small.join(", ")) }
            }
            Cell::By => t.by.clone(),
            Cell::Date => t.date.clone(),
            Cell::Tolerances => own(&t.tolerances, &|| if self.unit == Unit::Mm { format!("ISO 2768-{}", self.general.letter()) } else {
                let (l, turn) = self.general.places();
                let short = |v: f64| { let t = num(v, 4); t.strip_prefix('0').map(str::to_string).unwrap_or(t) };
                // those for four decimals only where a size has them
                let four = self.places == Some(4) || self.sizes.iter().any(|q| q.places == Some(4));
                let rows: Vec<String> = l.iter().filter(|p| p.0 < 4 || four).map(|(n, v)| format!(".{} ±{}", "X".repeat(*n), short(*v))).collect();
                format!("{}  ∠ ±{}°", rows.join("  "), short(turn))
            }),
            Cell::Surfaces => t.surfaces.clone(),
            Cell::Edges => t.edges.clone(),
            Cell::Page => format!("{} of {}, {}", t.page, t.pages.max(t.page), self.paper.name()),
            Cell::Angle => String::new(),
        }
    }

    /// Everything around the views. Gives back the boxes no size may stand in.
    pub(crate) fn frame(&self, all: &Solids, values: &[(SizeId, f64)], out: &mut Vec<Item>) -> Vec<Rect> {
        let s = self.size();
        let k = self.k();
        let (thin, thick) = (0.25 * k, 0.7 * k);
        if let Some(page) = self.page() {
            self.own_frame(all, page, out);
            let (block, mut keep, mut p) = (self.below(), page.keep.clone(), Pen { out, thin });
            let mut top = block.min.y;
            if self.list > 0 { keep.push(self.list_page(all, &mut p)); } else if self.parts { let r = self.list(all, &mut p, &block); top = r.min.y; keep.push(r); }
            if self.fits { keep.extend(self.fit_table(values, &mut p, &block, top, &page.keep)); }
            return keep;
        }
        let mut p = Pen { out, thin };
        let (outer, inner) = (Rect::new(15.0, 5.0, s.x - 20.0, s.y - 10.0), self.inner());
        p.rect(Tag::Frame, &outer, thin);
        p.rect(Tag::Frame, &inner, thick);
        // fields of 50 mm, counted from the middle, with letters down and figures across
        let (m, nx, ny) = (s * 0.5, (s.x / 100.0).round().max(1.0) as i32, (s.y / 100.0).round().max(1.0) as i32);
        for i in 1 - nx..nx { if i != 0 { let x = m.x + 50.0 * f64::from(i); if x < inner.max.x - 5.0 && x > inner.min.x + 5.0 { p.line(Tag::Frame, Vec2::new(x, outer.min.y), Vec2::new(x, inner.min.y), thin); p.line(Tag::Frame, Vec2::new(x, inner.max.y), Vec2::new(x, outer.max.y), thin); } } }
        for i in 1 - ny..ny { if i != 0 { let y = m.y + 50.0 * f64::from(i); if y < inner.max.y - 5.0 && y > inner.min.y + 5.0 { p.line(Tag::Frame, Vec2::new(outer.min.x, y), Vec2::new(inner.min.x, y), thin); p.line(Tag::Frame, Vec2::new(inner.max.x, y), Vec2::new(outer.max.x, y), thin); } } }
        let h = 2.5;
        let field = |c: f64, half: f64, lo: f64, hi: f64| { let (a, b) = ((c - half).max(lo), (c + half).min(hi)); 0.5 * (a + b) };
        for i in 0..2 * nx {
            let x = field(m.x + 50.0 * (f64::from(i - nx) + 0.5), 25.0, inner.min.x, inner.max.x);
            let t = (i + 1).to_string();
            for y in [outer.min.y + 3.75, inner.max.y + 3.75] { p.text(Tag::Frame, Vec2::new(x - 0.5 * text_width(&t, h), y), &t, h); }
        }
        for (i, c) in ('A'..='Z').filter(|c| !"IO".contains(*c)).take(2 * ny as usize).enumerate() {
            let y = field(m.y + 50.0 * (i as f64 - f64::from(ny) + 0.5), 25.0, inner.min.y, inner.max.y);
            let t = c.to_string();
            for x in [outer.min.x + 2.5, inner.max.x + 2.5] { p.text(Tag::Frame, Vec2::new(x - 0.5 * text_width(&t, h), y + 0.5 * h), &t, h); }
        }

        let block = self.block();
        let mut keep = vec![block];
        self.title(all, &mut p, &block, thick);
        let mut top = block.min.y;
        if self.list > 0 { keep.push(self.list_page(all, &mut p)); } else if self.parts { let r = self.list(all, &mut p, &block); top = r.min.y; keep.push(r); }
        if self.fits { keep.extend(self.fit_table(values, &mut p, &block, top, &[])); }
        keep
    }

    /// The marks in the middle of every side. Where the title block or a table begins there, they end at the frame.
    pub(crate) fn middles(&self, keep: &[Rect], out: &mut Vec<Item>) {
        if self.page().is_some() { return; }
        let (s, r, k) = (self.size(), self.inner(), self.k());
        let m = s * 0.5;
        let mut p = Pen { out, thin: 0.25 * k };
        for (from, on, d) in [(Vec2::new(m.x, 5.0), Vec2::new(m.x, r.min.y), Vec2::new(0.0, 5.0)), (Vec2::new(m.x, s.y - 5.0), Vec2::new(m.x, r.max.y), Vec2::new(0.0, -5.0)), (Vec2::new(15.0, m.y), Vec2::new(r.min.x, m.y), Vec2::new(5.0, 0.0)), (Vec2::new(s.x - 5.0, m.y), Vec2::new(r.max.x, m.y), Vec2::new(-5.0, 0.0))] {
            let taken = keep.iter().any(|b| b.meets(&Rect::of([on, on + d])));
            p.line(Tag::Frame, from, if taken { on } else { on + d }, 0.7 * k);
        }
    }

    fn title(&self, all: &Solids, p: &mut Pen, b: &Rect, thick: f64) {
        for (i, c) in Cell::ALL.into_iter().enumerate() {
            let tag = Tag::Title(i as u8);
            let ((_, _, _, _, h), r) = (c.place(), self.cell_box(c));
            // lines between the fields, the outer ones thick
            if r.min.x > b.min.x + 0.1 { p.line(Tag::Frame, r.min, Vec2::new(r.min.x, r.max.y), p.thin); }
            if r.min.y > b.min.y + 0.1 { p.line(Tag::Frame, r.min, Vec2::new(r.max.x, r.min.y), p.thin); }
            let label = match (c, self.unit, self.both) { (Cell::Tolerances, Unit::Mm, true) => "General tolerances, sizes in mm [inches]", (Cell::Tolerances, Unit::Inch, true) => "General tolerances, sizes in inches [mm]", (Cell::Tolerances, Unit::Inch, false) => "General tolerances, sizes in inches", _ => c.label(self.third) };
            p.text(tag, Vec2::new(r.min.x + 1.6, r.min.y + 3.4), label, 1.8);
            let base = r.max.y - if h > 4.0 { 0.5 * (r.h() - 4.5 - h) + 0.6 } else { 3.0 };
            let (t, x) = (self.cell(c, all), r.min.x + 2.0);
            // both have a sign of their own: a surface, and an edge with how much of it is taken off
            let lead = match c {
                Cell::Surfaces if t.starts_with("Ra") || t.starts_with("Rz") => { let q = |a: f64, b: f64| Vec2::new(x + 1.7 + a, base - b); for (a, b) in [((-1.5, 2.6), (0.0, 0.0)), ((0.0, 0.0), (3.0, 5.2)), ((-1.5, 2.6), (1.5, 2.6)), ((3.0, 5.2), (r.w() - 5.5, 5.2))] { p.line(tag, q(a.0, a.1), q(b.0, b.1), 0.25); } 5.6 }
                Cell::Edges if t.replace('−', "-").parse::<f64>().is_ok() => { let q = |a: f64, b: f64| Vec2::new(x + 0.4 + a, base - b); for (a, b) in [((0.0, 5.0), (0.0, 0.0)), ((0.0, 0.0), (5.0, 0.0))] { p.line(tag, q(a.0, a.1), q(b.0, b.1), 0.35); } 1.6 }
                _ => 0.0,
            };
            p.fitted(tag, Vec2::new(x + lead, base - if c == Cell::Edges && lead > 0.0 { 1.0 } else { 0.0 }), &t, h, r.w() - 4.0 - lead);
            if c == Cell::Angle { self.symbol(p, tag, Vec2::new(r.min.x + 0.5 * r.w(), r.max.y - 5.4)); }
        }
        self.company(p, b);
        p.line(Tag::Frame, b.min, Vec2::new(b.max.x, b.min.y), thick);
        p.line(Tag::Frame, b.min, Vec2::new(b.min.x, b.max.y), thick);
    }

    /// The cone that tells how the views lie: from the side, and beside it what one sees from its left.
    fn symbol(&self, p: &mut Pen, tag: Tag, c: Vec2) {
        let x = if self.third { 6.0 } else { -6.0 };
        let mut add = |trace: Trace, dash: Dash, w: f64| p.out.push(Item { of: tag, layer: Layer::Frame, draw: Draw::Line { trace, pen: w, dash } });
        let (o, cone) = (Vec2::new(c.x - x, c.y), Vec2::new(c.x + x, c.y));
        // in both the small end points to the left
        let q = [(-3.5, -1.75), (3.5, -3.5), (3.5, 3.5), (-3.5, 1.75)].map(|(a, b)| cone + Vec2::new(a, b));
        for i in 0..4 { add(Trace::line(q[i], q[(i + 1) % 4]), Dash::None, 0.35); }
        for r in [1.75, 3.5] { add(Trace::circle(o, r), Dash::None, 0.35); }
        add(Trace::line(cone - Vec2::new(5.0, 0.0), cone + Vec2::new(5.0, 0.0)), Dash::Chain(1), 0.18);
        for d in [Vec2::new(4.7, 0.0), Vec2::new(0.0, 4.7)] { add(Trace::line(o - d, o + d), Dash::Chain(2), 0.18); }
    }

    /// The parts, one row for all copies of one: the number, which counts from the bottom, its name, material, mass and how many.
    pub(crate) fn rows(all: &Solids) -> Vec<(u64, usize)> {
        let mut l: Vec<(u64, usize)> = vec![];
        let mut seen = std::collections::HashSet::new();
        for s in &all.all { let more = usize::from(s.piece.is_none_or(|p| seen.insert((s.part, p)))); match l.iter_mut().find(|x| x.0 == s.part) { Some(x) => x.1 += more, None => l.push((s.part, more)) } }
        l
    }
    /// How many rows stand above each other over the title block, and how many columns of them fit.
    fn list_shape(&self) -> (usize, usize) {
        let (r, b) = (self.inner(), self.below());
        let air = if self.list > 0 { 6.0 } else { 0.0 };
        ((((b.min.y - r.min.y - air) / ROW).floor() as usize).saturating_sub(1).max(1), ((r.w() / W + 1e-6) as usize).max(1))
    }
    /// How many parts have room in the list on this sheet.
    pub(crate) fn list_room(&self) -> usize { let (n, m) = self.list_shape(); n * m }
    /// How many sheets like this one a parts list takes that has sheets of its own.
    pub fn list_pages(&self, all: &Solids) -> u32 { let s = Self { list: 1, ..Self::new(self.paper, self.upright) }; Self::rows(all).len().div_ceil(s.list_room()).max(1) as u32 }
    /// How many rows the parts list has.
    pub fn list_rows(all: &Solids) -> usize { Self::rows(all).len() }

    /// The list above the title block, counted upwards; a second column of rows where one is not enough.
    fn list(&self, all: &Solids, p: &mut Pen, b: &Rect) -> Rect {
        let rows = Self::rows(all);
        let (most, columns) = self.list_shape();
        let per = rows.len().min(most).max(1);
        let mut whole = Rect::EMPTY;
        for (c, part) in rows.chunks(per).enumerate().take(columns) {
            let r = Rect::new(b.min.x - c as f64 * W, b.min.y - ROW * (part.len() + 1) as f64, W, ROW * (part.len() + 1) as f64);
            self.column(all, p, &r, part, c * per, true);
            whole = whole.with(&r);
        }
        whole
    }
    /// A page of the list that has nothing else on it. It is read from above, as every table.
    fn list_page(&self, all: &Solids, p: &mut Pen) -> Rect {
        let rows = Self::rows(all);
        let (per, columns) = self.list_shape();
        let (inner, from) = (self.inner(), (self.list.max(1) as usize - 1) * per * columns);
        let mut whole = Rect::EMPTY;
        for (c, part) in rows.get(from..).unwrap_or(&[]).chunks(per).enumerate().take(columns) {
            let r = Rect::new(inner.min.x + c as f64 * W, inner.min.y, W, ROW * (part.len() + 1) as f64);
            self.column(all, p, &r, part, from + c * per, false);
            whole = whole.with(&r);
        }
        whole
    }
    /// Rows of the list in a box, with what stands in them at its lower end or its upper one.
    fn column(&self, all: &Solids, p: &mut Pen, r: &Rect, part: &[(u64, usize)], first: usize, up: bool) {
        // a list of bars also says how long each is cut and how its ends are
        let bars = all.all.iter().any(|s| s.cut.is_some());
        let x: &[f64] = if bars { &[0.0, 10.0, 69.0, 84.0, 118.0, 148.0, 167.0, 180.0] } else { &[0.0, 12.0, 84.0, 134.0, 160.0, 180.0] };
        let heads: &[&str] = if bars { &["No.", "Part", "Length", "Ends", "Material", "Mass", "Count"] } else { &["No.", "Part", "Material", "Mass", "Count"] };
        let (thick, left) = (0.5 * self.k(), r.min.x);
        // the lower line of a row, counted from the one with the headings
        let low = |i: usize| if up { r.max.y - ROW * i as f64 } else { r.min.y + ROW * (i + 1) as f64 };
        for i in 0..=part.len() + 1 { let y = r.min.y + ROW * i as f64; let head = if up { i >= part.len() } else { i < 2 }; p.line(Tag::Frame, Vec2::new(left, y), Vec2::new(left + W, y), if head || i == 0 || i == part.len() + 1 { thick } else { p.thin }); }
        for x in x.iter().copied() { p.line(Tag::Frame, Vec2::new(left + x, r.min.y), Vec2::new(left + x, r.max.y), if x == 0.0 || x == W { thick } else { p.thin }); }
        for (i, t) in heads.iter().enumerate() { p.text(Tag::Frame, Vec2::new(left + x[i] + 2.0, low(0) - 2.3), t, 2.5); }
        for (i, (id, n)) in part.iter().enumerate() {
            let Some(s) = all.all.iter().find(|s| s.part == *id) else { continue };
            // of one piece, which may have several bodies
            let own: Vec<_> = all.all.iter().filter(|q| q.part == *id && (std::ptr::eq(*q, s) || (q.piece.is_some() && q.piece == s.piece))).collect();
            let kind = if own.iter().all(|q| q.material == s.material) { s.material.clone() } else { "Several".into() };
            let (no, y) = (first + i, low(i + 1) - 1.9);
            let mut cells = vec![(no + 1).to_string(), if s.name.is_empty() { format!("Part {}", no + 1) } else { s.name.clone() }, kind, own.iter().map(|q| q.mass).sum::<Option<f64>>().map_or(String::new(), |m| self.style().mass(m)), n.to_string()];
            if bars { let (l, e) = s.cut.as_ref().map_or(Default::default(), |c| (self.style().len((c.0 * 10.0).round() / 10.0), c.1.clone())); cells.splice(2..2, [l, e]); }
            for (j, t) in cells.iter().enumerate() { p.fitted(Tag::Part(no as u32), Vec2::new(left + x[j] + 2.0, y), t, 3.5, x[j + 1] - x[j] - if bars { 3.0 } else { 4.0 }); }
        }
    }

    /// What the fits on this sheet mean.
    fn fit_table(&self, values: &[(SizeId, f64)], p: &mut Pen, b: &Rect, top: f64, taken: &[Rect]) -> Option<Rect> {
        let mut rows: Vec<(String, f64, String, String)> = vec![];
        for q in &self.sizes {
            let Tolerance::Fit { code, .. } = &q.tolerance else { continue };
            let Some(v) = values.iter().find(|v| v.0 == q.id).map(|v| v.1) else { continue };
            let Ok(Some((up, lo))) = q.tolerance.limits(v) else { continue };
            let sty = self.style_of(q);
            let n = sty.digits(&q.tolerance, v);
            let name = format!("{}{} {code}", if matches!(q.what, Measure::Hole { .. } | Measure::Diameter { .. }) { "⌀" } else { "" }, sty.put(v, n));
            if !rows.iter().any(|r| r.0 == name) { rows.push((name, v, sty.signed(up, n), sty.signed(lo, n))); }
        }
        if rows.is_empty() { return None; }
        rows.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let (w, h) = (66.0, 7.0 * (rows.len() + 1) as f64);
        // left of the title block, or above it where the sheet is too narrow
        let inner = self.inner();
        let left = Rect::new(b.min.x - w, inner.max.y - h, w, h);
        let r = if left.min.x >= inner.min.x - 0.1 && !taken.iter().any(|t| t.grown(-0.1).meets(&left)) { left } else { Rect::new(b.max.x - w, top - h, w, h) };
        p.rect(Tag::Frame, &r, 0.5 * self.k());
        for i in 1..=rows.len() { let y = r.min.y + 7.0 * i as f64; p.line(Tag::Frame, Vec2::new(r.min.x, y), Vec2::new(r.max.x, y), if i == 1 { 0.5 * self.k() } else { p.thin }); }
        for x in [26.0, 46.0] { p.line(Tag::Frame, Vec2::new(r.min.x + x, r.min.y), Vec2::new(r.min.x + x, r.max.y), p.thin); }
        for (x, t) in [(0.0, "Fit"), (26.0, "Upper"), (46.0, "Lower")] { p.text(Tag::Frame, Vec2::new(r.min.x + x + 2.0, r.min.y + 4.7), t, 2.5); }
        for (i, (n, _, up, lo)) in rows.iter().enumerate() { let y = r.min.y + 7.0 * (i + 2) as f64 - 1.9; for (x, t, w) in [(0.0, n, 26.0), (26.0, up, 20.0), (46.0, lo, 20.0)] { p.fitted(Tag::Frame, Vec2::new(r.min.x + x + 2.0, y), t, 3.5, w - 4.0); } }
        Some(r)
    }

    /// What is the same on every sheet of a drawing: the title block and its frame, the unit, the angle and the changes.
    pub fn like(&mut self, o: &Sheet) { (self.title, self.template, self.rules, self.general, self.third, self.changes, self.unit, self.both, self.places) = (o.title.clone(), o.template.clone(), o.rules.clone(), o.general, o.third, o.changes.clone(), o.unit, o.both, o.places); }
    /// A length as this sheet writes it, with the decimals of a size if it is one. Without its unit.
    pub fn length(&self, of: Option<&Size>, mm: f64) -> String { of.map_or(self.style(), |q| self.style_of(q)).len(mm) }
    /// What a tolerance allows, with as many decimals as it needs and with its unit.
    pub fn zone(&self, mm: f64) -> String { format!("{} {}", self.style().zone(mm), self.unit.name()) }
    /// What the sheet allows for a length nobody says anything about.
    pub fn allows(&self, length: f64) -> Option<f64> { General::length(self.general, length) }
    /// How far a length may be off that has no tolerance itself, in millimetres: by how long it is, or in inches by its decimals.
    pub fn loose(&self, q: &Size, length: f64) -> Option<f64> {
        if !self.title.tolerances.trim().is_empty() { return None; }
        if self.unit == Unit::Mm { return self.allows(length); }
        let n = self.style_of(q).least();
        self.general.places().0.iter().find(|p| p.0 == n).map(|p| p.1 * Unit::Inch.mm())
    }
}

