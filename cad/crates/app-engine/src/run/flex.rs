//! Bodies that are bent, twisted, tapered and stretched between two planes.
use super::*;
use app_doc::steps::{Axis, Flex, Flexing, Keeps, Stays};
use kern_occt::Went;
use kern_script::kernel::{self, Bow, Hold};

/// How bodies were flexed, for the stage and the card.
#[derive(Clone, Debug)]
pub struct Curled {
    /// Its frame begins at the first plane with z along the bodies, and they bend towards its x.
    pub flex: kernel::Flex,
    /// The box around the bodies in that frame, before.
    pub reach: Aabb3,
    /// How far it is from the exact form at most. None: it is exact.
    pub off: Option<f64>,
    /// From this angle on, in degrees, they would run into themselves. It is only told when more was asked for.
    pub most: Option<f64>,
}

impl Run<'_> {
    pub(super) fn flexed(&mut self, s: &Step, q: &Flex) -> Do<()> {
        let which = self.named(&q.bodies)?;
        if which.is_empty() { return no(if self.bodies.is_empty() { say!("There is no body yet. Make one first") } else { say!("Pick a body first") }); }
        let all: Vec<Body> = which.iter().map(|i| self.bodies[*i].body.clone()).collect();
        let (o, d) = self.axis(&q.axis, Vec3::ZERO)?;
        let own = !matches!(q.axis, Axis::X | Axis::Y | Axis::Z);
        let lost = || Fault::new(say!("There is no direction to go along"));
        // X is where it bends to, or Z if it lies along X
        let first = if d.cross(Vec3::X).norm() < 0.5 { Vec3::Z } else { Vec3::X };
        let side = self.num(&q.side)?;
        let plain = Frame::new(Vec3::ZERO, d, first).ok_or_else(lost)?;
        let to = plain.x() * side.to_radians().cos() + plain.y() * side.to_radians().sin();
        let f = Frame::new(Vec3::ZERO, d, to).ok_or_else(lost)?;
        let cx = Ctx::new(0, self.how.cancel.clone());
        let b = kernel::reach(&Occt, &cx, &all, &f)?;
        let (lo, hi) = (b.min.z + self.num(&q.from)?, b.max.z - self.num(&q.upto)?);
        if lo >= b.max.z - 1e-6 || hi <= b.min.z + 1e-6 || hi - lo < 1e-3 {
            return Err(Fault::new(say!("There is nothing between the two planes")).fix(say!("Take the whole body"), Mend::Whole(s.id)).into());
        }
        let turn = self.num(&q.turn)?;
        let base = {
            let c = if own { f.to_local(o) } else { b.center() };
            // a bend to the other side has its inside there
            let x = match (q.how == Flexing::Bend).then_some(&q.keeps) { Some(Keeps::Inner) => if turn < 0.0 { b.min.x } else { b.max.x }, Some(Keeps::Outer) => if turn < 0.0 { b.max.x } else { b.min.x }, _ => c.x };
            Vec3::new(x, c.y, lo)
        };
        let how = match q.how {
            Flexing::Bend | Flexing::Twist => {
                if turn.abs() > 36000.0 { return Err(Fault::new(say!("This is more than a hundred turns")).fix(say!("Use 360°"), Mend::Set(at(s.id, "turn"), 360.0)).into()); }
                if q.how == Flexing::Bend { Bow::Bend { angle: turn.to_radians() } } else { Bow::Twist { angle: turn.to_radians() } }
            }
            Flexing::Taper => { let k = self.size(s.id, "wide", &q.size, 50.0)? / 100.0; Bow::Taper { x: k, y: if q.one { 1.0 } else { k } } }
            Flexing::Stretch => {
                let by = 1.0 + self.num(&q.more)? / (hi - lo);
                if by < 1e-3 { return Err(Fault::new(say!("Only {} lie between the planes, it cannot get shorter than that", mm(hi - lo))).fix(say!("Use 10"), Mend::Set(at(s.id, "more"), 10.0)).into()); }
                Bow::Stretch { by }
            }
        };
        let hold = match q.stays { Stays::Start => Hold::Start, Stays::Middle => Hold::Middle, Stays::End => Hold::End };
        let flex = kernel::Flex { at: Frame::new(f.to_world(base), d, to).ok_or_else(lost)?, len: hi - lo, how, hold };
        
        let reach = Aabb3 { min: b.min - base, max: b.max - base };
        self.did.axes = vec![(flex.at.origin(), d)];
        self.did.on = which.iter().map(|i| (self.bodies[*i].id, vec![])).collect();
        self.did.curled = Some(Arc::new(Curled { flex: flex.clone(), reach, off: None, most: None }));
        let went = Went::new(&flex)?;
        let (kind, a, c) = match how { Bow::Bend { angle } => (0, angle, 0.0), Bow::Twist { angle } => (1, angle, 0.0), Bow::Taper { x, y } => (2, x, y), Bow::Stretch { by } => (3, by, 0.0) };
        let mix = |key| Mix::new("flex").key(key).vec(flex.at.origin()).vec(flex.at.x()).vec(flex.at.z()).nums([flex.len, a, c]).int(kind as u32).int(hold as u32);
        let (mut off, mut change, mut stiff) = (None::<f64>, vec![], false);
        for i in which {
            let (body, key, id) = (self.bodies[i].body.clone(), self.bodies[i].key, self.bodies[i].id);
            // its faces are still called after the steps that made them
            let map: Vec<(u32, u32)> = features(&body).into_iter().map(|f| (f, self.eng.moved(s.id, f))).collect();
            let key = map.iter().fold(mix(key), |k, (a, b)| k.int(*a).int(*b)).done();
            let made = self.near(key, self.eng.own(s.id, 0), |cx| {
                let r = kern_occt::flexed(cx, &body, &flex)?;
                // edges that lie in a plane are new
                let map: Vec<(u32, u32)> = features(&r.body).into_iter().map(|f| map.iter().find(|m| m.0 == f).copied().unwrap_or((f, f))).collect();
                Ok((vec![Occt.transform(cx, &r.body, &Transform::IDENTITY, &map)?], (!r.exact).then_some(r.off)))
            });
            let (made, o) = match made {
                Ok(m) => m,
                Err(Stop::Fault(mut e)) => {
                    // say what would still do
                    if let Ok(Some(a)) = kern_occt::too_far(&cx, &body, &flex) {
                        let most = (a.to_degrees() * 10.0).floor() / 10.0;
                        if let Some(c) = &self.did.curled { self.did.curled = Some(Arc::new(Curled { most: Some(most), ..(**c).clone() })); }
                        let good = (most.ceil() - 1.0).max(1.0).copysign(turn);
                        *e = Fault::new(say!("The body would run into itself from {}° on", app_doc::sums::number(most))).fix(say!("Use {}°", app_doc::sums::number(good)), Mend::Set(at(s.id, "turn"), good));
                    }
                    return Err(Stop::Fault(e));
                }
                Err(e) => return Err(e),
            };
            if let Some(o) = o { off = Some(off.unwrap_or(0.0).max(o)); }
            let was = Arc::new(lies(&body)?.to_vec());
            for (a, b) in &map { if let Some(k) = self.knows.get(a).cloned() { self.know(*b, Knows::Flexed { of: k, went, f: *a, was: was.clone() }); } }
            change.push((i, made));
            // it is no longer what a saw or a bending machine makes
            self.bars.remove(&id);
            self.plates.remove(&id);
            stiff |= self.metals.remove(&id).is_some();
        }
        if let Some(c) = &self.did.curled { self.did.curled = Some(Arc::new(Curled { off, ..(**c).clone() })); }
        if stiff { self.remark(Fault::new(say!("The sheet can no longer be unfolded. Bend of the sheet tools makes bends that can"))); }
        self.settle(s.id, change, vec![])
    }
}
