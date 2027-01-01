//! New projects: an empty page and an empty board in a folder of their own.

use ecad_blocks::list::{self, Drawn, List};
use ecad_board::BLANK as BLANK_BOARD;
use ecad_edit::new_id;
use ecad_schematic::Design;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes the files of a new project and gives the path of its schematic. `path` is where it was
/// asked for, as `folder/name`. Files that exist are left alone.
pub fn create(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = ["kicad_pro", "kicad_sch", "kicad_pcb"]
        .iter()
        .find_map(|e| name.strip_suffix(e)?.strip_suffix('.'))
        .unwrap_or(&name)
        .trim();
    if name.is_empty() {
        return Err("it has no name".to_owned());
    }
    let mut folder = path.parent().unwrap_or(Path::new("")).to_owned();
    if folder.file_name().is_none_or(|f| f.to_string_lossy() != name) {
        folder.push(name);
    }
    let file = |ending: &str| folder.join(format!("{name}.{ending}"));
    let project = format!(
        "{{\n  \"meta\": {{\n    \"filename\": {},\n    \"version\": 1\n  }}\n}}\n",
        json(&format!("{name}.kicad_pro"))
    );
    let files = [
        (file("kicad_pro"), project),
        (file("kicad_sch"), ecad_schematic::BLANK.replace("UUID", &new_id()) + "\n"),
        (file("kicad_pcb"), BLANK_BOARD.to_owned() + "\n"),
    ];
    if let Some((there, _)) = files.iter().find(|(f, _)| f.exists()) {
        return Err(format!("{} is already there", there.display()));
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for (path, text) in &files {
        // Never over a file that came meanwhile.
        let new = std::fs::OpenOptions::new().write(true).create_new(true).open(path);
        new.and_then(|mut f| f.write_all(text.as_bytes())).map_err(|e| e.to_string())?;
    }
    Ok(file("kicad_sch"))
}

/// Where new projects go unless one says otherwise.
pub fn home() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let home = PathBuf::from(home);
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home }.join("Boards"))
}

fn json(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

/// What came of a list, and where it is.
#[derive(Clone, Debug)]
pub struct Listed {
    pub schematic: PathBuf,
    /// The first program, if one was wished.
    pub program: Option<PathBuf>,
    pub drawn: Drawn,
}

/// A new project whose schematic is made of the blocks of a list, see [`ecad_blocks::list`]. If the list can not be drawn,
/// there are no files.
pub fn create_from(path: &Path, list: &List, program: bool) -> Result<Listed, String> {
    list::attempt(list).map_err(|e| e.to_string())?;
    let schematic = create(path)?;
    let mut design = Design::load(&schematic).map_err(|e| e.to_string())?;
    let drawn = list::draw(&mut design, list).map_err(|e| e.to_string())?;
    for (_, (path, page)) in design.pages.iter().enumerate().filter(|(i, _)| design.is_used(*i)) {
        ecad_save::write(path, page.doc.write(Default::default())).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let program = program.then(|| schematic.with_file_name("main.py"));
    if let Some(file) = &program {
        ecad_save::write(file, list::program(list, &drawn)).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(Listed { schematic, program, drawn })
}
