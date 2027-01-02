//! What winds around an axis: coils of Fusion, and helixes that a shape is led along.
use ecad_say::word;
use super::*;
use cadmpeg_ir::design::ops::surface::{CurveDefinition, CurveFeature};
use cadmpeg_ir::design::ops::swept::{Apex, HelicalSection, HelicalSweep, Helix, HelixLaw, HelixShape, HelixStart, HelixTaper, SectionPlacement, SectionShape, SpiralLaw};
use cadmpeg_ir::design::options::Hand;

const LOUD: &str = "EXCHANGE_LOUD";

/// A place, what is ahead of it, and its axis.
type Stood = (Vec3, Vec3, Vec3);
fn stood(f: &FrameValue) -> Stood { (point3(f.origin), vec3(f.x_axis.as_raw()), vec3(f.z_axis.as_raw())) }

/// A helix or a spiral in the words of the part, apart from where it stands.
#[derive(Clone)]
struct Wound { d: Said, taper: Option<Said>, flat: bool, h: Option<Said>, pitch: Option<Said>, n: Option<Said>, turn: Said, left: Option<bool> }

impl Wound {
    /// The height, where the file names it or it follows from the two others.
    fn high(&self) -> Option<Said> { self.h.clone().or_else(|| Some(self.pitch.as_ref()?.by(self.n.as_ref()?, '*'))) }
}

impl Maker<'_> {
    fn wound(&self, h: &Helix) -> Option<Wound> {
        let (d, turn) = match h.start.as_ref()? {
            HelixStart::Radius { radius, angle } => (match radius.as_ref()? { RadialDimension::Radius(r) => self.sums.len(r)?.times(2.0), RadialDimension::Diameter(d) => self.sums.len(d)? }, angle.as_ref().and_then(|a| self.sums.angle(a)).unwrap_or_else(|| Said::plain(0.0))),
            _ => return None,
        };
        let left = h.hand.as_ref().and_then(|h| if let cadmpeg_ir::design::dimension::Dimension::Literal(h) = h { Some(*h == Hand::Left) } else { None });
        let mut w = Wound { d, taper: None, flat: false, h: None, pitch: None, n: None, turn, left };
        match &h.shape {
            HelixShape::Helix { law, taper } => {
                match law.as_ref()? {
                    HelixLaw::PitchHeight { pitch, height } => { w.pitch = self.sums.len(pitch.as_ref()?); w.h = self.sums.len(height.as_ref()?); }
                    HelixLaw::PitchTurns { pitch, turns } => { w.pitch = self.sums.len(pitch.as_ref()?); w.n = self.sums.count_of(turns.as_ref()?); }
                    HelixLaw::HeightTurns { height, turns } => { w.h = self.sums.len(height.as_ref()?); w.n = self.sums.count_of(turns.as_ref()?); }
                    HelixLaw::Native(_) => return None,
                }
                w.taper = match taper { None => None, Some(HelixTaper::Angle(a)) => self.sums.angle(a).filter(|a| a.v.abs() > 1e-9), Some(HelixTaper::Growth(_) | HelixTaper::Radius(_)) => return None };
            }
            HelixShape::Spiral { law } => {
                w.flat = true;
                match law.as_ref()? {
                    SpiralLaw::PitchTurns { pitch, turns } => { w.pitch = self.sums.len(pitch.as_ref()?); w.n = self.sums.count_of(turns.as_ref()?); }
                    _ => return None,
                }
            }
            HelixShape::Native(_) => return None,
        }
        // two of the three have to be there
        ([&w.h, &w.pitch, &w.n].iter().filter(|s| s.is_some()).count() >= 2).then_some(w)
    }

    /// It as a step, standing on `f` and beginning `up` above it.
    fn winding(&mut self, w: &Wound, (o, x, z): Stood, up: f64, left: bool, grow: f64) -> Option<st::Curve> {
        let o = o + z * up;
        let (on, frame) = self.on(o, z)?;
        let (c, u) = (frame.to_local(o), frame.dir_to_local(x));
        let flip = frame.z().dot(z) < 0.0;
        // turned about the axis the way it goes, which is the other way round where that is down
        let turn = if flip { w.turn.minus() } else { w.turn.clone() };
        let base = u.y.atan2(u.x).to_degrees();
        // what was only measured may be off by a hair
        let base = Said::plain(if (base - base.round()).abs() < 1e-5 { base.round() } else { base });
        let turn = if base.v.abs() < 1e-9 { turn } else if turn.v.abs() < 1e-9 && turn.sum.is_none() { base } else { base.plus(&turn) };
        let mut k = st::Curve { on, how: if w.flat { st::Bow::Spiral } else { st::Bow::Helix }, x: Said::plain(c.x).num(), y: Said::plain(c.y).num(), d: w.d.num(), turn: turn.num(), left, flip, ..Default::default() };
        if let Some(p) = &w.pitch { k.pitch = p.num(); }
        if let Some(n) = &w.n { k.n = n.num(); }
        if !w.flat {
            let h = w.high()?;
            k.h = h.num();
            k.counted = w.n.is_some();
            if let Some(t) = &w.taper { k.d2 = Some(w.d.plus(&h.by(&t.map(|v| v.to_radians().tan(), "tan"), '*').times(2.0 * grow)).num()); }
        }
        Some(k)
    }

    /// A coil: a round, square or three-sided wire around an axis.
    pub(super) fn coil(&mut self, e: &HelicalSweep) -> Vec<Way> {
        let result = self.result(&e.output);
        let HelicalSection::Generated { shape, placement } = &e.section else { return vec![] };
        let (Some(w), Some(f)) = (self.wound(&e.helix), e.helix.placement.resolved.clone()) else { return vec![] };
        let size = |m: &Self, d: &Option<cadmpeg_ir::design::dimension::Dimension<cadmpeg_ir::scalar::PositiveLength>>| d.as_ref().and_then(|d| m.sums.len(d));
        let (thick, hole) = match shape { SectionShape::Circle { diameter, inner_diameter } => (size(self, diameter), size(self, inner_diameter)), SectionShape::Square { size: s } | SectionShape::Triangle { size: s, .. } => (size(self, s), None), SectionShape::Native(_) => (None, None) };
        let Some(t) = thick else { return vec![] };
        if std::env::var_os(LOUD).is_some() { eprintln!("a coil: d {} h {:?} pitch {:?} n {:?} taper {:?} wire {} {placement:?} at {:?}", w.d.v, w.h, w.pitch, w.n, w.taper, t.v, f.origin); }
        // The diameter is that of the middle, the outside or the inside of the wire.
        let mid = |k: f64| if k == 0.0 { w.d.clone() } else { w.d.plus(&t.times(k)) };
        let ds = match placement { Some(SectionPlacement::Inside) => vec![mid(-1.0), mid(0.0)], Some(SectionPlacement::Outside) => vec![mid(1.0), mid(0.0)], _ => vec![mid(0.0)] };
        let mut ways = vec![];
        for d in ds { for up in [0.0, t.v * 0.5] { for left in match w.left { Some(l) => vec![l], None => vec![false, true] } { for grow in if w.taper.is_some() { &[1.0, -1.0][..] } else { &[1.0] } {
            let w = Wound { d: d.clone(), ..w.clone() };
            let Some(c) = self.winding(&w, stood(&f), up, left, *grow) else { continue };
            // how high it is may count the wire
            for less in [0.0, 1.0] {
                if less > 0.0 && (w.flat || w.h.is_none()) { continue; }
                let mut c = c.clone();
                if less > 0.0 { let Some(h) = w.high().map(|h| h.plus(&t.minus())).filter(|h| h.v > 1e-6) else { continue }; c.h = h.num(); }
                match shape {
                    SectionShape::Circle { .. } => ways.push(vec![Does::Curve(c), Does::Sweep(st::Sweep { along: BEFORE, axial: w.taper.is_none() && !w.flat, wire: Some(t.num()), wall: hole.as_ref().map(|i| t.plus(&i.minus()).times(0.5).num()), result: result.clone(), ..Default::default() })]),
                    _ => {
                        let Some(s) = self.bar(shape, &t) else { continue };
                        ways.push(vec![Does::Curve(c), Does::Sketch(s), Does::Sweep(st::Sweep { of: BEFORE, along: BEFORE, put: true, axial: w.taper.is_none() && !w.flat, result: result.clone(), ..Default::default() })]);
                    }
                }
            }
        } } } }
        ways
    }
    /// The outline of a wire that is not round, seen along it: to the right is away from the axis.
    fn bar(&self, shape: &SectionShape, t: &Said) -> Option<st::Sketch> {
        let mut s = Sketch::new();
        let (a, h) = (t.v, t.v / 2.0);
        let corners = match shape {
            SectionShape::Square { .. } => vec![(-h, -h), (h, -h), (h, h), (-h, h)],
            // as high as it says, with its middle on the line
            SectionShape::Triangle { apex, .. } => { let (k, w) = (if *apex == Some(Apex::Inward) { -1.0 } else { 1.0 }, a / 3f64.sqrt()); vec![(h * k, 0.0), (-h * k, w * k), (-h * k, -w * k)] }
            _ => return None,
        };
        let p: Vec<app_sketch::PointId> = corners.into_iter().map(|(x, y)| s.add_point(Point2::new(x, y)).ok()).collect::<Option<_>>()?;
        for i in 0..p.len() { s.line(p[i], p[(i + 1) % p.len()]).ok()?; }
        for q in &p { s.set_fixed(*q, true); }
        Some(st::Sketch { on: On::Top, draw: st::Drawing(s), ..Default::default() })
    }

    /// A helix by itself changes no solid. It stays as a step that others go along.
    pub(super) fn bow(&mut self, name: &str, id: &FeatureId, c: &CurveFeature) -> Option<How> {
        let CurveDefinition::Helix(h) = &c.definition else { return None };
        // SolidWorks winds it around a circle in a sketch, and only that one says exactly where it is and how wide
        let ring = super::places::picks(&h.placement).cloned().collect::<Vec<_>>().into_iter().find_map(|p| {
            let PickTarget::SketchEntity(e) = &p.target else { return None };
            let sit = self.sit(&self.ir.design.sketch_entities.iter().find(|x| x.id == *e)?.sketch.clone())?;
            let s = &sit.drawn.sketch;
            let app_sketch::Entity::Circle { c, r } = s.entity(*sit.drawn.lines.get(e)?)? else { return None };
            let c = s.point(c)?;
            Some((sit.frame.to_world(Vec3::new(c.x, c.y, 0.0)), sit.frame.z(), r))
        });
        let exact = |(mut w, f): (Wound, FrameValue)| {
            let (mut o, x, mut z) = stood(&f);
            if let Some((c, n, r)) = ring {
                if (w.d.v - 2.0 * r).abs() < 1e-3 { w.d = Said::plain(2.0 * r); }
                if o.dist(c) < 1e-4 { o = c; }
                if n.cross(z).norm() < 1e-5 { z = if n.dot(z) < 0.0 { -n } else { n }; }
            }
            (w, (o, x, z))
        };
        Some(match self.wound(h).zip(h.placement.resolved.clone()).map(exact).and_then(|(w, f)| self.winding(&w, f, 0.0, w.left.unwrap_or(false), 1.0)).and_then(|c| self.helper(name, Does::Curve(c))) {
            Some(s) => { self.made.insert(id.clone(), vec![s]); How::Same }
            None => How::Left(word!("How it winds is not known.").into()),
        })
    }
}
