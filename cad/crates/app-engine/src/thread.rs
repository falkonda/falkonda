//! Threads in bores and on shafts. Most of them are only drawn: the bore has the size of the drill, the shaft that of the
//! thread, and that is what a machine shop needs. For a 3D printer the grooves are cut for real.
//!
//! The form is that of ISO 68-1: flanks of 60 degrees, and flat crests and roots. Pipe threads have their own, and some of them run together
//! by 1 in 16. The round crests of those of 55 degrees are cut flat.
use ecad_say::{say};
use crate::fault::{Do, Fault, Mend, Stop, no};
use crate::run::{Made, Run, at, mm};
use crate::store::Mix;
use app_doc::names::{Body as Name, Face, Side};
use app_doc::Part;
use app_doc::steps::{Does, Fit, Mirror, Pattern, Step, Thread};
use app_doc::tables::{INCHES, PIPES, Pipe, RUNS, SCREWS, Screw, pipe, screw};
use kern_math::{Frame, Point2, Vec3};
use kern_occt::Occt;
use kern_occt::show::{Sits, lies, trace};
use kern_script::kernel::{BoolOp, Kernel, KernelError, Path, Profile, Seg2, Seg3};
use rayon::prelude::*;
use std::f64::consts::PI;

/// The shape of a groove, in turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// How far each flank leans, in degrees.
    pub flank: f64,
    /// From the crest of a screw to where its groove and its ridge are equally wide, to where the crest of a nut is, and to its own root.
    pub half: f64, pub nut: f64, pub deep: f64,
}
/// ISO 68-1 and ASME B1.1.
pub const SCREW: Form = Form { flank: 30.0, half: 0.324_759_526, nut: 0.541_265_877, deep: 0.613_434 };
/// ISO 228-1 and ISO 7-1.
const WHITWORTH: Form = Form { flank: 27.5, half: 0.320_163_5, nut: 0.640_327, deep: 0.640_327 };
/// ASME B1.20.1.
const NPT: Form = Form { flank: 30.0, half: 0.4, nut: 0.8, deep: 0.8 };

/// A thread of any table: how wide it is outside, the drill for its bore, and whether it runs together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind { pub name: &'static str, pub d: f64, pub pitch: f64, pub tap: f64, pub form: Form, /** Runs together by 1 in 16. */ pub pipe: Option<&'static Pipe> }
impl From<&'static Screw> for Kind { fn from(s: &'static Screw) -> Self { Self { name: s.name, d: s.d, pitch: s.pitch, tap: s.tap, form: SCREW, pipe: None } } }
impl From<&'static Pipe> for Kind { fn from(p: &'static Pipe) -> Self { Self { name: p.name, d: p.d, pitch: p.pitch, tap: p.tap, form: if p.flank() == 30.0 { NPT } else { WHITWORTH }, pipe: Some(p) } } }
impl Kind {
    pub fn named(name: &str) -> Option<Self> { screw(name).map(Self::from).or_else(|| pipe(name).map(Self::from)) }
    pub fn tapers(&self) -> bool { self.pipe.is_some_and(Pipe::tapers) }
    /// From where to where a face may be wide that takes it with this pitch.
    fn takes(&self, pitch: f64, hollow: bool) -> (f64, f64) { if hollow { let inner = self.d - 2.0 * self.form.nut * pitch; (inner - 0.3 * pitch, inner + 0.45 * pitch) } else { (self.d - 0.3 * pitch, self.d + 1e-3) } }
    fn fits(&self, d: f64, hollow: bool) -> bool { let (a, b) = self.takes(self.pitch, hollow); (a..=b).contains(&d) }
}

/// Where a thread runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Winding {
    pub body: Name,
    /// The middle of the end where it begins, and the way along it.
    pub o: Vec3, pub d: Vec3,
    /// How far the round face itself is from the axis.
    pub face: f64,
    /// From the axis to the crest and to the root of the thread on a screw.
    pub crest: f64, pub root: f64,
    pub pitch: f64, pub len: f64, pub left: bool, pub hollow: bool,
    /// Where around the axis the groove goes through the end where it begins, in degrees from [`about`].
    pub turn: f64,
    /// It leaves the material at its beginning, and at its end.
    pub open: (bool, bool),
    pub form: Form,
    /// How much further from the axis it gets with every millimetre along it. All distances from the axis are those where it begins.
    pub lean: f64,
}

/// Two directions square to an axis, as a flat place with this normal is drawn on.
fn about(d: Vec3) -> (Vec3, Vec3) { let x = crate::flat(Vec3::ZERO, d).x(); (x, d.cross(x)) }


/// A little more, so that the groove begins outside of the material.
const OVER: f64 = 0.06;

impl Winding {
    /// Where around the axis a point lies, in degrees.
    pub fn around(&self, p: Vec3) -> f64 { let ((x, y), v) = (about(self.d), p - self.o); v.dot(y).atan2(v.dot(x)).to_degrees() }
    /// Half of the groove along the axis, at this distance from it.
    fn half(&self, r: f64) -> f64 {
        let further = (r - (self.crest - self.form.half * self.pitch)) * self.form.flank.to_radians().tan();
        self.pitch / 4.0 + if self.hollow { -further } else { further }
    }
    /// From the axis to the crest of a nut that goes onto it.
    fn inner(&self) -> f64 { self.crest - self.form.nut * self.pitch }
    /// The four corners of the groove: distance from the axis, and along it.
    fn corners(&self) -> [(f64, f64); 4] {
        // but one turn must not run into the next one there
        let crest = if self.hollow { self.form.nut - self.form.half } else { self.form.half };
        let over = OVER.min(0.6 * (0.25 / self.form.flank.to_radians().tan() - crest)) * self.pitch;
        let (from, to) = if self.hollow { (self.inner() - over, self.crest) } else { (self.crest + over, self.root) };
        let (a, b) = (self.half(from), self.half(to));
        [(from, -a), (to, -b), (to, b), (from, a)].map(|(r, z)| (r + self.lean * z, z))
    }
    /// What it takes away from the material on every millimetre, all around.
    pub fn takes(&self, bore: f64) -> f64 {
        let (lo, hi) = if self.hollow { (bore, self.crest) } else { (self.root, self.crest.min(bore)) };
        let n = 400;
        (0..n).map(|i| { let r = lo + (hi - lo) * (i as f64 + 0.5) / n as f64; 2.0 * PI * r * 2.0 * self.half(r) / self.pitch * (hi - lo) / n as f64 }).sum()
    }
    /// The groove as a shape that is led along a helix.
    pub fn groove(&self) -> Option<(Profile, Path)> {
        // a turn more where it leaves the material
        let (a, b) = (if self.open.0 { self.pitch } else { -self.pitch * 0.5 }, if self.open.1 { self.pitch } else { -self.pitch * 0.5 });
        let long = self.len + a + b;
        if long < self.pitch * 0.25 { return None; }
        // it begins that far before the end, and has turned as far less there
        let t = self.turn.to_radians() - if self.left { -1.0 } else { 1.0 } * 2.0 * PI * a / self.pitch;
        let (x, y) = about(self.d);
        // against its own axis a helix turns the other way
        let z = if self.left { -self.d } else { self.d };
        let f = Frame::new(self.o - self.d * a, z, x * t.cos() + y * t.sin())?;
        let far = self.lean * a;
        let r = self.crest - far;
        let k = self.pitch / (2.0 * PI) * if self.left { -1.0 } else { 1.0 };
        let n = r.hypot(k);
        // square to the helix, with x leading outwards
        let start = f.to_world(Vec3::new(r, 0.0, 0.0));
        let along = f.dir_to_world(Vec3::new(0.0, r / n, k / n));
        let flat = Frame::new(start, along, f.x())?;
        let up = flat.y();
        let (uy, uz) = (up.dot(f.y()), up.dot(f.z()));
        // the corners are meant in a cut along the axis, so each is turned back along the helix into this plane
        let into = |(rho, z): (f64, f64)| {
            let rho = rho - far;
            let mut w = z / uz;
            let mut u = rho - r;
            for _ in 0..12 { let t = w * uy; u = (rho * rho - t * t).max(0.0).sqrt() - r; let turn = t.atan2(r + u); w = (z + k * turn) / uz; }
            Point2::new(u, w)
        };
        let p = self.corners().map(into);
        let round = |l: [Point2; 4]| (0..4).map(|i| Seg2::Line { a: l[i], b: l[(i + 1) % 4] }).collect::<Vec<_>>();
        let area = (0..4).map(|i| { let (a, b) = (p[i], p[(i + 1) % 4]); a.x * b.y - b.x * a.y }).sum::<f64>();
        let outer = if area > 0.0 { round(p) } else { round([p[3], p[2], p[1], p[0]]) };
        let path = Path { segs: vec![Seg3::Helix { frame: f, r, pitch: if self.left { -self.pitch } else { self.pitch }, turns: long / self.pitch, grow: self.lean * self.pitch }] };
        Some((Profile { frame: flat, outer, holes: vec![] }, path))
    }
    /// The line of its crest, for showing it without cutting anything: `parts` places in every turn.
    pub fn line(&self, r: f64, parts: usize) -> Vec<Vec3> {
        let (x, y) = about(self.d);
        let y = y * if self.left { -1.0 } else { 1.0 };
        let n = ((self.len / self.pitch) * parts as f64).ceil().max(2.0) as usize;
        (0..=n).map(|i| { let t = self.len / self.pitch * i as f64 / n as f64; let (s, c) = (t * 2.0 * PI).sin_cos(); let r = r + self.lean * t * self.pitch; self.o + self.d * (t * self.pitch) + x * (r * c) + y * (r * s) }).collect()
    }
}

/// Where around the axis the groove may begin, the best place first. With this kernel the cut only works when the groove
/// leaves the far end of the face about a quarter of a turn past the seam of the face; `examples/turns.rs` tries it all
/// around. Where that end is closed any place does.
pub fn places(w: &Winding, seam: f64) -> Vec<f64> {
    let hand = if w.left { -1.0 } else { 1.0 };
    let goes = hand * 360.0 * w.len / w.pitch;
    if w.open.1 { [80.0, 95.0, 65.0, 110.0, 50.0, 125.0, 38.0, -80.0, 180.0, -130.0, -30.0, 5.0].iter().map(|v| seam + hand * v - goes).collect() }
    else { [47.0, 133.0, -47.0, -133.0, 80.0, -80.0].iter().map(|v| seam + hand * v).collect() }
}

/// The screw that goes with a round face: by its drill for a bore, by its own size for a shaft. One in inches only where no metric one fits.
pub fn fitting(d: f64, hollow: bool) -> &'static Screw {
    let near = |l: &'static [Screw]| l.iter().min_by(|a, b| { let of = |s: &Screw| if hollow { s.tap } else { s.d }; (of(a) - d).abs().total_cmp(&(of(b) - d).abs()) });
    let best = near(&SCREWS).unwrap_or(&SCREWS[0]);
    if Kind::from(best).fits(d, hollow) { return best; }
    near(&INCHES).filter(|s| Kind::from(*s).fits(d, hollow)).unwrap_or(best)
}
/// How wide the end of a tapered face is that a pipe thread asks for: the mouth of a bore, the end of a pipe.
fn mouth(p: &Pipe, hollow: bool) -> f64 { if hollow { p.inner } else { p.d - p.gauge * RUNS } }
/// The tapered pipe thread that goes with such a face.
fn piped(d: f64, hollow: bool) -> &'static Pipe { PIPES.iter().filter(|p| p.tapers()).min_by(|a, b| (mouth(a, hollow) - d).abs().total_cmp(&(mouth(b, hollow) - d).abs())).unwrap_or(&PIPES[0]) }

/// The thread that a hole was drilled for, also if it is a copy of one.
pub fn meant(part: &Part, step: u32) -> Option<Kind> {
    match &part.step(step)?.does {
        Does::Hole(h) if h.fit == Fit::Thread => screw(&h.screw).map(Kind::from),
        Does::Hole(h) if h.fit == Fit::Pipe => pipe(&h.screw).map(Kind::from),
        Does::Pattern(Pattern { what, .. }) | Does::Mirror(Mirror { what, .. }) => what.iter().filter(|w| **w != step).find_map(|w| meant(part, *w)),
        _ => None,
    }
}

/// The size of the thread that goes on a round face by itself: what its hole was drilled for, or the one that fits best. None where none goes.
pub fn usual(part: &Part, s: &crate::Solid, i: usize) -> Option<&'static str> {
    let all = lies(&s.body).ok()?;
    let lie = all.get(i)?;
    let (d, tapers) = match lie.sits {
        Sits::Cylinder { r, .. } => (2.0 * r, false),
        Sits::Cone { tip, axis, half } => {
            if (half.tan().abs() - RUNS / 2.0).abs() > 2e-3 { return None; }
            let l = lie.rim.iter().map(|p| 2.0 * (*p - tip).dot(axis).abs() * half.tan().abs());
            (if lie.hollow { l.fold(0.0, f64::max) } else { l.fold(f64::INFINITY, f64::min) }, true)
        }
        _ => return None,
    };
    let hollow = lie.hollow;
    Some(meant(part, s.faces.get(i)?.step).filter(|k| k.tapers() == tapers && (tapers || k.fits(d, hollow))).map_or_else(|| if tapers { piped(d, hollow).name } else { fitting(d, hollow).name }, |k| k.name))
}

impl Run<'_> {
    pub fn thread(&mut self, s: &Step, q: &Thread) -> Do<()> {
        if q.on.is_empty() { return no(say!("Pick a bore or a shaft first")); }
        let found = self.faces(s.id, &q.on)?;
        let own = |k: &'static str, n: &Option<app_doc::Num>, usual: f64| -> Do<Option<f64>> { n.as_ref().map(|n| self.size(s.id, k, n, usual)).transpose() };
        let (pitch, len) = (own("pitch", &q.pitch, 1.0)?, own("len", &q.len, 10.0)?);
        self.did.on = found.iter().map(|(b, l)| (self.bodies[*b].id, l.clone())).collect();
        let mut all: Vec<(usize, Vec<(Winding, Vec<f64>)>)> = vec![];
        for (b, faces) in &found {
            let mut l = vec![];
            for i in faces { l.push(self.winding(s, q, *b, *i, pitch, len)?); }
            all.push((*b, l));
        }
        self.did.threads = all.iter().flat_map(|a| a.1.iter().map(|w| w.0)).collect();
        if !q.real { return Ok(()); }
        let f = self.eng.own(s.id, 0);
        let done = all.par_iter().map(|(b, l)| Ok((*b, self.wind(s.id, f, *b, l)?))).collect::<Do<Vec<_>>>()?;
        self.did.threads = done.iter().flat_map(|d| d.1.1.iter().copied()).collect();
        self.settle(s.id, done.into_iter().map(|(b, d)| (b, vec![d.0])).collect(), vec![])
    }

    /// Cuts the grooves out of a body, and says where each begins now.
    pub(crate) fn wind(&self, id: u32, f: u32, b: usize, l: &[(Winding, Vec<f64>)]) -> Do<(Made, Vec<Winding>)> {
        let mut now = Made { body: self.bodies[b].body.clone(), key: self.bodies[b].key };
        let first: Vec<Winding> = l.iter().map(|w| w.0).collect();
        match self.grooves(f, &now, &first) { Err(Stop::Fault(_)) => {} done => return Ok((done?, first)) }
        // one after the other, and the places to begin side by side: the best that works counts
        let mut out = vec![];
        for (w, places) in l {
            let hit = places.par_iter().with_max_len(1).find_map_first(|t| { let w = Winding { turn: *t, ..*w }; match self.grooves(f, &now, &[w]) { Ok(m) => Some(Ok((m, w))), Err(Stop::Fault(_)) => None, Err(e) => Some(Err(e)) } });
            let Some(hit) = hit else { return Err(Fault::new(say!("The grooves of this thread cannot be cut here")).at(w.o).fix(say!("Only draw it"), Mend::Draw(id)).into()) };
            let (m, w) = hit?;
            now = m;
            out.push(w);
        }
        Ok((now, out))
    }
    fn grooves(&self, f: u32, from: &Made, l: &[Winding]) -> Do<Made> {
        let key = l.iter().fold(Mix::new("thread").key(from.key).int(f), |m, w| m.vec(w.o).vec(w.d).nums([w.crest, w.root, w.pitch, w.len, w.turn, w.lean, w.form.flank, w.form.nut]).int(u32::from(w.left)).int(u32::from(w.hollow)).int(u32::from(w.open.0)).int(u32::from(w.open.1))).done();
        let made = self.op(key, f, |cx| {
            let tools = l.par_iter().map(|w| { let (p, path) = w.groove().ok_or_else(|| KernelError::failed(ecad_say::word!("The thread is too short for its pitch")))?; Occt.sweep(cx, &p, &path) }).collect::<Result<Vec<_>, _>>()?;
            let left = Occt.boolean(cx, BoolOp::Difference, &[&from.body], &tools.iter().collect::<Vec<_>>())?;
            // nothing half done, but what was wrong before does not count
            if left.len() != 1 || !Occt.check(&left[0])?.is_empty() && Occt.check(&from.body)?.is_empty() { return Err(KernelError::failed(ecad_say::word!("The thread came out wrong"))); }
            Ok(left)
        })?;
        made.into_iter().next().ok_or_else(|| Fault::new(say!("Nothing solid comes out of it. Try other numbers")).into())
    }

    /// The threads that go into the bores of a step, to be shown.
    pub fn tapped(&self, s: &Step, size: &str) -> Vec<Winding> {
        let q = Thread { size: size.into(), ..Thread::default() };
        // below the thread of a tapered one its drill goes on
        let tapers = pipe(size).map(Pipe::tapers);
        self.bodies.iter().enumerate().flat_map(|(b, k)| k.faces.iter().enumerate().filter(|(_, f)| f.step == s.id && f.side == Side::Bore).filter(|(i, _)| tapers.is_none_or(|t| lies(&k.body).ok().and_then(|l| l.get(*i).map(|l| matches!(l.sits, Sits::Cone { .. }) == t)).unwrap_or(false))).filter_map(|(i, _)| self.winding(s, &q, b, i, None, None).ok()).map(|w| w.0).collect::<Vec<_>>()).collect()
    }

    /// Works out where the thread runs on one face, and where else it may begin.
    pub(crate) fn winding(&self, s: &Step, q: &Thread, b: usize, i: usize, pitch: Option<f64>, len: Option<f64>) -> Do<(Winding, Vec<f64>)> {
        let body = &self.bodies[b];
        let lie = &lies(&body.body)?[i];
        let hollow = lie.hollow;
        // on a cone: how it leans. `r` then is its width at `o`.
        let (o, axis, mut r, lean) = match lie.sits {
            Sits::Cylinder { o, axis, r } => (o, axis, r, 0.0),
            // away from its tip a cone gets wider
            Sits::Cone { tip, axis, half } => { let up = lie.rim.iter().map(|p| (*p - tip).dot(axis)).sum::<f64>(); (tip, axis, 0.0, half.tan().abs().copysign(up)) }
            _ => return no(say!("A thread needs a round face, such as a bore or a shaft")),
        };
        let wanted = if q.size.is_empty() { None } else { Some(Kind::named(&q.size).ok_or_else(|| Fault::new(say!("There is no thread {} in the table, only {} and so on", q.size, SCREWS.iter().chain(&INCHES[8..12]).map(|s| s.name).chain(PIPES[1..4].iter().map(|p| p.name)).collect::<Vec<_>>().join(", "))))?) };
        if lean != 0.0 && ((lean.abs() - RUNS / 2.0).abs() > 2e-3 || wanted.is_some_and(|w| !w.tapers())) {
            return no(if let Some(w) = wanted.filter(|w| !w.tapers()) { say!("{} needs a face that is as wide everywhere, and this one tapers", w.name) } else { say!("Only pipe threads go on a cone, and they need one that tapers by 1 in 16, which is {}° to each side", app_doc::sums::number((RUNS / 2.0).atan().to_degrees())) });
        }
        // how far the face reaches along its axis, and where it is sewn together
        let (mut lo, mut hi, mut seam) = (f64::INFINITY, f64::NEG_INFINITY, None);
        for (k, e) in body.body.edges()?.iter().enumerate() {
            if !e.faces.contains(&i) { continue; }
            let l = trace(&body.body, k);
            for p in &l { let z = (*p - o).dot(axis); (lo, hi) = (lo.min(z), hi.max(z)); }
            if seam.is_none() || e.faces == [i, i] { seam = l.first().copied(); }
        }
        // a cone takes its thread from its mouth, a pipe from its end
        let widens = lean > 0.0;
        if lean != 0.0 { r = if widens == hollow { hi } else { lo }.abs() * lean.abs(); }
        let kind = wanted.or_else(|| meant(self.part, body.faces[i].step).filter(|k| if k.tapers() { lean != 0.0 } else { lean == 0.0 && k.fits(2.0 * r, hollow) })).unwrap_or_else(|| if lean == 0.0 { fitting(2.0 * r, hollow).into() } else { piped(2.0 * r, hollow).into() });
                if lean == 0.0 && let Some(q) = kind.pipe.filter(|p| p.tapers()) {
            let how = if hollow { say!("Drill it with Hole, for a pipe thread") } else { say!("Draw a cone that is ⌀{} at its end and gets wider by 1 in 16", app_doc::sums::number((mouth(q, false) * 1000.0).round() / 1000.0)) };
            return no(if hollow { say!("{} runs together, and this bore is as wide everywhere. {how}", q.name) } else { say!("{} runs together, and this shaft is as wide everywhere. {how}", q.name) });
        }
        let p = pitch.unwrap_or(kind.pitch);
        if p > kind.d * 0.5 { return Err(Fault::new(say!("A pitch of {} is too coarse for {}", mm(p), kind.name)).fix(say!("Use {}", mm(kind.pitch)), Mend::Set(at(s.id, "pitch"), kind.pitch)).into()); }
        // the face has to have the size that goes with the thread
        let ((least, most), right) = match kind.pipe.filter(|p| p.tapers()) {
            Some(q) => { let w = mouth(q, hollow); ((w - 0.3 * p, w + 0.45 * p), w) }
            None => (kind.takes(p, hollow), if !hollow { kind.d } else if pitch.is_none() { kind.tap } else { kind.d - p }),
        };
        if 2.0 * r < least || 2.0 * r > most {
            let round = |v: f64| app_doc::sums::number((v * 1000.0).round() / 1000.0);
            let (wants, has) = (round(right), round(2.0 * r));
            let mut f = Fault::new(match (lean != 0.0, hollow) {
                (false, true) => say!("{} needs a bore of ⌀{wants}, and this one has ⌀{has}", kind.name),
                (false, false) => say!("{} needs a shaft of ⌀{wants}, and this one has ⌀{has}", kind.name),
                (true, true) => say!("{} needs a bore of ⌀{wants} at its mouth, and this one has ⌀{has}", kind.name),
                (true, false) => say!("{} needs a shaft of ⌀{wants} at its end, and this one has ⌀{has}", kind.name),
            });
            if let Some(k) = self.width_of(&body.faces[i]) { f = f.fix(if hollow { say!("Make the bore ⌀{wants}") } else { say!("Make the shaft ⌀{wants}") }, Mend::Set(k, right)); }
            let other: Kind = if lean == 0.0 { fitting(2.0 * r, hollow).into() } else { piped(2.0 * r, hollow).into() };
            if other.name != kind.name { f = f.fix(say!("Use {}", other.name), Mend::Size(s.id, other.name.into())); }
            return Err(f.into());
        }
        if !(hi - lo > 0.25 * p) { return no(say!("This face is too short for a thread")); }
        // an end is open where nothing but air follows
        let far = 1.5 * p + 0.7 * r;
        let beside = if hollow { Vec3::ZERO } else { axis.any_perp().unwrap_or(Vec3::X) * (r * 0.5) };
        let open = |z: f64| -> Do<bool> { Ok(!Occt.contains(&body.body, o + axis * z + beside)?) };
        let (a, z) = (open(lo - far)?, open(hi + far)?);
        // it begins at the open end, and where both are open at the one that looks up
        let up = [axis.z, axis.x, -axis.y].into_iter().max_by(|a, b| (a.abs() + 1e-9).total_cmp(&b.abs())).unwrap_or(1.0) > 0.0;
        let high = if a == z { up } else { z };
        let high = if lean != 0.0 { widens == hollow } else { high != q.flip };
        let (start, d, open) = if high { (o + axis * hi, -axis, (z, a)) } else { (o + axis * lo, axis, (a, z)) };
        let whole = hi - lo;
        let long = len.unwrap_or(whole);
        if long > whole + 1e-6 { return Err(Fault::new(say!("There is room for {} of thread, not {}", mm(whole), mm(long))).fix(say!("Use {}", mm((whole * 100.0).floor() / 100.0)), Mend::Set(at(s.id, "len"), (whole * 100.0).floor() / 100.0)).into()); }
        // a pipe goes in up to its gauge length, so its end is narrower than that place
        let crest = (kind.d - if hollow || lean == 0.0 { 0.0 } else { kind.pipe.map_or(0.0, |p| p.gauge * RUNS) }) / 2.0;
        let open = (open.0, open.1 && long > whole - 1e-6);
        let w = Winding { body: body.id, o: start, d, face: r, crest, root: crest - kind.form.deep * p, pitch: p, len: long, left: q.left, hollow, turn: 0.0, open, form: kind.form, lean: if hollow { -lean.abs() } else { lean.abs() } };
        let places = places(&w, seam.map_or(0.0, |p| w.around(p)));
        Ok((Winding { turn: places[0], ..w }, places))
    }

    /// The number that says how wide a round face is, where the step that made it has one.
    fn width_of(&self, f: &Face) -> Option<app_doc::At> {
        let s = self.part.step(f.step)?;
        let k = match (&s.does, f.side) { (Does::Hole(h), Side::Bore) if h.fit == Fit::Plain => "d", (Does::Simple(_) | Does::Solid(_), _) => "d", _ => return None };
        s.numbers().iter().any(|n| n.0.0 == k).then(|| at(s.id, k))
    }
}
