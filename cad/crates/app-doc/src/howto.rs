//! How an assembly goes together, step by step, once somebody has changed it. As long as nobody has, nothing of it is kept: the program works
//! the order out by itself, and a better one the next time.
use crate::{choice, record};
use std::collections::BTreeSet;

choice! {
    /// What is put in.
    pub enum Goes {
        /// A part: the number of its component, and which one of an assembly inside it is.
        One((u32, u32)) = "one",
        /// Something that was built before, by its place in the list.
        Built(u32) = "built",
    }
}
record! {
    pub struct Did {
        pub puts: Vec<Goes> = vec![],
        /// Without one it is called after what is put in.
        pub title: String = String::new(),
        /// What else has to be known, such as how tight a screw is.
        pub note: String = String::new(),
        /// From where it is looked at: turned and lifted, in degrees. None for the best that is found.
        pub view: Option<(f64, f64)> = None,
    }
}
record! {
    /// Something that is built on its own. The last one is the whole.
    pub struct Built { pub name: String = String::new(), pub steps: Vec<Did> = vec![] }
}
record! { pub struct HowTo { pub built: Vec<Built> = vec![] } }

impl HowTo {
    pub fn none(&self) -> bool { self.built.is_empty() }
    /// Every part that is put in anywhere.
    pub fn parts(&self) -> impl Iterator<Item = (u32, u32)> { self.built.iter().flat_map(|b| &b.steps).flat_map(|s| &s.puts).filter_map(|p| if let Goes::One(u) = p { Some(*u) } else { None }) }
    /// Leaves out parts that are gone or come twice, steps in which nothing is left, and what is built without anybody needing it.
    pub fn sweep(&mut self, here: impl Fn((u32, u32)) -> bool) {
        let mut seen = BTreeSet::new();
        for (i, b) in self.built.iter_mut().enumerate() { for s in &mut b.steps { s.puts.retain(|p| match p { Goes::One(u) => here(*u) && seen.insert(*u), Goes::Built(k) => (*k as usize) < i }); } }
        // something built from nothing is nothing, and what is built is used once
        let mut to: Vec<Option<u32>> = vec![];
        let mut out: Vec<Built> = vec![];
        let n = self.built.len();
        let used: Vec<Option<(usize, usize)>> = (0..n).map(|k| self.built.iter().enumerate().find_map(|(b, q)| q.steps.iter().position(|s| s.puts.contains(&Goes::Built(k as u32))).map(|s| (b, s)))).collect();
        for (i, b) in std::mem::take(&mut self.built).into_iter().enumerate() {
            let mut b = b;
            let mut once = BTreeSet::new();
            for (k, s) in b.steps.iter_mut().enumerate() { s.puts = std::mem::take(&mut s.puts).into_iter().filter_map(|p| match p { Goes::Built(q) => (used[q as usize] == Some((i, k)) && once.insert(q)).then(|| to[q as usize]).flatten().map(Goes::Built), one => Some(one) }).collect(); }
            b.steps.retain(|s| !s.puts.is_empty());
            let keep = !b.steps.is_empty() && (i + 1 == n || used[i].is_some());
            to.push(keep.then_some(out.len() as u32));
            if keep { out.push(b); }
        }
        self.built = out;
    }
    /// Puts a step of something at another place in it.
    pub fn shift(&mut self, b: usize, from: usize, to: usize) -> bool {
        let Some(l) = self.built.get_mut(b).map(|b| &mut b.steps) else { return false };
        if from >= l.len() || to >= l.len() || from == to { return false; }
        let s = l.remove(from);
        l.insert(to, s);
        true
    }
    /// Makes one step of this one and the one before it.
    pub fn join(&mut self, b: usize, s: usize) -> bool {
        let Some(l) = self.built.get_mut(b).map(|b| &mut b.steps) else { return false };
        if s == 0 || s >= l.len() { return false; }
        let q = l.remove(s);
        let p = &mut l[s - 1];
        p.puts.extend(q.puts);
        if p.title.is_empty() { p.title = q.title; }
        p.note = [std::mem::take(&mut p.note), q.note].into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" ");
        p.view = None;
        true
    }
    /// Takes these out of a step, by their place in it, into a step of their own right after it.
    pub fn split(&mut self, b: usize, s: usize, out: &BTreeSet<usize>) -> bool {
        let Some(l) = self.built.get_mut(b).map(|b| &mut b.steps) else { return false };
        let Some(q) = l.get_mut(s) else { return false };
        let (go, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut q.puts).into_iter().enumerate().partition(|(i, _)| out.contains(i));
        let (go, stay): (Vec<Goes>, Vec<Goes>) = (go.into_iter().map(|p| p.1).collect(), stay.into_iter().map(|p| p.1).collect());
        if go.is_empty() || stay.is_empty() { q.puts = if go.is_empty() { stay } else { go }; return false; }
        q.puts = stay;
        l.insert(s + 1, Did { puts: go, ..Did::default() });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{Node, Save};
    fn step(l: &[Goes]) -> Did { Did { puts: l.to_vec(), ..Did::default() } }
    fn one(c: u32) -> Goes { Goes::One((c, 0)) }
    fn sample() -> HowTo { HowTo { built: vec![Built { name: "Wheel".into(), steps: vec![step(&[one(1)]), step(&[one(2), one(3)])] }, Built { name: "Cart".into(), steps: vec![step(&[one(4)]), step(&[Goes::Built(0)]), Did { note: "Hand tight \"first\"".into(), view: Some((35.0, -28.0)), ..step(&[Goes::One((5, 2)), one(6)]) }] }] } }
    #[test]
    fn it_is_read_as_it_was_written() {
        let h = sample();
        let mut t = String::new();
        h.save().write(&mut t);
        assert_eq!(HowTo::load(&Node::read(&t).unwrap()[0].1).unwrap(), h);
    }
    #[test]
    fn parts_that_are_gone_leave_no_empty_step() {
        let mut h = sample();
        h.sweep(|u| u.0 != 4);
        assert_eq!(h.built[1].steps.len(), 2);
        // the wheel is gone, and so is the step in which it was put in
        let mut h = sample();
        h.sweep(|u| u.0 > 3);
        assert_eq!((h.built.len(), h.built[0].name.as_str(), h.built[0].steps.len()), (1, "Cart", 2));
        // a file written by hand that names things twice, or something that only comes later
        let mut h = sample();
        h.built[1].steps.push(step(&[one(4), Goes::Built(0), Goes::Built(7)]));
        h.built[0].steps.push(step(&[Goes::Built(1)]));
        h.sweep(|_| true);
        assert_eq!(h, sample());
        let mut h = HowTo::default();
        h.sweep(|_| true);
        assert!(h.none());
    }
    #[test]
    fn steps_are_moved_joined_and_split() {
        let mut h = sample();
        assert!(h.shift(1, 2, 0) && h.built[1].steps[0].puts.len() == 2 && !h.shift(1, 3, 0) && !h.shift(9, 0, 1));
        assert!(h.shift(1, 0, 2) && h == sample());
        assert!(h.split(1, 2, &[1].into()) && h.built[1].steps[3].puts == [one(6)] && !h.split(1, 3, &[0].into()) && h.built[1].steps[3].puts == [one(6)]);
        assert!(h.join(1, 3) && h.built[1].steps[2].puts.len() == 2 && h.built[1].steps[2].note == sample().built[1].steps[2].note && !h.join(1, 0));
    }
}
