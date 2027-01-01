//! Which joints cannot hold together, and how to say it.

use crate::assembly::Assembly;
use crate::close::fine;
use crate::mech::{Mech, NONE};
use crate::model::{Kind, Link, LinkId, Unit, Val};
use crate::net::Net;
use crate::pose::DEG;
use crate::solve::Stand;
use crate::words::{Miss, Refusal, some, small, with_unit};
use ecad_say::{Said, say};

/// How many other starts are tried before a few joints are said not to fit.
const TRIES: usize = 8;

impl Assembly {
    /// Why the joints do not hold, for those that found out that they do not.
    pub(crate) fn why_not(&self) -> Refusal { self.clash(&vec![true; self.joints.len() + self.links.len()]).map_or_else(|| crate::words::say(say!("The joints do not hold as they are now.")), |c| c.0) }
    /// The smallest set of joints and links that cannot hold together, out of those that are `on`: why, and which one came last.
    /// `on` counts joints first and links behind them.
    pub(crate) fn clash(&self, on: &[bool]) -> Option<(Refusal, usize)> {
        let m = Mech::new(self, Some(on));
        let numbers = !m.wrong.is_empty();
        let mut set = if numbers { m.wrong.iter().map(|&i| i as usize).collect() } else { self.suspects(&m)? };
        set.sort_unstable();
        set.dedup();
        let fails = |set: &[usize]| {
            let mut only = vec![false; on.len()];
            for &i in set { only[i] = true; }
            let m = Mech::new(self, Some(&only));
            if !m.wrong.is_empty() { return true; }
            !numbers && !Stand::new(&m).close(&m, TRIES)
        };
        // sometimes only everything together fails
        if !fails(&set) { set = (0..on.len()).filter(|&i| on[i]).collect(); if !fails(&set) { return None; } }
        // leave out as many as possible, first half of them at a time, then fewer
        let mut part = set.len().div_ceil(2);
        loop {
            let mut at = 0;
            while at < set.len() && set.len() > 1 {
                let end = (at + part).min(set.len());
                let less: Vec<usize> = set[..at].iter().chain(&set[end..]).copied().collect();
                if !less.is_empty() && fails(&less) { set = less; } else { at = end; }
            }
            if part == 1 { break; }
            part = part.div_ceil(2);
        }
        let last = *set.iter().max_by_key(|&&i| self.number_of(i))?;
        Some((self.tell(&set, last, numbers), last))
    }
    /// The number a joint or a link got when it was made.
    fn number_of(&self, i: usize) -> u32 { if i < self.joints.len() { self.joints[i].id.0 } else { self.links[i - self.joints.len()].id.0 } }

    /// Joints and links that have to do with the first loop that stays open.
    fn suspects(&self, m: &Mech) -> Option<Vec<usize>> {
        let mut s = Stand::new(m);
        let mut open: Vec<usize> = vec![];
        for g in 0..m.groups.len() as u32 {
            let mut net = Net::new(m, &[g], &[]);
            if net.close(m, &mut s.st, &mut s.look, TRIES) <= fine(net.size) { continue; }
            net.least(m, &mut s.st, &mut s.look);
            net.measure(m, &s.look);
            open = net.loops.iter().zip(&net.gaps).filter(|(_, c)| c.iter().any(|v| v.abs() > fine(net.size) / 6.0)).map(|(l, _)| *l as usize).collect();
            break;
        }
        if open.is_empty() {
            open = (0..m.loops.len()).filter(|&l| m.loops[l].group == NONE && { let l = &m.loops[l]; let (mm, a) = m.opens(&s.look, l); mm > fine(l.arm) || a * l.arm > fine(l.arm) }).take(1).collect();
        }
        if open.is_empty() { return None; }
        let mut out = vec![];
        let (mut vars, mut bodies) = (vec![], vec![]);
        for l in open {
            if m.loops[l].row != NONE {
                let r = &m.rows[m.loops[l].row as usize];
                out.push(r.link as usize);
                for d in r.dofs() { let d = &m.dofs[d as usize]; out.push(m.edges[d.edge as usize].joint as usize); if d.var != NONE { vars.push(d.var); } }
            }
            for &(e, _) in &m.loops[l].steps {
                let e = &m.edges[e as usize];
                out.push(e.joint as usize);
                bodies.extend([e.a, e.b]);
                vars.extend((e.dof..e.dof + e.n).map(|d| m.dofs[d as usize].var).filter(|v| *v != NONE));
            }
        }
        // rigid joints that make one body out of several parts, and links that lead to the same numbers
        let body = |c| self.comp_index(c).map_or(0, |c| m.pieces.get(m.piece_of[c] as usize).map_or(NONE, |p| p.body));
        out.extend(self.joints.iter().enumerate().filter(|(i, j)| j.on && j.kind == Kind::Rigid && m.edge_of[*i] == NONE && bodies.contains(&body(j.a.on))).map(|(i, _)| i));
        for (i, l) in self.links.iter().enumerate().filter(|(_, l)| l.on) {
            let its = |v| m.dof(self, v).map(|d| d.0);
            let (Some(a), Some(b)) = (its(l.from), its(l.to)) else { continue };
            let known = |d: &crate::mech::Dof| d.var == NONE && out.contains(&(m.edges[d.edge as usize].joint as usize));
            if [&a, &b].iter().any(|d| vars.contains(&d.var) || known(d)) { for d in [&a, &b] { out.push(m.edges[d.edge as usize].joint as usize); } out.push(self.joints.len() + i); }
        }
        Some(out)
    }

    /// The sentence about a smallest set.
    fn tell(&self, set: &[usize], last: usize, numbers: bool) -> Refusal {
        let n = self.joints.len();
        let (joints, links): (Vec<usize>, Vec<usize>) = set.iter().partition(|&&i| i < n);
        let names: Vec<Said> = set.iter().map(|&i| if i < n { self.name_of(&self.joints[i]) } else { self.link_name(self.links[i - n].id) }).collect();
        let mut out = Refusal { joints: joints.iter().map(|&i| self.joints[i].id).collect(), links: links.iter().map(|&i| self.links[i - n].id).collect(), ..Refusal::default() };
        if numbers { out.why = self.tell_numbers(&joints, &links.iter().map(|&i| self.links[i - n].id).collect::<Vec<_>>(), &names); return out; }

        // would they hold without their limits, or without what is driven?
        let mut only = vec![false; n + self.links.len()];
        for &i in set { only[i] = true; }
        let mut free = self.clone();
        for &i in &joints { for v in &mut free.joints[i].values { if v.lo != v.hi { (v.lo, v.hi) = (None, None); } } }
        let without = |a: &Self| { let m = Mech::new(a, Some(&only)); let mut s = Stand::new(&m); (m.wrong.is_empty() && s.close(&m, TRIES)).then_some((m, s)) };
        if let Some((m, s)) = without(&free) {
            let mut past = vec![];
            for (e, edge) in m.edges.iter().enumerate() {
                let j = &self.joints[edge.joint as usize];
                for ((q, v), (unit, _)) in m.numbers(&s.st, e as u32).iter().zip(j.values()).zip(j.kind.values()) {
                    let now = q * unit.factor();
                    let end = v.lo.filter(|lo| now < *lo).or(v.hi.filter(|hi| now > *hi));
                    if let Some(end) = end { past.push((j, now, end, *unit)); }
                }
            }
            if let Some((j, now, end, unit)) = past.first() {
                out.why = say!("{} would have to go to {} to fit, but its limit is {}.", self.name_of(j).large(), with_unit(*now, *unit), with_unit(*end, *unit));
                out.miss = Some(match unit { Unit::Mm => Miss { mm: (now - end).abs(), degrees: 0.0 }, Unit::Degrees => Miss { mm: 0.0, degrees: (now - end).abs() } });
                return out;
            }
        }
        let miss = self.miss_of(&only);
        out.miss = Some(miss);
        let by = match (miss.mm > 1e-6, miss.degrees > 1e-4) { (true, true) => say!("{} mm and {}°", small(miss.mm), small(miss.degrees)), (false, true) => Said::measure(small(miss.degrees).english().to_owned() + "°"), _ => say!("{} mm", small(miss.mm)) };
        for &i in &joints { for v in &mut free.joints[i].values { v.drive = None; } }
        let held: Vec<Said> = joints.iter().flat_map(|&i| { let j = &self.joints[i]; j.values().iter().zip(j.kind.values()).filter_map(|(v, (u, _))| v.drive.map(|d| say!("{} at {}", self.name_of(j), with_unit(d, *u)))).collect::<Vec<_>>() }).collect();
        out.why = if !held.is_empty() && without(&free).is_some() {
            say!("With {} the parts do not reach each other: they miss by {by}.", some(&held))
        } else if names.len() == 2 {
            say!("{} and {} cannot hold together: they miss each other by {by}.", names[0].clone().large(), names[1])
        } else {
            let first = set.iter().position(|&i| i == last).unwrap_or(0);
            let rest: Vec<Said> = names.iter().enumerate().filter(|(i, _)| *i != first).map(|(_, n)| n.clone()).collect();
            if rest.is_empty() { say!("{} cannot hold: its two sides miss each other by {by}.", names[first].clone().large()) } else { say!("{} cannot hold together with {}: they miss each other by {by}.", names[first].clone().large(), some(&rest)) }
        };
        out
    }

    /// Numbers that contradict each other before anything has a place.
    fn tell_numbers(&self, joints: &[usize], links: &[LinkId], names: &[Said]) -> Said {
        let unit = |v: Val| self.joint(v.joint).map_or(Unit::Mm, |j| j.kind.values()[v.k as usize].0);
        let end = |v: Val, n: f64| self.value(v).and_then(|x| x.lo.filter(|lo| n < *lo).or(x.hi.filter(|hi| n > *hi)));
        let held = joints.iter().flat_map(|&i| { let j = &self.joints[i]; j.values().iter().enumerate().filter_map(|(k, v)| v.drive.map(|d| (j.id.val(k as u8), d))) }).next();
        let links: Vec<&Link> = links.iter().filter_map(|l| self.link_of(*l)).collect();
        let Some((v, d)) = held else {
            let mut ends: Vec<Val> = links.iter().flat_map(|l| l.vals()).collect();
            ends.sort_unstable_by_key(|v| (v.joint, v.k));
            ends.dedup();
            if links.len() >= ends.len() { return say!("These links lead back to where they began and ask for different numbers: {}.", some(&links.iter().map(|l| self.link_name(l.id)).collect::<Vec<_>>())); }
            return say!("The limits of these do not go together with the links between them: {}.", some(&joints.iter().map(|&i| self.name_of(&self.joints[i])).collect::<Vec<_>>()));
        };
        let (who, held) = (self.joint_name(v.joint).large(), with_unit(d, unit(v)));
        if let Some(end) = end(v, d) { return say!("{who} is held at {held}, but its limit is {}.", with_unit(end, unit(v))); }
        // what follows from this one, link by link
        let (mut known, mut i) = (vec![(v, d)], 0);
        while let Some(&(v, n)) = known.get(i) {
            i += 1;
            for l in links.iter().filter(|l| l.is_plain()) {
                let (to, n) = if l.from == v { (l.to, l.ratio * n + l.offset) } else if l.to == v { (l.from, (n - l.offset) / l.ratio) } else { continue };
                if known.iter().any(|k| k.0 == to) { continue; }
                known.push((to, n));
                let (other, goes) = (self.joint_name(to.joint), with_unit(n, unit(to)));
                if let Some(end) = end(to, n) { return say!("{who} is held at {held}, and that takes {other} to {goes}, but its limit is {}.", with_unit(end, unit(to))); }
                if let Some(d) = self.value(to).and_then(|x| x.drive).filter(|d| (d - n).abs() > 1e-7 * (1.0 + n.abs())) { return say!("{who} is held at {held}, and that takes {other} to {goes}, but it is held at {}.", with_unit(d, unit(to))); }
            }
        }
        say!("These ask for numbers that contradict each other: {}.", some(names))
    }
    /// By how much these joints miss when they come as near to each other as they can.
    fn miss_of(&self, only: &[bool]) -> Miss {
        let m = Mech::new(self, Some(only));
        let mut s = Stand::new(&m);
        for g in 0..m.groups.len() as u32 {
            let mut net = Net::new(&m, &[g], &[]);
            if net.close(&m, &mut s.st, &mut s.look, TRIES) > fine(net.size) { net.least(&m, &mut s.st, &mut s.look); }
        }
        let off = s.off(&m);
        // what is nothing but rounding is not told
        Miss { mm: if off.mm < fine(m.size) { 0.0 } else { off.mm }, degrees: if off.degrees < 1e-6 * DEG { 0.0 } else { off.degrees } }
    }
}
