//! Finds nets: copper that touches is one, across layers through plated holes. Files that know
//! the names give them.

use crate::model::{Object, What};
use crate::set::NEAR;
use ecad_geom::{Nm, Pt, Rect, Vec2, pt, round};
use ecad_import::outline::deepest;
use ecad_poly::{PolySet, Polygon};
use rayon::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::f64::consts::TAU;

/// The pieces of copper on a layer that do not touch each other.
pub struct Islands {
    pub all: PolySet,
    /// By the size of the box around them, the smallest first.
    order: Vec<(Rect, usize)>,
}

impl Islands {
    pub fn new(objects: &[Object]) -> Islands {
        let areas: Vec<PolySet> = objects.par_iter().map(|o| o.what.area()).collect();
        let mut all = PolySet::new();
        areas.into_iter().for_each(|a| all.append(a));
        all.simplify();
        Islands::of(all)
    }

    pub fn of(all: PolySet) -> Islands {
        let mut order: Vec<(Rect, usize)> =
            all.polygons.iter().enumerate().map(|(i, p)| (Rect::of(p.outline.iter().copied()), i)).collect();
        order.sort_by_key(|(r, i)| {
            let (w, h) = r.size();
            (i128::from(w) * i128::from(h), *i)
        });
        Islands { all, order }
    }

    pub fn at(&self, p: Pt) -> Option<usize> {
        let mut near = self.order.iter().filter(|(r, _)| r.contains(p));
        near.find(|(_, i)| self.all.polygons[*i].contains(p)).map(|(_, i)| *i)
    }

    /// The island that a hole reaches, also if its middle has no copper.
    pub fn around(&self, p: Pt, hole: Nm) -> Option<usize> {
        self.at(p).or_else(|| {
            let r = f64::from(hole) / 2.0 + NEAR as f64;
            (0..8).find_map(|i| {
                let (sin, cos) = (TAU * f64::from(i) / 8.0).sin_cos();
                self.at(p + Vec2::new(r * cos, r * sin).round())
            })
        })
    }

    fn of_object(&self, what: &What) -> Option<usize> {
        match what {
            What::Line(_, path) => self.at(path.start).or_else(|| self.at(path.end())),
            What::Flash(at, stamp) => self.at(*at).or_else(|| {
                let area = stamp.area();
                area.polygons.iter().find_map(|p| self.at(inside(p)? + *at))
            }),
            What::Area(_) | What::Shape(_) => what.area().polygons.iter().find_map(|p| self.at(inside(p)?)),
        }
    }
}

/// A place that is surely in a polygon.
pub fn inside(p: &Polygon) -> Option<Pt> {
    let n = p.outline.len();
    let near = (0..n.min(40)).find_map(|i| {
        let (a, b) = (p.outline[i].vec(), p.outline[(i + 1) % n].vec());
        let way = b - a;
        let long = way.length();
        if long < 10_000.0 {
            return None;
        }
        let middle = (a + b).scaled(0.5);
        let side = Vec2::new(-way.y, way.x).scaled(3_000.0 / long);
        [middle + side, middle - side].map(Vec2::round).into_iter().find(|q| p.contains(*q))
    });
    near.or_else(|| Some(deepest(p).0).filter(|q| p.contains(*q)))
}

/// A hole that joins layers, by their places in the list.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub at: Pt,
    pub size: Nm,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Default)]
pub struct Nets {
    /// The first is empty.
    pub names: Vec<String>,
    /// For each layer and each object on it.
    pub objects: Vec<Vec<usize>>,
    pub joints: Vec<usize>,
    /// Objects that touch nothing else on their layer.
    pub alone: Vec<Vec<bool>>,
    /// How many got a name of ours.
    pub invented: usize,
    /// Names that are on the same copper.
    pub touching: Vec<Vec<String>>,
}

struct Union(Vec<usize>);

impl Union {
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Places whose net is known from elsewhere: a place, the layer or `None` for all, and the name.
pub type Known = (Pt, Option<usize>, String);

pub fn find(layers: &[Vec<Object>], joints: &[Joint], known: &[Known]) -> Nets {
    let islands: Vec<Islands> = layers.par_iter().map(|l| Islands::new(l)).collect();
    let mut first = vec![0];
    for i in &islands {
        first.push(first[first.len() - 1] + i.all.polygons.len());
    }
    let mut union = Union((0..first[islands.len()]).collect());
    let of_joint: Vec<Vec<usize>> = joints
        .par_iter()
        .map(|j| (j.from..=j.to.min(islands.len().saturating_sub(1))).filter_map(|l| Some(first[l] + islands[l].around(j.at, j.size)?)).collect())
        .collect();
    of_joint.iter().for_each(|all| all.windows(2).for_each(|w| union.join(w[0], w[1])));
    let of_object: Vec<Vec<Option<usize>>> = layers
        .par_iter()
        .zip(&islands)
        .enumerate()
        .map(|(l, (objects, own))| objects.par_iter().map(|o| Some(first[l] + own.of_object(&o.what)?)).collect())
        .collect();

    // What each piece is called, and how many pads hang on it.
    let mut names: HashMap<usize, HashMap<&str, usize>> = HashMap::new();
    let mut pads: HashMap<usize, (usize, Pt)> = HashMap::new();
    for (objects, at) in layers.iter().zip(&of_object) {
        for (o, at) in objects.iter().zip(at) {
            let Some(at) = at else { continue };
            let root = union.find(*at);
            if let Some(n) = o.tag.net.as_deref().filter(|n| !n.is_empty()) {
                *names.entry(root).or_default().entry(n).or_default() += 1;
            }
            if let What::Flash(p, _) = &o.what {
                pads.entry(root).or_insert((0, *p)).0 += 1;
            }
        }
    }
    for (j, at) in joints.iter().zip(&of_joint) {
        if let Some(at) = at.first() {
            pads.entry(union.find(*at)).or_insert((0, j.at)).0 += 1;
        }
    }
    for (p, layer, name) in known {
        let range = layer.map_or(0..islands.len(), |l| l..(l + 1).min(islands.len()));
        let found = range.into_iter().find_map(|l| Some(first[l] + islands[l].around(*p, 0)?));
        if let Some(at) = found {
            *names.entry(union.find(at)).or_default().entry(name).or_default() += 1;
        }
    }

    let mut out = Nets { names: vec![String::new()], ..Nets::default() };
    let mut numbers: HashMap<String, usize> = HashMap::new();
    let mut number = |out: &mut Nets, name: &str| {
        *numbers.entry(name.to_owned()).or_insert_with(|| {
            out.names.push(name.to_owned());
            out.names.len() - 1
        })
    };
    let mut net_of: HashMap<usize, usize> = HashMap::new();
    let mut touching: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut roots: Vec<(usize, (usize, Pt))> = pads.into_iter().collect();
    // The largest first, then from the top left.
    roots.sort_by_key(|(r, (count, p))| (std::cmp::Reverse(*count), p.y, p.x, *r));
    let mut named: Vec<(&usize, &HashMap<&str, usize>)> = names.iter().collect();
    named.sort_by_key(|n| n.0);
    for (root, own) in named {
        let Some(most) = own.iter().max_by_key(|(n, count)| (**count, std::cmp::Reverse(**n))) else { continue };
        net_of.insert(*root, number(&mut out, most.0));
        if own.len() > 1 {
            let mut all: Vec<String> = own.keys().map(|n| (*n).to_owned()).collect();
            all.sort();
            touching.insert(all);
        }
    }
    let taken: BTreeSet<&str> = names.values().flat_map(|n| n.keys().copied()).collect();
    let mut next = (1..).map(|i| format!("N{i}")).filter(|n| !taken.contains(n.as_str()));
    for (root, (count, _)) in roots {
        if count > 1 && !net_of.contains_key(&root) {
            let name = next.next().expect("there is always one more number");
            net_of.insert(root, number(&mut out, &name));
            out.invented += 1;
        }
    }
    out.touching = touching.into_iter().collect();
    let mut crowd: HashMap<usize, usize> = HashMap::new();
    of_object.iter().flatten().flatten().for_each(|at| *crowd.entry(*at).or_default() += 1);
    out.alone = of_object.iter().map(|l| l.iter().map(|at| at.is_some_and(|at| crowd[&at] == 1)).collect()).collect();
    for (objects, at) in layers.iter().zip(&of_object) {
        let mut own = Vec::with_capacity(objects.len());
        for (o, at) in objects.iter().zip(at) {
            own.push(match o.tag.net.as_deref() {
                Some(n) if !n.is_empty() => number(&mut out, n),
                // The file says that it is on none.
                Some(_) => 0,
                None => at.and_then(|at| net_of.get(&union.find(at)).copied()).unwrap_or(0),
            });
        }
        out.objects.push(own);
    }
    out.joints = of_joint.iter().map(|at| at.first().and_then(|at| net_of.get(&union.find(*at)).copied()).unwrap_or(0)).collect();
    out
}

/// The middle between two places.
pub fn between(a: Pt, b: Pt) -> Pt {
    pt(round((f64::from(a.x) + f64::from(b.x)) / 2.0), round((f64::from(a.y) + f64::from(b.y)) / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Path, Shape, Stamp, Step, Tag};

    #[test]
    fn copper_that_touches() {
        let mm = |x: i32, y: i32| pt(x * 1_000_000, y * 1_000_000);
        let object = |what| Object { what, dark: true, tag: Tag::default() };
        let dot = |p| object(What::Flash(p, Stamp::new(Shape::Circle(1_000_000))));
        let line = |a, b| object(What::Line(200_000, Path { start: a, steps: vec![Step { to: b, arc: None }] }));
        let mut front = vec![dot(mm(0, 0)), line(mm(0, 0), mm(5, 0)), dot(mm(5, 0)), dot(mm(9, 9))];
        let back = vec![dot(mm(5, 0)), line(mm(5, 0), mm(5, 9)), dot(mm(5, 9))];
        let joints = [Joint { at: mm(5, 0), size: 300_000, from: 0, to: 1 }];
        let nets = find(&[front.clone(), back.clone()], &joints, &[]);
        assert_eq!(nets.names, ["", "N1"]);
        assert_eq!(nets.objects, [vec![1, 1, 1, 0], vec![1, 1, 1]]);
        front[0].tag.net = Some("GND".into());
        let known = [(mm(5, 9), Some(1), "VCC".to_owned()), (mm(9, 9), None, "LONE".to_owned())];
        let nets = find(&[front, back], &joints, &known);
        assert_eq!(nets.touching, [vec!["GND".to_owned(), "VCC".to_owned()]]);
        assert_eq!(nets.names[nets.objects[0][3]], "LONE");
        assert_eq!(nets.invented, 0);
    }
}
