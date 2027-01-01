//! What is written into a design about its parts and nets.

use crate::text;
use crate::tree::Node;
use std::collections::HashMap;

/// What stands where there is nothing.
pub const ABSENT: &str = "(CTF_OLD_NAME_INVALID)";

/// The names of all attributes by their ids.
pub fn attribute_names(root: &Node) -> HashMap<&str, &str> {
    let codes = root.at(&["ASSIGNMENTS", "CODEDEFS"]);
    codes.into_iter().flat_map(|c| c.all("ATTRNAME")).map(|a| (a.text(0), a.text(1))).collect()
}

/// The attributes of a part, first its own and then those of its kind.
pub fn fields(names: &HashMap<&str, &str>, c: &Node, part: Option<&Node>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let definition = part.and_then(|p| p.get("PARTDEFINITION"));
    for a in [Some(c), part, definition].into_iter().flatten().flat_map(|n| n.all("ATTR")) {
        let name = field_name(names.get(a.text(0)).copied().unwrap_or_default());
        let text = text::plain(a.text(1)).trim().to_owned();
        if let Some(name) = name.filter(|_| !text.is_empty() && text != ABSENT)
            && !out.iter().any(|o| o.0.eq_ignore_ascii_case(&name))
        {
            out.push((name, text));
        }
    }
    out
}
/// What we call an attribute. `None` for those that only CADSTAR itself has a use for.
pub fn field_name(name: &str) -> Option<String> {
    let name = name.trim();
    match name {
        "" => None,
        "(PartDescription)" => Some("Description".to_owned()),
        "(PartNumber)" => Some("Part Number".to_owned()),
        "(PartDefinitionValue)" => Some("Value".to_owned()),
        _ if name.starts_with('(') => None,
        // Names of ours, for something else.
        _ if ["reference", "footprint"].contains(&name.to_lowercase().as_str()) => Some(format!("Own {name}")),
        _ => Some(name.to_owned()),
    }
}

/// The name of a net. Those without one are called by their number, as CADSTAR shows them.
pub fn net_name(n: &Node) -> String {
    match n.get("SIGNAME").map(|s| s.text(0).trim()) {
        Some(name) if !name.is_empty() => ecad_import::letters::net(&bars(name)),
        _ => format!("${}", n.get("SIGNUM").map_or("", |s| s.text(0))),
    }
}

/// A bar over letters is a quote on each side of them.
pub fn bars(name: &str) -> String {
    let count = name.matches('\'').count();
    if count < 2 {
        return name.to_owned();
    }
    let mut out = String::new();
    let mut open = false;
    let mut left = count;
    for c in name.chars() {
        if c != '\'' {
            out.push(c);
            continue;
        }
        left -= 1;
        if open {
            out.push('}');
        } else if left > 0 {
            out.push_str("~{");
        } else {
            out.push(c);
            continue;
        }
        open = !open;
    }
    out
}
