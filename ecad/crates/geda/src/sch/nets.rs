//! What is connected in a design: wires that meet, and names.

use ecad_geom::Pt;
use std::collections::HashMap;

/// Things with the same number are one net.
#[derive(Clone, Debug, Default)]
pub struct Nets {
    parent: Vec<usize>,
    pages: Vec<Page>,
    names: HashMap<(Option<usize>, String), usize>,
    /// The name of a net that people gave it, by any of its numbers.
    given: Vec<(usize, String)>,
}

#[derive(Clone, Debug, Default)]
struct Page {
    wires: Vec<((Pt, Pt), usize)>,
    places: HashMap<Pt, usize>,
}

/// Whether a place is on a line, with its ends.
pub fn is_on(p: Pt, (a, b): (Pt, Pt)) -> bool {
    let (d, v) = (b - a, p - a);
    let (dx, dy, vx, vy) = (i64::from(d.x), i64::from(d.y), i64::from(v.x), i64::from(v.y));
    let along = dx * vx + dy * vy;
    dx * vy == dy * vx && along >= 0 && along <= dx * dx + dy * dy
}

impl Nets {
    fn fresh(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }

    pub fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }

    /// Adds a page with its wires.
    pub fn page(&mut self, wires: &[(Pt, Pt)]) {
        let all: Vec<((Pt, Pt), usize)> = wires.iter().map(|w| (*w, self.fresh())).collect();
        let mut ends: Vec<(Pt, usize)> = all.iter().flat_map(|(w, i)| [(w.0, *i), (w.1, *i)]).collect();
        ends.sort_by_key(|(p, _)| (p.x, p.y));
        for (w, i) in &all {
            let (low, high) = (w.0.x.min(w.1.x), w.0.x.max(w.1.x));
            let from = ends.partition_point(|(p, _)| p.x < low);
            for (_, other) in ends[from..].iter().take_while(|(p, _)| p.x <= high).filter(|(p, _)| is_on(*p, *w)) {
                self.join(*i, *other);
            }
        }
        self.pages.push(Page { wires: all, places: HashMap::new() });
    }

    /// The net at a place of a page. It is a new one if nothing is there.
    pub fn at(&mut self, page: usize, p: Pt) -> usize {
        let on: Vec<usize> = self.pages[page].wires.iter().filter(|(w, _)| is_on(p, *w)).map(|w| w.1).collect();
        let first = match (on.first(), self.pages[page].places.get(&p)) {
            (Some(i), _) | (None, Some(i)) => *i,
            (None, None) => {
                let i = self.fresh();
                self.pages[page].places.insert(p, i);
                i
            }
        };
        self.root(first)
    }

    pub fn of_wire(&mut self, page: usize, wire: usize) -> usize {
        self.root(self.pages[page].wires[wire].1)
    }

    /// Says that a net has this name. All with the same one are connected, within `scope`.
    pub fn name(&mut self, net: usize, scope: Option<usize>, name: &str) {
        let key = (scope, name.to_owned());
        match self.names.get(&key) {
            Some(other) => self.join(*other, net),
            None => {
                self.names.insert(key, net);
                self.given.push((net, name.to_owned()));
            }
        }
    }

    /// The first name that each net got.
    pub fn named(&mut self) -> HashMap<usize, String> {
        let mut out = HashMap::new();
        for (net, name) in self.given.clone() {
            out.entry(self.root(net)).or_insert(name);
        }
        out
    }
}
