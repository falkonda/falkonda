//! What is connected on a page of LTspice.

use crate::asc::Sheet;
use ecad_geom::Pt;
use std::collections::HashMap;

/// The groups of things that are connected: all wires first, then other places.
pub struct Nets<'a> {
    sheet: &'a Sheet,
    parent: Vec<usize>,
    /// Places with no wire.
    places: HashMap<Pt, usize>,
    /// Where wires end, to be fast on large pages.
    names: HashMap<String, usize>,
}

/// Whether a place is on a line, with its ends.
pub fn is_on(p: Pt, (a, b): (Pt, Pt)) -> bool {
    let (d, v) = (b - a, p - a);
    let (dx, dy, vx, vy) = (i64::from(d.x), i64::from(d.y), i64::from(v.x), i64::from(v.y));
    let along = dx * vx + dy * vy;
    dx * vy == dy * vx && along >= 0 && along <= dx * dx + dy * dy
}

/// Whether this name is ground.
pub fn is_ground(name: &str) -> bool {
    name == "0" || name.eq_ignore_ascii_case("gnd")
}

impl<'a> Nets<'a> {
    pub fn new(sheet: &'a Sheet) -> Nets<'a> {
        let mut out = Nets { sheet, parent: (0..sheet.wires.len()).collect(), places: HashMap::new(), names: HashMap::new() };
        for (i, w) in sheet.wires.iter().enumerate() {
            for p in [w.0, w.1] {
                for (j, _) in sheet.wires.iter().enumerate().filter(|(j, o)| *j != i && is_on(p, **o)) {
                    out.join(i, j);
                }
            }
        }
        for f in sheet.flags.iter().filter(|f| !f.name.is_empty()) {
            let own = out.at(f.at);
            let name = if is_ground(&f.name) { "0".to_owned() } else { f.name.to_lowercase() };
            let other = *out.names.entry(name).or_insert(own);
            out.join(own, other);
        }
        out
    }

    fn root(&mut self, mut i: usize) -> usize {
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

    /// The net at a place. It is a new one if nothing is there.
    pub fn at(&mut self, p: Pt) -> usize {
        let on: Vec<usize> = (0..self.sheet.wires.len()).filter(|i| is_on(p, self.sheet.wires[*i])).collect();
        let first = match (on.first(), self.places.get(&p)) {
            (Some(i), _) | (None, Some(i)) => *i,
            (None, None) => {
                self.parent.push(self.parent.len());
                self.places.insert(p, self.parent.len() - 1);
                self.parent.len() - 1
            }
        };
        on.iter().for_each(|i| self.join(first, *i));
        self.root(first)
    }

    /// The net that a number from before is now.
    pub fn root_of(&mut self, i: usize) -> usize {
        self.root(i)
    }

    /// The net of a wire.
    pub fn of_wire(&mut self, i: usize) -> usize {
        self.root(i)
    }

    /// The names of all nets that have one, in small letters. Ground is `0`.
    pub fn named(&mut self) -> HashMap<usize, String> {
        let all: Vec<(String, usize)> = self.names.iter().map(|(n, i)| (n.clone(), *i)).collect();
        let mut out: HashMap<usize, String> = HashMap::new();
        for (name, i) in all {
            let net = self.root(i);
            let there = out.entry(net).or_insert_with(|| name.clone());
            // Ground goes before all other names.
            if name == "0" || there != "0" && name < *there {
                *there = name;
            }
        }
        out
    }

    /// Wires that end where nothing else is, with the place.
    pub fn loose_ends(&self, pins: &std::collections::HashSet<Pt>) -> Vec<Pt> {
        let mut count: HashMap<Pt, usize> = HashMap::new();
        self.sheet.wires.iter().flat_map(|w| [w.0, w.1]).for_each(|p| *count.entry(p).or_default() += 1);
        let flags: std::collections::HashSet<Pt> = self.sheet.flags.iter().map(|f| f.at).collect();
        let mut out: Vec<Pt> = count.into_iter().filter(|(p, n)| *n == 1 && !flags.contains(p) && !pins.contains(p)).map(|c| c.0).collect();
        out.retain(|p| self.sheet.wires.iter().filter(|w| is_on(*p, **w)).count() == 1);
        // A name or a sign for ground can stand on a pin without a wire.
        out.extend(flags.iter().filter(|p| !pins.contains(p) && !self.sheet.wires.iter().any(|w| is_on(**p, *w))));
        out.sort_by_key(|p| (p.x, p.y));
        out
    }
}
