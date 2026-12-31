//! Changes one thing in a design, and looks whether anything else changed with it.
//!
//! `ecad-compare --touch LIST FOLDER` moves a footprint of each board by 1 mm and gives a symbol on each page of its
//! schematic another value. In the file, only that thing may be different, and taking it back brings back every byte.

use crate::probe::Failure;
use crate::whole::{Design as Entry, read};
use ecad_board::Board;
use ecad_geom::pt;
use ecad_schematic::Design;
use ecad_sexpr::{Doc, NodeId, Style};
use rayon::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::ExitCode;

/// How many files were tried, and what went wrong.
type Seen = (usize, Vec<String>);

pub fn run(list: &Path, folder: &Path) -> Result<ExitCode, Failure> {
    let entries = read(list)?;
    let all: Vec<Seen> = entries
        .par_iter()
        .map(|e| {
            catch_unwind(AssertUnwindSafe(|| one(e, folder)))
                .unwrap_or_else(|_| Err("crashed".into()))
                .unwrap_or_else(|why| (0, vec![format!("{}: {why}", e.name())]))
        })
        .collect();
    all.iter().flat_map(|s| &s.1).for_each(|fault| println!("{fault}"));
    let (files, faults) = all.iter().fold((0, 0), |n, s| (n.0 + s.0, n.1 + s.1.len()));
    println!("{} designs, {files} files changed, {faults} faults", entries.len());
    Ok(if faults == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn one(e: &Entry, folder: &Path) -> Result<Seen, Failure> {
    let path = folder.join(e.name()).join(&e.board);
    let (mut files, mut faults) = (0, Vec::new());
    let mut board = Board::open(&path)?;
    let before = board.doc.write(Style::Normal);
    if let Some(node) = board.footprints.get(board.footprints.len() / 2).map(|f| f.node) {
        files += 1;
        board.edit("Move", |e| e.translate(&[node], pt(1_000_000, 0)))?;
        let more = others(&before, &board.doc.write(Style::Normal), "footprint", 1)?;
        faults.extend(more.map(|m| format!("{}: {m}", path.display())));
        board.undo();
        if board.doc.write(Style::Normal) != before {
            faults.push(format!("{}: not as before after an undo", path.display()));
        }
    }
    let page = path.with_extension("kicad_sch");
    if !page.exists() {
        return Ok((files, faults));
    }
    let mut design = Design::load(&page)?;
    let texts = |d: &Design| -> Vec<String> { d.pages.iter().map(|(_, p)| p.doc.write(Style::Normal)).collect() };
    let before = texts(&design);
    for i in 0..design.pages.len() {
        let symbols = &design.pages[i].1.symbols;
        // A power symbol keeps the name of its pin, whatever its value says.
        let parts: Vec<_> = symbols.iter().filter(|s| s.field("Reference").is_some_and(|r| !r.starts_with('#'))).collect();
        let Some(node) = parts.get(parts.len() / 2).map(|s| s.node) else { continue };
        files += 1;
        design.edit_all("Value", |all| all.page(i).set_field(node, "Value", "Touched"))?;
        let name = design.pages[i].0.display().to_string();
        let old = design.version() < 20221002;
        for (k, (a, b)) in before.iter().zip(texts(&design)).enumerate() {
            let most = usize::from(k == i) + usize::from(old && k == 0);
            faults.extend(others(a, &b, "symbol", most)?.map(|m| format!("{name}: {m}")));
        }
        let mut parts = design.parts.iter().filter(|p| design.sheets[p.sheet].page == i && design.symbol(p).node == node);
        if !parts.all(|p| p.value == "Touched") {
            let p = design.parts.iter().find(|p| design.symbol(p).node == node).map(|p| format!("{} unit {} {}", p.reference, p.unit, p.value));
            faults.push(format!("{name}: the new value does not count: {p:?}"));
        }
        design.undo();
        if texts(&design) != before {
            faults.push(format!("{name}: not as before after an undo"));
        }
    }
    Ok((files, faults))
}

/// What is different between two files, if it is more than `most` things, or something other than wanted.
fn others(a: &str, b: &str, wanted: &str, most: usize) -> Result<Option<String>, Failure> {
    if a == b {
        return Ok(None);
    }
    let (a, b) = (Doc::parse(a)?, Doc::parse(b)?);
    let list = |d: &Doc| d.children(d.root()).collect::<Vec<NodeId>>();
    let (x, y) = (list(&a), list(&b));
    if x.len() != y.len() {
        return Ok(Some(format!("{} things before, {} now", x.len(), y.len())));
    }
    let changed: Vec<&str> = x
        .iter()
        .zip(&y)
        .filter(|(x, y)| tokens(&a, **x) != tokens(&b, **y))
        .map(|(x, _)| a.head(*x).unwrap_or_default())
        .collect();
    let is_wanted = |head: &&&str| [wanted, "module", "symbol_instances"].contains(*head);
    let fine = changed.len() <= most && changed.iter().all(|h| is_wanted(&h));
    Ok((!fine).then(|| format!("changed: {}", changed.join(", "))))
}

fn tokens(d: &Doc, node: NodeId) -> Vec<&str> {
    let (mut out, mut stack) = (Vec::new(), vec![node]);
    while let Some(n) = stack.pop() {
        out.push(d.raw(n));
        stack.extend(d.children(n));
    }
    out
}
