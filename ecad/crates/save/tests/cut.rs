use ecad_save::{cut, write, write_all};
use std::fs;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-save-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn the_old_or_the_new_one_is_there() {
    let folder = folder("one");
    let file = folder.join("a.kicad_pcb");
    let mut seen = Vec::new();
    let cuts = cut::everywhere(
        || fs::write(&file, "old and long").unwrap(),
        || _ = write(&file, "new"),
        |_| seen.push(fs::read_to_string(&file).unwrap()),
    );
    assert!(cuts >= 5, "{cuts}");
    let first_new = seen.iter().position(|t| t == "new").unwrap();
    assert!(seen[..first_new].iter().all(|t| t == "old and long"), "{seen:?}");
    assert!(seen[first_new..].iter().all(|t| t == "new"), "{seen:?}");
    fs::remove_dir_all(folder).unwrap();
}

/// The way that most programs save, to show that the cut finds it.
#[test]
fn a_plain_write_loses_the_file() {
    let folder = folder("plain");
    let file = folder.join("a.kicad_pcb");
    let mut seen = Vec::new();
    cut::everywhere(
        || fs::write(&file, "old and long").unwrap(),
        || _ = ecad_save::put(&file, "new and long"),
        |_| seen.push(fs::read_to_string(&file).unwrap()),
    );
    assert!(seen.iter().any(|t| t.is_empty()) && seen.iter().any(|t| t == "new an"), "{seen:?}");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn several_files_are_each_whole() {
    let folder = folder("several");
    let files: Vec<_> = (0..4).map(|i| folder.join(format!("{i}.kicad_sch"))).collect();
    let mut mixed = 0;
    let cuts = cut::everywhere(
        || files.iter().for_each(|f| fs::write(f, "old").unwrap()),
        || _ = write_all(&files.iter().map(|f| (f, "new")).collect::<Vec<_>>()),
        |_| {
            let all: Vec<_> = files.iter().map(|f| fs::read_to_string(f).unwrap()).collect();
            assert!(all.iter().all(|t| t == "old" || t == "new"), "{all:?}");
            mixed += usize::from(all.iter().any(|t| *t != all[0]));
        },
    );
    // Only between the first and the last name.
    assert!(cuts >= 16 && mixed == 3, "{cuts} cuts, {mixed} mixed");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_failure_leaves_nothing_behind() {
    let folder = folder("failure");
    let good = folder.join("a.kicad_pcb");
    fs::write(&good, "old").unwrap();
    let bad = folder.join("no folder").join("b.kicad_pcb");
    assert!(write_all(&[(&good, "new"), (&bad, "new")]).is_err());
    assert_eq!(fs::read_to_string(&good).unwrap(), "old");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(folder).unwrap();
}

#[cfg(unix)]
#[test]
fn links_and_permissions_stay() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = folder("links");
    let (file, link) = (folder.join("a.kicad_pcb"), folder.join("b.kicad_pcb"));
    fs::write(&file, "old").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    symlink("a.kicad_pcb", &link).unwrap();
    write(&link, "new").unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    fs::remove_dir_all(folder).unwrap();
}
