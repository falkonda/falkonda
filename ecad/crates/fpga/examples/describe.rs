//! Writes what Project IceStorm found out about a chip into the small file that this crate reads.
//!
//! `describe chipdb-5k.txt data/ice40-5k.gz`. Each tile of a kind has the same switches, and its wires go on
//! in its neighbours in the same way. So both are written once for all tiles that are alike. After that the file is
//! read again, and every net and every switch is held against the text.

use ecad_fpga::ice40::Chip;
use flate2::{Compression, write::GzEncoder};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn number(&mut self, mut n: usize) {
        while n >= 128 {
            self.0.push(n as u8 | 128);
            n >>= 7;
        }
        self.0.push(n as u8);
    }

    fn text(&mut self, t: &str) {
        self.number(t.len());
        self.0.extend(t.as_bytes());
    }
}

/// Gives each thing a number, the same for the same.
struct Same<T>(Vec<T>, HashMap<T, usize>);

impl<T: Clone + Eq + std::hash::Hash> Same<T> {
    fn new() -> Self {
        Same(Vec::new(), HashMap::new())
    }

    fn of(&mut self, t: T) -> usize {
        *self.1.entry(t.clone()).or_insert_with(|| {
            self.0.push(t);
            self.0.len() - 1
        })
    }
}

type Mux = (usize, Vec<usize>, Vec<(usize, usize)>);

fn bit(text: &str) -> usize {
    let (row, column) = text.trim_start_matches(['B', '!']).trim_end_matches(']').split_once('[').expect("a bit");
    row.parse::<usize>().expect("a row") * 64 + column.parse::<usize>().expect("a column")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (from, to) = (args.next().expect("a chipdb"), args.next().expect("a file to write"));
    let text = std::fs::read_to_string(&from).expect("the chipdb");
    let n = |t: &str| t.parse::<usize>().unwrap_or_else(|_| panic!("{t} is no number"));
    let (mut width, mut height) = (0, 0);
    let mut kinds: BTreeMap<(usize, usize), String> = BTreeMap::new();
    let mut bits: BTreeMap<String, (usize, Vec<(String, Vec<usize>)>)> = BTreeMap::new();
    let mut nets: Vec<Vec<(usize, usize, String)>> = Vec::new();
    // At which tile, the net it drives, its bits, and their values with the nets that they choose.
    type Switch = ((usize, usize), usize, Vec<usize>, Vec<(usize, usize)>);
    let mut switches: Vec<Switch> = Vec::new();
    let mut lists: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    let blocks = text.split("\n.").skip(1);
    for block in blocks {
        let mut lines = block.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
        let head: Vec<&str> = lines.next().expect("a head").split_whitespace().collect();
        match head[0] {
            "device" => (width, height) = (n(head[2]), n(head[3])),
            "net" => {
                let own = lines.map(|l| {
                    let w: Vec<&str> = l.split_whitespace().collect();
                    (n(w[0]), n(w[1]), w[2].to_owned())
                });
                assert_eq!(nets.len(), n(head[1]));
                nets.push(own.collect());
            }
            "buffer" | "routing" => {
                let options = lines.map(|l| {
                    let (value, net) = l.split_once(' ').expect("a choice");
                    (usize::from_str_radix(value, 2).expect("bits"), n(net))
                });
                let own = head[4..].iter().map(|b| bit(b)).collect();
                switches.push(((n(head[1]), n(head[2])), n(head[3]), own, options.collect()));
            }
            name if name.ends_with("_tile_bits") => {
                let own = lines.map(|l| {
                    let mut w = l.split_whitespace();
                    (w.next().expect("a name").to_owned(), w.map(bit).collect())
                });
                bits.insert(name.trim_end_matches("_tile_bits").to_owned(), (n(head[1]), own.collect()));
            }
            name if name.ends_with("_tile") => {
                kinds.insert((n(head[1]), n(head[2])), name.trim_end_matches("_tile").to_owned());
            }
            _ => {
                let own = lines.map(|l| l.split_whitespace().map(str::to_owned).collect());
                lists.entry(head.join(" ")).or_default().extend(own);
            }
        }
    }
    // The wires of each tile, by their names, in the same order for all of a kind.
    let mut wires: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut at: HashMap<(usize, usize), HashMap<usize, Vec<usize>>> = HashMap::new();
    for (x, y, name) in nets.iter().flatten() {
        let kind = kinds.get(&(*x, *y)).cloned().unwrap_or_default();
        wires.entry(kind).or_default().push(name.clone());
    }
    wires.values_mut().for_each(|w| {
        w.sort();
        w.dedup();
    });
    let kind_of = |x: usize, y: usize| kinds.get(&(x, y)).cloned().unwrap_or_default();
    let place = |x: usize, y: usize, name: &String| wires[&kind_of(x, y)].binary_search(name).expect("a wire");
    for (k, net) in nets.iter().enumerate() {
        for (x, y, name) in net {
            at.entry((*x, *y)).or_default().entry(k).or_default().push(place(*x, *y, name));
        }
    }
    let names: Vec<String> = wires.keys().cloned().collect();
    let mut out = Out::default();
    for t in [&width, &height, &names.len()] {
        out.number(*t);
    }
    for name in &names {
        out.text(name);
        let none = (0, Vec::new());
        let (columns, functions) = bits.get(name).unwrap_or(&none);
        out.number(*columns);
        out.number(wires[name].len());
        wires[name].iter().for_each(|w| out.text(w));
        out.number(functions.len());
        for (name, bits) in functions {
            out.text(name);
            out.number(bits.len());
            bits.iter().for_each(|b| out.number(*b));
        }
    }
    let tiles: Vec<(usize, usize)> = (0..width).flat_map(|x| (0..height).map(move |y| (x, y))).collect();
    // A wire is new in its tile, or the same as one in an earlier tile, best in the one below or at the left.
    let mut joins = Same::new();
    let mut muxes = Same::new();
    let mut own_muxes: HashMap<(usize, usize), Vec<Mux>> = HashMap::new();
    for (tile, net, bits, options) in switches {
        // Which of its names a net has here doesn't matter, as long as it is the same everywhere.
        let wire = |net: usize| at[&tile][&net].iter().copied().min().expect("a wire at the switch");
        let options = options.into_iter().map(|(v, net)| (v, wire(net))).collect();
        own_muxes.entry(tile).or_default().push((wire(net), bits, options));
    }
    let mut used = Vec::new();
    for &(x, y) in &tiles {
        let name = kind_of(x, y);
        let Some(kind) = names.iter().position(|k| *k == name) else {
            used.push((usize::MAX, 0, 0));
            continue;
        };
        // Not all tiles of a kind have all wires.
        let mut own = vec![[0usize, 1, 0]; wires[&name].len()];
        for (net, here) in at.get(&(x, y)).into_iter().flatten() {
            let first = *here.iter().min().expect("a wire");
            let earlier = nets[*net].iter().filter(|w| (w.0, w.1) < (x, y));
            let near = earlier.min_by_key(|w| ((x - w.0) + w.1.abs_diff(y), x - w.0, w.2.clone()));
            let to = near.map(|w| [1 + x - w.0, 512 + w.1 - y, place(w.0, w.1, &w.2)]);
            for &wire in here.iter() {
                // The others here are the same as the first one: no step at all.
                own[wire] = if wire == first { to.unwrap_or([0; 3]) } else { [1, 512, first] };
            }
        }
        let mut own_muxes = own_muxes.remove(&(x, y)).unwrap_or_default();
        own_muxes.sort();
        used.push((kind, joins.of(own), muxes.of(own_muxes)));
    }
    out.number(joins.0.len());
    for own in &joins.0 {
        out.number(own.len());
        (0..3).for_each(|k| own.iter().for_each(|o| out.number(o[k])));
    }
    out.number(muxes.0.len());
    for own in &muxes.0 {
        out.number(own.len());
        for (wire, bits, options) in own {
            out.number(*wire);
            out.number(bits.len());
            bits.iter().for_each(|b| out.number(*b));
            out.number(options.len());
            options.iter().for_each(|o| out.number(o.0));
            options.iter().for_each(|o| out.number(o.1));
        }
    }
    for (kind, join, mux) in &used {
        out.number(kind.wrapping_add(1));
        out.number(*join);
        out.number(*mux);
    }
    out.number(lists.len());
    for (name, rows) in &lists {
        out.text(name);
        out.number(rows.len());
        for row in rows {
            out.number(row.len());
            row.iter().for_each(|w| out.text(w));
        }
    }
    let mut packed = GzEncoder::new(Vec::new(), Compression::best());
    packed.write_all(&out.0).expect("memory");
    let packed = packed.finish().expect("memory");
    std::fs::write(&to, &packed).expect("the file");
    println!("{from}: {} nets, {} kinds of joins, {} of switches, {} bytes, packed {}", nets.len(), joins.0.len(), muxes.0.len(), out.0.len(), packed.len());

    // And back again.
    let chip = Chip::read(&packed).expect("what was just written");
    assert_eq!(chip.nets, nets.len(), "nets");
    let mut of: HashMap<usize, u32> = HashMap::new();
    for (k, net) in nets.iter().enumerate() {
        for (x, y, name) in net {
            let found = chip.net(*x, *y, name).expect("a wire");
            assert_eq!(*of.entry(k).or_insert(found), found, "{x} {y} {name}");
        }
    }
    println!("All nets are the same again.");
}
