//! "Save as": a whole project under another name.

use ecad_schematic::Design;
use std::fs;
use std::path::{Path, PathBuf};

fn fresh(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-copy-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::canonicalize(folder).unwrap()
}

fn part(id: u32, reference: &str, project: &str, path: &str) -> String {
    format!(
        r#"(symbol (lib_id "Device:R") (at 50 {y} 0) (unit 1) (in_bom yes) (on_board yes) (uuid "00000000-0000-0000-0000-0000000001{id:02}")
  (property "Reference" "R?" (at 0 0 0)) (property "Value" "10k" (at 0 0 0)) (property "Footprint" "mine:R" (at 0 0 0))
  (instances (project "{project}" (path "{path}" (reference "{reference}") (unit 1)))))
"#,
        y = 50 + id * 10
    )
}

fn page(id: &str, rest: &str) -> String {
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "{id}") (paper "A4")
 (lib_symbols (symbol "Device:R" (property "Reference" "R" (at 0 0 0)) (symbol "R_1_1" (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1")))))
 {rest}
 (sheet_instances (path "/" (page "1"))))
"#
    )
}

const TOP: &str = "00000000-0000-0000-0000-000000000001";

fn sheet(id: u32, file: &str, project: &str) -> String {
    format!(
        r#"(sheet (at 100 {y}) (size 20 10) (uuid "00000000-0000-0000-0000-0000000002{id:02}")
 (property "Sheetname" "S{id}" (at 0 0 0)) (property "Sheetfile" "{file}" (at 0 0 0))
 (instances (project "{project}" (path "/{TOP}" (page "{}")))))
"#,
        id + 1,
        y = 40 * id
    )
}

/// A project with all that can belong to one: `shared/old` and, beside it, a sheet and a model from elsewhere.
fn project(root: &Path) -> PathBuf {
    let home = root.join("shared/old");
    fs::create_dir_all(home.join("sheets")).unwrap();
    fs::create_dir_all(home.join("mine.pretty")).unwrap();
    fs::create_dir_all(home.join("3d")).unwrap();
    let inner = |id: u32| format!("/{TOP}/00000000-0000-0000-0000-0000000002{id:02}");
    let top = [part(1, "R1", "old", &format!("/{TOP}")), sheet(1, "sheets/inner.kicad_sch", "old"), sheet(2, "../common.kicad_sch", "old")].concat();
    fs::write(home.join("old.kicad_sch"), page(TOP, &top)).unwrap();
    fs::write(home.join("sheets/inner.kicad_sch"), page("00000000-0000-0000-0000-000000000002", &part(2, "R2", "old", &inner(1)))).unwrap();
    fs::write(root.join("shared/common.kicad_sch"), page("00000000-0000-0000-0000-000000000003", &part(3, "R3", "old", &inner(2)))).unwrap();
    fs::write(
        home.join("old.kicad_pcb"),
        r#"(kicad_pcb (version 20241229) (generator "pcbnew") (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
 (footprint "mine:R" (layer "F.Cu") (at 10 10) (property "Reference" "R1" (at 0 0 0) (layer "F.SilkS")) (property "Sheetfile" "old.kicad_sch" (at 0 0) (layer "F.Fab"))
  (model "${KIPRJMOD}/3d/r.step") (model "${KIPRJMOD}/../far.step") (model "${KICAD9_3DMODEL_DIR}/r.step"))
 (gr_text "old \"quoted\" \\ 1.0" (at 1 1) (layer "F.Cu")))
"#,
    )
    .unwrap();
    fs::write(home.join("old.kicad_pro"), r#"{"meta": {"filename": "old.kicad_pro", "version": 3}, "text_variables": {"A": "old"}}"#).unwrap();
    fs::write(home.join("fp-lib-table"), "(fp_lib_table (version 7) (lib (name \"mine\")(type \"KiCad\")(uri \"${KIPRJMOD}/mine.pretty\")(options \"\")(descr \"\")))\n").unwrap();
    fs::write(home.join("mine.pretty/R.kicad_mod"), "(footprint \"R\" (layer \"F.Cu\"))").unwrap();
    fs::write(home.join("3d/r.step"), [0u8, 159, 146, 150]).unwrap();
    fs::write(root.join("shared/far.step"), "far").unwrap();
    fs::write(home.join("holiday.txt"), "not of the project").unwrap();
    fs::write(home.join("older.kicad_pcb"), "another board").unwrap();
    home
}

/// All files below a folder with what is in them.
fn all(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(f) = folders.pop() {
        for p in fs::read_dir(f).unwrap().map(|e| e.unwrap().path()) {
            if p.is_dir() { folders.push(p) } else { out.push((p.strip_prefix(folder).unwrap().to_owned(), fs::read(&p).unwrap())) }
        }
    }
    out.sort();
    out
}

fn references(schematic: &Path) -> Vec<String> {
    let design = Design::load(schematic).unwrap();
    let mut all: Vec<String> = design.parts.iter().map(|p| p.reference.clone()).collect();
    all.sort();
    all
}

#[test]
fn a_project_goes_along_with_all_that_is_its_own() {
    let root = fresh("all");
    let home = project(&root);
    let before = all(&root);
    let new = ecad_finish::copy(&home.join("old.kicad_sch"), &root.join("away/new"), &[]).unwrap();
    assert_eq!(new.file, root.join("away/new/new.kicad_sch"));
    let names: Vec<String> = all(&root.join("away/new")).into_iter().map(|(p, _)| p.to_string_lossy().replace('\\', "/")).collect();
    assert_eq!(
        names,
        ["3d/r.step", "common.kicad_sch", "fp-lib-table", "mine.pretty/R.kicad_mod", "new.kicad_pcb", "new.kicad_pro", "new.kicad_sch", "sheets/inner.kicad_sch"]
    );
    assert_eq!(references(&home.join("old.kicad_sch")), ["R1", "R2", "R3"]);
    assert_eq!(references(&new.file), ["R1", "R2", "R3"], "the parts keep their names");
    assert_eq!(new.outside, [root.join("shared/far.step")]);
    let board = fs::read_to_string(root.join("away/new/new.kicad_pcb")).unwrap();
    assert!(board.contains(r#"(model "${KIPRJMOD}/3d/r.step")"#) && board.contains(r#"(model "${KICAD9_3DMODEL_DIR}/r.step")"#), "{board}");
    assert!(board.contains(&format!("(model \"{}\")", root.join("shared/far.step").display())), "{board}");
    assert!(board.contains(r#""Sheetfile" "new.kicad_sch""#) && board.contains(r#""old \"quoted\" \\ 1.0""#), "{board}");
    let settings = fs::read_to_string(root.join("away/new/new.kicad_pro")).unwrap();
    assert!(settings.contains(r#""new.kicad_pro""#) && settings.contains(r#""A": "old""#), "{settings}");
    // The one it came from is as it was.
    let after: Vec<_> = all(&root).into_iter().filter(|(p, _)| !p.starts_with("away")).collect();
    assert!(before == after);
    // Back under the first name it is the same again, up to the sheet that lies in the folder now.
    let again = ecad_finish::copy(&new.file, &root.join("again/old"), &[]).unwrap();
    assert_eq!(fs::read(again.file.with_extension("kicad_pro")).unwrap(), fs::read(home.join("old.kicad_pro")).unwrap());
    let inner = "sheets/inner.kicad_sch";
    assert_eq!(fs::read(root.join("again/old").join(inner)).unwrap(), fs::read(home.join(inner)).unwrap());
    fs::remove_dir_all(root).unwrap();
}

/// What is in the window counts, not what is on the disk, which can be older.
#[test]
fn changes_that_are_in_no_file_go_along() {
    let root = fresh("open");
    let home = project(&root);
    let inner = home.join("sheets/inner.kicad_sch");
    let text = fs::read_to_string(&inner).unwrap().replace("\"R2\"", "\"R77\"");
    let common = root.join("shared/common.kicad_sch");
    let other = fs::read_to_string(&common).unwrap().replace("\"R3\"", "\"R88\"");
    let new = ecad_finish::copy(&home.join("old.kicad_pcb"), &root.join("new"), &[(inner, text), (common, other)]).unwrap();
    assert_eq!(new.file, root.join("new/new.kicad_pcb"));
    assert_eq!(references(&root.join("new/new.kicad_sch")), ["R1", "R77", "R88"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn nothing_is_written_over_or_left_half() {
    let root = fresh("no");
    let home = project(&root);
    let before = all(&root);
    let copy = |to: PathBuf| ecad_finish::copy(&home.join("old.kicad_sch"), &to, &[]);
    for bad in [home.clone(), root.join("shared"), root.join("shared/far.step"), root.join("shared/far.step/new")] {
        let said = copy(bad.clone());
        assert!(said.is_err(), "{}: {said:?}", bad.display());
        assert!(before == all(&root), "{}", bad.display());
    }
    assert!(ecad_finish::copy(&home.join("none.kicad_sch"), &root.join("new"), &[]).is_err());
    assert!(!root.join("new").exists());
    // An empty folder is fine, it can have been made in the dialog.
    fs::create_dir(root.join("made")).unwrap();
    copy(root.join("made")).unwrap();
    // Into a folder of the project itself.
    let inside = copy(home.join("copies/two")).unwrap();
    assert_eq!(references(&inside.file), ["R1", "R2", "R3"]);
    fs::remove_dir_all(root).unwrap();
}

/// A library folder with a link that leads back to where it lies has no end.
#[cfg(unix)]
#[test]
fn links_that_lead_back_end() {
    let root = fresh("links");
    let home = project(&root);
    std::os::unix::fs::symlink(&home, home.join("mine.pretty/back")).unwrap();
    std::os::unix::fs::symlink(home.join("mine.pretty/nowhere"), home.join("mine.pretty/lost.kicad_mod")).unwrap();
    let new = ecad_finish::copy(&home.join("old.kicad_pcb"), &root.join("new"), &[]).unwrap();
    assert!(new.files < 40, "{}", new.files);
    fs::remove_dir_all(root).unwrap();
}
