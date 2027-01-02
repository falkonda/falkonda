//! Pulling an assembly apart: every part goes out the short way along the line it was put in on, far enough to stand free, and what is
//! further out goes further, so that the picture reads like the steps in which it is put together.
use super::Asm;
use app_doc::app_joint::CompId;
use kern_math::{Aabb3, Vec3};
use std::collections::{BTreeMap, HashMap};

/// Where the slider stands when everything is just free of the rest. Beyond that is air.
pub const FREE: f64 = 0.6;

/// How far a box reaches along a direction, from and to.
fn along(b: &Aabb3, d: Vec3) -> (f64, f64) {
    let (c, h) = (b.center().dot(d), b.size() / 2.0);
    let r = h.x * d.x.abs() + h.y * d.y.abs() + h.z * d.z.abs();
    (c - r, c + r)
}
/// Whether two boxes are in each other's way when one of them goes along `d`.
fn in_the_way(a: &Aabb3, b: &Aabb3, d: Vec3) -> bool {
    let x = d.any_perp().unwrap_or(Vec3::X);
    // boxes stand along the axes, so for a straight direction the other two axes are the sides to look at
    let (x, y) = if d.x.abs() > 0.999 { (Vec3::Y, Vec3::Z) } else if d.y.abs() > 0.999 { (Vec3::X, Vec3::Z) } else if d.z.abs() > 0.999 { (Vec3::X, Vec3::Y) } else { (x, d.cross(x)) };
    [x, y].into_iter().all(|s| { let ((a0, a1), (b0, b1)) = (along(a, s), along(b, s)); let slack = 1e-3 * (a1 - a0).min(b1 - b0); a0 < b1 - slack && b0 < a1 - slack })
}
/// So far something has to go along `d` to be clear of the others.
fn way_out(own: &Aabb3, others: &[Aabb3], d: Vec3) -> f64 {
    let low = along(own, d).0;
    others.iter().filter(|o| in_the_way(own, o, d)).map(|o| along(o, d).1 - low).fold(0.0, f64::max)
}
fn moved(b: &Aabb3, v: Vec3) -> Aabb3 { Aabb3 { min: b.min + v, max: b.max + v } }

/// Where everything goes: what hangs on something goes along the line it is held on, the rest the short way out.
fn plan<K: Copy + Ord + std::hash::Hash>(boxes: &BTreeMap<K, Aabb3>, still: &[K], holder: &HashMap<K, (K, Vec3)>, mid: Vec3, gap: f64) -> HashMap<K, Vec3> {
    let mut way: HashMap<K, Vec3> = HashMap::new();
    for (&c, b) in boxes {
        if still.contains(&c) { continue; }
        let others: Vec<Aabb3> = boxes.iter().filter(|(o, _)| **o != c).map(|(_, b)| *b).collect();
        let from = b.center() - mid;
        let dirs: Vec<Vec3> = match holder.get(&c) { Some((_, z)) => vec![*z, -*z], None => vec![Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y] };
        // the short way out; where two are alike, the one that leads away from the middle
        let cost = |d: Vec3| way_out(b, &others, d) - 0.25 * from.dot(d);
        if let Some(d) = dirs.into_iter().min_by(|x, y| cost(*x).total_cmp(&cost(*y))) { way.insert(c, d); }
    }
    // what hangs on something that goes another way goes along with it, so it comes after it
    let turns = |c: K| { let (mut n, mut at) = (0, c); while let Some((h, _)) = holder.get(&at) { if let (Some(a), Some(b)) = (way.get(h), way.get(&at)) && a.dot(*b).abs() < 0.99 { n += 1; } at = *h; } n };
    let mut order: Vec<(usize, f64, K)> = way.iter().map(|(c, d)| (turns(*c), (boxes[c].center() - mid).dot(*d), *c)).collect();
    order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut go: HashMap<K, Vec3> = HashMap::new();
    let mut stand: Vec<Aabb3> = still.iter().map(|c| boxes[c]).collect();
    for (_, _, c) in order {
        let d = way[&c];
        // sideways it follows whatever it hangs on
        let (mut at, mut side) = (c, Vec3::ZERO);
        while let Some((h, _)) = holder.get(&at) {
            let Some(hd) = way.get(h) else { break };
            if hd.dot(d).abs() < 0.99 { let g = go.get(h).copied().unwrap_or(Vec3::ZERO); side = g - d * g.dot(d); break; }
            at = *h;
        }
        let own = moved(&boxes[&c], side);
        let out = way_out(&own, &stand, d);
        let v = side + d * if out > 0.0 { out + gap } else { gap };
        stand.push(moved(&boxes[&c], v));
        go.insert(c, v);
    }
    go
}
/// The same for bodies that nothing holds together. The largest one stays.
pub fn loose(boxes: &[Aabb3]) -> Vec<Vec3> {
    let all = boxes.iter().fold(Aabb3::EMPTY, |a, b| a.union(*b));
    let list: BTreeMap<usize, Aabb3> = boxes.iter().copied().enumerate().filter(|(_, b)| !b.is_empty()).collect();
    let Some(still) = list.iter().max_by(|a, b| a.1.size().norm().total_cmp(&b.1.size().norm())).map(|b| *b.0) else { return vec![Vec3::ZERO; boxes.len()] };
    let go = plan(&list, &[still], &HashMap::new(), all.center(), all.size().norm() * 0.05);
    (0..boxes.len()).map(|i| go.get(&i).map_or(Vec3::ZERO, |v| *v / FREE)).collect()
}

impl Asm {
    /// Works out where every piece goes. What stands on the ground stays, and so does the largest part if nothing does.
    pub fn plan_apart(&mut self) {
        let all = self.bounds(None);
        self.ways = vec![Vec3::ZERO; self.pieces.len()];
        if all.is_empty() { return; }
        let (mid, gap) = (all.center(), all.size().norm() * 0.05);
        let mech = &self.doc.mech;
        // what moves as one piece goes as one piece
        let unit = |c: CompId| self.unit(c);
        let boxes: BTreeMap<CompId, Aabb3> = self.pieces.iter().map(|p| unit(p.comp)).collect::<std::collections::BTreeSet<_>>().into_iter().map(|c| (c, self.bounds(Some(c)))).filter(|(_, b)| !b.is_empty()).collect();
        let grounded = |c: CompId| { let mut at = Some(c); while let Some(q) = at.and_then(|c| mech.component(c)) { if q.ground { return true; } at = q.holder; } false };
        let mut still: Vec<CompId> = boxes.keys().copied().filter(|c| grounded(*c)).collect();
        // where much stands on the ground, as in an opened file, only the largest stays
        let mut ground = std::mem::take(&mut still);
        ground.sort_by(|a, b| boxes[b].size().norm().total_cmp(&boxes[a].size().norm()));
        still.extend(ground.first());
        if still.is_empty() { still.extend(boxes.iter().max_by(|a, b| a.1.size().norm().total_cmp(&b.1.size().norm())).map(|(c, _)| *c)); }
        // who holds whom, from what stands still outwards
        let mut holder: HashMap<CompId, (CompId, Vec3)> = HashMap::new();
        let mut row = still.clone();
        let mut others = ground.into_iter().skip(1);
        let mut i = 0;
        loop {
            let Some(&c) = row.get(i) else { match others.next() { Some(o) => { if !row.contains(&o) { row.push(o); } continue; } None => break } };
            i += 1;
            for j in mech.joints().iter().filter(|j| j.on) {
                let (x, y) = (unit(j.a.on), unit(j.b.on));
                let o = if x == c { y } else if y == c { x } else { continue };
                if row.contains(&o) || !boxes.contains_key(&o) { continue; }
                let Some(f) = mech.connector_frame(&j.a) else { continue };
                holder.insert(o, (c, f.z()));
                row.push(o);
            }
        }
        let go = plan(&boxes, &still, &holder, mid, gap);
        self.ways = self.pieces.iter().map(|p| go.get(&unit(p.comp)).map_or(Vec3::ZERO, |v| *v / FREE)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Aabb3 { Aabb3 { min: Vec3::new(x.0, y.0, z.0), max: Vec3::new(x.1, y.1, z.1) } }

    #[test]
    fn the_short_way_out() {
        let (plate, pin) = (b((0.0, 60.0), (0.0, 40.0), (0.0, 12.0)), b((10.0, 15.0), (10.0, 15.0), (-3.0, 27.0)));
        assert_eq!(way_out(&pin, &[plate], Vec3::Z), 15.0);
        assert_eq!(way_out(&pin, &[plate], -Vec3::Z), 27.0);
        // what lies beside is not in the way
        assert_eq!(way_out(&pin, &[b((20.0, 60.0), (0.0, 40.0), (0.0, 12.0))], Vec3::Z), 0.0);
    }
}
