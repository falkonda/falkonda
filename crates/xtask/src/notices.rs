//! `NOTICES.txt`: everybody whose work is in the programs, with their licences. The download carries it. What the board app
//! took from others it says itself, in a file of the same name; the packages come from Cargo.
//!
//! A package without the text of its licence needs that text in `notices/NAME.txt`, from where it is made.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What the download is made of: the place of its workspace, and its package.
const PROGRAMS: [(&str, &str); 2] = [("Cargo.toml", "falkonda"), ("cad/Cargo.toml", "app-exchange")];
const TARGETS: [&str; 2] = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"];
/// Any package of the board app: its repository holds what the board app says.
const BOARDS: &str = "ecad-app";
/// Where the packages begin in the file of the board app.
const PACKAGES: &str = " packages\n";

/// Work of others that lies in our own folders, with its texts below `cad/`.
const PIECES: [(&str, &[&str]); 4] = [
    ("The kernel: OCCT-Rust, based on Open CASCADE Technology, with our changes", &[".kernel/NOTICE", "kernel/OCCT_LGPL_EXCEPTION.txt", "kernel/LICENSE-LGPL-2.1.txt"]),
    ("The renderer, a port of Cycles, with networks of Open Image Denoise", &["renderer/NOTICE", "renderer/LICENCES-OTHERS.md", "renderer/LICENSE"]),
    ("The typefaces Ubuntu Sans and Ubuntu Sans Mono", &["crates/app/assets/fonts/LICENCE-ubuntu-fonts.txt"]),
    ("cadmpeg, which reads Fusion 360 and SolidWorks", &["crates/app-exchange/LICENCE-cadmpeg.txt"]),
];

struct Package { name: String, version: String, licence: String, home: String, folder: PathBuf }

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let text = write(root)?;
    let file = root.join("NOTICES.txt");
    let io = |e: std::io::Error| format!("{}: {e}", file.display());
    if !check { std::fs::write(&file, &text).map_err(io)?; println!("NOTICES.txt has {} KB", text.len() / 1000); return Ok(()); }
    if std::fs::read_to_string(&file).map_err(io)?.replace("\r\n", "\n") != text { return Err("NOTICES.txt is out of date: cargo xtask notices".into()); }
    println!("NOTICES.txt names everybody");
    Ok(())
}

fn write(root: &Path) -> Result<String, String> {
    let packages = packages(root)?;
    let boards = packages.values().find(|p| p.name == BOARDS).and_then(|p| p.folder.ancestors().nth(2)).ok_or("the board app is missing")?;
    let mut out = String::from("Falkonda is free software under the GNU General Public License, version 3 or later. The work of many others is in it.\nThese are their notices: first of what lies in our own source, then of the board app, then of all packages.\n");
    for (name, texts) in PIECES {
        heading(&mut out, name);
        for t in texts { let _ = writeln!(out, "{}\n", read(&root.join("cad").join(t))?); }
    }
    // its own words up to its packages, which are among ours
    let theirs = read(&boards.join("NOTICES.txt"))?;
    let end = theirs.find(PACKAGES).and_then(|at| theirs[..at].rfind("\n====").or(Some(at))).ok_or("the notices of the board app look different now")?;
    heading(&mut out, "The board app, falkonda-ecad");
    out += theirs[..end].trim_end();
    out.push('\n');
    let mut texts: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    heading(&mut out, &format!("The {} packages", packages.len()));
    let more = [root.join("crates/xtask/notices"), boards.join("crates/xtask/notices")];
    let mut without = vec![];
    for p in packages.values() {
        let _ = writeln!(out, "{} {}  {}  {}", p.name, p.version, p.licence, p.home);
        let own = texts_of(p, &more)?;
        if own.is_empty() { without.push(format!("{} {} ({}), {}", p.name, p.version, p.licence, p.home)); }
        for text in own {
            // some only break their lines elsewhere
            let same = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let name = format!("{} {}", p.name, p.version);
            let of = &mut texts.entry(same).or_insert_with(|| (text, vec![])).1;
            if !of.contains(&name) { of.push(name); }
        }
    }
    if !without.is_empty() { return Err(format!("These come without their licence. Put its text from there into crates/xtask/notices/NAME.txt:\n{}", without.join("\n"))); }
    let mut texts: Vec<_> = texts.into_values().collect();
    texts.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    for (text, of) in texts { let _ = write!(out, "\n{}\nFor {}:\n\n{text}\n", "-".repeat(100), of.join(", ")); }
    Ok(out)
}
fn heading(out: &mut String, name: &str) { let line = "=".repeat(100); let _ = write!(out, "\n{line}\n{name}\n{line}\n\n"); }
fn read(file: &Path) -> Result<String, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n");
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().map(str::trim_end).collect();
    Ok(lines.join("\n").trim_matches('\n').to_owned())
}

/// All that is linked into the programs, on any of the systems.
fn packages(root: &Path) -> Result<BTreeMap<(String, String, String), Package>, String> {
    let mut all = BTreeMap::new();
    for ((manifest, program), target) in PROGRAMS.into_iter().flat_map(|p| TARGETS.map(|t| (p, t))) {
        let said = Command::new("cargo").args(["metadata", "--format-version", "1", "--locked", "--filter-platform", target, "--manifest-path", manifest]).current_dir(root).output().map_err(|e| format!("cargo: {e}"))?;
        if !said.status.success() { return Err(String::from_utf8_lossy(&said.stderr).into_owned()); }
        let said: Value = serde_json::from_slice(&said.stdout).map_err(|e| e.to_string())?;
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let known: BTreeMap<String, Value> = list(&said["packages"]).into_iter().map(|p| (word(&p["id"]), p)).collect();
        let nodes: BTreeMap<String, Value> = list(&said["resolve"]["nodes"]).into_iter().map(|n| (word(&n["id"]), n)).collect();
        let mut open: Vec<String> = known.iter().filter(|(_, p)| p["name"] == program).map(|(id, _)| id.clone()).collect();
        if open.is_empty() { return Err(format!("{manifest} has no package {program}")); }
        let mut seen = BTreeSet::new();
        while let Some(id) = open.pop() {
            if !seen.insert(id.clone()) { continue; }
            let (Some(node), Some(p)) = (nodes.get(&id), known.get(&id)) else { return Err(format!("Cargo does not know {id}")) };
            // the others are for tests and for building
            for d in list(&node["deps"]) { if list(&d["dep_kinds"]).iter().any(|k| k["kind"].is_null()) { open.push(word(&d["pkg"])); } }
            let source = word(&p["source"]);
            if source.is_empty() { continue; }
            let (name, version) = (word(&p["name"]), word(&p["version"]));
            let home = match source.strip_prefix("git+") {
                Some(git) => format!("{} {}", git.split(['?', '#']).next().unwrap_or(git), git.rsplit('#').next().unwrap_or("")),
                None if p["repository"].is_string() => word(&p["repository"]),
                None => format!("https://crates.io/crates/{name}"),
            };
            let folder = PathBuf::from(word(&p["manifest_path"])).parent().ok_or("a package without a folder")?.to_owned();
            all.insert((name.clone(), version.clone(), home.clone()), Package { name, version, licence: word(&p["license"]), home, folder });
        }
    }
    Ok(all)
}

fn is_licence(name: &str) -> bool {
    let name = name.to_lowercase();
    let is_text = ![".rs", ".html", ".py"].iter().any(|e| name.ends_with(e));
    let starts = ["license", "licence", "copying", "copyright", "notice", "unlicense", "authors"];
    is_text && (starts.iter().any(|s| name.starts_with(s)) || name.contains("license") || name.contains("-ofl"))
}
/// The licences and notices in a package, also those of what it brings along. None if it comes without.
fn texts_of(p: &Package, more: &[PathBuf]) -> Result<Vec<String>, String> {
    let io = |e: std::io::Error| format!("{}: {e}", p.name);
    let mut files = vec![];
    let mut folders = vec![p.folder.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).map_err(io)? {
            let path = entry.map_err(io)?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            // a folder may be called LICENSES
            if path.is_dir() { folders.push(path); } else if is_licence(&name) || folder.file_name().is_some_and(|f| f == "LICENSES") { files.push(path); }
        }
    }
    // one of several packages in a repository: the texts are at its top. The notices of the board app are in ours already
    if files.is_empty() && let Some(top) = p.folder.ancestors().skip(1).take(3).find(|f| f.join("Cargo.lock").is_file()) {
        for entry in std::fs::read_dir(top).map_err(io)? { let path = entry.map_err(io)?.path(); let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned(); if path.is_file() && name != "NOTICES.txt" && is_licence(&name) { files.push(path); } }
    }
    // `cadmpeg-ir` finds `cadmpeg.txt` too
    let family = p.name.split('-').next().unwrap_or(&p.name);
    files.extend([&p.name[..], family].iter().flat_map(|n| more.iter().map(move |m| m.join(format!("{n}.txt")))).find(|f| f.is_file()));
    files.sort();
    let texts = files.iter().map(|f| read(f)).collect::<Result<Vec<_>, _>>()?;
    Ok(texts.into_iter().filter(|t| !t.is_empty()).collect())
}
