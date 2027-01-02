//! Thin walls. The part has no word for them, but its sketches have copies at a distance: the wall is drawn once more around
//! the line it follows, and one size in that sketch sets how thick it is.
use ecad_say::{plain, word};
use super::*;
use cadmpeg_ir::design::options::{BodyForm, NativeOption, ThinWall};
use app_sketch::PointId;

/// Lines that run in one row, closed or open.
type RowOf = Vec<EntityId>;
/// How far the wall reaches to one side and to the other.
type Reach = (Option<Said>, Option<Said>);

/// Which walls an extrude is looked at with.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Walls { /** Thin by the setting of the step. */ Own, /** Drawn as a wall where the file says there is one. */ Told, /** Drawn as one although it does not. */ Guessed }

/// How a step stands to its lines when it is a thin wall.
#[derive(Clone)]
pub(super) struct Thin { t: Num, stands: st::Stands, lines: Vec<u32> }
impl Thin {
    pub(super) fn put(&self, e: &mut st::Extrude) { (e.thin, e.stands, e.lines, e.shapes) = (Some(self.t.clone()), self.stands.clone(), self.lines.clone(), vec![]); }
    pub(super) fn turn(&self, e: &mut st::Revolve) { (e.thin, e.stands, e.lines, e.shapes) = (Some(self.t.clone()), self.stands.clone(), self.lines.clone(), vec![]); }
}
/// The setting that is meant by a reach. What reaches unlike to both sides has none.
fn setting(r: &Reach, rows: &[RowOf]) -> Option<Thin> {
    let (t, stands) = match r {
        (Some(a), None) => (a.clone(), st::Stands::In),
        (None, Some(b)) => (b.clone(), st::Stands::Out),
        (Some(a), Some(b)) if (a.v - b.v).abs() < 1e-9 => (a.times(2.0), st::Stands::Middle),
        _ => return None,
    };
    (t.v > 1e-6).then(|| Thin { t: t.num(), stands, lines: rows.iter().flatten().map(|l| l.number()).collect() })
}

impl Maker<'_> {
    /// The drawing of an extrude with each setting that its wall may have.
    pub(super) fn own_walls(&mut self, e: &Extrude, name: &str, id: &FeatureId) -> Vec<(Sit, Option<Vec<st::Region>>, Option<Thin>)> {
        let thick = match self.thick(e) { Some(t) => t, None if self.marked(e, name) && e.output.body.is_none() => self.maybe(e, name, id, false), None => return vec![] };
        let Some((sit, rows)) = self.rows_of(target(&e.profile)) else { return vec![] };
        thick.iter().filter_map(|r| setting(r, &rows)).map(|t| (sit.clone(), None, Some(t))).collect()
    }
    /// The same for lines that are turned.
    pub(super) fn turned_walls(&mut self, of: &[Picked], t: &Thickness) -> Vec<(Sit, Thin)> {
        let thick = self.reaches(t);
        let Some((sit, rows)) = self.rows_of(of) else { return vec![] };
        thick.iter().filter_map(|r| setting(r, &rows)).map(|t| (sit.clone(), t)).collect()
    }
    /// Above its sketch and below it a wall may have two thicknesses: that takes two steps.
    pub(super) fn two_walls(&mut self, e: &Extrude) -> Vec<Way> {
        let Some(BodyForm::Thin(ThinWall { thickness, start: Some(back), .. })) = &e.output.body else { return vec![] };
        let Some(Span::Between { start, end }) = &e.span else { return vec![] };
        let far = |l: &Limit<cadmpeg_ir::scalar::Length>| if let Limit::Amount(a) = l { self.sums.len(a) } else { None };
        let (Some(lo), Some(hi)) = (far(start), far(end)) else { return vec![] };
        let (a, b) = (self.reaches(thickness), self.reaches(back));
        let Some((sit, rows)) = self.rows_of(target(&e.profile)) else { return vec![] };
        let mut up = vec3(sit.plane.z_axis.as_raw()).dot(sit.frame.z()) > 0.0;
        if let Some(ExtrudeDirection::ProfileNormal { reversed: Some(r) }) = &e.direction && self.sums.is(r) { up = !up; }
        let result = self.result(&e.output);
        let one = |t: &Thin, h: &Said, up: bool, result: Blend| { let mut x = st::Extrude { of: sit.step, h: h.num(), flip: (result == Blend::Cut) == up, result, ..Default::default() }; t.put(&mut x); Does::Extrude(x) };
        let mut ways = vec![];
        for x in a.iter().filter_map(|r| setting(r, &rows)) { for y in b.iter().filter_map(|r| setting(r, &rows)) { for second in if result == Blend::New { vec![Blend::Join, Blend::New] } else { vec![result.clone()] } {
            ways.push(vec![one(&x, &hi, up, result.clone()), one(&y, &lo, !up, second)]);
        } } }
        ways
    }
    /// Whether SolidWorks says that it is a thin step.
    fn marked(&self, e: &Extrude, name: &str) -> bool { e.native_options.iter().any(|o| o.0.as_str().contains("thin")) || name.contains("薄壁") || name.to_lowercase().contains("thin") }
    /// The readings of how thick a wall is, `None` if there is no wall.
    fn thick(&self, e: &Extrude) -> Option<Vec<Reach>> {
        let old = || match e.native_options.iter().find(|(k, _)| k.as_str().ends_with("Side1WallThickness"))?.1 { NativeOption::Length(d) => self.sums.len(d), _ => None };
        let t = match &e.output.body {
            Some(BodyForm::Thin(ThinWall { thickness, .. })) => thickness,
            None if !target(&e.profile).is_empty() && target(&e.profile).iter().all(|p| matches!(p.target, PickTarget::SketchEntity(_))) => return old().map(|t| vec![(Some(t.clone()), None), (None, Some(t))]),
            _ => return None,
        };
        if let Thickness::OneSide { value: None, .. } = t { return Some(old().map_or(vec![], |t| vec![(Some(t.clone()), None), (None, Some(t))])); }
        Some(self.reaches(t))
    }
    pub(super) fn reaches(&self, t: &Thickness) -> Vec<Reach> {
        match t {
            Thickness::OneSide { value, .. } => { let Some(t) = value.as_ref().and_then(|v| self.sums.len(v)) else { return vec![] }; vec![(Some(t.clone()), None), (None, Some(t))] }
            Thickness::Symmetric(v) => { let Some(t) = self.sums.len(v) else { return vec![] }; let h = t.times(0.5); vec![(Some(h.clone()), Some(h)), (Some(t.clone()), Some(t))] }
            Thickness::Offsets { outside, inside } => { let (a, b) = (outside.as_ref().and_then(|v| self.sums.len(v)), inside.as_ref().and_then(|v| self.sums.len(v))); vec![(a.clone(), b.clone()), (b, a)] }
            Thickness::Native(_) => vec![],
        }
    }
    /// Drawings of the wall of a thin extrude. `None` if it is an extrude like others.
    pub(super) fn walls(&mut self, e: &Extrude, name: &str) -> Option<Vec<Sit>> {
        let thick = self.thick(e)?;
        Some(self.walled(e, name, thick))
    }
    /// SolidWorks has a mark for thin steps, but the file does not say what it stands for. The thickness is one of the sizes
    /// of the step, so each is tried: the solid of the file shows whether it is right.
    pub(super) fn maybe_walls(&mut self, e: &Extrude, name: &str, id: &FeatureId, any: bool) -> Vec<Sit> {
        if !any && !self.marked(e, name) { return vec![]; }
        let thick = self.maybe(e, name, id, any);
        self.walled(e, name, thick)
    }
    fn maybe(&mut self, e: &Extrude, name: &str, id: &FeatureId, any: bool) -> Vec<Reach> {
        let mut sizes = self.own(id).1;
        if !sizes.is_empty() { sizes.remove(0); }
        if any && sizes.is_empty() { sizes = self.apart_by(e); }
        if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{name}: a wall of {:?}?", sizes.iter().map(|s| s.v).collect::<Vec<_>>()); }
        let mut thick: Vec<Reach> = vec![];
        for t in sizes.into_iter().filter(|t| t.v > 1e-6) {
            if thick.iter().any(|(a, _)| a.as_ref().is_some_and(|a| (a.v - t.v).abs() < 1e-9)) { continue; }
            thick.extend([(Some(t.clone()), None), (None, Some(t.clone())), (Some(t.times(0.5)), Some(t.times(0.5)))]);
            if thick.len() >= 9 { break; }
        }
        thick
    }
    /// How far the flat faces of the solid that comes out stand from the lines of the drawing: one of these is the wall.
    fn apart_by(&mut self, e: &Extrude) -> Vec<Said> {
        let Some((sit, rows)) = self.rows_of(target(&e.profile)) else { return vec![] };
        let (s, z) = (&sit.drawn.sketch, sit.frame.z());
        let lines: Vec<(Vec3, Vec3)> = rows.iter().flatten().filter_map(|l| { let [a, b] = s.entity(*l)?.ends()?; let at = |p| s.point(p).map(|p| sit.frame.to_world(Vec3::new(p.x, p.y, 0.0))); Some((at(a)?, at(b)?)) }).filter(|(a, b)| a.dist(*b) > 1e-6).collect();
        let flat: Vec<(Vec3, Vec3)> = self.ahead.iter().flatten().flat_map(|w| lies(&w.body).unwrap_or_default()).filter_map(|l| if let Sits::Plane { o, n } = l.sits { (n.dot(z).abs() < 1e-7).then_some((o, n)) } else { None }).collect();
        // The distance that shows at the most lines comes first, and a small one before a large one.
        let mut found: Vec<(f64, usize)> = vec![];
        for (a, b) in &lines {
            let mut own: Vec<f64> = flat.iter().filter(|(_, n)| ((*b - *a).normalized().unwrap_or(z)).dot(*n).abs() < 1e-7).map(|(o, n)| (*o - *a).dot(*n).abs()).filter(|d| *d > 1e-3).collect();
            own.sort_by(f64::total_cmp);
            own.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
            for d in own { match found.iter_mut().find(|f| (f.0 - d).abs() < 1e-5) { Some(f) => f.1 += 1, None => found.push((d, 1)) } }
        }
        found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.total_cmp(&b.0)));
        found.into_iter().take(3).map(|(d, _)| Said::plain(if (d - (d * 1e4).round() / 1e4).abs() < 1e-7 { (d * 1e4).round() / 1e4 } else { d })).collect()
    }
    fn walled(&mut self, e: &Extrude, name: &str, thick: Vec<Reach>) -> Vec<Sit> {
        let Some((sit, rows)) = self.rows_of(target(&e.profile)) else { return vec![] };
        let Some(Does::Sketch(st::Sketch { on, .. })) = self.part.step(sit.step).map(|s| s.does.clone()) else { return vec![] };
        let mut out = vec![];
        for (a, b) in thick {
            // Around holes the wall may lie on the other side than around the outline.
            let shut = rows.iter().any(|r| closed(&sit.drawn.sketch, r));
            for turned in if rows.len() > 1 && shut { vec![false, true] } else { vec![false] } {
                let Some(s) = wall(&sit.drawn.sketch, &rows, &a, &b, turned) else { if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{name}: no wall around {} rows of {:?}", rows.len(), rows.iter().map(Vec::len).collect::<Vec<_>>()); } continue };
                let label = if name.is_empty() { word!("Wall").to_string() } else { plain!("{name} wall") };
                let Some(step) = self.helper(&label, Does::Sketch(st::Sketch { on: on.clone(), draw: st::Drawing(s.clone()), ..Default::default() })) else { continue };
                self.spare(step);
                out.push(Sit { step, drawn: Arc::new(Drawn { sketch: s, turn: sit.drawn.turn.clone(), lines: HashMap::new(), missing: vec![], left: 0, kept: 0 }), frame: sit.frame, plane: sit.plane.clone() });
            }
        }
        out
    }
    pub(super) fn rows_of(&mut self, p: &[Picked]) -> Option<(Sit, Vec<RowOf>)> {
        let mut rows: Vec<RowOf> = vec![];
        let mut loose: RowOf = vec![];
        let (mut id, mut lines) = (None, vec![]);
        for q in p {
            match &q.target {
                PickTarget::SketchRegion { sketch, region } => { id.get_or_insert(sketch.clone()); for l in std::iter::once(&region.outer).chain(&region.holes) { lines.push((true, l.iter().map(|u| u.entity.clone()).collect::<Vec<_>>())); } }
                PickTarget::Sketch(k) => { id.get_or_insert(k.clone()); for e in self.ir.design.sketch_entities.iter().filter(|x| x.sketch == *k && x.construction != Some(true) && !matches!(x.definition.solved_curve(), Some(PlanarCurve::Point(_)))) { lines.push((false, vec![e.id.clone()])); } }
                PickTarget::SketchEntity(e) => { id.get_or_insert(self.ir.design.sketch_entities.iter().find(|x| x.id == *e)?.sketch.clone()); lines.push((false, vec![e.clone()])); }
                _ => return None,
            }
        }
        let sit = self.sit(&id?)?;
        for (whole, l) in lines { for e in &l { let k = *sit.drawn.lines.get(e)?; if !whole { loose.push(k); } } if whole { rows.push(l.iter().filter_map(|e| sit.drawn.lines.get(e).copied()).collect()); } }
        // Loose lines go together where they touch.
        let s = &sit.drawn.sketch;
        let ends = |e: EntityId| s.entity(e).and_then(|e| e.ends());
        while let Some(e) = loose.pop() {
            let mut row = vec![e];
            while let Some(i) = loose.iter().position(|l| ends(*l).is_some_and(|a| row.iter().filter_map(|r| ends(*r)).flatten().any(|p| a.contains(&p)))) { row.push(loose.remove(i)); }
            rows.push(row);
        }
        Some((sit, rows))
    }
}

/// The two loose ends of a row; none if it is closed.
fn tips(s: &Sketch, row: &[EntityId]) -> Vec<PointId> {
    let all: Vec<PointId> = row.iter().filter_map(|e| s.entity(*e).and_then(|e| e.ends())).flatten().collect();
    all.iter().copied().filter(|p| all.iter().filter(|q| *q == p).count() == 1).collect()
}
fn closed(s: &Sketch, row: &[EntityId]) -> bool { tips(s, row).is_empty() }

fn wall(from: &Sketch, rows: &[RowOf], a: &Option<Said>, b: &Option<Said>, turned: bool) -> Option<Sketch> {
    let mut s = from.clone();
    let used: Vec<EntityId> = rows.iter().flatten().copied().collect();
    for e in from.entities() { if !used.contains(&e.id) { s.set_help(e.id, true); } }
    for (i, row) in rows.iter().enumerate() {
        let open = tips(&s, row);
        let k = if turned && i > 0 { -1.0 } else { 1.0 };
        let mut side = |d: &Said, k: f64| -> Option<Vec<PointId>> {
            let m = s.offset(row, d.v.abs() * k * d.v.signum(), None).inspect_err(|e| if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("the wall of {} lines, {}: {e:?}", row.len(), d.v * k) }).ok()?;
            if let Some(c) = m.size { s.set_text(c, d.sum.clone()); }
            Some(m.pts)
        };
        let (p, q) = (match a { Some(d) => Some(side(d, k)?), None => None }, match b { Some(d) => Some(side(d, -k)?), None => None });
        if p.is_some() && q.is_some() { for e in row { s.set_help(*e, true); } }
        if open.len() != 2 { continue; }
        // The ends of the wall.
        let own = |s: &Sketch, to: PointId| { let at = s.point(to)?; open.iter().copied().min_by(|a, b| { let d = |p: &PointId| s.point(*p).map_or(f64::INFINITY, |q| q.dist(at)); d(a).total_cmp(&d(b)) }) };
        for last in [false, true] {
            let tip = |l: &Vec<PointId>| if last { l.last().copied() } else { l.first().copied() };
            let (x, y) = match (&p, &q) { (Some(p), Some(q)) => (tip(p)?, tip(q)?), (Some(p), None) | (None, Some(p)) => { let t = tip(p)?; (t, own(&s, t)?) } _ => return None };
            s.line(x, y).ok()?;
        }
    }
    Some(s)
}
