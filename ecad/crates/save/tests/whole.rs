//! A file is there whole, the old one or the new one.

use ecad_save::{write as save, write_all as save_all};
use std::fs;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("ecad-save-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&at);
    fs::create_dir_all(&at).unwrap();
    at
}

fn names(at: &PathBuf) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(at).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    all.sort();
    all
}

#[test]
fn nothing_else_is_left_in_the_folder() {
    let at = folder("one");
    save(at.join("a"), "1").unwrap();
    save(at.join("a"), "2").unwrap();
    assert_eq!((fs::read_to_string(at.join("a")).unwrap().as_str(), names(&at)), ("2", vec!["a".to_owned()]));
    assert!(save(at.join("gone/a"), "3").is_err());
    fs::remove_dir_all(at).unwrap();
}

/// The second one can't be written, so the first one stays from before.
#[test]
fn of_files_that_belong_together_all_change_or_none() {
    let at = folder("all");
    save_all(&[(at.join("copper"), "1"), (at.join("holes"), "1")]).unwrap();
    assert!(save_all(&[(at.join("copper"), "2"), (at.join("gone/holes"), "2")]).is_err());
    assert_eq!(fs::read_to_string(at.join("copper")).unwrap(), "1");
    assert_eq!(names(&at), ["copper", "holes"]);
    fs::remove_dir_all(at).unwrap();
}

#[cfg(unix)]
#[test]
fn links_stay_links_and_rights_stay_as_they_are() {
    use std::os::unix::fs::PermissionsExt;
    let at = folder("links");
    save(at.join("real"), "1").unwrap();
    fs::set_permissions(at.join("real"), fs::Permissions::from_mode(0o640)).unwrap();
    std::os::unix::fs::symlink(at.join("real"), at.join("link")).unwrap();
    save(at.join("link"), "2").unwrap();
    assert!(at.join("link").is_symlink());
    assert_eq!(fs::read_to_string(at.join("real")).unwrap(), "2");
    assert_eq!(fs::metadata(at.join("real")).unwrap().permissions().mode() & 0o777, 0o640);
    save("/dev/null", "3").unwrap();
    fs::remove_dir_all(at).unwrap();
}
