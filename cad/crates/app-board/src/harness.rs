//! The cables between circuit boards as the board app keeps them, in the file of a product of several boards. Here they become lines from plug
//! to plug with others that branch off them, so that a case can lead them through itself.
use ecad_product::cables::{Harness, harnesses};
use ecad_product::{End, Node, Product, Whole};
use std::path::{Path, PathBuf};

/// Where one ends: at the plug of a board, or at a branch of another one of the list, by its place there and the name of the branch.
#[derive(Clone, Debug, PartialEq)]
pub enum Tip { Plug(Plug), Branch(usize, String) }
#[derive(Clone, Debug, PartialEq)]
pub struct Plug { /** The board's file. */ pub file: PathBuf, /** Which of the boards of this file it is, if the product has several of them. */ pub no: usize, /** What it is called in the product. */ pub board: String, /** Such as `J3`. */ pub plug: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Wired { pub name: String, /** Letters of IEC 60757. */ pub color: String, pub mm2: Option<f64>, pub from: String, pub to: String }
/// A cable without branches.
#[derive(Clone, Debug, PartialEq)]
pub struct Limb {
    pub name: String,
    pub ends: [Tip; 2],
    /// Where others branch off it, by how much of its length lies before.
    pub branches: Vec<(String, f64)>,
    pub wires: Vec<Wired>,
    /// Over all of its wires at its thickest place, in mm.
    pub thick: f64,
    /// So long it is in the board app.
    pub long: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looms { pub limbs: Vec<Limb>, /** Boards that could not be read, in words. */ pub troubles: Vec<String> }

/// The files of the products in a folder.
pub fn near(board: &Path) -> Option<PathBuf> { ecad_product::product_of(board) }

pub fn read(file: &Path) -> Result<Looms, String> {
    let product = Product::open(file)?;
    let all = ecad_product::members(&product, file);
    let troubles = all.iter().zip(&product.boards).filter_map(|(m, b)| m.as_ref().err().map(|e| format!("{}: {e}", b.name))).collect();
    let whole = Whole::new(&product, all.into_iter().map(Result::ok).collect());
    let mut out = Looms { limbs: vec![], troubles };
    for h in harnesses(&whole) { split(&h, &product, file, &mut out.limbs); }
    Ok(out)
}
fn plug_of(end: &End, p: &Product, file: &Path) -> Option<Plug> {
    let i = p.boards.iter().position(|b| b.name == end.board)?;
    let own = &p.boards[i];
    let no = p.boards[..i].iter().filter(|b| b.project == own.project).count();
    Some(Plug { file: Product::project_of(file, own).with_extension("kicad_pcb"), no, board: end.board.clone(), plug: end.plug.clone() })
}
/// The longest way through the tree is one cable. What is left of the tree hangs on that, and is taken apart the same way.
fn split(h: &Harness, p: &Product, file: &Path, out: &mut Vec<Limb>) {
    let ways = &h.tree.ways;
    let mut free: Vec<bool> = vec![true; ways.len()];
    // for each branch the cable that has it
    let mut held: Vec<(String, usize)> = vec![];
    loop {
        let mut best: Option<(f64, Node, Vec<usize>)> = None;
        // the first one leads from plug to plug, the others begin at a branch that is there already
        let from: Vec<Node> = if held.is_empty() { h.tree.nodes().into_iter().filter(|n| n.plug().is_some()).cloned().collect() } else { held.iter().map(|k| Node::Knot(k.0.clone())).collect() };
        for a in &from {
            let mut open = vec![(a.clone(), vec![], 0.0)];
            while let Some((n, way, long)) = open.pop() {
                if n.plug().is_some() && !way.is_empty() && best.as_ref().is_none_or(|b| long > b.0 + 1e-9) { best = Some((long, a.clone(), way.clone())); }
                for (i, w) in ways.iter().enumerate() { if free[i] && !way.contains(&i) && w.has(&n) { let mut q: Vec<usize> = way.clone(); q.push(i); open.push((w.other(&n).clone(), q, long + w.length_mm)); } }
            }
        }
        let Some((long, a, way)) = best else { return };
        for i in &way { free[*i] = false; }
        let (me, first) = (out.len(), held.is_empty());
        let (mut at, mut gone, mut branches) = (a.clone(), 0.0, vec![]);
        for i in &way[..way.len() - 1] { gone += ways[*i].length_mm; at = ways[*i].other(&at).clone(); if let Node::Knot(k) = &at { branches.push((k.clone(), if long > 0.0 { gone / long } else { 0.5 })); held.push((k.clone(), me)); } }
        let z = ways[way[way.len() - 1]].other(&at).clone();
        let tip = |n: &Node| match n { Node::Plug(e) => plug_of(e, p, file).map(Tip::Plug), Node::Knot(k) => held.iter().find(|h| h.0 == *k).map(|h| Tip::Branch(h.1, k.clone())) };
        // a board that is not in the product any more
        let (Some(a), Some(z)) = (tip(&a), tip(&z)) else { return };
        let foot = |i: usize, r: &ecad_product::cables::Run| h.foot(&r.feet[i]);
        let wires = h.runs.iter().filter(|r| r.ways.iter().any(|w| way.contains(w)) || r.ways.is_empty() && first).map(|r| Wired { name: r.nets.iter().find(|n| !n.is_empty()).cloned().unwrap_or_else(|| r.number.to_string()), color: r.color.code(), mm2: r.wire_mm2, from: foot(0, r), to: foot(1, r) }).collect();
        let name = if first { h.name.clone() } else { let Tip::Plug(q) = &z else { return }; format!("{} to {}", h.name, q.plug) };
        out.push(Limb { name, ends: [a, z], branches, wires, thick: way.iter().filter_map(|i| h.trunks.get(*i)).map(|t| t.thick).fold(0.0, f64::max), long });
    }
}

/// The pins of a plug in their order, each with its net as the board calls it: without the sheets it lies on, and empty if it goes nowhere.
pub fn pins(file: &Path, plug: &str) -> Vec<(String, String)> {
    let Some(b) = ecad_board::Board::open(file).ok() else { return vec![] };
    let Some(f) = b.footprints.iter().find(|f| f.reference() == plug) else { return vec![] };
    let mut out: Vec<(String, String)> = vec![];
    for p in &f.pads {
        let net = b.nets.get(p.net.0 as usize).map_or("", |n| n.as_str());
        // what only holds it has no number, or letters
        if !p.number.starts_with(|c: char| c.is_ascii_digit()) && net.is_empty() || p.number.is_empty() || out.iter().any(|o| o.0 == p.number) { continue; }
        out.push((p.number.clone(), if net.starts_with("unconnected-") { String::new() } else { net.rsplit('/').next().unwrap_or(net).to_string() }));
    }
    out.sort_by_key(|p| crate::order(&p.0));
    out
}
