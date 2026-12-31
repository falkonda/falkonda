//! Extrudes whose reach or shapes the file does not say in a way that is understood. The solids before and after the step show
//! where something was added or taken away, right above each area of the drawing. The sizes that come out are plain numbers.
use super::*;

/// Where the solid changes above one area of a drawing: from, to, and whether something was added.
struct Change { area: usize, lo: f64, hi: f64, more: bool }

impl Maker<'_> {
    pub(super) fn measured(&mut self, e: &Extrude, want: &[Solid]) -> Vec<Way> {
        let mut sits: Vec<Sit> = self.profile(target(&e.profile)).into_iter().map(|s| s.0).collect();
        // Without a word about the drawing it is one that nothing has used yet, most likely the last.
        if sits.is_empty() {
            let used: BTreeSet<u32> = self.part.steps.iter().flat_map(|s| s.uses()).collect();
            sits = self.sits.values().filter(|s| !used.contains(&s.step) && self.part.step(s.step).is_some_and(|q| !q.off)).cloned().collect();
            sits.sort_by_key(|s| std::cmp::Reverse(s.step));
            sits.truncate(3);
        }
        let told = self.result(&e.output);
        sits.iter().flat_map(|s| self.above(s, want, &told)).collect()
    }
    fn above(&self, sit: &Sit, want: &[Solid], told: &Blend) -> Vec<Way> {
        let (o, n) = (sit.frame.origin(), sit.frame.z());
        // Every height at which something can begin or end.
        let mut hs: Vec<f64> = vec![0.0];
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for b in self.built.bodies.iter().map(|b| &b.body).chain(want.iter().map(|w| &w.body)) {
            for l in lies(b).unwrap_or_default() {
                for p in &l.rim { let h = (*p - o).dot(n); low = low.min(h); high = high.max(h); }
                if let Sits::Plane { o: p, n: m } = l.sits && m.cross(n).norm() < 1e-7 { hs.push((p - o).dot(n)); }
            }
        }
        if low >= high { return vec![]; }
        hs.extend([low, high]);
        hs.sort_by(f64::total_cmp);
        hs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let regions = sit.drawn.sketch.regions();
        if regions.list.is_empty() || hs.len() * regions.list.len() > 4000 { return vec![]; }
        let mids: Vec<f64> = hs.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
        let is_in = |b: &kern_occt::Body, p: &[Vec3]| p.iter().map(|p| kern_occt::Occt.contains(b, *p).unwrap_or(false)).collect::<Vec<bool>>();
        let either = |l: Vec<Vec<bool>>, n: usize| -> Vec<bool> { (0..n).map(|i| l.iter().any(|b| b[i])).collect() };
        let looks: Vec<(Vec<bool>, Vec<bool>)> = regions.list.par_iter().map(|q| {
            let p = q.point_inside();
            let line: Vec<Vec3> = mids.iter().map(|h| sit.frame.to_world(Vec3::new(p.x, p.y, *h))).collect();
            (either(self.built.bodies.iter().map(|b| is_in(&b.body, &line)).collect(), line.len()), either(want.iter().map(|w| is_in(&w.body, &line)).collect(), line.len()))
        }).collect();
        if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("heights {hs:.3?}"); for (q, l) in regions.list.iter().zip(&looks) { let s = |v: &[bool]| v.iter().map(|b| if *b { '#' } else { '.' }).collect::<String>(); eprintln!("   area {:.3} at {:.3?}: {} {}", q.area, q.point_inside(), s(&l.0), s(&l.1)); } }
        let mut all: Vec<Change> = vec![];
        for (area, (was, is)) in looks.iter().enumerate() {
            for more in [true, false] {
                let hit: Vec<usize> = (0..mids.len()).filter(|i| was[*i] != is[*i] && is[*i] == more).collect();
                if let (Some(a), Some(b)) = (hit.first(), hit.last()) { all.push(Change { area, lo: hs[*a], hi: hs[*b + 1], more }); }
            }
        }
        let shape = |l: Vec<usize>| -> Vec<st::Region> { l.into_iter().map(|i| app_engine::shape::remember(&regions.list[i])).collect() };
        let says = |lo: f64, hi: f64, shapes: &Vec<st::Region>, result: &Blend| -> Option<Way> {
            if hi - lo < 1e-6 { return None; }
            let num = |v: f64| Said::plain(if (v - v.round()).abs() < 1e-7 { v.round() } else { v }).num();
            let zero = |v: f64| v.abs() < 1e-6;
            let (h, to, up) = if (lo + hi).abs() < 1e-6 { (num(hi - lo), To::Both, true) } else if hi > 1e-6 { (num(hi), if zero(lo) { To::Far } else { To::Two(num(-lo)) }, true) } else { (num(-lo), if zero(hi) { To::Far } else { To::Two(num(hi)) }, false) };
            let flip = if *result == Blend::Cut { up } else { !up };
            Some(vec![Does::Extrude(st::Extrude { of: sit.step, shapes: shapes.clone(), h, to, flip, taper: Num::from(0.0), result: result.clone(), ..Default::default() })])
        };
        let mut ways = vec![];
        for more in if *told == Blend::Cut { [false, true] } else { [true, false] } {
            let l: Vec<&Change> = all.iter().filter(|c| c.more == more).collect();
            if l.is_empty() { continue; }
            let result = if more { if *told == Blend::New || self.built.bodies.is_empty() { Blend::New } else { Blend::Join } } else { Blend::Cut };
            let (lo, hi) = (l.iter().map(|c| c.lo).fold(f64::INFINITY, f64::min), l.iter().map(|c| c.hi).fold(f64::NEG_INFINITY, f64::max));
            let areas = shape(l.iter().map(|c| c.area).collect());
            // What was in the solid already does not show, neither below nor beside.
            let level = |i: usize, lo: f64, hi: f64| mids.iter().enumerate().filter(|(_, m)| **m > lo && **m < hi).all(|(k, _)| looks[i].1[k] == more);
            let mut reaches = vec![(lo, hi), (lo.min(0.0), hi.max(0.0))];
            // Several areas may go on at different heights because of what stood there. The one that reaches from the drawing counts.
            for c in &l { let r = (c.lo.min(0.0), c.hi.max(0.0)); if !reaches.contains(&r) && reaches.len() < 5 { reaches.push(r); } }
            reaches.dedup();
            for (lo, hi) in reaches {
                ways.extend(says(lo, hi, &areas, &result));
                let wide = shape((0..regions.list.len()).filter(|i| level(*i, lo, hi)).collect());
                if !wide.is_empty() && wide != areas { ways.extend(says(lo, hi, &wide, &result)); }
            }
        }
        // A cut may also leave what lies in the drawing, and take all around it.
        if *told != Blend::New && !self.built.bodies.is_empty() {
            let kept = shape((0..regions.list.len()).filter(|i| looks[*i].1.iter().any(|b| *b)).collect());
            if !kept.is_empty() { for (lo, hi) in [(low - 1.0, high + 1.0), (0.0, high + 1.0), (low - 1.0, 0.0)] { ways.extend(says(lo, hi, &kept, &Blend::Common)); } }
        }
        ways
    }
}
