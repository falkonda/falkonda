//! What a company wants to see on all of its drawings: which paper, scales and tolerances, how thick lines are and how high letters, what
//! has to be filled in, which materials are in the store, and on which layers a DXF lies. A sheet keeps its own copy, as with a
//! [`crate::Template`]. It says what breaks a rule, and mends what can be mended without knowing more than the sheet does.

use crate::drawing::{Draw, Drawing, Tag};
use crate::fits::General;
use crate::frame::Cell;
use crate::sheet::{Paper, Sheet, SizeId, ViewId, scale_name};
use crate::size::{Measure, Tolerance};
use crate::solids::Solids;
use crate::units::Unit;
use crate::words::num;
use ecad_say::{Said, say, word};

/// The rules. What is empty or `None` allows everything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub name: String,
    pub papers: Vec<Paper>,
    /// Paper millimetres for one of the part, as in [`Sheet::scale`].
    pub scales: Vec<f64>,
    pub unit: Option<Unit>,
    pub third: Option<bool>,
    /// How thick visible lines are.
    pub pen: Option<f64>,
    /// How high letters of sizes and notes are at least.
    pub letters: Option<f64>,
    pub general: Vec<General>,
    /// No tolerance may be narrower than this, in millimetres from its lower to its upper end.
    pub finest: Option<f64>,
    /// Fits that may be used, `H7`.
    pub fits: Vec<String>,
    /// What stands in the title block for surfaces and edges.
    pub surfaces: Option<String>,
    pub edges: Option<String>,
    /// Fields of the title block that may not stay empty.
    pub need: Vec<Need>,
    /// How a drawing number looks: `#` is a figure, `@` a letter, `*` anything, all else stands for itself.
    pub number: Option<String>,
    pub materials: Vec<String>,
    /// How the layers of a DXF are called. Those that are not here keep their own names.
    pub coats: Vec<Coat>,
}

/// A field that has to be filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need { Cell(Cell), /** One that this company brings, by its name. */ Own(String) }

/// A layer of a DXF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coat { pub of: Sort, pub name: String, /** Its number of colour in AutoCAD, 1 to 255. */ pub color: u8, pub line: Stroke }
/// What lies on a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sort { Visible, Hidden, Thin, Centre, Hatch, Sizes, Frame, FrameThin, Outside, Holes, BendUp, BendDown }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stroke { #[default] Continuous, Hidden, Centre }

impl Sort {
    pub const ALL: [Sort; 12] = [Sort::Visible, Sort::Hidden, Sort::Thin, Sort::Centre, Sort::Hatch, Sort::Sizes, Sort::Frame, Sort::FrameThin, Sort::Outside, Sort::Holes, Sort::BendUp, Sort::BendDown];
    /// What it is called in files of this app that follow no rules.
    pub const fn plain(self) -> &'static str { ["VISIBLE", "HIDDEN", "THIN", "CENTRE", "HATCH", "SIZES", "FRAME", "FRAME_THIN", "OUTSIDE", "HOLES", "BEND_UP", "BEND_DOWN"][self as usize] }
    pub fn name(self) -> &'static str { [word!("Visible edges"), word!("Hidden edges"), word!("Thin lines"), word!("Centre lines"), word!("Hatching"), word!("Sizes and notes"), word!("Frame"), word!("Thin lines of the frame"), word!("Cut, outside"), word!("Cut, holes"), word!("Bend up"), word!("Bend down")][self as usize] }
    pub(crate) fn coat(self) -> Coat {
        let (color, line) = match self { Sort::Visible | Sort::Frame | Sort::Outside => (7, Stroke::Continuous), Sort::Hidden => (8, Stroke::Hidden), Sort::Thin | Sort::Hatch | Sort::FrameThin => (8, Stroke::Continuous), Sort::Centre => (1, Stroke::Centre), Sort::Sizes => (5, Stroke::Continuous), Sort::Holes => (1, Stroke::Continuous), Sort::BendUp => (3, Stroke::Hidden), Sort::BendDown => (6, Stroke::Hidden) };
        Coat { of: self, name: self.plain().into(), color, line }
    }
}
impl Stroke {
    pub const ALL: [Stroke; 3] = [Stroke::Continuous, Stroke::Hidden, Stroke::Centre];
    pub const fn plain(self) -> &'static str { ["CONTINUOUS", "HIDDEN", "CENTRE"][self as usize] }
    pub fn name(self) -> &'static str { [word!("Solid"), word!("Dashed"), word!("Chain")][self as usize] }
}

impl Need {
    /// Fields of the usual title block that somebody has to fill in.
    pub const CELLS: [Cell; 7] = [Cell::Title, Cell::Number, Cell::Revision, Cell::Material, Cell::Mass, Cell::By, Cell::Date];
    pub(crate) fn word(&self) -> String { match self { Need::Own(n) => n.clone(), Need::Cell(c) => ["title", "number", "revision", "material", "mass", "by", "date"][Self::CELLS.iter().position(|x| x == c).unwrap_or(0)].into() } }
    pub(crate) fn of(w: &str) -> Need { Self::CELLS.into_iter().map(Need::Cell).find(|n| n.word().eq_ignore_ascii_case(w.trim())).unwrap_or_else(|| Need::Own(w.trim().into())) }
    pub fn name(&self) -> Said { match self { Need::Cell(c) => say!("{}", c.label(false)), Need::Own(n) => Said::name(n.clone()) } }
}

/// What a sheet can not know by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hands { pub by: String, pub date: String }

/// Something that breaks a rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Breach {
    /// `The paper is A0`
    pub what: Said,
    /// `Your company draws on A4, A3 and A2.`
    pub why: Said,
    pub on: On,
    pub fix: Option<Fix>,
}
/// Where one sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum On { Sheet, View(ViewId), Size(SizeId), /** A field of the title block: its number in what [`Sheet::cell_at`] gives. */ Field(u8) }
/// How it can be mended.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix { Paper(Paper), Scale(f64), ViewScale(ViewId, f64), Unit(Unit), Third(bool), Pen(f64), General(General), Cell(Cell, String), Code(SizeId, String) }

impl Fix {
    /// What a button says that does it.
    pub fn name(&self) -> Said {
        match self {
            Fix::Paper(p) => say!("Use {}", p.name()),
            Fix::Scale(s) | Fix::ViewScale(_, s) => say!("Draw it {}", scale_name(*s)),
            Fix::Unit(Unit::Mm) => say!("Write millimetres"),
            Fix::Unit(Unit::Inch) => say!("Write inches"),
            Fix::Third(true) => say!("Use the third angle"),
            Fix::Third(false) => say!("Use the first angle"),
            Fix::Pen(p) => say!("Draw lines of {} mm", num(*p, 2)),
            Fix::General(g) => say!("Use ISO 2768-{}", g.letter()),
            Fix::Cell(_, t) | Fix::Code(_, t) => say!("Write {t}"),
        }
    }
}

/// Only what one would read aloud: `EN AW-6082` and `en aw 6082` are the same.
fn bare(t: &str) -> String { t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
/// `Ra 3,2` and `Ra 3.2` say the same, and so do both sorts of a minus.
fn alike(a: &str, b: &str) -> bool { let f = |t: &str| t.chars().filter(|c| !c.is_whitespace()).map(|c| match c { ',' => '.', '−' | '–' => '-', c => c.to_ascii_lowercase() }).collect::<String>(); f(a) == f(b) }

/// Whether a text looks like a pattern.
fn matches(p: &[char], t: &[char]) -> bool {
    // the last star and what it has taken so far, so that no text takes long
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < t.len() {
        match p.get(i) {
            Some('*') => { star = Some((i, j)); i += 1; }
            Some('#') if t[j].is_ascii_digit() => { i += 1; j += 1; }
            Some('@') if t[j].is_alphabetic() => { i += 1; j += 1; }
            Some(c) if *c == t[j] && !matches!(c, '#' | '@') => { i += 1; j += 1; }
            _ => { let Some((a, b)) = star else { return false }; star = Some((a, b + 1)); i = a + 1; j = b + 1; }
        }
    }
    p[i..].iter().all(|c| *c == '*')
}
/// A text written the way a pattern wants it, if only capitals, spaces and dashes are in the way.
fn shaped(p: &[char], t: &str) -> Option<String> {
    if p.contains(&'*') { let t = t.trim().to_uppercase(); return matches(p, &t.chars().collect::<Vec<_>>()).then_some(t); }
    let mut l = t.chars().filter(|c| c.is_alphanumeric());
    let mut out = String::new();
    for c in p {
        match c {
            '#' => out.push(l.next().filter(char::is_ascii_digit)?),
            '@' => out.extend(l.next().filter(|c| c.is_alphabetic())?.to_uppercase()),
            c if c.is_alphanumeric() => { l.next().filter(|x| x.to_lowercase().eq(c.to_lowercase()))?; out.push(*c); }
            c => out.push(*c),
        }
    }
    l.next().is_none().then_some(out)
}

/// `A4, A3 or A2`
fn list(l: &[String]) -> Said {
    match l { [] => Said::name(String::new()), [a] => Said::name(a.clone()), [a @ .., z] => say!("{} or {}", Said::name(a.join(", ")), Said::name(z.clone())) }
}

/// Lines as thick as ISO 128 knows them, and what letters they have.
const PENS: [f64; 7] = [0.25, 0.35, 0.5, 0.7, 1.0, 1.4, 2.0];

impl Rules {
    /// Whether they ask for anything at all.
    pub fn is_empty(&self) -> bool { *self == Self { name: self.name.clone(), ..Self::default() } }
    /// Rules that can not be kept at the same time, or that say nothing.
    pub fn faults(&self) -> Vec<Said> {
        let mut out = vec![];
        if let (Some(p), Some(h)) = (self.pen, self.letters) && 7.0 * p < h - 1e-9 { out.push(say!("Lines of {} mm have letters of {} mm, and the letters have to be {} mm high. Take thicker lines or lower letters.", num(p, 2), num(7.0 * p, 2), num(h, 2))); }
        if let Some(u) = self.unit && !self.papers.is_empty() && !self.papers.iter().any(|p| p.american() == (u == Unit::Inch)) { out.push(if u == Unit::Inch { say!("Sizes are in inches, but all papers are metric.") } else { say!("Sizes are in millimetres, but all papers are American.") }); }
        for c in &self.coats { if layer_name(&c.name) != c.name { out.push(say!("The layer “{}” becomes “{}” in the file, as DXF allows only letters, figures, _ and -.", c.name, layer_name(&c.name))); } }
        let mut coats = self.coats.clone();
        coats.sort_by_key(|c| c.of);
        for (i, c) in coats.iter().enumerate() { if let Some(d) = coats[..i].iter().find(|d| layer_name(&d.name).eq_ignore_ascii_case(&layer_name(&c.name)) && d.color != c.color) { out.push(say!("The layer “{}” has two colours. Everything on it gets the first one, {}.", c.name, d.color)); } }
        out
    }
    /// The layer on which something lies.
    pub fn coat(&self, s: Sort) -> Coat { coat(&self.coats, s) }
    pub(crate) fn fields(&self) -> impl Iterator<Item = &String> { self.need.iter().filter_map(|n| if let Need::Own(n) = n { Some(n) } else { None }) }
    /// What this sheet does already, as a beginning for somebody who writes rules.
    pub fn of(s: &Sheet, all: &Solids) -> Self {
        let m = s.cell(Cell::Material, all);
        Self {
            papers: s.paper.kind().to_vec(), unit: Some(s.unit), third: Some(s.third), pen: Some(s.pen), letters: Some(s.letters()), general: vec![s.general], surfaces: Some(s.title.surfaces.clone()), edges: Some(s.title.edges.clone()),
            need: [Cell::Title, Cell::Number, Cell::Material, Cell::By, Cell::Date].map(Need::Cell).to_vec(), materials: if m.is_empty() || all.all.iter().any(|b| b.material != all.all[0].material) { vec![] } else { vec![m] }, ..Self::default()
        }
    }
}

pub(crate) fn coat(l: &[Coat], s: Sort) -> Coat { l.iter().find(|c| c.of == s).map_or_else(|| s.coat(), |c| Coat { name: layer_name(&c.name), ..c.clone() }) }
/// A name every reader of the old form takes: 31 letters, figures, `_`, `-` and `$`.
fn layer_name(n: &str) -> String {
    let mut out = String::new();
    for c in n.trim().chars() { match c { 'ä' => out.push_str("ae"), 'ö' => out.push_str("oe"), 'ü' => out.push_str("ue"), 'Ä' => out.push_str("AE"), 'Ö' => out.push_str("OE"), 'Ü' => out.push_str("UE"), 'ß' => out.push_str("ss"), c if c.is_ascii_alphanumeric() || "_-$".contains(c) => out.push(c), _ => out.push('_') } }
    out.truncate(31);
    if out.is_empty() { "0".into() } else { out }
}

impl Sheet {
    /// What of this sheet breaks the rules of its company. Without rules nothing does.
    pub fn breaches(&self, all: &Solids, hands: &Hands) -> Vec<Breach> {
        let Some(r) = &self.rules else { return vec![] };
        let mut out = vec![];
        let mut say = |what: Said, why: Said, on: On, fix: Option<Fix>| out.push(Breach { what, why, on, fix });
        if !r.papers.is_empty() && !r.papers.contains(&self.paper) {
            say(say!("The paper is {}", self.paper.name()), say!("Your company draws on {}.", list(&r.papers.iter().map(|p| p.name().to_string()).collect::<Vec<_>>())), On::Sheet, Some(Fix::Paper(self.best_paper(all, &r.papers))));
        }
        if let Some(u) = r.unit && u != self.unit { say(if u == Unit::Mm { say!("Sizes are in inches") } else { say!("Sizes are in millimetres") }, if u == Unit::Mm { say!("Your company writes them in millimetres.") } else { say!("Your company writes them in inches.") }, On::Sheet, Some(Fix::Unit(u))); }
        if let Some(t) = r.third && t != self.third { say(if t { say!("It is drawn in the first angle") } else { say!("It is drawn in the third angle") }, if t { say!("Your company uses the third angle, so the view from the right stands at the right.") } else { say!("Your company uses the first angle, so the view from the right stands at the left.") }, On::Sheet, Some(Fix::Third(t))); }
        if !r.scales.is_empty() && self.list == 0 {
            let names = || list(&r.scales.iter().map(|s| scale_name(*s)).collect::<Vec<_>>());
            let good = |s: f64| r.scales.iter().any(|x| (x / s - 1.0).abs() < 1e-6);
            if !good(self.scale) { say(say!("The scale is {}", scale_name(self.scale)), say!("Your company draws in {}.", names()), On::Sheet, Some(Fix::Scale(self.best_scale(all, &r.scales)))); }
            for v in &self.views {
                let Some(s) = v.scale.filter(|s| !good(*s)) else { continue };
                let near = r.scales.iter().copied().min_by(|a, b| (a / s).ln().abs().total_cmp(&(b / s).ln().abs())).unwrap_or(s);
                say(if v.name.is_empty() { say!("A view is drawn {}", scale_name(s)) } else { say!("View {} is drawn {}", v.name, scale_name(s)) }, say!("Your company draws in {}.", names()), On::View(v.id), Some(Fix::ViewScale(v.id, near)));
            }
        }
        let thick = r.pen.unwrap_or(self.pen);
        if (self.pen - thick).abs() > 1e-6 { say(say!("Visible lines are {} mm thick", num(self.pen, 2)), say!("Your company draws them {} mm thick. Letters grow with them.", num(thick, 2)), On::Sheet, Some(Fix::Pen(thick))); }
        else if let Some(h) = r.letters && self.letters() < h - 1e-6 {
            say(say!("Letters are {} mm high", num(self.letters(), 2)), say!("Your company wants at least {} mm. Lines get thicker with them.", num(h, 2)), On::Sheet, r.pen.is_none().then(|| Fix::Pen(PENS.into_iter().find(|p| 7.0 * p >= h - 1e-6).unwrap_or(h / 7.0))));
        }
        let field = |c: Cell| On::Field(Cell::ALL.iter().position(|x| *x == c).unwrap_or(0) as u8);
        if !r.general.is_empty() && self.title.tolerances.trim().is_empty() && !r.general.contains(&self.general) {
            // the nearest one that is not looser, for that could make the part wrong
            let to = r.general.iter().copied().filter(|g| (*g as u8) <= self.general as u8).max_by_key(|g| *g as u8).or_else(|| r.general.iter().copied().min_by_key(|g| *g as u8)).unwrap_or_default();
            say(say!("General tolerances are ISO 2768-{}", self.general.letter()), say!("Your company uses {}.", list(&r.general.iter().map(|g| format!("ISO 2768-{}", g.letter())).collect::<Vec<_>>())), field(Cell::Tolerances), Some(Fix::General(to)));
        }
        if !r.general.is_empty() && !self.title.tolerances.trim().is_empty() && self.unit == Unit::Mm && !r.general.iter().any(|g| bare(&self.title.tolerances) == bare(&format!("ISO 2768-{}", g.letter()))) {
            say(say!("General tolerances are “{}”", self.title.tolerances), say!("Your company uses {}.", list(&r.general.iter().map(|g| format!("ISO 2768-{}", g.letter())).collect::<Vec<_>>())), field(Cell::Tolerances), Some(Fix::General(if r.general.contains(&self.general) { self.general } else { r.general[0] })));
        }
        for (want, c, is) in [(&r.surfaces, Cell::Surfaces, &self.title.surfaces), (&r.edges, Cell::Edges, &self.title.edges)] {
            let Some(w) = want else { continue };
            // numbers in the other unit are wrong only because of that, and right again with it
            if self.unit != r.unit.unwrap_or_default() || alike(w, is) { continue; }
            let what = match (c, is.trim().is_empty()) { (Cell::Surfaces, true) => say!("Nothing is said about other surfaces"), (Cell::Surfaces, _) => say!("Other surfaces are “{is}”"), (_, true) => say!("Nothing is said about other edges"), _ => say!("Other edges are “{is}”") };
            say(what, say!("Your company writes “{w}”."), field(c), Some(Fix::Cell(c, w.clone())));
        }
        let more = self.more();
        for n in &r.need {
            let (on, is) = match n {
                Need::Cell(c) => (field(*c), self.cell(*c, all)),
                Need::Own(n) => { let i = more.iter().position(|m| m.0.trim().eq_ignore_ascii_case(n.trim())); (On::Field((Cell::ALL.len() + i.unwrap_or(0)) as u8), i.map_or(String::new(), |i| more[i].1.clone())) }
            };
            if !is.trim().is_empty() { continue; }
            let fix = match n { Need::Cell(Cell::By) if !hands.by.trim().is_empty() => Some(Fix::Cell(Cell::By, hands.by.trim().into())), Need::Cell(Cell::Date) if !hands.date.is_empty() => Some(Fix::Cell(Cell::Date, hands.date.clone())), Need::Cell(Cell::Revision) => Some(Fix::Cell(Cell::Revision, "0".into())), _ => None };
            let why = match n {
                Need::Cell(Cell::Material) => say!("Choose a material for the part, or write it into the field."),
                Need::Cell(Cell::Mass) => say!("The mass comes from the material of the part. Choose one, or write it into the field."),
                _ => say!("Your company wants this field filled in. Click on it and write."),
            };
            say(say!("The field “{}” is empty", n.name()), why, on, fix);
        }
        if let Some(p) = &r.number && let is = self.title.number.trim() && !is.is_empty() {
            let p: Vec<char> = p.trim().chars().collect();
            if !matches(&p, &is.chars().collect::<Vec<_>>()) { say(say!("The drawing number is “{is}”"), say!("Numbers of your company look like {}. # stands for a figure and @ for a letter.", p.iter().collect::<String>()), field(Cell::Number), shaped(&p, is).map(|t| Fix::Cell(Cell::Number, t))); }
        }
        if !r.materials.is_empty() {
            let names = if r.materials.len() > 6 { say!("{} and {} more", Said::name(r.materials[..5].join(", ")), r.materials.len() - 5) } else { list(&r.materials) };
            // one written into the title block goes before that of the part
            let own = self.title.material.trim();
            let one = !own.is_empty() || all.all.iter().all(|b| b.material == all.all[0].material);
            let l: Vec<(&str, &str)> = if !own.is_empty() { vec![("", own)] } else { all.all.iter().map(|b| (if one { "" } else { &b.name[..] }, b.material.trim())).collect() };
            let mut seen: Vec<&str> = vec![];
            for (who, m) in l {
                if m.is_empty() || seen.contains(&m) || r.materials.iter().any(|x| x.trim() == m) { continue; }
                seen.push(m);
                let same: Vec<&String> = r.materials.iter().filter(|x| bare(x) == bare(m)).collect();
                let fix = if one && let [x] = same[..] { Some(Fix::Cell(Cell::Material, x.trim().to_string())) } else { None };
                let what = if who.is_empty() { say!("The material is {m}") } else { say!("{who} is made of {m}") };
                let why = if same.is_empty() { say!("Your company uses {names}. Choose one of them for the part.") } else { say!("Your company writes it {}.", same[0].trim()) };
                say(what, why, field(Cell::Material), fix);
            }
        }
        if r.finest.is_some() || !r.fits.is_empty() {
            let d = self.draw(all);
            for q in &self.sizes {
                if let Tolerance::Fit { code, .. } = &q.tolerance && !r.fits.is_empty() && !r.fits.iter().any(|f| f.trim() == code.trim()) {
                    // spaces only: H and h are not the same
                    let same = r.fits.iter().find(|f| f.chars().filter(|c| !c.is_whitespace()).eq(code.chars().filter(|c| !c.is_whitespace())));
                    say(say!("A size has the fit {code}"), say!("Your company uses {}, as it has gauges and reamers for them.", list(&r.fits)), On::Size(q.id), same.map(|f| Fix::Code(q.id, f.trim().into())));
                }
                let Some(f) = r.finest else { continue };
                let wide = match &q.what {
                    Measure::Frame { value, .. } => Some(*value),
                    Measure::Angle { .. } | Measure::Turn { .. } => None,
                    _ => d.sizes.iter().find(|m| m.size == q.id).and_then(|m| q.tolerance.limits(m.value).ok()?).map(|(a, b)| a - b),
                };
                if let Some(w) = wide && w < f - 1e-9 { say(say!("A tolerance is {} wide", self.zone(w)), say!("Your company makes nothing closer than {}. Allow more, if the part still works.", self.zone(f)), On::Size(q.id), None); }
            }
        }
        out
    }

    fn on_paper(&self, all: &Solids, p: Paper, scale: Option<f64>) -> Sheet { let mut t = self.clone(); t.change(all, p, p.least() || self.upright && !self.paper.least(), scale, t.third); t }
    /// The smallest allowed paper on which everything still fits as large as it is drawn now, else the largest.
    fn best_paper(&self, all: &Solids, l: &[Paper]) -> Paper {
        let mut l: Vec<Paper> = l.iter().copied().filter(|p| !l.iter().any(|q| q.american() == self.paper.american()) || p.american() == self.paper.american()).collect();
        let area = |p: &Paper| { let s = p.size(false); s.x * s.y };
        l.sort_by(|a, b| area(a).total_cmp(&area(b)));
        l.iter().copied().find(|p| area(p) >= 0.49 * area(&self.paper) && self.on_paper(all, *p, Some(self.scale)).clear(all)).or(l.last().copied()).unwrap_or(self.paper)
    }
    /// The allowed scale nearest to the one it has with which everything fits.
    fn best_scale(&self, all: &Solids, l: &[f64]) -> f64 {
        let mut l = l.to_vec();
        l.sort_by(|a, b| (a / self.scale).ln().abs().total_cmp(&(b / self.scale).ln().abs()));
        let fits = |s: f64| { let mut t = self.clone(); t.change(all, t.paper, t.upright, Some(s), t.third); t.clear(all) };
        l.iter().copied().find(|s| fits(*s)).or_else(|| l.iter().copied().reduce(f64::min)).unwrap_or(self.scale)
    }

    /// Does what a [`Breach`] proposes.
    pub fn mend(&mut self, all: &Solids, fix: &Fix) {
        match fix {
            Fix::Paper(p) => { let t = self.on_paper(all, *p, Some(self.scale)); *self = if t.clear(all) { t } else { self.on_paper(all, *p, None) }; }
            Fix::Scale(s) => self.change(all, self.paper, self.upright, Some(*s), self.third),
            Fix::ViewScale(v, s) => { if let Some(v) = self.view_mut(*v) { v.scale = Some(*s); } self.arrange(all, crate::draw::Arrange::New); }
            Fix::Unit(u) => self.set_unit(all, *u, self.both),
            Fix::Third(t) => self.change(all, self.paper, self.upright, Some(self.scale), *t),
            Fix::Pen(p) => { self.pen = *p; self.arrange(all, crate::draw::Arrange::All); }
            Fix::General(g) => { self.general = *g; self.title.tolerances.clear(); }
            Fix::Cell(c, t) => { if let Some(f) = self.title.field_mut(*c) { f.clone_from(t); } }
            Fix::Code(q, t) => if let Some(q) = self.get_mut(*q) && let Tolerance::Fit { code, .. } = &mut q.tolerance { code.clone_from(t); },
        }
    }
    /// Mends everything that can be mended, and says how much that was.
    pub fn mend_all(&mut self, all: &Solids, hands: &Hands) -> usize {
        let mut n = 0;
        // one may bring up the next, such as a smaller paper another scale; none of them twice
        let mut done: Vec<Fix> = vec![];
        while done.len() < 200 {
            let Some(f) = self.breaches(all, hands).into_iter().filter_map(|b| b.fix).find(|f| !done.contains(f)) else { break };
            self.mend(all, &f);
            done.push(f);
            n += 1;
        }
        n
    }
}

impl Drawing {
    /// How high the lowest letters of its sizes are.
    pub fn least_letters(&self) -> Option<f64> { self.items.iter().filter(|i| matches!(i.of, Tag::Size(_))).filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.h) } else { None }).reduce(f64::min) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chars(t: &str) -> Vec<char> { t.chars().collect() }

    #[test]
    fn patterns() {
        for (p, t, yes) in [("AB-####", "AB-0123", true), ("AB-####", "AB-012", false), ("AB-####", "AB-01234", false), ("@@-#*", "XY-1", true), ("@@-#*", "XY-1 b c", true), ("*", "", true), ("*-##", "a-b-12", true), ("*-##", "a-b-1", false), ("#", "٣", false), ("", "a", false)] { assert_eq!(matches(&chars(p), &chars(t)), yes, "{p} {t}"); }
        let long = "a".repeat(20_000);
        assert!(!matches(&chars("*a*a*a*a*a*b"), &chars(&long)));
        assert_eq!(shaped(&chars("AB-####"), "ab 0123").as_deref(), Some("AB-0123"));
        assert_eq!(shaped(&chars("AB-####"), "ac 0123"), None);
        assert_eq!(shaped(&chars("AB-####"), "ab 01234"), None);
        assert_eq!(shaped(&chars("@-*"), " x-7b ").as_deref(), Some("X-7B"));
    }
    #[test]
    fn layers_get_names_a_reader_takes() { for (a, b) in [("Maße 1", "Masse_1"), ("KONTUR", "KONTUR"), ("  ", "0"), ("a/b:c", "a_b_c")] { assert_eq!(layer_name(a), b); } assert_eq!(layer_name(&"x".repeat(40)).len(), 31); }
    #[test]
    fn the_same_in_other_words() { assert!(alike("Ra 3,2", "ra3.2") && alike("-0.3", "−0.3") && !alike("Ra 3.2", "Ra 6.3")); assert_eq!(bare("EN AW-6082"), bare("en aw 6082")); }
}
