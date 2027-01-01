//! Further columns for the list of positions, such as the order number or the tolerance: the people who put parts
//! on tell a 47k of 1 % from one of 0.1 % by them. The project file keeps which, under a name of our own.

use ecad_board::Board;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

const PLACE: &str = "ecad";
const KEY: &str = "position_columns";

/// Those that were chosen for this board.
pub fn columns(board: &Board) -> Vec<String> {
    let own = board.beside.settings.as_deref().map(str::to_owned);
    // What lies on the disk is newer than what was read with the board.
    let text = std::fs::read_to_string(board.path.with_extension("kicad_pro")).ok().filter(|_| !board.path.as_os_str().is_empty());
    let json: Option<Value> = text.or(own).and_then(|t| serde_json::from_str(&t).ok());
    let Some(json) = json else { return Vec::new() };
    json[PLACE][KEY].as_array().into_iter().flatten().filter_map(|v| Some(v.as_str()?.to_owned())).collect()
}

/// The fields that parts of this board have, the most common ones first. Without those that the list has anyway.
pub fn field_names(board: &Board) -> Vec<String> {
    let mut all: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &board.footprints {
        for (name, value) in f.texts.iter().filter_map(|t| Some((t.field.as_ref()?, &t.text))) {
            let is_usual = matches!(&**name, "Reference" | "Value" | "Footprint") || name.starts_with("ki_") || **name == *"Model box";
            if !is_usual && !value.is_empty() {
                *all.entry(name).or_default() += 1;
            }
        }
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.1));
    all.into_iter().map(|a| a.0.to_owned()).collect()
}

/// Keeps them in the project file beside the board.
pub fn set_columns(board: &Path, columns: &[String]) -> io::Result<()> {
    let file = board.with_extension("kicad_pro");
    let mut json: Value = match std::fs::read(&file) {
        Ok(text) => serde_json::from_slice(&text)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            json!({ "meta": { "filename": file.file_name().unwrap_or_default().to_string_lossy(), "version": 3 } })
        }
        Err(e) => return Err(e),
    };
    if !json.is_object() || json.get(PLACE).is_some_and(|p| !p.is_object()) {
        return Err(io::Error::other("it is not a project file"));
    }
    json[PLACE][KEY] = json!(columns);
    // Never leaves half a file behind.
    let beside = file.with_extension("kicad_pro.new");
    ecad_save::write(&beside, format!("{json:#}\n"))?;
    std::fs::rename(beside, file)
}
