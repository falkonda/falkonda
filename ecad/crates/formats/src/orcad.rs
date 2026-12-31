//! Files of OrCAD that belong together: the project, its schematics and its board.

use crate::{find, title};
use ecad_import::letters::latin;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

/// Whether a file is a project of OrCAD.
pub fn is_project(data: &[u8]) -> bool {
    data.starts_with(b"(ExpressProject")
}

/// The first schematic that a project of OrCAD names and that is there.
pub fn schematic_of(folder: &Path, data: &[u8]) -> Option<PathBuf> {
    let text = latin(data);
    let mut names = text.split('"').skip(1).step_by(2);
    names.find_map(|path| {
        let path = path.trim();
        let is_one = path.get(path.len().checked_sub(4)?..)?.eq_ignore_ascii_case(".dsn");
        // The whole path is often one of another computer.
        let cuts = path.match_indices(['\\', '/']).map(|(i, _)| i + 1);
        let mut parts = std::iter::once(0).chain(cuts).filter(|_| is_one);
        parts.find_map(|i| find(folder, &path[i..]))
    })
}

/// The other schematics that are a part of this one. `None` if it is none of OrCAD.
pub fn parts_of(path: &Path, data: &[u8]) -> Option<Vec<PathBuf>> {
    let folder = path.parent().unwrap_or(Path::new(""));
    let used = RefCell::new(Vec::new());
    let files = |other: &str| {
        let file = find(folder, other)?;
        let data = fs::read(&file).ok()?;
        used.borrow_mut().push(file);
        Some(data)
    };
    let is_one = ecad_cadence::visit(&title(path), data, &files);
    is_one.then(|| used.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::partner::partner;

    #[test]
    fn projects_name_their_schematics() {
        let folder = std::env::temp_dir().join(format!("ecad-orcad-{}", std::process::id()));
        fs::create_dir_all(folder.join("allegro")).unwrap();
        fs::write(folder.join("Main.DSN"), "").unwrap();
        let project = b"(ExpressProject \"x\" (Folder \"Resources\" (File \".\\gone.dsn\")\n\
            (File \"C:\\work\\old place\\main.dsn\" (Type \"Schematic Design\"))))";
        assert!(is_project(project) && !is_project(b"(kicad_pcb"));
        // Windows takes either way to write its name.
        let real = |f: PathBuf| dunce::canonicalize(f).unwrap();
        assert_eq!(schematic_of(&folder, project).map(real), Some(real(folder.join("Main.DSN"))));
        assert_eq!(schematic_of(&folder.join("allegro"), project), None);
        // Files of others with these endings.
        fs::write(folder.join("allegro/Main.brd"), "a board").unwrap();
        assert!(partner(&folder.join("allegro/Main.brd"), b"a board").is_none());
        assert!(parts_of(&folder.join("Main.DSN"), b"(pcb").is_none());
        fs::remove_dir_all(&folder).unwrap();
    }
}
