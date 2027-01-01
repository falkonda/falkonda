//! Leading: some numbers go to new values by hand and all loops follow, always on the way they are on.
//!
//! Each small step first goes where the slopes point, so it runs straight through places where two ways cross, like a parallelogram
//! that is flat. Where the slopes alone do not tell which way is meant, it goes on as it came.

use ecad_say::say;
use crate::assembly::Assembly;
use crate::close::fine;
use crate::dense;
use crate::drag::stops;
use crate::look::Look;
use crate::mech::{Mech, NONE, State};
use crate::model::{NO_VALUE, Val};
use crate::net::Net;
use crate::solve::{Solved, Stand};
use crate::words::{Refusal, say};

/// How far the numbers of a joint went the last time something moved. It is no part of what a joint is, so all of them are alike.
#[derive(Clone, Copy, Debug, Default)]
pub struct Went(pub [f64; 3]);
impl PartialEq for Went { fn eq(&self, _: &Self) -> bool { true } }

/// Numbers that are led, and the loops that follow them.
pub struct Lead {
    /// For each led number the open one it hangs on: by what factor and shift, and how much one is of what the user sees.
    vars: Vec<(u32, f64, f64, f64)>,
    nets: Vec<Net>,
    /// How far everything in each of them went last.
    went: Vec<Vec<f64>>,
}

impl Lead {
    pub fn new(a: &Assembly, m: &Mech, vals: &[Val]) -> Result<Self, Refusal> {
        let mut vars = vec![];
        for v in vals {
            if let Some(why) = a.asleep(v.joint) { return Err(why); }
            let Some((d, f)) = m.dof(a, *v) else { return Err(say(NO_VALUE)) };
            if d.var == NONE { return Err(Refusal { joints: vec![v.joint], ..say(say!("{} cannot move: other numbers that are held decide where it stands.", a.joint_name(v.joint).large())) }); }
            vars.push((d.var, d.s, d.o, f));
        }
        let mut groups: Vec<u32> = vars.iter().map(|v| m.vars[v.0 as usize].group).filter(|g| *g != NONE).collect();
        groups.sort_unstable();
        groups.dedup();
        let nets: Vec<Net> = groups.iter().map(|&g| Net::new(m, &[g], &[])).collect();
        Ok(Self { went: nets.iter().map(|n| n.went(a, m)).collect(), vars, nets })
    }

    /// Brings the led numbers to these values in small steps. `false` if the loops cannot follow; then everything is where it still could.
    pub fn take(&mut self, m: &Mech, s: &mut Stand, want: &[f64]) -> bool {
        let to: Vec<f64> = self.vars.iter().zip(want).map(|((_, k, o, f), w)| (w / f - o) / k).collect();
        let from: Vec<f64> = self.vars.iter().map(|v| s.st.y[v.0 as usize]).collect();
        // two that lead the same number have to agree, and limits hold for all
        for (v, b) in self.vars.iter().zip(&to) {
            let x = &m.vars[v.0 as usize];
            if self.vars.iter().zip(&to).any(|(w, c)| w.0 == v.0 && (c - b).abs() * x.unit > 1e-7) || (b.clamp(x.lo, x.hi) - b).abs() * x.unit > 1e-7 { return false; }
        }
        let mut far = 0.0f64;
        for (v, (a, b)) in self.vars.iter().zip(to.iter().zip(&from)) { let x = &m.vars[v.0 as usize]; if x.group != NONE { far = far.max(((a - b) * x.unit).abs() / m.groups[x.group as usize].size); } }
        let part = 1.0 / (far / 0.08).ceil().clamp(1.0, 20_000.0);
        let (mut t, mut dt, mut ok) = (0.0, part, true);
        while t < 1.0 && !self.nets.is_empty() {
            let next = if t + dt > 1.0 - 1e-9 { 1.0 } else { t + dt };
            let y = |i: usize| if next == 1.0 { to[i] } else { from[i] + (to[i] - from[i]) * next };
            let was = s.st.clone();
            let mut all = true;
            for (net, went) in self.nets.iter_mut().zip(&mut self.went) {
                let by: Vec<(usize, f64)> = self.vars.iter().enumerate().filter_map(|(i, v)| net.place(v.0).map(|p| (p, y(i)))).collect();
                all &= net.advance(m, &mut s.st, &mut s.look, &by, went);
                if !all { break; }
            }
            if all { t = next; dt = (2.0 * dt).min(part); continue; }
            s.st = was;
            for net in &self.nets { net.look(m, &s.st, &mut s.look); }
            dt *= 0.5;
            if dt * far.max(1e-3) < 1e-7 { ok = false; break; }
        }
        // those outside of loops go there at once, or as far as the others got
        for (i, v) in self.vars.iter().enumerate().filter(|(_, v)| m.vars[v.0 as usize].group == NONE) {
            s.st.y[v.0 as usize] = if ok { to[i] } else { from[i] + (to[i] - from[i]) * t };
            for &d in &m.vars[v.0 as usize].dofs { m.look_one(&s.st, m.dofs[d as usize].edge, &mut s.look); }
        }
        s.x = m.stand(&s.look);
        ok
    }
    /// The limits that others stand at.
    pub fn held(&self, a: &Assembly, m: &Mech, s: &Stand) -> Vec<Val> {
        let mut out = vec![];
        for n in &self.nets {
            let held: Vec<i8> = n.vars.iter().map(|&v| {
                let (x, y) = (&m.vars[v as usize], s.st.y[v as usize]);
                if self.vars.iter().any(|l| l.0 == v) { 0 } else if (y - x.lo) * x.unit < 1e-4 * n.size { -1 } else if (x.hi - y) * x.unit < 1e-4 * n.size { 1 } else { 0 }
            }).collect();
            out.extend(stops(a, m, n, &held));
        }
        out
    }
}

impl Net {
    /// How far each number went when something moved last, in mm.
    pub fn went(&self, a: &Assembly, m: &Mech) -> Vec<f64> {
        self.vars.iter().map(|&v| {
            let x = &m.vars[v as usize];
            let d = &m.dofs[x.lead as usize];
            if x.ball == NONE { a.joints[m.edges[d.edge as usize].joint as usize].went.0[d.k as usize] / d.s * x.unit } else { 0.0 }
        }).collect()
    }

    /// Takes some numbers to new values not far away and lets all others follow. `went` is how far each one went the last time, and is
    /// written anew. `false` if they cannot follow: then nothing has changed.
    pub fn advance(&mut self, m: &Mech, st: &mut State, look: &mut Look, to: &[(usize, f64)], went: &mut Vec<f64>) -> bool {
        let (n, size, was) = (self.len(), self.size, st.clone());
        self.led = vec![false; n];
        let mut push = vec![0.0; n];
        for &(i, y) in to { let v = self.vars[i] as usize; self.led[i] = true; push[i] = (y - was.y[v]) * m.vars[v].unit; }
        self.slope(m, look);
        let gaps = self.gaps.clone();
        // how the last step would go on
        let first = to.iter().map(|t| t.0).max_by(|&a, &b| push[a].abs().total_cmp(&push[b].abs()));
        let again = first.filter(|&i| went[i].abs() > 1e-9 * size).map_or(0.0, |i| push[i] / went[i]);
        let (mut held, mut s, mut z) = (vec![false; n], vec![0.0; n], vec![]);
        let mut best: Option<(f64, State)> = None;
        for on in [false, true] {
            if on {
                if again == 0.0 || again.abs() > 1e6 { break; }
                // back to the beginning, where the slopes belong
                self.look(m, &was, look);
                self.slope(m, look);
            }
            let g: Vec<f64> = went.iter().map(|w| if on { -w * again } else { 0.0 }).collect();
            self.push.clone_from(&push);
            self.bounded_step(m, &was, &g, &gaps, 0.0, None, &mut held, &mut s);
            self.push = vec![0.0; n];
            let long = dense::norm(&s);
            if !(long <= size * (n as f64).sqrt()) { continue; }
            st.clone_from(&was);
            m.go(st, &self.vars, &s);
            for &v in &self.vars { let (x, y) = (&m.vars[v as usize], &mut st.y[v as usize]); *y = y.clamp(x.lo, x.hi); }
            for &(i, y) in to { st.y[self.vars[i] as usize] = y; }
            self.look(m, st, look);
            let near = st.clone();
            if self.run(m, st, look, &near) > fine(size) { continue; }
            // how wrong the slopes were
            self.apart(m, &near, st, &mut z);
            let d = dense::norm(&z);
            if best.as_ref().is_none_or(|b| d < b.0) { best = Some((d, st.clone())); }
            if d <= 0.05 * long { break; }
        }
        self.led.fill(false);
        let ok = best.is_some();
        *st = best.map_or(was.clone(), |b| b.1);
        self.look(m, st, look);
        if ok { self.apart(m, &was, st, went); }
        ok
    }
}

impl Assembly {
    /// Where everything holds and only driven numbers have changed, goes to the new ones along the way. `None` if it is not like that.
    pub(crate) fn solve_led(&mut self) -> Option<Solved> {
        let mut led: Vec<(Val, f64)> = vec![];
        for j in self.joints.iter().filter(|j| j.on && j.values().iter().any(|v| v.drive.is_some())) {
            let now = self.values_now(j);
            for (k, v) in j.values().iter().enumerate() { if let Some(d) = v.drive.filter(|d| (d - now[k]).abs() > 1e-9 * (1.0 + d.abs())) { led.push((j.id.val(k as u8), d)); } }
        }
        if led.is_empty() { return None; }
        let mut a = self.clone();
        for (v, _) in &led { let i = a.joint_index(v.joint)?; a.joints[i].values[v.k as usize].drive = None; }
        let m = Mech::new(&a, None);
        // asleep or decided by others
        led.retain(|(v, _)| m.dof(&a, *v).is_some_and(|(d, _)| d.var != NONE));
        if !m.wrong.is_empty() || !led.iter().any(|(v, _)| m.dof(&a, *v).is_some_and(|(d, _)| m.vars[d.var as usize].group != NONE)) { return None; }
        let mut s = Stand::new(&m);
        let off = s.off(&m);
        if off.mm > 1e-7 * m.size.max(1e-3) || off.degrees > 1e-5 { return None; }
        let (vals, want): (Vec<Val>, Vec<f64>) = led.into_iter().unzip();
        let mut lead = Lead::new(&a, &m, &vals).ok()?;
        if !lead.take(&m, &mut s, &want) { return None; }
        let off = s.off(&m);
        Some(Solved { ok: true, off, moved: self.write(&m, &mut s) })
    }
}
