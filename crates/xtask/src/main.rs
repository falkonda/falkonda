//! Work on the repository itself. `cargo xtask` lists it.
mod mac;
mod notices;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const HELP: &str = "\
cargo xtask cad [COMMIT]   takes the CAD app as it is on its main, or at a commit, into cad/
cargo xtask check          is cad/ still the exact copy it says it is, and does NOTICES.txt name everybody?
cargo xtask notices        writes NOTICES.txt again, after a change of packages
cargo xtask package [READER]
                           makes the program to install, for Linux, in dist/. READER is a cad-exchange that was built
                           before from the same code, as building it takes an hour.
                           Needs zig and cargo-zigbuild
cargo xtask windows [READER]
                           makes the installer for Windows. On Windows it needs Inno Setup 6; on Linux also mingw-w64, and
                           ISCC with the path of a script that starts Inno Setup in Wine
cargo xtask mac [READER]   makes the program for Macs with an Apple chip, in dist/. It needs such a Mac
cargo xtask last-ecad TAG  makes the last release of falkonda-ecad in dist/last-ecad/ out of a release from here, so that the app for
                           circuit boards alone renews itself to this program. It publishes nothing, and says how to";

/// Where the CAD app comes from.
const CAD: &str = "https://github.com/falkonda/falkonda-cad";
/// What of it stays there: the clickable model it was designed after, parts that no program uses yet, and its own checks.
const LEFT_OUT: [&str; 3] = ["concept", "parked", ".github"];
/// Which commit of it lies in `cad/`, and the tree that belongs to it, without what was left out and without [`LOCK`].
const NOTE: &str = "cad.commit";
/// This one file is ours: it names the packages of `ecad/` too, which the CAD app takes from the folder beside it.
const LOCK: &str = "Cargo.lock";
/// What the download runs on: any Linux with this version of its system library, from 2018, or a newer one.
const TARGET: &str = "x86_64-unknown-linux-gnu";
const GLIBC: &str = "2.28";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match &args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["cad"] => cad("main"),
        ["cad", commit] => cad(commit),
        ["check"] => check().and_then(|()| notices::run(&root(), true)),
        ["notices"] => notices::run(&root(), false),
        ["windows"] => windows(None),
        ["windows", reader] => windows(Some(Path::new(reader))),
        ["mac"] => mac::make(None),
        ["mac", reader] => mac::make(Some(Path::new(reader))),
        ["last-ecad", tag] => last_ecad(tag),
        ["package"] => package(None),
        ["package", reader] => package(Some(Path::new(reader))),
        _ => Err(HELP.into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("{e}"); ExitCode::FAILURE }
    }
}

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..") }
/// Runs a program in the root of the repository and gives what it says.
fn run(name: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(name).args(args).current_dir(root()).output().map_err(|e| format!("{name} could not be started: {e}"))?;
    if !o.status.success() { return Err(format!("{name} {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim())); }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}
fn git(args: &[&str]) -> Result<String, String> { run("git", args) }

/// The two repositories may name their contents by different sums (SHA-1 and SHA-256), so files are copied and no objects of git.
fn cad(what: &str) -> Result<(), String> {
    if !git(&["status", "--porcelain"])?.is_empty() { return Err("Something here is not committed yet".into()); }
    let io = |e: std::io::Error| e.to_string();
    let there = root().join("target/cad-from");
    if there.is_dir() { std::fs::remove_dir_all(&there).map_err(io)?; }
    std::fs::create_dir_all(&there).map_err(io)?;
    let at = there.to_string_lossy().into_owned();
    let from = |args: &[&str]| git(&[&["-C", &at], args].concat());
    from(&["init", "-q", "--object-format=sha1"])?;
    from(&["fetch", "-q", "--depth", "1", CAD, what])?;
    from(&["checkout", "-q", "FETCH_HEAD"])?;
    let commit = from(&["rev-parse", "HEAD"])?;
    let all = from(&["ls-files", "-z"])?;
    let kept: Vec<&str> = all.split('\0').filter(|f| !f.is_empty() && !LEFT_OUT.contains(&f.split('/').next().unwrap_or(f))).collect();
    // what git does not know, such as the kernel, stays where it is
    git(&["rm", "-r", "-q", "--ignore-unmatch", "cad"])?;
    for f in &kept {
        let to = root().join("cad").join(f);
        std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(io)?;
        std::fs::copy(there.join(f), &to).map_err(|e| format!("{f}: {e}"))?;
    }
    let list = there.join("files");
    std::fs::write(&list, kept.iter().map(|f| format!("cad/{f}\0")).collect::<String>()).map_err(io)?;
    git(&["--literal-pathspecs", "add", "-f", "--pathspec-file-nul", &format!("--pathspec-from-file={}", std::path::absolute(&list).map_err(io)?.display())])?;
    let tree = copied(&git(&["write-tree", "--prefix=cad/"])?)?;
    std::fs::remove_dir_all(&there).map_err(io)?;
    std::fs::write(root().join(NOTE), format!("{commit} {tree}\n")).map_err(|e| format!("{NOTE}: {e}"))?;
    git(&["add", NOTE])?;
    println!("cad/ is {commit} now. Next: cad/kernel/setup.sh, then `cargo tree --manifest-path cad/Cargo.toml`, which brings its Cargo.lock in step with ecad/, the tests, and a commit.");
    Ok(())
}

/// A tree of `cad/` without the one file that is ours.
fn copied(tree: &str) -> Result<String, String> {
    let lines = git(&["ls-tree", tree])?;
    let kept: String = lines.lines().filter(|l| l.rsplit('\t').next() != Some(LOCK)).map(|l| format!("{l}\n")).collect();
    let io = |e: std::io::Error| format!("git mktree: {e}");
    let mut make = Command::new("git").arg("mktree").current_dir(root()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(io)?;
    // dropped at once, or git waits for more
    make.stdin.take().ok_or("git mktree takes nothing")?.write_all(kept.as_bytes()).map_err(io)?;
    let done = make.wait_with_output().map_err(io)?;
    if !done.status.success() { return Err(format!("git mktree: {}", done.status)); }
    Ok(String::from_utf8_lossy(&done.stdout).trim().to_string())
}

/// The program with what belongs beside it: the one that opens Fusion 360 and SolidWorks, and all licences.
fn package(reader: Option<&Path>) -> Result<(), String> {
    notices::run(&root(), true)?;
    let root = root().canonicalize().map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    let build = |more: &[&str]| run("cargo", &[&["zigbuild", "--release", "--locked", "--target", &format!("{TARGET}.{GLIBC}")][..], more].concat());
    build(&["-p", "falkonda"])?;
    // compiling this one takes about 6 GB of memory, so it is not done at the same time
    if reader.is_none() { build(&["--manifest-path", "cad/Cargo.toml", "--target-dir", "target", "-p", "app-exchange", "--bin", "cad-exchange"])?; }
    let release = root.join("target").join(TARGET).join("release");
    let name = format!("falkonda-{}-linux", env!("CARGO_PKG_VERSION"));
    let to = root.join("dist").join(&name);
    if to.is_dir() { std::fs::remove_dir_all(&to).map_err(io)?; }
    std::fs::create_dir_all(&to).map_err(io)?;
    let reader = reader.map_or_else(|| release.join("cad-exchange"), Path::to_path_buf);
    for (from, file) in [(release.join("falkonda"), "Install Falkonda"), (reader, "cad-exchange")] {
        let file = to.join(file);
        std::fs::copy(from, &file).map_err(io)?;
        // the names of the functions stay: reports about mistakes need them
        run("strip", &["--strip-debug", &file.to_string_lossy()])?;
    }
    licences(&root, &to.join("licences"))?;
    // without the version, so that a link to the newest one stays right
    let packed = "dist/falkonda-linux.tar.xz";
    run("tar", &["-C", "dist", "--owner=0", "--group=0", "-cJf", packed, &name])?;
    println!("{packed}");
    Ok(())
}

/// The licences of everything, and where its source is.
fn licences(root: &Path, to: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(to.join("kernel/patches")).map_err(io)?;
    let cad = root.join("cad");
    std::fs::copy(root.join("NOTICES.txt"), to.join("NOTICES.txt")).map_err(io)?;
    for (from, file) in [("LICENSE", "LICENSE"), ("crates/app-exchange/LICENCE-cadmpeg.txt", "LICENCE-cadmpeg.txt"), ("crates/app/assets/fonts/LICENCE-ubuntu-fonts.txt", "LICENCE-ubuntu-fonts.txt"),
        ("renderer/LICENSE", "renderer-LICENSE"), ("renderer/NOTICE", "renderer-NOTICE"), ("renderer/LICENCES-OTHERS.md", "renderer-LICENCES-OTHERS.md"),
        (".kernel/LICENSE-LGPL-2.1.txt", "kernel/LICENSE-LGPL-2.1.txt"), (".kernel/OCCT_LGPL_EXCEPTION.txt", "kernel/OCCT_LGPL_EXCEPTION.txt"), (".kernel/NOTICE", "kernel/NOTICE")] {
        std::fs::copy(cad.join(from), to.join(file)).map_err(|e| format!("{from}: {e}"))?;
    }
    for f in std::fs::read_dir(cad.join("kernel/patches")).map_err(io)?.flatten() { std::fs::copy(f.path(), to.join("kernel/patches").join(f.file_name())).map_err(io)?; }
    std::fs::write(to.join("README"), format!("Falkonda is under the GPL, version 3 or later.\nIts source, with the scripts that build it: https://github.com/falkonda/falkonda, tag v{}. Cargo.lock there names the\nexact state of every other part, all of them public.\n\nNOTICES.txt names everybody whose work is in it, with their licences.\n\nThe kernel in it is OCCT-Rust, based on Open CASCADE Technology, with the changes in kernel/patches, under the LGPL 2.1\nwith the Open CASCADE exception 1.0.\n", env!("CARGO_PKG_VERSION"))).map_err(io)?;
    Ok(())
}

/// The installer for Windows: the window, the command `ecad` for terminals, and the program that opens Fusion 360 and SolidWorks.
fn windows(reader: Option<&Path>) -> Result<(), String> {
    notices::run(&root(), true)?;
    let root = std::path::absolute(root()).map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    let target = if cfg!(windows) { "x86_64-pc-windows-msvc" } else { "x86_64-pc-windows-gnu" };
    // else people would have to install a library of Microsoft first
    let build = |more: &[&str]| {
        let mut c = Command::new("cargo");
        c.args(["build", "--release", "--locked", "--target", target]).args(more).current_dir(&root).env("RUSTFLAGS", "-C target-feature=+crt-static");
        match c.status() { Ok(s) if s.success() => Ok(()), Ok(s) => Err(format!("cargo build: {s}")), Err(e) => Err(format!("cargo: {e}")) }
    };
    build(&["-p", "falkonda"])?;
    if reader.is_none() { build(&["--manifest-path", "cad/Cargo.toml", "--target-dir", "target", "-p", "app-exchange", "--bin", "cad-exchange"])?; }
    let release = root.join("target").join(target).join("release");
    let folder = root.join("dist/windows");
    if folder.is_dir() { std::fs::remove_dir_all(&folder).map_err(io)?; }
    std::fs::create_dir_all(folder.join("bin")).map_err(io)?;
    let reader = reader.map_or_else(|| release.join("cad-exchange.exe"), Path::to_path_buf);
    for (from, file) in [(release.join("falkonda.exe"), "Falkonda.exe"), (release.join("ecad.exe"), "bin/ecad.exe"), (reader, "cad-exchange.exe")] {
        std::fs::copy(&from, folder.join(file)).map_err(|e| format!("{}: {e}", from.display()))?;
        if !cfg!(windows) { run("x86_64-w64-mingw32-strip", &["--strip-debug", &folder.join(file).to_string_lossy()])?; }
    }
    licences(&root, &folder.join("licences"))?;
    // as long as the source is not public it comes along: whoever gets the program has a right to it
    if std::env::var_os("WITH_SOURCE").is_some() { run("git", &["archive", "--format=zip", "--prefix=falkonda/", "-o", "dist/windows/licences/source.zip", "HEAD"])?; }
    let inno = std::env::var_os("ISCC").map_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe"), PathBuf::from);
    let v = env!("CARGO_PKG_VERSION");
    // Inno Setup in Wine finds paths of Linux below Z:
    let place = |p: &Path| if cfg!(windows) { p.display().to_string() } else { format!("Z:{}", p.display()).replace('/', "\\") };
    let done = Command::new(inno).args(["/Q", &format!("/DVersion={v}"), &format!("/DBuild={v}"), &format!("/DFolder={}", place(&folder)), &format!("/O{}", place(&root.join("dist"))), &place(&root.join("crates/falkonda/windows/setup.iss"))]).status().map_err(|e| format!("Inno Setup: {e}"))?;
    if !done.success() { return Err(format!("Inno Setup: {done}")); }
    println!("dist/Falkonda-Setup.exe");
    Ok(())
}

/// The same files under the names that the app for circuit boards alone looks for. What they do there is in `install.rs` and `setup.iss`.
fn last_ecad(tag: &str) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let to = root().join("dist/last-ecad");
    if to.is_dir() { std::fs::remove_dir_all(&to).map_err(io)?; }
    std::fs::create_dir_all(&to).map_err(io)?;
    run("gh", &["release", "download", tag, "-R", "falkonda/falkonda", "-D", "dist/last-ecad"])?;
    // what GitHub built, and nothing that came there in another way
    let files = || -> Result<Vec<String>, String> {
        let mut l: Vec<String> = std::fs::read_dir(&to).map_err(io)?.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f != "SHA256SUMS").collect();
        l.sort();
        Ok(l)
    };
    for f in files()? { run("gh", &["attestation", "verify", &format!("dist/last-ecad/{f}"), "-R", "falkonda/falkonda"])?; }
    let _ = std::fs::remove_file(to.join("SHA256SUMS"));
    std::fs::rename(to.join("falkonda-linux.tar.xz"), to.join("ecad-linux.tar.xz")).map_err(|e| format!("falkonda-linux.tar.xz: {e}"))?;
    if !to.join("Falkonda-Setup.exe").is_file() { return Err(format!("{tag} has no Falkonda-Setup.exe")); }
    let files = files()?;
    let o = Command::new("sha256sum").args(&files).current_dir(&to).output().map_err(|e| format!("sha256sum: {e}"))?;
    if !o.status.success() { return Err("sha256sum failed".into()); }
    std::fs::write(to.join("SHA256SUMS"), o.stdout).map_err(io)?;
    println!("dist/last-ecad has {} and SHA256SUMS. Once the owner has agreed to this release:\n\ngh release create {tag} dist/last-ecad/* -R falkonda/falkonda-ecad --title 'Falkonda {}' --notes-file docs/last-ecad.md --draft\n\nTry the draft, then publish it as the newest one.", files.join(", "), tag.trim_start_matches('v'));
    Ok(())
}

fn check() -> Result<(), String> {
    let note = git(&["show", &format!("HEAD:{NOTE}")])?;
    let (commit, tree) = note.split_once(' ').ok_or(format!("{NOTE} wants a commit and its tree"))?;
    let is = copied("HEAD:cad")?;
    if is != tree { return Err(format!("cad/ is no exact copy of falkonda-cad {commit} any more. Make the change there and take it with `cargo xtask cad`.")); }
    // `[patch]` counts only in the root of a build. What is missing there comes from the net, without our repairs.
    let lock = std::fs::read_to_string(root().join("Cargo.lock")).map_err(|e| e.to_string())?;
    let bare: Vec<&str> = lock.split("[[package]]").filter(|p| p.contains("/OCCT-Rust?")).filter_map(|p| p.split('"').nth(1)).collect();
    if !bare.is_empty() { return Err(format!("The kernel comes without our repairs in {}. Copy the lines of [patch] from cad/Cargo.toml to Cargo.toml.", bare.join(", "))); }
    println!("cad/ is an exact copy of falkonda-cad {commit}, without {}, and with a Cargo.lock of its own", LEFT_OUT.join(", "));
    Ok(())
}
