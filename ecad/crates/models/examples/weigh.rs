//! What takes the room in our own models: `weigh [LIBRARY]`, sums of each library, or each model of one.
use std::collections::BTreeMap;

fn main() {
    let of = std::env::args().nth(1);
    let all = ecad_models::own().weights().unwrap();
    let mut sums: BTreeMap<&str, (usize, usize, usize, usize)> = BTreeMap::new();
    for (name, bytes, triangles) in &all {
        let library = name.split_once(".3dshapes/").map_or(*name, |(l, _)| l);
        let key = match &of {
            None => library,
            Some(of) if of == library => name,
            _ => continue,
        };
        let sum = sums.entry(key).or_default();
        *sum = (sum.0 + 1, sum.1 + bytes, sum.2 + triangles, sum.3.max(*triangles));
    }
    let mut rows: Vec<_> = sums.into_iter().collect();
    rows.sort_by_key(|(_, s)| std::cmp::Reverse(s.1));
    println!("models  kB before packing  triangles each  at most");
    for (name, (n, bytes, triangles, most)) in rows {
        println!("{n:6} {:9} {:9} {most:9}  {name}", bytes / 1000, triangles / n);
    }
}
