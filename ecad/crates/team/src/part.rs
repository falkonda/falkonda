//! The files that parts are, and what their names may be.

use ecad_parts::file_name;
use ecad_sexpr::{Doc, Style};
use std::io;
use std::path::Path;

pub(crate) const SYMBOLS: [&str; 2] = ["kicad_symdir", "kicad_sym"];
pub(crate) const FOOTPRINTS: [&str; 2] = ["pretty", "kicad_mod"];

/// Whether a part is a symbol or a footprint, its library and its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place<'a> {
    pub is_symbol: bool,
    pub library: &'a str,
    pub name: &'a str,
}

/// Takes `Acme.pretty/SOT-23.kicad_mod` apart. `None` if it is something else, or leads somewhere else.
pub(crate) fn split(part: &str) -> Option<Place<'_>> {
    let (folder, file) = part.split_once('/')?;
    let of = |[folder_end, file_end]: [&str; 2]| {
        let library = folder.strip_suffix(folder_end)?.strip_suffix('.')?;
        let name = file.strip_suffix(file_end)?.strip_suffix('.')?;
        (file_name(library) == library && file_name(name) == name).then_some((library, name))
    };
    let symbol = of(SYMBOLS).map(|p| (true, p));
    let (is_symbol, (library, name)) = symbol.or_else(|| of(FOOTPRINTS).map(|p| (false, p)))?;
    Some(Place { is_symbol, library, name })
}

pub(crate) fn join(is_symbol: bool, library: &str, name: &str) -> String {
    let [folder, file] = if is_symbol { SYMBOLS } else { FOOTPRINTS };
    format!("{}.{folder}/{}.{file}", file_name(library), file_name(name))
}

/// `Library:Name`, as designs name a part.
pub(crate) fn id(part: &str) -> String {
    split(part).map_or_else(|| part.to_owned(), |p| format!("{}:{}", p.library, p.name))
}

/// All parts in a folder with libraries, and the files that are something else but look like a library.
pub(crate) fn all_in(folder: &Path) -> io::Result<(Vec<String>, Vec<String>)> {
    let (mut parts, mut others) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.ends_with(".kicad_sym") || name.ends_with(".lib") {
            others.push(name);
            continue;
        }
        let ending = [SYMBOLS, FOOTPRINTS].into_iter().find(|e| name.strip_suffix(e[0]).is_some_and(|n| n.ends_with('.')));
        let Some([_, ending]) = ending else { continue };
        for file in std::fs::read_dir(entry.path())? {
            let Ok(file) = file?.file_name().into_string() else { continue };
            if !file.strip_suffix(ending).is_some_and(|n| n.ends_with('.')) {
                continue;
            }
            // What programs that keep folders alike make of a file that two computers wrote at once. Its change is known.
            if file.contains("conflicted copy") || file.contains(".sync-conflict-") {
                continue;
            }
            let part = format!("{name}/{file}");
            if split(&part).is_some() { parts.push(part) } else { others.push(part) }
        }
    }
    parts.sort();
    others.sort();
    Ok((parts, others))
}

/// The text of a part as all programs would write it, so that what only looks different is the same.
pub(crate) fn plain(part: &str, text: &str) -> Option<String> {
    let doc = Doc::parse(text).ok()?;
    let head = doc.head(doc.root())?;
    let is_right = match split(part)?.is_symbol {
        true => head == "kicad_symbol_lib" && doc.find(doc.root(), "symbol").is_some(),
        false => matches!(head, "footprint" | "module"),
    };
    is_right.then(|| doc.write(Style::Normal))
}
