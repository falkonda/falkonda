//! The coil from a chip to a capacitor and back through ground, worked out from the field of the real copper,
//! to check the quick way of [`Picture::loops`]:
//! `cargo run --release -p ecad-copper --example field -- BOARD NET GROUND CHIP[,CAPACITOR...] [STEP]`
//!
//! All copper near both is cut into squares of `STEP` millimetres (0.1 if nobody says), and each side between
//! two of them carries a current of its own. Every current is coupled to every other by its magnetic field (A.
//! Ruehli, Inductance calculations in a complex integrated circuit environment, 1972), and they flow so that
//! there is the least energy in it, as fast ones do. Nothing here knows of planes, holes or widths. Copper of
//! other nets is there too, where it is wide: currents run round in it.

use ecad_board::{Board, Layer, NetId};
use ecad_copper::memory::Memory;
use ecad_copper::pieces::{Node, Pieces};
use ecad_copper::{Picture, PolySet};
use ecad_roles::PadRef;
use ecad_rules::Item;
use ecad_shape::item::pad_copper;
use rayon::prelude::*;
use std::collections::HashMap;
use std::error::Error;
use std::f64::consts::TAU;

/// In nanohenries for a millimetre, over four pi.
const MU: f64 = 0.1;
/// How much of the board around both parts counts, in millimetres.
const AROUND: f64 = 5.0;
/// Copper of other nets counts from this part of the area on.
const WIDE: f64 = 0.1;

type C = (f64, f64);

/// Turns rows of a power of two into their waves, or back, without dividing.
fn waves(row: &mut [C], turns: &[C], is_back: bool) {
    let n = row.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            row.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for start in (0..n).step_by(2 * half) {
            for k in 0..half {
                let (c, s) = turns[k * (n / 2 / half)];
                let s = if is_back { -s } else { s };
                let (a, b) = (row[start + k], row[start + k + half]);
                let b = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                row[start + k] = (a.0 + b.0, a.1 + b.1);
                row[start + k + half] = (a.0 - b.0, a.1 - b.1);
            }
        }
        half *= 2;
    }
}

struct Waves {
    n: usize,
    turns: Vec<C>,
}

impl Waves {
    fn new(n: usize) -> Waves {
        let turn = |k: usize| (TAU * k as f64 / n as f64).sin_cos();
        Waves { n, turns: (0..n / 2).map(turn).map(|(s, c)| (c, -s)).collect() }
    }

    fn turn(&self, field: &mut Vec<C>, is_back: bool) {
        let n = self.n;
        for _ in 0..2 {
            field.par_chunks_mut(n).for_each(|row| waves(row, &self.turns, is_back));
            *field = (0..n * n).into_par_iter().map(|i| field[i % n * n + i / n]).collect();
        }
    }
}

/// The integral of one over the distance over a square with a side of 1 around zero, seen from a place.
fn seen(x: f64, y: f64, z: f64) -> f64 {
    let corner = |x: f64, y: f64| {
        let r = (x * x + y * y + z * z).sqrt();
        let part = |a: f64, b: f64| if a == 0.0 { 0.0 } else { a * (b / (a * a + z * z).sqrt()).asinh() };
        part(x, y) + part(y, x) - if z > 0.0 { z * (x * y / (z * r)).atan() } else { 0.0 }
    };
    corner(x + 0.5, y + 0.5) - corner(x - 0.5, y + 0.5) - corner(x + 0.5, y - 0.5) + corner(x - 0.5, y - 0.5)
}

/// How two such squares see each other on the average.
fn between(x: f64, y: f64, z: f64) -> f64 {
    if x * x + y * y + z * z > 100.0 {
        return 1.0 / (x * x + y * y + z * z).sqrt();
    }
    // Gauss, with four places each way.
    const AT: [(f64, f64); 4] =
        [(-0.430568, 0.173927), (-0.169991, 0.326073), (0.169991, 0.326073), (0.430568, 0.173927)];
    AT.iter().flat_map(|a| AT.iter().map(move |b| a.1 * b.1 * seen(x + a.0, y + b.0, z))).sum()
}

/// A barrel between two layers.
struct Barrel {
    at: (f64, f64),
    radius: f64,
    z: (f64, f64),
}

impl Barrel {
    fn sees(&self, other: &Barrel) -> f64 {
        let far = (self.at.0 - other.at.0).hypot(self.at.1 - other.at.1).max(self.radius.max(other.radius));
        let f = |u: f64| u * (u / far).asinh() - u.hypot(far);
        let ((a, b), (c, d)) = (self.z, other.z);
        MU * (f(d - a) + f(c - b) - f(d - b) - f(c - a))
    }
}

struct Groups(Vec<u32>);

impl Groups {
    fn of(&mut self, n: u32) -> u32 {
        let mut n = n;
        while self.0[n as usize] != n {
            self.0[n as usize] = self.0[self.0[n as usize] as usize];
            n = self.0[n as usize];
        }
        n
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

/// The copper as squares, and what couples them.
struct Field {
    /// The step in millimetres, and how many squares there are across, down and over each other.
    step: f64,
    wide: usize,
    high: usize,
    deep: usize,
    /// From one node to another. First those across, then those down, for each square of each layer. Those that
    /// aren't there are `None`.
    flat: [Vec<Option<(u32, u32)>>; 2],
    barrels: Vec<(Barrel, u32, u32)>,
    waves: Waves,
    /// For each two layers.
    seen: Vec<Vec<C>>,
}

impl Field {
    /// The voltage that each current gets when all of them grow, in volts for amperes a nanosecond.
    fn volts(&self, amps: &[Vec<f64>; 3]) -> [Vec<f64>; 3] {
        let (n, size) = (self.waves.n, self.wide * self.high);
        let flat = |own: &[f64]| -> Vec<f64> {
            let fields: Vec<Vec<C>> = (0..self.deep)
                .map(|l| {
                    let mut out = vec![(0.0, 0.0); n * n];
                    for y in 0..self.high {
                        for x in 0..self.wide {
                            out[y * n + x].0 = own[l * size + y * self.wide + x];
                        }
                    }
                    self.waves.turn(&mut out, false);
                    out
                })
                .collect();
            let mut out = Vec::with_capacity(own.len());
            for to in 0..self.deep {
                let mut sum = vec![(0.0, 0.0); n * n];
                sum.par_iter_mut().enumerate().for_each(|(i, s)| {
                    for (from, f) in fields.iter().enumerate() {
                        let (k, f) = (self.seen[to * self.deep + from][i], f[i]);
                        s.0 += k.0 * f.0 - k.1 * f.1;
                        s.1 += k.0 * f.1 + k.1 * f.0;
                    }
                });
                self.waves.turn(&mut sum, true);
                let all = (n * n) as f64;
                (0..self.high).for_each(|y| out.extend((0..self.wide).map(|x| sum[y * n + x].0 / all)));
            }
            out
        };
        let up = |to: &Barrel| self.barrels.iter().zip(&amps[2]).map(|(b, a)| to.sees(&b.0) * a).sum();
        let up = self.barrels.par_iter().map(|b| up(&b.0)).collect();
        [flat(&amps[0]), flat(&amps[1]), up]
    }

    /// From a node to another one, for each current.
    fn ways(&self) -> impl Iterator<Item = (usize, usize, (u32, u32))> + '_ {
        let flat = (0..2).flat_map(|w| self.flat[w].iter().enumerate().filter_map(move |(i, b)| Some((w, i, (*b)?))));
        flat.chain(self.barrels.iter().enumerate().map(|(i, b)| (2, i, (b.1, b.2))))
    }

    /// Of some currents only what goes round, without what comes in or out anywhere.
    fn round(&self, amps: &mut [Vec<f64>; 3], pieces: &Pieces, count: usize) {
        let mut out = vec![0.0; count];
        for (w, i, (a, b)) in self.ways() {
            out[a as usize] += amps[w][i];
            out[b as usize] -= amps[w][i];
        }
        let volts = pieces.solve(&out);
        for (w, i, (a, b)) in self.ways() {
            amps[w][i] -= volts[a as usize] - volts[b as usize];
        }
        for w in 0..2 {
            amps[w].iter_mut().zip(&self.flat[w]).filter(|f| f.1.is_none()).for_each(|f| *f.0 = 0.0);
        }
    }
}

fn times(a: &[Vec<f64>; 3], b: &[Vec<f64>; 3]) -> f64 {
    a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| a * b).sum()
}

fn add(a: &mut [Vec<f64>; 3], b: &[Vec<f64>; 3], times: f64) {
    a.iter_mut().flatten().zip(b.iter().flatten()).for_each(|(a, b)| *a += times * b);
}

/// Which squares lie on some copper, by their middle.
fn drawn(copper: &PolySet, corner: (f64, f64), step: f64, wide: usize, high: usize) -> Vec<bool> {
    let mut out = vec![false; wide * high];
    for (y, row) in out.chunks_mut(wide).enumerate() {
        // Not quite in the middle, so that no corner of the copper lies on the line.
        let at = corner.1 + (y as f64 + 0.50013) * step;
        let mut cuts = Vec::new();
        for ring in copper.rings() {
            for (i, a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let [ax, ay, bx, by] = [a.x, a.y, b.x, b.y].map(|v| f64::from(v) / 1e6);
                if (ay > at) != (by > at) {
                    cuts.push(ax + (bx - ax) * (at - ay) / (by - ay));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.as_chunks::<2>().0 {
            let first = ((pair[0] - corner.0) / step - 0.5).ceil().max(0.0) as usize;
            let last = ((pair[1] - corner.0) / step - 0.5).floor();
            if last >= 0.0 {
                (first..=(last as usize).min(wide - 1)).for_each(|x| row[x] = true);
            }
        }
    }
    out
}

/// The coil of a loop in nanohenries: into the net at some pads of a chip, through a capacitor that lets
/// everything pass, and out at the pads of the chip on ground.
fn coil(board: &Board, picture: &Picture, nets: [NetId; 2], chip: &Ends, capacitor: &Ends, step: f64) -> f64 {
    let mm = |v: i32| f64::from(v) / 1e6;
    let place = |r: &PadRef| {
        let p = board.footprints[r.part as usize].pads[r.pad as usize].position;
        (mm(p.x), mm(p.y))
    };
    let all: Vec<(f64, f64)> = [&chip.0, &chip.1, &capacitor.0, &capacitor.1].into_iter().flatten().map(place).collect();
    let most = |f: fn(f64, f64) -> f64, start: f64| all.iter().fold((start, start), |m, p| (f(m.0, p.0), f(m.1, p.1)));
    let (low, up) = (most(f64::min, f64::INFINITY), most(f64::max, f64::NEG_INFINITY));
    let corner = (low.0 - AROUND, low.1 - AROUND);
    let count = |a: f64, b: f64| ((b - a + 2.0 * AROUND) / step).ceil() as usize;
    let (wide, high) = (count(low.0, up.0), count(low.1, up.1));
    let layers: Vec<Layer> = picture.stack.copper.iter().map(|c| c.layer).collect();
    let deep = layers.len();
    let z: Vec<f64> = layers.iter().map(|&l| picture.stack.distance(layers[0], l).unwrap_or(0.0)).collect();
    let size = wide * high;
    let mut owner: Vec<u32> = vec![u32::MAX; size * deep];
    // Only areas are wide.
    let has_area = |n: u32| board.zones.iter().any(|z| z.net == NetId(n));
    for net in (0..board.nets.len() as u32).filter(|&n| !board.nets[n as usize].is_empty()) {
        let is_own = nets.contains(&NetId(net));
        if !is_own && !has_area(net) {
            continue;
        }
        let own: Vec<(usize, Vec<bool>)> = (0..deep)
            .into_par_iter()
            .map(|l| (l, drawn(&picture.copper_of(NetId(net), layers[l]), corner, step, wide, high)))
            .collect();
        for (l, own) in own {
            let part = own.iter().filter(|o| **o).count() as f64 / size as f64;
            if is_own || part > WIDE {
                own.iter().enumerate().filter(|o| *o.1).for_each(|(i, _)| owner[l * size + i] = net);
            }
        }
    }
    let mut groups = Groups((0..(size * deep) as u32).collect());
    let mut places: Vec<[i32; 2]> =
        (0..size * deep).map(|i| [(i % size % wide) as i32 * 1000, (i % size / wide) as i32 * 1000]).collect();
    let mut barrels = Vec::new();
    let under = |layer: usize, net: NetId, is_in: &dyn Fn(f64, f64) -> bool, around: ((f64, f64), f64)| -> Vec<u32> {
        let ((x, y), r) = around;
        let cells = |at: f64, corner: f64, count: usize| {
            let from = ((at - r - corner) / step).max(0.0) as usize;
            from..(((at + r - corner) / step).max(0.0) as usize + 1).min(count)
        };
        let mut out = Vec::new();
        for cy in cells(y, corner.1, high) {
            for cx in cells(x, corner.0, wide) {
                let i = layer * size + cy * wide + cx;
                let middle = (corner.0 + (cx as f64 + 0.5) * step, corner.1 + (cy as f64 + 0.5) * step);
                if owner[i] == net.0 && is_in(middle.0, middle.1) {
                    out.push(i as u32);
                }
            }
        }
        out
    };
    for item in Item::all(board) {
        let (at, drill, net, on): (_, _, _, Vec<usize>) = match &item {
            Item::Via(v) => {
                let on = v.layers().iter().filter_map(|l| layers.iter().position(|o| *o == l)).collect();
                (v.position, v.drill, v.net, on)
            }
            Item::Pad(_, p) => match &p.drill {
                Some(d) => (p.position, d.size.x.min(d.size.y), p.net, (0..deep).collect()),
                None => continue,
            },
            _ => continue,
        };
        let (Some(&first), Some(&last)) = (on.iter().min(), on.iter().max()) else { continue };
        let at = (mm(at.x), mm(at.y));
        let is_near = |a: f64, c: f64, n: usize| a > c && a < c + n as f64 * step;
        if !is_near(at.0, corner.0, wide) || !is_near(at.1, corner.1, high) || !nets.contains(&net) && !owner.contains(&net.0) {
            continue;
        }
        let radius = mm(drill) / 2.0;
        let nodes: Vec<u32> = (first..=last)
            .map(|l| {
                let own = groups.0.len() as u32;
                groups.0.push(own);
                places.push([((at.0 - corner.0) / step * 1000.0) as i32, ((at.1 - corner.1) / step * 1000.0) as i32]);
                let is_in = |x: f64, y: f64| (x - at.0).hypot(y - at.1) <= radius.max(0.71 * step);
                under(l, net, &is_in, (at, radius.max(step))).into_iter().for_each(|n| groups.join(own, n));
                own
            })
            .collect();
        for (l, w) in (first..).zip(nodes.windows(2)) {
            barrels.push((Barrel { at, radius, z: (z[l], z[l + 1]) }, w[0], w[1]));
        }
    }
    // All pads of a part on a net are one.
    let mut pads = |all: &[PadRef], net: NetId| -> u32 {
        let own = groups.0.len() as u32;
        groups.0.push(own);
        places.push(all.first().map_or([0, 0], |r| {
            let at = place(r);
            [((at.0 - corner.0) / step * 1000.0) as i32, ((at.1 - corner.1) / step * 1000.0) as i32]
        }));
        for r in all {
            let f = &board.footprints[r.part as usize];
            let p = &f.pads[r.pad as usize];
            let item = Item::Pad(f, p);
            let on = item.layers(board);
            for l in (0..deep).filter(|&l| on.contains(layers[l])) {
                let shapes = pad_copper(p, p.stack.on(layers[l]), 5000);
                let is_in = |x: f64, y: f64| {
                    let p = ecad_geom::pt((x * 1e6) as i32, (y * 1e6) as i32);
                    shapes.iter().any(|s| s.contains(p))
                };
                under(l, net, &is_in, (place(r), 3.0)).into_iter().for_each(|n| groups.join(own, n));
            }
        }
        own
    };
    let [a, b, c, d] = [(&chip.0, nets[0]), (&chip.1, nets[1]), (&capacitor.0, nets[0]), (&capacitor.1, nets[1])]
        .map(|(all, net)| pads(all, net));
    groups.join(c, d);
    // Only nodes with copper get a number.
    let mut number: HashMap<u32, u32> = HashMap::new();
    let mut nodes = Vec::new();
    let mut node = |i: u32, groups: &mut Groups| {
        let g = groups.of(i);
        *number.entry(g).or_insert_with(|| {
            nodes.push(Node { at: places[g as usize], name: u64::from(g) });
            nodes.len() as u32 - 1
        })
    };
    let mut flat = [vec![None; size * deep], vec![None; size * deep]];
    for i in (0..size * deep).filter(|&i| owner[i] != u32::MAX) {
        let (x, y) = (i % size % wide, i % size / wide);
        for (way, is_there, next) in [(0, x + 1 < wide, i + 1), (1, y + 1 < high, i + wide)] {
            if is_there && owner[next] == owner[i] {
                flat[way][i] = Some((node(i as u32, &mut groups), node(next as u32, &mut groups)));
            }
        }
    }
    let barrels: Vec<_> =
        barrels.into_iter().map(|(own, a, b)| (own, node(a, &mut groups), node(b, &mut groups))).collect();
    let (from, to) = (node(a, &mut groups), node(b, &mut groups));
    let n = (2 * wide.max(high)).next_power_of_two();
    let waves = Waves::new(n);
    let kernel = |apart: f64| {
        let far = |i: usize| if i < n / 2 { i as f64 } else { i as f64 - n as f64 };
        // Seen in steps, and a square of that has a coil of MU times a step.
        let one = |i: usize| (MU * step * between(far(i % n), far(i / n), apart / step), 0.0);
        let mut out: Vec<C> = (0..n * n).into_par_iter().map(one).collect();
        waves.turn(&mut out, false);
        out
    };
    let seen = (0..deep * deep).map(|i| kernel((z[i / deep] - z[i % deep]).abs())).collect();
    let field = Field { step, wide, high, deep, flat, barrels, waves, seen };
    let count = nodes.len();
    let links: Vec<(u32, u32, f64)> = field.ways().map(|w| (w.2.0, w.2.1, 1.0)).collect();
    let pieces = Pieces::new(&nodes, &links, &[], &Memory::default());

    // One ampere from the one to the other, on any way to begin with.
    let mut into = vec![0.0; count];
    (into[from as usize], into[to as usize]) = (1.0, -1.0);
    let volts = pieces.solve(&into);
    let mut amps = [vec![0.0; size * deep], vec![0.0; size * deep], vec![0.0; field.barrels.len()]];
    for (w, i, (a, b)) in field.ways() {
        amps[w][i] = volts[a as usize] - volts[b as usize];
    }
    // Then what goes round until there is the least energy (conjugate gradients).
    let mut rest = field.volts(&amps);
    let mut energy = times(&amps, &rest);
    rest.iter_mut().flatten().for_each(|r| *r = -*r);
    field.round(&mut rest, &pieces, count);
    let mut way = rest.clone();
    let mut size_of = times(&rest, &rest);
    let first = size_of;
    for i in 0..600 {
        let own = field.volts(&way);
        let far = size_of / times(&way, &own);
        add(&mut amps, &way, far);
        let was = energy;
        energy -= far * size_of;
        add(&mut rest, &own, -far);
        field.round(&mut rest, &pieces, count);
        let new = times(&rest, &rest);
        let old = std::mem::replace(&mut size_of, new);
        way.iter_mut().flatten().zip(rest.iter().flatten()).for_each(|(w, r)| *w = r + new / old * *w);
        if i > 20 && was - energy < 1e-5 * energy && new < 1e-6 * first {
            break;
        }
    }
    let _ = field.step;
    let volts = field.volts(&amps);
    times(&amps, &volts)
}

/// The pads of a part on a net and on ground.
type Ends = (Vec<PadRef>, Vec<PadRef>);

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, net, ground, parts, step @ ..] = &args[..] else {
        return Err("give a board, a net, the ground, and a chip with capacitors: U1,C1,C2".into());
    };
    let step = step.first().map_or(Ok(0.1), |s| s.parse())?;
    let board = Board::open(file.as_ref())?;
    let number = |name: &str| {
        let at = board.nets.iter().position(|n| n == name).ok_or("there is no such net")?;
        Ok::<_, Box<dyn Error>>(NetId(at as u32))
    };
    let nets = [number(net)?, number(ground)?];
    let ends = |part: usize| -> Ends {
        let on = |net: NetId| {
            let all = board.footprints[part].pads.iter().zip(0..).filter(|p| p.0.net == net);
            all.map(|(_, pad)| PadRef { part: part as u32, pad }).collect()
        };
        (on(nets[0]), on(nets[1]))
    };
    let mut names = parts.split(',');
    let find = |name: &str| board.footprints.iter().position(|f| f.reference() == name).ok_or("there is no such part");
    let chip = find(names.next().unwrap_or_default())?;
    let mut others = names.map(find).collect::<Result<Vec<_>, _>>()?;
    let at = |part: usize| ends(part).0.first().map(|r| board.footprints[part].pads[r.pad as usize].position);
    if others.is_empty() {
        // The nearest three.
        let from = at(chip).ok_or("the chip is not on this net")?;
        let far = |p: ecad_geom::Pt| f64::from(p.x - from.x).hypot(f64::from(p.y - from.y));
        let is_one = |&i: &usize| board.footprints[i].reference().starts_with('C') && !ends(i).1.is_empty();
        let mut near: Vec<(f64, usize)> =
            (0..board.footprints.len()).filter(is_one).filter_map(|i| Some((far(at(i)?), i))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        others = near.into_iter().take(3).map(|n| n.1).collect();
    }
    let picture = Picture::new(&board);
    let grounds = picture.grounds(&nets[1..]);
    let chip_ends = ends(chip);
    for other in others {
        let own = ends(other);
        let quick = picture.loops(&grounds, nets[0], &[chip_ends.clone(), own.clone()]);
        let quick = quick.map_or(f64::NAN, |l| 1e9 / l.growth[0]);
        let name = |i: usize| board.footprints[i].reference();
        print!("{net} {} {}: quick {quick:.2} nH", name(chip), name(other));
        if step <= 0.0 {
            println!();
            continue;
        }
        println!(", field {:.2} nH", coil(&board, &picture, nets, &chip_ends, &own, step));
    }
    Ok(())
}
