//! Names of nets, pins and parts.

/// Tildes in the names of P-CAD start and end a bar over the letters. Ours are `~{...}`.
pub fn bars(name: &str) -> String {
    if !name.contains('~') {
        return name.to_owned();
    }
    let mut out = String::new();
    for (i, part) in name.split('~').enumerate() {
        match part {
            "" => {}
            _ if i % 2 == 1 => out += &format!("~{{{part}}}"),
            _ => out += part,
        }
    }
    if out.is_empty() { name.to_owned() } else { out }
}

pub fn net(name: &str) -> String {
    ecad_import::letters::net(&bars(name.trim()))
}

/// Text that is shown as it is.
pub fn plain(text: &str) -> String {
    ecad_import::letters::plain(text)
}

/// Things from the library get `_1` behind their names in a design.
pub fn original(n: &crate::tree::Node) -> &str {
    let own = n.word("originalname").trim();
    if own.is_empty() { n.text(0) } else { own }
}
