//! `Falkonda.app` for Macs with an Apple chip, in a disk image to drag it out of.
use crate::{licences, notices, root, run};
use std::path::Path;

const TARGET: &str = "aarch64-apple-darwin";
/// The oldest macOS it is built for, from 2021.
const SYSTEM: &str = "12.0";
const PACKED: &str = "dist/Falkonda-Mac.dmg";

/// What opens with it: how the files end, what they are called, and whether they are its own.
const OPENS: [(&[&str], &str, bool); 6] = [
    (&["cad"], "Falkonda project", true),
    (&["kicad_pro", "kicad_pcb", "kicad_sch"], "KiCad project", false),
    (&["step", "stp"], "STEP file", false),
    (&["f3d", "f3z"], "Fusion 360 design", false),
    (&["sldprt", "sldasm"], "SolidWorks file", false),
    (&["stl", "3mf", "obj"], "Mesh", false),
];

fn about() -> String {
    let v = env!("CARGO_PKG_VERSION");
    let line = |k: &str, t: &str| format!("  <key>{k}</key><string>{t}</string>\n");
    let opens: String = OPENS.iter().map(|(ends, name, own)| {
        let ends: String = ends.iter().map(|e| format!("<string>{e}</string>")).collect();
        format!("    <dict><key>CFBundleTypeName</key><string>{name}</string><key>CFBundleTypeRole</key><string>Editor</string><key>LSHandlerRank</key><string>{}</string><key>CFBundleTypeExtensions</key><array>{ends}</array></dict>\n", if *own { "Owner" } else { "Alternate" })
    }).collect();
    let words: String = [("CFBundleName", "Falkonda"), ("CFBundleDisplayName", "Falkonda"), ("CFBundleIdentifier", "io.github.falkonda.falkonda"), ("CFBundleExecutable", "Falkonda"), ("CFBundleIconFile", "falkonda"),
        ("CFBundlePackageType", "APPL"), ("CFBundleInfoDictionaryVersion", "6.0"), ("CFBundleShortVersionString", v), ("CFBundleVersion", v), ("LSMinimumSystemVersion", SYSTEM), ("LSApplicationCategoryType", "public.app-category.graphics-design"),
        ("NSHumanReadableCopyright", "GNU GPL, version 3 or later")].map(|(k, t)| line(k, t)).concat();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n{words}  <key>NSHighResolutionCapable</key><true/>\n  <key>CFBundleDocumentTypes</key>\n  <array>\n{opens}  </array>\n</dict>\n</plist>\n")
}

/// `reader` is a `cad-exchange` that was built before from the same code.
pub fn make(reader: Option<&Path>) -> Result<(), String> {
    if !cfg!(target_os = "macos") { return Err("this needs a Mac: only there are the programs that sign and pack it".into()); }
    notices::run(&root(), true)?;
    let root = root().canonicalize().map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    let old = format!("MACOSX_DEPLOYMENT_TARGET={SYSTEM}");
    let build = |more: &[&str]| run("env", &[&[&old, "cargo", "build", "--release", "--locked", "--target", TARGET][..], more].concat());
    build(&["-p", "falkonda"])?;
    if reader.is_none() { build(&["--manifest-path", "cad/Cargo.toml", "--target-dir", "target", "-p", "app-exchange", "--bin", "cad-exchange"])?; }
    let release = root.join("target").join(TARGET).join("release");
    let folder = root.join("dist/mac");
    if folder.is_dir() { std::fs::remove_dir_all(&folder).map_err(io)?; }
    let inside = folder.join("Falkonda.app/Contents");
    let (programs, rest) = (inside.join("MacOS"), inside.join("Resources"));
    std::fs::create_dir_all(&programs).map_err(io)?;
    std::fs::create_dir_all(&rest).map_err(io)?;
    std::fs::write(inside.join("Info.plist"), about()).map_err(io)?;
    std::fs::copy(root.join("ecad/crates/app/mac/falkonda.icns"), rest.join("falkonda.icns")).map_err(io)?;
    licences(&root, &rest.join("licences"))?;
    let reader = reader.map_or_else(|| release.join("cad-exchange"), Path::to_path_buf);
    for (from, file) in [(release.join("falkonda"), "Falkonda"), (reader, "cad-exchange")] { std::fs::copy(&from, programs.join(file)).map_err(|e| format!("{}: {e}", from.display()))?; }
    // under this name the program is the command for circuit boards
    #[cfg(unix)] std::os::unix::fs::symlink("Falkonda", programs.join("ecad")).map_err(io)?;
    // Without the account of a maker of programs this names nobody. But a Mac calls a program with no signature at all damaged.
    let app = folder.join("Falkonda.app");
    for p in [programs.join("cad-exchange"), app.clone()] { run("codesign", &["--force", "--sign", "-", &p.to_string_lossy()])?; }
    run("codesign", &["--verify", "--deep", "--strict", &app.to_string_lossy()])?;
    #[cfg(unix)] std::os::unix::fs::symlink("/Applications", folder.join("Applications")).map_err(io)?;
    run("hdiutil", &["create", "-volname", "Falkonda", "-srcfolder", "dist/mac", "-fs", "HFS+", "-format", "ULFO", "-ov", PACKED])?;
    println!("{PACKED}");
    Ok(())
}

#[test]
fn it_opens_what_the_linux_menu_opens() {
    let linux = std::fs::read_to_string(root().join("crates/falkonda/linux/falkonda.xml")).unwrap();
    let ends: Vec<&str> = linux.split("pattern=\"*.").skip(1).filter_map(|p| p.split('"').next()).collect();
    assert!(ends.len() > 8);
    for e in ends { assert!(about().contains(&format!("<string>{e}</string>")), "{e}"); }
}
