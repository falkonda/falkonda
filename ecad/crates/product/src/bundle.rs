//! Cables that are tied into one bundle, which parts on its way: from one plug to a branch, and from there to others.
//!
//! A bundle is a tree. Its leaves are plugs, and where it branches there is a knot with a letter. A cable belongs to it if
//! both of its plugs do, and is as long as its way through the tree. So the ways are what counts, and
//! [`Product::settle`] writes the lengths of the cables by them.

use crate::file::{By, End, Link, Product, Rest};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A plug, or a place where a bundle branches.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Node {
    Plug(End),
    /// `A`, `B` and so on, without a dot in it.
    Knot(String),
}

/// A piece of a bundle between two nodes.
#[derive(Clone, PartialEq, Debug)]
pub struct Way {
    pub ends: [Node; 2],
    pub length_mm: f64,
    pub(crate) rest: Rest,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Bundle {
    pub name: String,
    pub ways: Vec<Way>,
    /// The wires are only tied, with no sleeve around them.
    pub is_bare: bool,
    pub(crate) rest: Rest,
}

/// No piece is shorter, as nobody could make it.
pub const SHORTEST: f64 = 5.0;
/// From a plug to the first branch, where nothing says how far it is.
const TAIL: f64 = 50.0;
/// Two branches that would be closer than this are one.
const NEAR: f64 = 20.0;

impl Node {
    pub fn parse(text: &str) -> Option<Node> {
        let text = text.trim();
        End::parse(text).map(Node::Plug).or_else(|| (!text.is_empty() && !text.contains('.')).then(|| Node::Knot(text.to_owned())))
    }

    pub fn plug(&self) -> Option<&End> {
        if let Node::Plug(e) = self { Some(e) } else { None }
    }
}

impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Plug(e) => e.fmt(f),
            Node::Knot(k) => f.write_str(k),
        }
    }
}

impl Way {
    pub fn new(a: Node, b: Node, length_mm: f64) -> Way {
        Way { ends: [a, b], length_mm, rest: Rest::new() }
    }

    /// The end that is not this one.
    pub fn other(&self, node: &Node) -> &Node {
        if self.ends[0] == *node { &self.ends[1] } else { &self.ends[0] }
    }

    pub fn has(&self, node: &Node) -> bool {
        self.ends.contains(node)
    }

    /// `Main.J3 to A`.
    pub fn title(&self) -> String {
        format!("{} to {}", self.ends[0], self.ends[1])
    }
}

/// `A` to `Z`, then `A2` and so on.
pub(crate) fn letters(i: usize) -> String {
    let letter = char::from(b'A' + (i % 26) as u8);
    if i < 26 { letter.to_string() } else { format!("{letter}{}", i / 26 + 1) }
}

/// Lengths are not finer than a tenth of a millimetre.
fn tidy(mm: f64) -> f64 {
    (mm * 10.0).round() / 10.0
}

fn tail(length: f64) -> f64 {
    ((length / 4.0).clamp(10.0, TAIL) / 5.0).round() * 5.0
}

impl Bundle {
    /// The nodes in the order of the ways.
    pub fn nodes(&self) -> Vec<&Node> {
        let mut out: Vec<&Node> = Vec::new();
        for n in self.ways.iter().flat_map(|w| &w.ends) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
        out
    }

    pub fn has(&self, node: &Node) -> bool {
        self.ways.iter().any(|w| w.has(node))
    }

    pub fn has_plug(&self, end: &End) -> bool {
        self.ways.iter().flat_map(|w| &w.ends).any(|n| n.plug() == Some(end))
    }

    /// The ways that end at a node.
    pub fn at(&self, node: &Node) -> Vec<usize> {
        (0..self.ways.len()).filter(|i| self.ways[*i].has(node)).collect()
    }

    /// The ways from one node to another, in this order.
    pub fn path(&self, from: &Node, to: &Node) -> Option<Vec<usize>> {
        let mut open = vec![(from, Vec::new())];
        while let Some((node, way)) = open.pop() {
            if node == to {
                return Some(way);
            }
            // A way is never gone twice, so this ends in a broken bundle too.
            if way.len() > self.ways.len() {
                return None;
            }
            for i in self.at(node) {
                if way.last() != Some(&i) {
                    let mut next = way.clone();
                    next.push(i);
                    open.push((self.ways[i].other(node), next));
                }
            }
        }
        None
    }

    pub fn length(&self, from: &Node, to: &Node) -> Option<f64> {
        Some(tidy(self.path(from, to)?.iter().map(|i| self.ways[*i].length_mm).sum()))
    }

    /// Why it can't be made, if somebody wrote it by hand.
    pub fn trouble(&self) -> Option<String> {
        let nodes = self.nodes();
        let mut known: BTreeSet<&Node> = nodes.first().copied().into_iter().collect();
        while let Some(next) = self.ways.iter().find_map(|w| {
            let [a, b] = [&w.ends[0], &w.ends[1]];
            [(a, b), (b, a)].into_iter().find(|(x, y)| known.contains(x) && !known.contains(y)).map(|p| p.1)
        }) {
            known.insert(next);
        }
        if let Some(far) = nodes.iter().find(|n| !known.contains(*n)) {
            return Some(format!("{far} is not joined to {}", nodes[0]));
        }
        if self.ways.len() + 1 != nodes.len().max(1) {
            return Some("its ways make a loop".to_owned());
        }
        let through = nodes.iter().find(|n| n.plug().is_some() && self.at(n).len() > 1);
        through.map(|n| format!("{n} is a plug, so only one way can end there"))
    }

    fn free_knot(&self) -> Node {
        (0..).map(|i| Node::Knot(letters(i))).find(|k| !self.has(k)).unwrap_or(Node::Knot("A".to_owned()))
    }

    /// The knot about so far from a plug on the way to another node. A new one is made where none is near.
    fn knot_on(&mut self, from: &Node, to: &Node, mm: f64, near: f64) -> Option<(Node, f64)> {
        let path = self.path(from, to)?;
        let whole: f64 = path.iter().map(|i| self.ways[*i].length_mm).sum();
        let mm = mm.min(whole - SHORTEST).max(SHORTEST);
        let (mut node, mut gone) = (from.clone(), 0.0);
        let mut best: Option<(Node, f64)> = None;
        let mut cut = None;
        for i in path {
            let next = gone + self.ways[i].length_mm;
            if cut.is_none() && mm < next {
                cut = Some((i, node.clone(), gone));
            }
            node = self.ways[i].other(&node).clone();
            gone = next;
            let is_nearer = best.as_ref().is_none_or(|b| (gone - mm).abs() < (b.1 - mm).abs());
            if node.plug().is_none() && (gone - mm).abs() <= near && is_nearer {
                best = Some((node.clone(), gone));
            }
        }
        if best.is_some() {
            return best;
        }
        let (i, before, gone) = cut?;
        let (knot, after, long) = (self.free_knot(), self.ways[i].other(&before).clone(), self.ways[i].length_mm);
        self.ways[i] = Way { ends: [before, knot.clone()], length_mm: tidy(mm - gone), rest: std::mem::take(&mut self.ways[i].rest) };
        self.ways.insert(i + 1, Way::new(knot.clone(), after, tidy(long - (mm - gone))));
        Some((knot, mm))
    }

    /// Leads one more cable through the bundle, so that it keeps its length. False if no board of it is known there.
    fn take(&mut self, ends: &[End; 2], length: f64) -> bool {
        if self.ways.is_empty() {
            self.ways.push(Way::new(Node::Plug(ends[0].clone()), Node::Plug(ends[1].clone()), length));
            return true;
        }
        let short = tail(length);
        let near = NEAR.min(short / 2.0);
        let on_board = |b: &Bundle, end: &End| b.nodes().into_iter().find(|n| n.plug().is_some_and(|p| p.board == end.board && p != end)).cloned();
        if !ends.iter().any(|e| self.has_plug(e)) {
            // One end first, beside the plug of the same board.
            let Some((k, beside)) = [0, 1].into_iter().find_map(|k| Some((k, on_board(self, &ends[k])?))) else { return false };
            let far = self.farthest(&beside);
            let Some((knot, _)) = self.knot_on(&beside, &far, short, NEAR) else { return false };
            self.ways.push(Way::new(Node::Plug(ends[k].clone()), knot, short));
        }
        let k = usize::from(!self.has_plug(&ends[0]));
        let (from, new) = (Node::Plug(ends[k].clone()), &ends[1 - k]);
        if self.has_plug(new) {
            return true;
        }
        let to = on_board(self, new).filter(|n| *n != from).unwrap_or_else(|| self.farthest(&from));
        let Some((knot, gone)) = self.knot_on(&from, &to, length - short, near) else { return false };
        self.ways.push(Way::new(knot, Node::Plug(new.clone()), tidy((length - gone).max(SHORTEST))));
        true
    }

    fn farthest(&self, from: &Node) -> Node {
        let far = |n: &&Node| self.length(from, n).unwrap_or(0.0);
        self.nodes().into_iter().filter(|n| n.plug().is_some()).max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(from).clone()
    }

    /// Takes off what leads to no plug that is needed, and knots where nothing branches any more.
    fn prune(&mut self, needed: &BTreeSet<End>) {
        loop {
            let nodes: Vec<Node> = self.nodes().into_iter().cloned().collect();
            let Some((node, at)) = nodes.into_iter().find_map(|n| {
                let at = self.at(&n);
                let is_loose = at.len() == 1 && n.plug().is_none_or(|p| !needed.contains(p));
                let is_through = at.len() == 2 && n.plug().is_none();
                (is_loose || is_through).then_some((n, at))
            }) else {
                return;
            };
            let last = self.ways.remove(at[at.len() - 1]);
            if at.len() == 2 {
                let way = &mut self.ways[at[0]];
                let other = last.other(&node).clone();
                let k = usize::from(way.ends[1] == node);
                way.ends[k] = other;
                way.length_mm = tidy(way.length_mm + last.length_mm);
            }
        }
    }
}

impl Product {
    /// The bundle that a cable runs in.
    pub fn bundle_of(&self, link: usize) -> Option<usize> {
        let link = self.links.get(link).filter(|l| l.cable().is_some())?;
        self.bundles.iter().position(|b| link.ends.iter().all(|e| b.has_plug(e)))
    }

    /// The cables of a bundle.
    pub fn cables_of(&self, bundle: usize) -> Vec<usize> {
        (0..self.links.len()).filter(|i| self.bundle_of(*i) == Some(bundle)).collect()
    }

    /// The cables that have a plug in common with this one, itself among them, and those that have one with these.
    fn sharing(&self, link: usize) -> Vec<usize> {
        let mut out = vec![link];
        let mut i = 0;
        while let Some(&at) = out.get(i) {
            let more = (0..self.links.len()).filter(|k| self.links[*k].cable().is_some() && self.links[*k].ends.iter().any(|e| self.links[at].has(e)));
            let more: Vec<usize> = more.filter(|k| !out.contains(k)).collect();
            out.extend(more);
            i += 1;
        }
        out
    }

    fn free_bundle(&self) -> String {
        (1..).map(|n| format!("H{n}")).find(|n| self.bundles.iter().all(|b| b.name != *n)).unwrap_or_default()
    }

    /// Puts everything right that follows from the links: bundles lose what has gone, cables that share a plug are in one
    /// bundle, and each cable is as long as its way.
    pub fn settle(&mut self) {
        for i in 0..self.bundles.len() {
            let cables = self.cables_of(i);
            let needed = cables.iter().flat_map(|c| self.links[*c].ends.clone()).collect();
            self.bundles[i].prune(&needed);
            if cables.len() < 2 {
                self.bundles[i].ways.clear();
            }
        }
        self.bundles.retain(|b| !b.ways.is_empty());
        for i in 0..self.links.len() {
            let all = if self.links[i].cable().is_some() { self.sharing(i) } else { Vec::new() };
            if all.len() > 1 && all.iter().any(|c| self.bundle_of(*c).is_none_or(|b| Some(b) != self.bundle_of(i))) {
                // They have a plug in common, so this finds a way.
                _ = self.put_together(&all);
            }
        }
        self.measure();
    }

    /// Writes the lengths of the ways to the cables.
    fn measure(&mut self) {
        for i in 0..self.links.len() {
            let Some(b) = self.bundle_of(i) else { continue };
            let [from, to] = self.links[i].ends.clone().map(Node::Plug);
            if let (Some(length), By::Cable(c)) = (self.bundles[b].length(&from, &to), &mut self.links[i].by) {
                c.length_mm = length;
            }
        }
    }

    /// The bundle that all of these are in from now on.
    fn put_together(&mut self, links: &[usize]) -> Result<usize, String> {
        // One that is there stays as it is, with all that somebody measured.
        let base = links.iter().filter_map(|l| self.bundle_of(*l)).min();
        let mut others: Vec<usize> = links.iter().filter_map(|l| self.bundle_of(*l)).filter(|b| Some(*b) != base).collect();
        let mut open: Vec<usize> = links.iter().copied().filter(|l| self.bundle_of(*l).is_none()).collect();
        open.extend(others.iter().flat_map(|b| self.cables_of(*b)));
        open.sort_unstable();
        open.dedup();
        let length = |l: &usize| self.links[*l].cable().map_or(0.0, |c| c.length_mm);
        open.sort_by(|a, b| length(b).total_cmp(&length(a)));
        let mut bundle = base.map_or_else(|| Bundle { name: self.free_bundle(), ..Bundle::default() }, |b| self.bundles[b].clone());
        while !open.is_empty() {
            let Some(at) = open.iter().position(|l| bundle.take(&self.links[*l].ends, length(l))) else {
                let names = |l: &usize| self.links[*l].title();
                return Err(format!("{} goes to no board of the others, so it can’t run with them", names(&open[0])));
            };
            open.remove(at);
        }
        let at = match base {
            Some(b) => {
                self.bundles[b] = bundle;
                b
            }
            None => {
                self.bundles.push(bundle);
                self.bundles.len() - 1
            }
        };
        others.sort_unstable();
        others.dedup();
        for b in others.into_iter().rev() {
            self.bundles.remove(b);
        }
        Ok(at)
    }

    /// Ties cables into one bundle. A good place for each branch is found, so that every cable keeps its length where that
    /// is possible. Cables that share a plug with one of them come along. Gives the name of the bundle.
    pub fn tie(&mut self, links: &[usize]) -> Result<String, String> {
        if let Some(plugged) = links.iter().find(|l| self.links[**l].cable().is_none()) {
            return Err(format!("{} is no cable", self.links[*plugged].title()));
        }
        let mut all: Vec<usize> = links.iter().flat_map(|l| self.sharing(*l)).collect();
        all.sort_unstable();
        all.dedup();
        if all.len() < 2 {
            return Err("a bundle needs two cables".to_owned());
        }
        let mut next = self.clone();
        let at = next.put_together(&all)?;
        let name = next.bundles[at].name.clone();
        next.settle();
        *self = next;
        Ok(name)
    }

    /// Takes a bundle apart. Its cables stay as long as they are. Those that share a plug stay together, as new.
    pub fn untie(&mut self, bundle: usize) {
        self.bundles.remove(bundle);
        self.settle();
    }

    /// Takes one cable out of its bundle.
    pub fn take_out(&mut self, link: usize) -> Result<(), String> {
        let bundle = self.bundle_of(link).ok_or(format!("{} is in no bundle", self.links[link].title()))?;
        if self.sharing(link).len() > 1 {
            return Err(format!("{} shares a plug with another cable", self.links[link].title()));
        }
        let rest = self.cables_of(bundle).into_iter().filter(|c| *c != link);
        let needed = rest.flat_map(|c| self.links[c].ends.clone()).collect();
        self.bundles[bundle].prune(&needed);
        self.settle();
        Ok(())
    }

    /// Makes one piece of a bundle longer or shorter, and with it all cables in it.
    pub fn set_way(&mut self, bundle: usize, way: usize, length_mm: f64) {
        if let Some(w) = self.bundles.get_mut(bundle).and_then(|b| b.ways.get_mut(way)) {
            w.length_mm = tidy(length_mm.max(SHORTEST));
        }
        self.measure();
    }

    /// Takes the ways of a bundle as somebody says, if every cable still has its plugs there.
    pub fn set_ways(&mut self, bundle: usize, ways: Vec<Way>) -> Result<(), String> {
        let new = Bundle { ways, ..self.bundles[bundle].clone() };
        if let Some(why) = new.trouble() {
            return Err(format!("{} can’t be made: {why}", new.name));
        }
        let cables = self.cables_of(bundle);
        let plugs: BTreeSet<&End> = cables.iter().flat_map(|c| &self.links[*c].ends).collect();
        if let Some(gone) = plugs.iter().find(|p| !new.has_plug(p)) {
            return Err(format!("no way leads to {gone}"));
        }
        if let Some(open) = new.nodes().into_iter().find(|n| new.at(n).len() == 1 && n.plug().is_none_or(|p| !plugs.contains(p))) {
            return Err(format!("no cable goes to {open}"));
        }
        self.bundles[bundle] = new;
        self.settle();
        Ok(())
    }

    /// Makes one cable so long, where it runs alone if it is in a bundle.
    pub fn set_length(&mut self, link: usize, length_mm: f64) -> Result<(), String> {
        let title = self.links[link].title();
        let By::Cable(cable) = &mut self.links[link].by else { return Err(format!("{title} is no cable")) };
        let now = cable.length_mm;
        cable.length_mm = length_mm;
        let Some(b) = self.bundle_of(link) else { return Ok(()) };
        let path = |l: &Link| self.bundles[b].path(&Node::Plug(l.ends[0].clone()), &Node::Plug(l.ends[1].clone())).unwrap_or_default();
        let others: BTreeSet<usize> = self.cables_of(b).into_iter().filter(|c| *c != link).flat_map(|c| path(&self.links[c])).collect();
        let own: Vec<usize> = path(&self.links[link]).into_iter().filter(|w| !others.contains(w)).collect();
        let long = |w: usize| self.bundles[b].ways[w].length_mm;
        let best = own.into_iter().max_by(|x, y| long(*x).total_cmp(&long(*y)));
        let wanted = best.map(|w| (w, long(w) + length_mm - now));
        if let Some((w, mm)) = wanted.filter(|(_, mm)| *mm >= SHORTEST) {
            self.set_way(b, w, mm);
            return Ok(());
        }
        self.measure();
        let name = &self.bundles[b].name;
        Err(match wanted {
            None => format!("{title} runs with others all the way: change the lengths in {name}"),
            Some(_) => format!("{title} can’t be that short in {name}: make the ways that it shares shorter"),
        })
    }

    /// Joins two plugs by one more cable, and leaves what is at them already: the cable branches.
    pub(crate) fn lay_branch(&mut self, link: Link) -> Result<usize, String> {
        if link.cable().is_none() {
            return Err("only a cable can branch".to_owned());
        }
        if let Some(l) = self.links.iter().find(|l| l.cable().is_none() && link.ends.iter().any(|e| l.has(e))) {
            return Err(format!("{} are plugged together, so no cable fits there", l.title()));
        }
        self.links.retain(|l| !link.ends.iter().all(|e| l.has(e)));
        self.links.push(link);
        self.settle();
        Ok(self.links.len() - 1)
    }

    /// How many cables end at each plug that has more than one.
    pub fn shared(&self) -> BTreeMap<&End, Vec<usize>> {
        let mut out: BTreeMap<&End, Vec<usize>> = BTreeMap::new();
        for (i, l) in self.links.iter().enumerate().filter(|(_, l)| l.cable().is_some()) {
            l.ends.iter().for_each(|e| out.entry(e).or_default().push(i));
        }
        out.retain(|_, all| all.len() > 1);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{Cable, Shield};

    fn cable(a: &str, b: &str, mm: f64) -> Link {
        Link::new(End::parse(a).unwrap(), End::parse(b).unwrap(), By::Cable(Cable { length_mm: mm, wire_mm2: None, shield: Shield::None }))
    }

    fn with(all: &[(&str, &str, f64)]) -> Product {
        let mut p = Product::new("t");
        for (a, b, mm) in all {
            p.links.push(cable(a, b, *mm));
        }
        p
    }

    fn lengths(p: &Product) -> Vec<f64> {
        p.links.iter().map(|l| l.cable().unwrap().length_mm).collect()
    }

    #[test]
    fn ties_cables_and_keeps_their_lengths() {
        let mut p = with(&[("Main.J1", "Eye.J1", 200.0), ("Main.J2", "Motor.J1", 300.0), ("Main.J3", "Foot.J1", 295.0), ("Main.J4", "Eye.J2", 120.0)]);
        assert_eq!(p.tie(&[0, 1, 2, 3]).unwrap(), "H1");
        assert_eq!(p.bundles[0].trouble(), None, "{:#?}", p.bundles);
        assert_eq!(lengths(&p), [200.0, 300.0, 295.0, 120.0], "{:#?}", p.bundles);
        // Eight plugs hang on a trunk, and branches that are near each other are one.
        let knots = p.bundles[0].nodes().into_iter().filter(|n| n.plug().is_none()).count();
        assert!((2..=4).contains(&knots), "{knots} {:#?}", p.bundles);
        assert_eq!(Product::parse(&p.write()).unwrap(), p);
        p.untie(0);
        assert!(p.bundles.is_empty());
        assert_eq!(lengths(&p), [200.0, 300.0, 295.0, 120.0]);
    }

    #[test]
    fn a_cable_that_branches_is_a_bundle_by_itself() {
        let mut p = with(&[("Main.J1", "Eye.J1", 200.0)]);
        p.lay_branch(cable("Main.J1", "Foot.J1", 260.0)).unwrap();
        assert_eq!((p.bundles.len(), p.bundles[0].ways.len()), (1, 3), "{:#?}", p.bundles);
        assert_eq!(lengths(&p), [200.0, 260.0]);
        assert!(p.take_out(0).is_err() && p.set_length(0, 3.0).is_err());
        assert_eq!(lengths(&p), [200.0, 260.0]);
        p.set_length(0, 180.0).unwrap();
        assert_eq!(lengths(&p), [180.0, 260.0]);
        // The piece that both share makes both longer.
        let trunk = p.bundles[0].at(&Node::parse("Main.J1").unwrap())[0];
        let long = p.bundles[0].ways[trunk].length_mm;
        p.set_way(0, trunk, long + 40.0);
        assert_eq!(lengths(&p), [220.0, 300.0]);
        // Taken apart, it is there again, as one plug holds both.
        p.untie(0);
        assert_eq!((p.bundles.len(), lengths(&p)), (1, vec![220.0, 300.0]));
        p.links.remove(1);
        p.settle();
        assert!(p.bundles.is_empty());
        assert!(p.lay_branch(Link::new(End::new("a", "J"), End::new("b", "J"), By::Plugged)).is_err());
    }

    #[test]
    fn what_has_gone_leaves_no_loose_end() {
        let mut p = with(&[("Main.J1", "Eye.J1", 200.0), ("Main.J2", "Motor.J1", 300.0), ("Main.J3", "Foot.J1", 150.0)]);
        p.tie(&[0, 1, 2]).unwrap();
        p.take_out(2).unwrap();
        assert_eq!((p.cables_of(0), p.bundle_of(2)), (vec![0, 1], None));
        assert!(p.bundles[0].nodes().iter().all(|n| n.plug().is_none() || p.bundles[0].at(n).len() == 1));
        assert_eq!(lengths(&p), [200.0, 300.0, 150.0]);
        assert_eq!(p.bundles[0].trouble(), None);
        p.remove("Motor");
        assert!(p.bundles.is_empty());
        // Boards that have nothing to do with each other can't be tied.
        let mut p = with(&[("A.J1", "B.J1", 200.0), ("C.J1", "D.J1", 300.0)]);
        assert!(p.tie(&[0, 1]).unwrap_err().contains("goes to no board"));
        assert!(p.bundles.is_empty());
    }

    #[test]
    fn ways_can_be_written_by_hand() {
        let mut p = with(&[("Main.J1", "Eye.J1", 200.0), ("Main.J2", "Motor.J1", 300.0)]);
        p.tie(&[0, 1]).unwrap();
        let way = |a: &str, b: &str, mm: f64| Way::new(Node::parse(a).unwrap(), Node::parse(b).unwrap(), mm);
        let mut ways = vec![way("Main.J1", "K", 30.0), way("Main.J2", "K", 40.0), way("K", "L", 100.0), way("L", "Eye.J1", 20.0), way("L", "Motor.J1", 80.0)];
        p.set_ways(0, ways.clone()).unwrap();
        assert_eq!(lengths(&p), [150.0, 220.0]);
        ways.push(way("K", "Motor.J1", 5.0));
        assert!(p.set_ways(0, ways.clone()).unwrap_err().contains("loop"));
        ways.truncate(4);
        assert!(p.set_ways(0, ways).unwrap_err().contains("Motor.J1"));
        assert_eq!(lengths(&p), [150.0, 220.0]);
        p.add("/x/t.ecad_product".as_ref(), "/x/Eye.kicad_pro".as_ref(), None);
        p.rename("Eye", "Camera").unwrap();
        assert_eq!((p.cables_of(0), p.bundles[0].has_plug(&End::new("Camera", "J1"))), (vec![0, 1], true));
    }
}
