//! Makes a differential pair of two nets by naming them alike: `USB_P` and `USB_N`. The names are all that a board
//! and other programs go by.

use ecad_say::{Said, say, word};
use ecad_edit::EditError;
use ecad_geom::{Pt, format_mm};
use ecad_schematic::{Design, Item, LabelKind, Net, Nets, escape_net_name, unescape};
use ecad_sexpr::{NodeId, escape};
use std::collections::BTreeSet;

/// How the two lines of a pair are told apart, the positive one first. Longer endings come first.
const ENDINGS: [[&str; 2]; 9] =
    [["_POS", "_NEG"], ["_DP", "_DM"], ["_P", "_N"], ["_P", "_M"], ["_H", "_L"], ["+", "-"], ["P", "N"], ["P", "M"], ["H", "L"]];

/// What the two nets are called now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Paired {
    /// The positive one first.
    pub names: [String; 2],
    /// The pages that changed. None if they were a pair before.
    pub pages: Vec<usize>,
}

/// Names two nets as a pair. Without `name` it is found by what the nets and their pins are called. `in_order` says that the
/// first one is the positive one, else that is found the same way.
pub fn pair(design: &mut Design, sheet: usize, of: [&str; 2], name: Option<&str>, in_order: bool) -> Result<Result<Paired, Said>, EditError> {
    let nets = Nets::new(design);
    let mut two = [0; 2];
    for (at, net) in two.iter_mut().zip(of) {
        match nets.all.iter().position(|n| n.name == net || unescape(&n.name) == net) {
            Some(n) => *at = n,
            None => return Ok(Err(say!("There is no net {net}"))),
        }
    }
    if two[0] == two[1] {
        return Ok(Err(say!("Both are the same net. A pair needs two")));
    }
    for n in two {
        if let Some(why) = refuses(design, &nets, n) {
            return Ok(Err(why));
        }
    }
    let words = two.map(|n| words(design, &nets.all[n]));
    let found = alike(&words[0], &words[1]);
    if name.is_none()
        && let [Some(a), Some(b)] = two.map(|n| labels(design, &nets.all[n]).into_iter().next().map(|l| l.2))
        && let Some((_, first)) = halves(&a, &b).filter(|h| ends_in_both(&a, &b) && (h.1 || !in_order))
    {
        return Ok(Ok(Paired { names: if first { [a, b] } else { [b, a] }, pages: Vec::new() }));
    }
    let taken: BTreeSet<String> =
        nets.all.iter().enumerate().filter(|(i, _)| !two.contains(i)).map(|(_, n)| short(n)).collect();
    let is_free = |base: &str| ["_P", "_N"].iter().all(|e| !taken.contains(&format!("{base}{e}")));
    let base = match name.map(str::trim) {
        Some(n) => {
            let n = n.trim_end_matches('_');
            if n.is_empty() || n.contains(char::is_whitespace) {
                return Ok(Err(say!("The name of a pair is one word, such as USB")));
            }
            if !is_free(n) {
                return Ok(Err(say!("There are nets {n}_P or {n}_N already. Take another name")));
            }
            n.to_owned()
        }
        None => {
            let base = found.as_ref().map(|f| f.0.clone()).filter(|b| is_free(b));
            base.or_else(|| (1..).map(|i| format!("PAIR{i}")).find(|b| is_free(b))).expect("some number is free")
        }
    };
    if !in_order && found.is_some_and(|f| !f.1) {
        two.swap(0, 1);
    }
    let names = ["_P", "_N"].map(|e| format!("{base}{e}"));
    let mut pages = BTreeSet::new();
    let before = members(&nets);
    let copy = design.clone();
    design.edit_all(word!("Define differential pair"), |all| {
        for (n, name) in two.iter().zip(&names) {
            let words = escape_net_name(name);
            let own = labels(&copy, &nets.all[*n]);
            for (page, node, _) in &own {
                all.page(*page).set_text(*node, &words)?;
                pages.insert(*page);
            }
            if own.is_empty()
                && let Some((page, at, angle)) = spot(&copy, &nets.all[*n], sheet)
            {
                let (x, y) = (format_mm(at.x), format_mm(at.y));
                all.page(page).add(&format!(
                    "(label \"{}\" (at {x} {y} {angle}) (effects (font (size 1.27 1.27)) (justify left bottom)))",
                    escape(&words)
                ))?;
                pages.insert(page);
            }
        }
        Ok(())
    })?;
    // Only names may change, never what is joined.
    let after = Nets::new(design);
    let is_named = |n: &str| after.all.iter().any(|a| short(a) == n);
    if members(&after) != before || !names.iter().all(|n| is_named(n)) {
        *design = copy;
        return Ok(Err(say!("The names {} and {} would join other nets here", names[0], names[1])));
    }
    Ok(Ok(Paired { names, pages: pages.into_iter().collect() }))
}

fn refuses(design: &Design, nets: &Nets, n: usize) -> Option<Said> {
    let net = &nets.all[n];
    let shown = unescape(&net.name);
    if !net.members.is_empty() {
        return Some(say!("{shown} is a bus. Choose two single nets"));
    }
    if crate::place::power_name(design, nets, n).is_some() {
        return Some(say!("{shown} is a supply and can't be half of a pair"));
    }
    nets.all.iter().any(|b| b.members.contains(&net.name)).then(|| say!("{shown} is part of a bus, which gives it its name"))
}

/// The last part of the name, without the sheets.
fn short(net: &Net) -> String {
    let name = unescape(&net.name);
    name.rsplit('/').next().unwrap_or(&name).to_owned()
}

fn members(nets: &Nets) -> BTreeSet<Vec<(String, String)>> {
    let of = |n: &Net| {
        let mut all: Vec<_> = n.nodes.iter().map(|n| (n.reference.clone(), n.pin.clone())).collect();
        all.sort();
        all
    };
    nets.all.iter().map(of).filter(|n| !n.is_empty()).collect()
}

/// The labels that name a net: page, node and words. Those that lead out of a sheet stay as they are.
fn labels(design: &Design, net: &Net) -> Vec<(usize, NodeId, String)> {
    let mut out: Vec<(usize, NodeId, String)> = Vec::new();
    for (sheet, item) in &net.items {
        let Item::Label(l) = item else { continue };
        let page = design.sheets[*sheet].page;
        let label = &design.page(*sheet).labels[*l as usize];
        let is_new = !out.iter().any(|o| (o.0, o.1) == (page, label.node));
        if matches!(label.kind, LabelKind::Local | LabelKind::Global) && is_new {
            out.push((page, label.node, unescape(&label.text)));
        }
    }
    out
}

/// Where a new label goes: on the longest wire of the net, else at a pin. On this sheet if it is there.
fn spot(design: &Design, net: &Net, sheet: usize) -> Option<(usize, Pt, i32)> {
    let mut best: Option<((bool, i64), (usize, Pt, i32))> = None;
    for (s, item) in &net.items {
        let page = design.sheets[*s].page;
        let (long, at, angle) = match item {
            Item::Line(l) => {
                let l = &design.page(*s).lines[*l as usize];
                let long = (l.to.x - l.from.x).abs().max((l.to.y - l.from.y).abs()) as i64;
                let is_flat = l.from.y == l.to.y;
                // Words read from the left or from below.
                let at = if is_flat { l.from.min_by_x(l.to) } else { l.from.max_by_y(l.to) };
                (long, at, if is_flat { 0 } else { 90 })
            }
            Item::Pin { part, pin } => {
                let Some(p) = design.pin(&design.parts[*part as usize], *pin as usize) else { continue };
                (0, p.at, 0)
            }
            _ => continue,
        };
        let worth = (*s == sheet, long);
        if best.as_ref().is_none_or(|b| b.0 < worth) {
            best = Some((worth, (page, at, angle)));
        }
    }
    best.map(|b| b.1)
}

/// What a net is known by: its labels, then its pins.
fn words(design: &Design, net: &Net) -> Vec<String> {
    let mut out: Vec<String> = labels(design, net).into_iter().map(|l| l.2).collect();
    let pins = net.nodes.iter().map(|n| unescape(&n.name));
    out.extend(pins.filter(|p| p.len() > 1 && !p.chars().all(|c| c.is_ascii_digit())));
    out
}

/// What two words have in common if they are the halves of a pair, and whether the first is the positive one.
fn halves(a: &str, b: &str) -> Option<(String, bool)> {
    let upper = [a, b].map(str::to_uppercase);
    ENDINGS.iter().find_map(|[p, n]| {
        let base = |i: usize, e: &str| upper[i].strip_suffix(e).map(str::to_owned);
        let same = |x: Option<String>, y: Option<String>| x.filter(|x| !x.is_empty() && Some(x) == y.as_ref());
        let of = |b: String| a[..b.len().min(a.len())].trim_end_matches('_').to_owned();
        same(base(0, p), base(1, n)).map(|b| (of(b), true)).or_else(|| same(base(0, n), base(1, p)).map(|b| (of(b), false)))
    })
}

/// Endings that every program takes for a pair.
fn ends_in_both(a: &str, b: &str) -> bool {
    [["_P", "_N"], ["+", "-"], ["P", "N"]].iter().any(|[p, n]| (a.ends_with(p) && b.ends_with(n)) || (a.ends_with(n) && b.ends_with(p)))
}

fn alike(a: &[String], b: &[String]) -> Option<(String, bool)> {
    let both = || a.iter().flat_map(|a| b.iter().map(move |b| (a, b)));
    let found = both().find_map(|(a, b)| halves(a, b));
    // `D` and `CK` of pins alone say too little, but which is which is known.
    found.or_else(|| {
        both().find_map(|(a, b)| {
            let same = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).map(|c| c.0).collect::<String>();
            let same = same.trim_end_matches(['_', '-']).to_owned();
            (same.len() > 1 && a != b && same.chars().any(char::is_alphabetic)).then_some((same, true))
        })
    })
}

trait Ends {
    fn min_by_x(self, other: Pt) -> Pt;
    fn max_by_y(self, other: Pt) -> Pt;
}

impl Ends for Pt {
    fn min_by_x(self, other: Pt) -> Pt {
        if other.x < self.x { other } else { self }
    }

    fn max_by_y(self, other: Pt) -> Pt {
        if other.y > self.y { other } else { self }
    }
}
