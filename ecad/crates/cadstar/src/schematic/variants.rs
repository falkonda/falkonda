//! Versions of a product that leave out some of its parts.

use ecad_say::word;
use super::Design;
use crate::tree::Node;
use ecad_import::schematic::{Page, PartVariant};
use ecad_import::{Level, Report};
use std::collections::HashMap;

/// The id of the version that all others are made from.
pub fn main<'a>(d: &Design<'a>) -> &'a str {
    d.every("VHIERARCHY").find_map(|v| v.get("VMASTER")).map_or("V0", |v| v.text(0))
}

/// Whether it does not only say how a part is in another version.
pub fn is_main(s: &Node, main: &str) -> bool {
    s.get("VSYMMASTER").is_none_or(|v| v.text(1) == main)
}

/// Adds what the versions leave out to the parts, and gives back their names.
pub fn add(d: &Design, main: &str, keys: &HashMap<&str, (usize, String)>, pages: &mut [Page], report: &mut Report) -> Vec<String> {
    // By the part and the version: whether it is left out.
    let mut own: HashMap<(&str, &str), bool> = HashMap::new();
    for s in d.every("SYMBOL") {
        if let Some(v) = s.get("VSYMMASTER") {
            own.insert((v.text(0), v.text(1)), v.has("NOTFITTED"));
        }
    }
    let all: Vec<&Node> = d.every("VHIERARCHY").flat_map(|v| v.all("VARIANT")).collect();
    let parents: HashMap<&str, &str> = all.iter().map(|v| (v.text(0), v.text(1))).collect();
    let is_out = |part: &str, version: &str| {
        let mut at = version;
        // Each version is like the one before it, as far as it says nothing else.
        for _ in 0..=all.len() {
            if let Some(out) = own.get(&(part, at)) {
                return *out;
            }
            match parents.get(at) {
                Some(p) => at = p,
                None => break,
            }
        }
        own.get(&(part, main)).copied().unwrap_or(false)
    };
    let mut names: Vec<String> = Vec::new();
    for v in &all {
        let mut name = v.text(2).trim().to_owned();
        if name.is_empty() || names.contains(&name) {
            name = format!("{name} {}", v.text(0)).trim().to_owned();
        }
        names.push(name);
    }
    for s in d.every("SYMBOL").filter(|s| is_main(s, main)) {
        let id = s.text(0);
        let Some((page, key)) = keys.get(id) else { continue };
        let Some(part) = pages[*page].parts.iter_mut().find(|p| p.key == *key) else { continue };
        part.not_fitted = is_out(id, main);
        for (v, name) in all.iter().zip(&names) {
            let not_fitted = is_out(id, v.text(0));
            if not_fitted != part.not_fitted {
                part.variants.push(PartVariant { name: name.clone(), not_fitted, ..PartVariant::default() });
            }
        }
    }
    if !names.is_empty() {
        report.item(Level::Info, word!("Assembly variants came along"), names.join(", "));
    }
    names
}
