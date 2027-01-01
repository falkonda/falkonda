//! Finds LTspice on this computer, for its symbols and models. They stay where they are.

use std::env;
use std::path::PathBuf;

/// The folders that can hold LTspice's `sym`, `sub` and `cmp`.
pub fn libraries() -> Vec<PathBuf> {
    if let Some(own) = env::var_os("LTSPICE_LIB") {
        return vec![PathBuf::from(own)];
    }
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |base: Option<PathBuf>, below: &[&str]| {
        out.extend(base.into_iter().flat_map(|b| below.iter().map(move |p| b.join(p))));
    };
    let of = |name: &str| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    add(of("LOCALAPPDATA"), &["LTspice/lib"]);
    let home = of("USERPROFILE").or_else(|| of("HOME"));
    add(home.clone(), &["AppData/Local/LTspice/lib", "Documents/LTspiceXVII/lib", "Documents/LTspice/lib", "Library/Application Support/LTspice/lib"]);
    add(of("ProgramFiles"), &["ADI/LTspice/lib", "LTC/LTspiceXVII/lib"]);
    add(of("ProgramFiles(x86)"), &["LTC/LTspiceIV/lib"]);
    // Wine
    let wine = of("WINEPREFIX").or_else(|| home.map(|h| h.join(".wine")));
    let drive = wine.map(|w| w.join("drive_c"));
    let users = drive.as_ref().and_then(|d| std::fs::read_dir(d.join("users")).ok());
    for user in users.into_iter().flatten().flatten() {
        add(Some(user.path()), &["AppData/Local/LTspice/lib", "Documents/LTspiceXVII/lib"]);
    }
    add(drive, &["Program Files/ADI/LTspice/lib", "Program Files/LTC/LTspiceXVII/lib", "Program Files (x86)/LTC/LTspiceIV/lib"]);
    out.retain(|p| p.is_dir());
    out
}
