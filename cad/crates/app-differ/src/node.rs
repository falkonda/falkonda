//! What a record says, field by field: where two differ, and how the changes of two people to one record come together.
//! Everything works on [`Save::whole`], in which each list says what it is.
use app_doc::tree::{Node, marked};

/// The mark of a list and what is in it.
pub(crate) fn open(n: &Node) -> (&str, &[Node]) {
    match n { Node::List(l) => match l.split_first() { Some((Node::Word(w), rest)) if w.starts_with('#') => (w, rest), _ => ("", l) }, _ => ("", &[]) }
}
/// A field of a record, or what stands at a key of a map.
pub(crate) fn field<'a>(n: &'a Node, key: &str) -> Option<&'a Node> { open(n).1.chunks_exact(2).find(|p| p[0].str().is_ok_and(|k| k == key)).map(|p| &p[1]) }

/// The same, wherever the faces and edges in it were last seen: that follows from the numbers before them.
pub(crate) fn same(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::List(p), Node::List(q)) => {
            let n = match open(a).0 { "#face" if open(b).0 == "#face" => 4, "#edge" if open(b).0 == "#edge" => return same_edge(p, q), _ => { if p.len() != q.len() { return false; } p.len() } };
            p.len() >= n && q.len() >= n && (n == p.len() || open(a).0 != "#face" || p.get(5) == q.get(5)) && p[..n].iter().zip(&q[..n]).all(|(a, b)| same(a, b))
        }
        _ => a == b,
    }
}
// inside of an edge its two faces have no mark: a step, a side, a copy and a place
fn same_edge(p: &[Node], q: &[Node]) -> bool {
    let face = |a: &Node, b: &Node| matches!((a, b), (Node::List(a), Node::List(b)) if a.len() == 4 && b.len() == 4 && a[..3] == b[..3]);
    p.len() == 4 && q.len() == 4 && face(&p[1], &q[1]) && face(&p[2], &q[2])
}
/// How far apart two edges between the same faces were seen.
fn apart(a: &Node, b: &Node) -> f64 {
    let at = |n: &Node| -> Option<[f64; 3]> { let (w, l) = open(n); let p = if w == "#edge" { l.get(2)? } else { return None }; app_doc::tree::Save::load(p).ok() };
    match (at(a), at(b)) { (Some(a), Some(b)) => (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f64::max), _ => 0.0 }
}
/// An edge in it is now seen at another place, between the same two faces.
pub(crate) fn strayed(a: &Node, b: &Node) -> bool {
    if open(a).0 == "#edge" && open(b).0 == "#edge" { return apart(a, b) > 2e-3; }
    matches!((a, b), (Node::List(p), Node::List(q)) if p.len() == q.len() && p.iter().zip(q).any(|(a, b)| strayed(a, b)))
}

/// Which of the new ones each old one is. What is the same is found first, and of edges between the same faces the nearest.
pub(crate) fn paired(old: &[Node], new: &[Node]) -> Vec<Option<usize>> {
    let mut free = vec![true; new.len()];
    old.iter().map(|o| {
        let i = (0..new.len()).filter(|i| free[*i] && same(o, &new[*i])).min_by(|a, b| apart(o, &new[*a]).total_cmp(&apart(o, &new[*b])))?;
        free[i] = false;
        Some(i)
    }).collect()
}

/// What tells the things in a list apart, if they have a number of their own.
fn key_of(parent: &str, n: &Node) -> Option<String> {
    let text = |n: &Node| { let mut s = String::new(); n.write(&mut s); s };
    let (w, l) = open(n);
    match (w, parent) {
        ("#record", "told") => Some(format!("{} {} {} {}", text(field(n, "of")?), text(field(n, "aside")?), text(field(n, "a")?), text(field(n, "b")?))),
        ("#record", "touches") => Some(format!("{} {}", text(field(n, "a")?), text(field(n, "b")?))),
        ("#record", "puts") => field(n, "size").map(text),
        ("#record", "other") => field(n, "at").map(text),
        ("#record", "wires" | "poses") => field(n, "name").map(text),
        ("#record", "leads" | "feels") => Some(format!("{} {}", text(field(n, "joint")?), text(field(n, "motor").or_else(|| field(n, "to"))?))),
        ("#record", _) => field(n, "id").or_else(|| field(n, "no")).filter(|n| matches!(n, Node::Word(_))).map(text),
        ("#row", "ties") => l.first().map(text),
        _ => None,
    }
}
fn keys(parent: &str, l: &[Node]) -> Option<Vec<String>> {
    let k: Option<Vec<String>> = l.iter().map(|n| key_of(parent, n)).collect();
    k.filter(|k| (1..k.len()).all(|i| !k[..i].contains(&k[i])))
}

/// Lists that mean nothing in pieces: a matrix, and a circuit board with everything on it.
const WHOLE: [&str; 3] = ["lay", "board", "rims"];

/// One thing that differs: the way to it, and what stood there.
#[derive(Clone, Debug)]
pub(crate) struct Leaf { pub path: Vec<String>, pub old: Option<Node>, pub new: Option<Node> }

pub(crate) fn leaves(old: &Node, new: &Node) -> Vec<Leaf> { let mut out = vec![]; walk(&mut vec![], Some(old), Some(new), &mut out); out }

fn walk(path: &mut Vec<String>, old: Option<&Node>, new: Option<&Node>, out: &mut Vec<Leaf>) {
    let (Some(a), Some(b)) = (old, new) else { if old.is_some() || new.is_some() { out.push(Leaf { path: path.clone(), old: old.cloned(), new: new.cloned() }); } return };
    if same(a, b) { return; }
    let ((w, p), (v, q)) = (open(a), open(b));
    if path.last().is_some_and(|k| WHOLE.contains(&&**k)) { out.push(Leaf { path: path.clone(), old: old.cloned(), new: new.cloned() }); return; }
    let mut each = |k: String, a: Option<&Node>, b: Option<&Node>| { path.push(k); walk(path, a, b, out); path.pop(); };
    match (w, v) {
        ("#record", "#record") => { for (x, y) in p.chunks_exact(2).zip(q.chunks_exact(2)) { each(x[0].str().unwrap_or("").into(), Some(&x[1]), Some(&y[1])); } return; }
        ("#kind", "#kind") if p[0] == q[0] => { each(p[0].str().unwrap_or("").into(), p.get(1), q.get(1)); return; }
        ("#one", "#one") if p.len() == 1 && q.len() == 1 && !matches!(open(&p[0]).0, "") => return walk(path, p.first(), q.first(), out),
        ("#map", "#map") => {
            let name = |k: &Node| { let mut s = String::new(); k.bare().write(&mut s); s.trim_matches('"').to_string() };
            for x in p.chunks_exact(2) { each(name(&x[0]), Some(&x[1]), q.chunks_exact(2).find(|y| y[0] == x[0]).map(|y| &y[1])); }
            for y in q.chunks_exact(2) { if !p.chunks_exact(2).any(|x| x[0] == y[0]) { each(name(&y[0]), None, Some(&y[1])); } }
            return;
        }
        ("#list", "#list") => {
            let parent = path.last().cloned().unwrap_or_default();
            if let (Some(a), Some(b)) = (keys(&parent, p), keys(&parent, q)) && !(p.is_empty() && q.is_empty()) {
                let mut each = |k: &str, a: Option<&Node>, b: Option<&Node>| { path.push(k.into()); walk(path, a, b, out); path.pop(); };
                for (i, k) in a.iter().enumerate() { each(k, Some(&p[i]), b.iter().position(|q| q == k).map(|i| &q[i])); }
                for (i, k) in b.iter().enumerate() { if !a.contains(k) { each(k, None, Some(&q[i])); } }
                if out.is_empty() { out.push(Leaf { path: path.clone(), old: old.cloned(), new: new.cloned() }); }
                return;
            }
            if p.len() == q.len() && p.iter().chain(q).all(|n| open(n).0 == "#record") { for i in 0..p.len() { path.push((i + 1).to_string()); walk(path, Some(&p[i]), Some(&q[i]), out); path.pop(); } return; }
        }
        _ => {}
    }
    out.push(Leaf { path: path.clone(), old: old.cloned(), new: new.cloned() });
}

/// Where both changed the same thing, each in another way.
#[derive(Clone, Debug)]
pub(crate) struct Both { pub path: Vec<String>, pub mine: Option<Node>, pub theirs: Option<Node> }

/// How a text inside of a record is put together, if somebody knows: a sketch.
pub(crate) type Inside<'a> = dyn FnMut(&str, &Node, &Node, &Node) -> Option<Node> + 'a;

pub(crate) struct Merge<'a> { pub theirs_wins: bool, pub both: Vec<Both>, pub inside: &'a mut Inside<'a>, path: Vec<String> }

impl<'a> Merge<'a> {
    pub fn new(theirs_wins: bool, inside: &'a mut Inside<'a>) -> Self { Self { theirs_wins, both: vec![], inside, path: vec![] } }

    /// `b` is what both started from.
    pub fn three(&mut self, b: Option<&Node>, m: Option<&Node>, t: Option<&Node>) -> Option<Node> {
        let like = |a: Option<&Node>, b: Option<&Node>| match (a, b) { (Some(a), Some(b)) => same(a, b), (None, None) => true, _ => false };
        if like(m, t) || like(b, t) { return m.cloned(); }
        if like(b, m) { return t.cloned(); }
        if let (Some(b), Some(m), Some(t)) = (b, m, t) { if let Some(n) = self.deep(b, m, t) { return Some(n); } }
        else if let (None, Some(m), Some(t)) = (b, m, t) && open(m).0 == "#map" && let Some(n) = self.deep(&marked("#map", []), m, t) { return Some(n); }
        self.clash(m, t)
    }
    fn clash(&mut self, m: Option<&Node>, t: Option<&Node>) -> Option<Node> {
        self.both.push(Both { path: self.path.clone(), mine: m.cloned(), theirs: t.cloned() });
        if self.theirs_wins { t } else { m }.cloned()
    }
    fn step(&mut self, k: &str, b: Option<&Node>, m: Option<&Node>, t: Option<&Node>) -> Option<Node> { self.path.push(k.into()); let n = self.three(b, m, t); self.path.pop(); n }

    fn deep(&mut self, b: &Node, m: &Node, t: &Node) -> Option<Node> {
        let ((w, p), (v, q), (u, r)) = (open(b), open(m), open(t));
        let parent = self.path.last().cloned().unwrap_or_default();
        if let (Node::Text(_), Node::Text(_), Node::Text(_)) = (b, m, t) { return (self.inside)(&parent, b, m, t); }
        if w != v || v != u { return None; }
        if WHOLE.contains(&&*parent) { return None; }
        match w {
            "#record" => {
                let mut out = vec![];
                for i in (0..p.len()).step_by(2) {
                    let k = p[i].str().ok()?;
                    // the last number that was given: whatever both gave stays taken
                    let n = if k == "last" { let n = |n: &Node| n.str().ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0); if n(&q[i + 1]) >= n(&r[i + 1]) { q[i + 1].clone() } else { r[i + 1].clone() } } else { self.step(k, Some(&p[i + 1]), Some(&q[i + 1]), Some(&r[i + 1]))? };
                    out.extend([p[i].clone(), n]);
                }
                Some(marked(w, out))
            }
            "#kind" if p[0] == q[0] && q[0] == r[0] => { let k = p[0].str().ok()?.to_string(); let n = self.step(&k, p.get(1), q.get(1), r.get(1))?; Some(marked(w, [p[0].clone(), n])) }
            "#one" if [p, q, r].iter().all(|l| l.len() == 1) && !open(&p[0]).0.is_empty() => { let n = self.three(p.first(), q.first(), r.first())?; Some(marked(w, [n])) }
            "#map" => {
                let at = |l: &[Node], k: &Node| l.chunks_exact(2).find(|x| x[0] == *k).map(|x| x[1].clone());
                let mut all: Vec<Node> = q.chunks_exact(2).map(|x| x[0].clone()).collect();
                all.extend(r.chunks_exact(2).map(|x| x[0].clone()).filter(|k| at(q, k).is_none()));
                let mut out = vec![];
                for k in all { let mut name = String::new(); k.bare().write(&mut name); if let Some(n) = self.step(name.trim_matches('"'), at(p, &k).as_ref(), at(q, &k).as_ref(), at(r, &k).as_ref()) { out.extend([k, n]); } }
                Some(marked(w, out))
            }
            "#list" => {
                if let (Some(a), Some(c), Some(d)) = (keys(&parent, p), keys(&parent, q), keys(&parent, r)) { return Some(self.numbered(&parent, [p, q, r], [a, c, d])); }
                let records = [p, q, r].iter().all(|l| l.iter().all(|n| open(n).0 == "#record"));
                if records && p.len() == q.len() && q.len() == r.len() { let l: Vec<Node> = (0..p.len()).filter_map(|i| self.step(&(i + 1).to_string(), p.get(i), q.get(i), r.get(i))).collect(); return Some(marked(w, l)); }
                sets(p, q, r, records).map(|l| marked(w, l))
            }
            _ => None,
        }
    }
    /// Things with a number of their own. Where both gave the same new number to different things, those of the others get new ones.
    fn numbered(&mut self, parent: &str, [p, q, r]: [&[Node]; 3], [a, c, d]: [Vec<String>; 3]) -> Node {
        let at = |k: &[String], l: &[Node], n: &str| k.iter().position(|k| k == n).map(|i| l[i].clone());
        let mut out = vec![];
        let mut next = a.iter().chain(&c).chain(&d).filter_map(|k| k.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        for (i, k) in c.iter().enumerate() {
            let (b, t) = (at(&a, p, k), at(&d, r, k));
            // two new ones with one number
            if b.is_none() && t.as_ref().is_some_and(|t| !same(t, &q[i])) && k.parse::<u32>().is_ok() && parent != "puts" && parent != "ties" { out.push(q[i].clone()); continue; }
            out.extend(self.step(k, b.as_ref(), Some(&q[i]), t.as_ref()));
        }
        for (i, k) in d.iter().enumerate() {
            let b = at(&a, p, k);
            if let Some(m) = at(&c, q, k) {
                if b.is_none() && !same(&m, &r[i]) && k.parse::<u32>().is_ok() && parent != "puts" && parent != "ties" && !q.iter().any(|m| same(m, &renumber(&r[i], m))) { out.push(with_number(&r[i], next)); next += 1; }
                continue;
            }
            out.extend(self.step(k, b.as_ref(), None, Some(&r[i])));
        }
        marked("#list", out)
    }
}
fn with_number(n: &Node, id: u32) -> Node {
    let (w, l) = open(n);
    marked(w, l.chunks_exact(2).flat_map(|p| [p[0].clone(), if p[0].str().is_ok_and(|k| k == "id" || k == "no") { Node::Word(id.to_string()) } else { p[1].clone() }]))
}
fn renumber(n: &Node, like: &Node) -> Node { field(like, "id").or_else(|| field(like, "no")).and_then(|i| i.str().ok()?.parse().ok()).map_or_else(|| n.clone(), |i| with_number(n, i)) }

/// Faces, edges, lines: what one of them took out is out, and what one of them put in is in. `None` if both changed the same one.
fn sets(p: &[Node], q: &[Node], r: &[Node], records: bool) -> Option<Vec<Node>> {
    let (to_m, to_t) = (paired(p, q), paired(p, r));
    let fresh = |to: &[Option<usize>], n: usize| (0..n).filter(|i| !to.contains(&Some(*i))).collect::<Vec<_>>();
    let (new_m, new_t) = (fresh(&to_m, q.len()), fresh(&to_t, r.len()));
    if records && (0..p.len()).any(|i| to_m[i].is_none() && to_t[i].is_none()) && !(new_m.len() == new_t.len() && new_m.iter().zip(&new_t).all(|(a, b)| same(&q[*a], &r[*b]))) { return None; }
    let gone: Vec<usize> = (0..p.len()).filter(|i| to_t[*i].is_none()).filter_map(|i| to_m[i]).collect();
    let mut out: Vec<(Option<usize>, Node)> = q.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(i, n)| (to_m.iter().position(|m| *m == Some(i)), n.clone())).collect();
    for i in new_t {
        if new_m.iter().any(|m| same(&q[*m], &r[i])) { continue; }
        // after what it follows in the list of the others
        let after = (0..i).rev().find_map(|k| to_t.iter().position(|t| *t == Some(k))).and_then(|b| out.iter().position(|o| o.0 == Some(b)));
        let mut at = after.map_or(0, |a| a + 1);
        while out.get(at).is_some_and(|o| o.0.is_none()) { at += 1; }
        out.insert(at, (None, r[i].clone()));
    }
    Some(out.into_iter().map(|o| o.1).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_doc::tree::Save;
    use app_doc::{Edge, Face, Side};

    fn f(step: u32, x: f64) -> Face { Face { step, side: Side::Wall(step), copy: 0, comp: 0, near: [x, 0.0, 0.0] } }
    fn three<T: Save>(b: &T, m: &T, t: &T) -> (T, usize) {
        let mut no = |_: &str, _: &Node, _: &Node, _: &Node| None;
        let mut g = Merge::new(false, &mut no);
        let n = g.three(Some(&b.whole()), Some(&m.whole()), Some(&t.whole())).unwrap();
        (T::load(&n.bare()).unwrap(), g.both.len())
    }

    #[test]
    fn a_place_that_moved_along_is_no_change() {
        let e = |x: f64| Edge::new(f(1, x), f(2, x), [x, 0.0, 0.0]);
        assert!(same(&f(1, 0.0).whole(), &f(1, 5.0).whole()) && !same(&f(1, 0.0).whole(), &f(2, 0.0).whole()));
        assert!(same(&e(0.0).whole(), &e(5.0).whole()) && strayed(&vec![e(0.0)].whole(), &vec![e(5.0)].whole()) && !strayed(&e(1.0).whole(), &e(1.001).whole()));
        assert!(!same(&e(0.0).whole(), &Edge::new(f(1, 0.0), f(3, 0.0), [0.0; 3]).whole()));
        // of two edges between the same faces the right one is gone
        assert_eq!(paired(&[e(0.0).whole(), e(9.0).whole()], &[e(8.9).whole()]), [Some(0), None]);
        assert_eq!(leaves(&vec![f(1, 0.0)].whole(), &vec![f(1, 3.0), f(2, 0.0)].whole()).len(), 1);
    }
    #[test]
    fn two_people_choose_faces() {
        let (a, n) = three(&vec![f(1, 0.0), f(2, 0.0), f(3, 0.0)], &vec![f(1, 1.0), f(3, 0.0), f(4, 0.0)], &vec![f(2, 0.0), f(3, 0.0), f(5, 0.0), f(4, 0.0)]);
        assert_eq!((a, n), (vec![f(3, 0.0), f(4, 0.0), f(5, 0.0)], 0));
        // numbers are kept as a list too
        assert_eq!(three(&vec![1u32, 2], &vec![1, 2, 3], &vec![2, 4]), (vec![2, 3, 4], 0));
    }
    #[test]
    fn two_people_change_one_record() {
        use app_doc::steps::{Hole, Spot};
        let s = |x: f64| Spot { x: x.into(), y: 0.0.into() };
        let h = |l: Vec<Spot>, d: f64| Hole { spots: l, d: d.into(), ..Hole::default() };
        // both another field, and another place each
        assert_eq!(three(&h(vec![s(1.0), s(2.0)], 8.0), &h(vec![s(1.5), s(2.0)], 8.0), &h(vec![s(1.0), s(2.5)], 9.0)), (h(vec![s(1.5), s(2.5)], 9.0), 0));
        // both one more
        assert_eq!(three(&h(vec![s(1.0)], 8.0), &h(vec![s(1.0), s(2.0)], 8.0), &h(vec![s(1.0), s(3.0)], 8.0)), (h(vec![s(1.0), s(2.0), s(3.0)], 8.0), 0));
        // one moved what the other took out
        assert_eq!(three(&h(vec![s(1.0), s(2.0)], 8.0), &h(vec![s(1.0), s(4.0)], 8.0), &h(vec![s(1.0)], 8.0)), (h(vec![s(1.0), s(4.0)], 8.0), 1));
        // both the same number
        assert_eq!(three(&h(vec![], 8.0), &h(vec![], 9.0), &h(vec![], 10.0)), (h(vec![], 9.0), 1));
    }
}
