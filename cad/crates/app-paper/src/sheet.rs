//! The sheet as somebody makes it: its paper, the views on it and the sizes in them. Only what was decided is in here. What follows
//! from the part is worked out when it is drawn, so that a drawing stays right while the part changes.

use crate::fits::General;
use crate::refs::Ref;
use crate::size::{Measure, Size, Tolerance};
use crate::space::Look;
use crate::tables::{Change, Table};
use crate::units::{Style, Unit};
use crate::words::num;
use kern_math::Vec2;
use std::fmt;

/// A view of a sheet. It keeps its number for as long as it lives, and so does a size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViewId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SizeId(pub u32);
/// A table that stands free on a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableId(pub u32);
impl fmt::Display for TableId { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "t{}", self.0) } }
impl fmt::Display for ViewId { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "v{}", self.0) } }
impl fmt::Display for SizeId { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "s{}", self.0) } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Paper { A4, #[default] A3, A2, A1, A0, /** 11 by 8.5 inches, as in America. */ A, B, C, D, E }

impl Paper {
    /// Paper of most of the world, the smallest first.
    pub const ISO: [Paper; 5] = [Paper::A4, Paper::A3, Paper::A2, Paper::A1, Paper::A0];
    /// Paper of America after ASME Y14.1.
    pub const ANSI: [Paper; 5] = [Paper::A, Paper::B, Paper::C, Paper::D, Paper::E];
    pub fn american(self) -> bool { Self::ANSI.contains(&self) }
    /// All papers of the same kind, the smallest first.
    pub fn kind(self) -> [Paper; 5] { if self.american() { Self::ANSI } else { Self::ISO } }
    pub(crate) fn of(unit: Unit) -> [Paper; 5] { if unit == Unit::Inch { Self::ANSI } else { Self::ISO } }
    /// The smallest one of its kind. It stands where the others lie, as they are filed.
    pub(crate) fn least(self) -> bool { matches!(self, Paper::A4 | Paper::A) }
    /// How wide and how high it is in millimetres.
    pub fn size(self, upright: bool) -> Vec2 { let (w, h) = [(297.0, 210.0), (420.0, 297.0), (594.0, 420.0), (841.0, 594.0), (1189.0, 841.0), (279.4, 215.9), (431.8, 279.4), (558.8, 431.8), (863.6, 558.8), (1117.6, 863.6)][self as usize]; if upright { Vec2::new(h, w) } else { Vec2::new(w, h) } }
    pub fn name(self) -> &'static str { ["A4", "A3", "A2", "A1", "A0", "A", "B", "C", "D", "E"][self as usize] }
}

/// What a view shows.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// The part from somewhere, by itself.
    From(Look),
    /// From the side of another view, and in line with it. `from` tells where one stands in that view: (1, 0) at its right, (0, 1) above.
    Beside { of: ViewId, from: Vec2, /** Straight onto this, a slanted face or the axis of a hole, whose side it then follows. */ onto: Option<Ref> },
    /// The same, but cut open.
    Section { of: ViewId, from: Vec2, cut: Cutting },
    /// A round piece of another view, larger. `r` is in millimetres of the part.
    Detail { of: ViewId, at: Ref, r: f64 },
}

/// Where a section cuts, as a line in the view it is taken from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cutting {
    /// What it runs through. With more than one it has steps.
    pub through: Vec<Pass>,
    /// Only one side of what it runs through first is cut, the other one stays as it is.
    pub half: Option<Half>,
    /// Or from one of these places to the next, each way as it leans, and all of it turned into one plane. Both ends run on out of the part.
    pub way: Vec<Ref>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub at: Ref,
    /// Where the step to the next one is; without it half way between both.
    pub until: Option<Ref>,
}
/// Which side a half section cuts: the one with the lower numbers in the view it is taken from, left or below, or the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half { Low, High }

/// A piece left out of a long part. Both places are told from the middle of the part, in its millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break { /** It shortens the view from bottom to top, not from left to right. */ pub up: bool, pub from: f64, pub to: f64 }

/// All that is left of a view: what lies inside of a closed line. Its places are told from the middle of the part, in its millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Crop { pub line: Vec<Vec2>, /** The line bends softly through its places, as by hand. Without it, it is straight with zigzags. */ pub wavy: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub id: ViewId,
    pub what: What,
    /// Where on the paper the middle of the part lies, or the middle of a detail. A view in line with another one only moves along that line.
    pub at: Vec2,
    /// Paper millimetres for one of the part. Without one it is that of the view it belongs to, or of the sheet.
    pub scale: Option<f64>,
    /// `A` for a section that is called A-A, or for a detail; a title for any other view.
    pub name: String,
    pub hidden: bool,
    /// Thin lines where one face runs smoothly into another.
    pub smooth: bool,
    /// Centre lines.
    pub marks: bool,
    /// Faces are filled as light falls on them.
    pub shade: bool,
    /// Numbers of the parts in circles around it.
    pub numbers: bool,
    /// The parts are pulled apart, so that those inside show too. What is made from this view shows them the same way.
    pub apart: bool,
    /// Sheet metal is laid flat, with its bending lines. What is made from this view shows it the same way.
    pub flat: bool,
    /// It need not stay in line.
    pub loose: bool,
    /// Of one that is slanted and loose: it is turned so that it stands straight on the sheet, and says by how much.
    pub level: bool,
    /// Of one straight onto a face: nothing but that face, with what is in it.
    pub only: bool,
    pub crop: Option<Crop>,
    pub breaks: Vec<Break>,
    /// Of a section: bodies, by their numbers, that are cut although shafts and screws stay whole, or left whole although others are cut.
    pub turned: Vec<u64>,
}

/// What stands in the title block. An empty field for the material or the mass is filled in from the part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    pub title: String,
    pub number: String,
    pub revision: String,
    pub material: String,
    pub mass: String,
    pub by: String,
    pub date: String,
    /// How rough all surfaces may be that have no sign of their own.
    pub surfaces: String,
    /// What happens to edges nobody says anything about.
    pub edges: String,
    /// Own words for the tolerances of everything without its own. Empty for those of [`Sheet::general`].
    pub tolerances: String,
    /// What stands in the fields that a template brings, see [`Sheet::more`].
    pub more: Vec<(String, String)>,
    pub page: u32,
    pub pages: u32,
}
impl Default for Title {
    fn default() -> Self {
        let no = String::new;
        Self { title: no(), number: no(), revision: no(), material: no(), mass: no(), by: no(), date: no(), surfaces: "Ra 3.2".into(), edges: "−0.3".into(), tolerances: no(), more: vec![], page: 1, pages: 1 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub paper: Paper,
    pub upright: bool,
    /// Third angle: the view from the right stands at the right, as in America. Without it, as in Europe, it stands at the left.
    pub third: bool,
    /// Paper millimetres for one of the part: 0.5 is 1:2. Nothing is drawn larger than 10 000:1 or smaller than 1:1 000 000.
    pub scale: f64,
    /// How thick visible lines are. Thin ones have half of it and letters are seven times as high.
    pub pen: f64,
    pub title: Title,
    /// The frame and the title block of a company. Without one they are the usual ones.
    pub template: Option<std::sync::Arc<crate::template::Template>>,
    /// What the company wants to see on it.
    pub rules: Option<std::sync::Arc<crate::rules::Rules>>,
    /// In what sizes are written.
    pub unit: Unit,
    /// The other unit stands behind every size in brackets.
    pub both: bool,
    /// Decimals of every length. Without it a millimetre has as many as say something, and an inch three.
    pub places: Option<u8>,
    /// How far every size may be off that says nothing itself, after ISO 2768.
    pub general: General,
    /// A table with all parts.
    pub parts: bool,
    /// This sheet holds nothing but a page of the parts list, the first one for 1.
    pub list: u32,
    /// A table with what the fits on the sheet mean in millimetres, if there are any.
    pub fits: bool,
    pub views: Vec<View>,
    pub sizes: Vec<Size>,
    /// Tables that stand where there is room: holes, changes, lists of the app.
    pub tables: Vec<Table>,
    /// What has changed on this drawing, the oldest first.
    pub changes: Vec<Change>,
    /// What every size said when the last change was written down.
    pub(crate) known: Vec<(u32, String)>,
    /// The last number that was given.
    pub(crate) last: u32,
}
impl Default for Sheet { fn default() -> Self { Self::new(Paper::A3, false) } }

/// Scales ISO 5455 knows, and how they are written.
pub const SCALES: [f64; 19] = [50.0, 20.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001, 0.0005, 0.0002, 0.0001, 0.00005];
/// `2:1`, `1:5`
pub fn scale_name(s: f64) -> String { if s >= 1.0 { format!("{}:1", crate::words::num(s, 2)) } else { format!("1:{}", crate::words::num(1.0 / s, 2)) } }

impl Sheet {
    pub fn new(paper: Paper, upright: bool) -> Self {
        Self { paper, upright, third: false, scale: 1.0, pen: 0.5, title: Title::default(), template: None, rules: None, unit: Unit::Mm, both: false, places: None, general: General::Medium, parts: false, list: 0, fits: true, views: vec![], sizes: vec![], tables: vec![], changes: vec![], known: vec![], last: 0 }
    }
    /// How wide and how high the paper is.
    pub fn size(&self) -> Vec2 { self.paper.size(self.upright) }
    /// How high letters are.
    pub fn letters(&self) -> f64 { 7.0 * self.pen }
    /// All small lengths are made for lines of 0.5 mm and grow with them.
    pub(crate) fn k(&self) -> f64 { self.pen / 0.5 }
    /// How lengths are written.
    pub(crate) fn style(&self) -> Style { Style { unit: self.unit, places: self.places.map(|n| n.min(6)), both: self.both } }
    /// The same for one size, which may have decimals of its own.
    pub(crate) fn style_of(&self, q: &Size) -> Style { let s = self.style(); Style { places: q.places.map(|n| n.min(6)).or(s.places), ..s } }
    /// Writes sizes in this unit, `both` with the other one behind them. What the title block says about surfaces and edges in
    /// numbers is written anew too. The part stays as it is.
    pub fn set_unit(&mut self, all: &crate::solids::Solids, unit: Unit, both: bool) {
        self.keep_known(all, |s| { s.both = both; s.use_unit(unit); });
        self.arrange(all, crate::draw::Arrange::New);
    }
    pub(crate) fn use_unit(&mut self, unit: Unit) {
        if self.unit == unit { return; }
        let (was, now) = (self.style(), Style { unit, places: None, both: false });
        let number = |t: &str| t.trim().replace(['−', '-'], "").parse::<f64>().ok();
        let t = &mut self.title;
        // only where it is written the way this app writes it
        let ra = t.surfaces.strip_prefix("Ra ").and_then(|r| number(r.trim_end_matches(" µin"))).filter(|_| (was.unit == Unit::Inch) == t.surfaces.ends_with("µin"));
        if let Some(v) = ra { t.surfaces = if unit == Unit::Inch { format!("Ra {} µin", now.rough(v)) } else { format!("Ra {}", num(crate::units::ra_of(v), 2)) }; }
        if let Some(v) = number(&t.edges) { let sign = if t.edges.trim().starts_with(['−', '-']) { "−" } else { "" }; t.edges = format!("{sign}{}", if unit == Unit::Inch { now.len(v) } else { num(v * crate::units::INCH, 1) }); }
        // decimals mean something else in the other unit
        (self.unit, self.places) = (unit, None);
        for q in &mut self.sizes { q.places = None; }
    }
    pub(crate) fn next(&mut self) -> u32 { self.last += 1; self.last }

    /// Adds a view. Sections and details get the next free letter.
    pub fn add(&mut self, what: What, at: Vec2) -> ViewId {
        let id = ViewId(self.next());
        let upright = |l: &Look| [l.right, l.up, l.to].iter().all(|v| v.x.abs().max(v.y.abs()).max(v.z.abs()) > 1.0 - 1e-9);
        let (name, hidden, marks) = match &what {
            What::From(l) => (String::new(), upright(l), upright(l)),
            What::Beside { of, onto: Some(_), .. } => (self.letter(), self.view(*of).is_none_or(|v| v.hidden), true),
            What::Beside { of, .. } => (String::new(), self.view(*of).is_none_or(|v| v.hidden), true),
            What::Section { .. } => (self.letter(), false, true),
            What::Detail { of, .. } => (self.letter(), self.view(*of).is_some_and(|v| v.hidden), true),
        };
        self.views.push(View { id, what, at, scale: None, name, hidden, smooth: true, marks, shade: false, numbers: false, apart: false, flat: false, loose: false, level: false, only: false, crop: None, breaks: vec![], turned: vec![] });
        id
    }
    pub fn view(&self, id: ViewId) -> Option<&View> { self.views.iter().find(|v| v.id == id) }
    /// From where a view looks at the part. None for one that stands beside a view that is gone.
    pub fn look(&self, id: ViewId) -> Option<Look> {
        let (mut at, mut way) = (id, vec![]);
        for _ in 0..=self.views.len() {
            let v = self.view(at)?;
            // as it stands on the sheet: one from a slanted side may have been turned upright
            let turn = |f: Vec2| if v.level && v.loose { crate::stand::level(f.normalized().unwrap_or(f)) } else { 0.0 };
            match &v.what { What::From(l) => return Some(way.iter().rev().fold(*l, |l: Look, (f, t)| l.beside(*f).turned(*t))), What::Beside { of, from, .. } => { way.push((*from, turn(*from))); at = *of; } What::Section { of, from, .. } => { way.push((*from, 0.0)); at = *of; } What::Detail { of, .. } => at = *of }
        }
        None
    }
    pub fn view_mut(&mut self, id: ViewId) -> Option<&mut View> { self.views.iter_mut().find(|v| v.id == id) }
    /// All views that are made from this one, and from those.
    pub fn kids(&self, id: ViewId) -> Vec<ViewId> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() { for v in &self.views { if v.what.of() == Some(out[i]) && !out.contains(&v.id) { out.push(v.id); } } i += 1; }
        out.remove(0);
        out
    }
    /// How a view has the parts, by itself or because the one it is made from has them so.
    pub fn lay(&self, id: ViewId) -> crate::solids::Lay {
        use crate::solids::Lay;
        let (mut now, mut lay) = (Some(id), Lay::Whole);
        for _ in 0..=self.views.len() { let Some(v) = now.and_then(|i| self.view(i)) else { break }; if v.flat { return Lay::Flat; } if v.apart { lay = Lay::Apart; } now = v.what.of(); }
        lay
    }
    pub fn is_apart(&self, id: ViewId) -> bool { self.lay(id) == crate::solids::Lay::Apart }
    /// The bodies where a view has them. What is clicked in a view is looked up in these.
    pub fn solids_of<'a>(&self, all: &'a crate::solids::Solids, id: ViewId) -> &'a crate::solids::Solids { all.at(self.lay(id)) }
    /// Takes a view away, with all that are made from it and with all sizes in them.
    pub fn remove_view(&mut self, id: ViewId) {
        let mut all = self.kids(id);
        all.push(id);
        self.views.retain(|v| !all.contains(&v.id));
        self.sizes.retain(|s| !all.contains(&s.view));
        self.tables.retain(|t| !t.what.view().is_some_and(|v| all.contains(&v)));
    }
    /// The first letter no section or detail has yet. I, O and Q look too much like figures.
    pub fn letter(&self) -> String {
        let used = |n: &str| self.views.iter().any(|v| v.name == n && (matches!(v.what, What::Section { .. } | What::Detail { .. }) || v.pointed()));
        let all: Vec<char> = ('A'..='Z').filter(|c| !"IOQ".contains(*c)).collect();
        (0..).flat_map(|n: usize| { let more = if n == 0 { String::new() } else { n.to_string() }; all.iter().map(move |c| format!("{c}{more}")).collect::<Vec<_>>() }).find(|n| !used(n)).unwrap_or_default()
    }

    /// Adds a size to a view. Where it stands is found when it is drawn, or by [`Sheet::arrange`].
    pub fn measure(&mut self, view: ViewId, what: Measure) -> SizeId {
        let id = SizeId(self.next());
        let all = matches!(what, Measure::Hole { .. } | Measure::Radius { .. } | Measure::Chamfer { .. });
        self.sizes.push(Size { id, view, what, tolerance: Tolerance::None, before: String::new(), after: String::new(), all, at: None, held: false, changed: None, places: None });
        id
    }
    pub fn get(&self, id: SizeId) -> Option<&Size> { self.sizes.iter().find(|s| s.id == id) }
    pub fn get_mut(&mut self, id: SizeId) -> Option<&mut Size> { self.sizes.iter_mut().find(|s| s.id == id) }
    pub fn remove(&mut self, id: SizeId) { self.sizes.retain(|s| s.id != id); }
}

impl View {
    /// Whether an arrow in the view it is made from, with its name, tells where one stands. Nobody needs one for a view that is where it belongs.
    pub fn pointed(&self) -> bool { matches!(self.what, What::Beside { onto, .. } if onto.is_some() || self.loose) && !self.name.is_empty() }
}

impl What {
    /// The view it is made from.
    pub fn of(&self) -> Option<ViewId> { match self { What::From(_) => None, What::Beside { of, .. } | What::Section { of, .. } | What::Detail { of, .. } => Some(*of) } }
}

impl Look {
    /// What one sees from the side of a view: `from` tells where one stands in it.
    pub fn beside(&self, from: Vec2) -> Look {
        let d = from.normalized().unwrap_or(Vec2::new(1.0, 0.0));
        let s = d.perp();
        let (to, side) = (self.right * d.x + self.up * d.y, self.right * s.x + self.up * s.y);
        Look { right: side * s.x - self.to * d.x, up: side * s.y - self.to * d.y, to }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kern_math::Vec3;

    #[test]
    fn views_beside_a_view() {
        let v = Vec2::new;
        for (from, look) in [(v(1.0, 0.0), Look::RIGHT), (v(-1.0, 0.0), Look::LEFT), (v(0.0, 1.0), Look::ABOVE), (v(0.0, -1.0), Look::BELOW)] {
            let l = Look::FRONT.beside(from);
            assert!(l.right.dist(look.right) < 1e-12 && l.up.dist(look.up) < 1e-12 && l.to.dist(look.to) < 1e-12, "{from:?} {l:?} {look:?}");
        }
        // at an angle it still is right-handed, and what lies on the line of sight of one lies on that of the other
        let d = v(0.6, 0.8);
        let l = Look::iso().beside(d);
        assert!(l.right.cross(l.up).dist(l.to) < 1e-12);
        let p = Vec3::new(3.0, 4.0, 5.0);
        assert!((l.at(p).dot(d.perp()) - Look::iso().at(p).dot(d.perp())).abs() < 1e-12);
    }

    #[test]
    fn letters_and_numbers_are_given_once() {
        let mut s = Sheet::default();
        let a = s.add(What::From(Look::FRONT), v0());
        let r = Ref::place(Vec3::ZERO);
        for i in 0..30 { let id = s.add(What::Detail { of: a, at: r, r: 5.0 }, v0()); assert_eq!(id.0, i + 2); }
        let names: Vec<&str> = s.views.iter().map(|v| v.name.as_str()).collect();
        assert_eq!((names[1], names[9], names[23], names[24]), ("A", "J", "Z", "A1"));
        let b = s.add(What::Beside { of: ViewId(5), from: v0(), onto: None }, v0());
        assert_eq!(s.kids(ViewId(5)), vec![b]);
        s.measure(b, Measure::Note { of: None, text: "x".into() });
        s.remove_view(ViewId(5));
        assert!(s.view(b).is_none() && s.sizes.is_empty() && s.view(a).is_some());
        s.remove_view(a);
        assert!(s.views.is_empty());
        assert_eq!(s.add(What::From(Look::FRONT), v0()).0, 34);
    }
    fn v0() -> Vec2 { Vec2::ZERO }

    #[test]
    fn scales_are_written_as_usual() { assert_eq!((scale_name(1.0), scale_name(2.0), scale_name(0.05), scale_name(1.0 / 3.0)), ("1:1".into(), "2:1".into(), "1:20".into(), "1:3".into())); }
}
