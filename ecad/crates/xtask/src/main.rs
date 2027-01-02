//! Jobs that turn parts of KiCad's source into data files for this project.
//!
//!     cargo run -p xtask -- stroke-font ../kicad
//!     cargo run --release -p xtask --features pack -- pack ../kicad-symbols ../kicad-footprints
//!
//! The second one makes the libraries that are part of the program, from checkouts of
//! <https://gitlab.com/kicad/libraries/kicad-symbols> and `kicad-footprints`. The 3D models come
//! from `kicad-packages3D`:
//!
//!     cargo run --release -p xtask --features pack -- models ../kicad-packages3D
//!
//! The parts made from data sheets, with the example `library` of `ecad-datasheet`, are packed too:
//!
//!     cargo run --release -p xtask --features pack -- sheets FOLDER
//!
//! Those that follow from standards (`ecad-standard`) take the place of KiCad's with the same names.
//! `pack` leaves those of KiCad out, so run it too when there are new ones. With a folder, their files are written there as well:
//!
//!     cargo run --release -p xtask --features pack -- standard [FOLDER]
//!
//! And one makes the downloads for Linux, the window and the command alone, which runs with glibc 2.28 (2018) and newer. It needs
//! `zig` and `cargo-zigbuild`, which link against that old version:
//!
//!     cargo run -p xtask -- linux-download
//!     cargo run -p xtask -- linux-headless          the command alone
//!
//! Those for Windows are made on Windows, with Inno Setup 6. The whole Falkonda, one folder up, takes the second:
//!
//!     cargo run -p xtask -- windows-download
//!     cargo run -p xtask -- windows-headless        the command alone
//!
//! The icon is drawn from the one for Linux:
//!
//!     cargo run -p xtask --features icon -- icon
//!
//! The notices of others, which the downloads need, see `notices.rs`:
//!
//!     cargo run -p xtask -- notices
//!
//! The pictures and films of the user guide, see `pictures.rs`:
//!
//!     cargo run -p xtask --features pictures -- pictures BOARDS [NAME...]
//!
//! A release is signed before it is published, see `sign.rs`:
//!
//!     cargo run -p xtask -- sign v0.3.0 KEY
//!
//! The website with the user guide needs `zola` and `pagefind`, see `site.rs`:
//!
//!     cargo run -p xtask -- site

use std::error::Error;
use std::path::Path;
use std::process::Command;

mod notices;
#[cfg(feature = "pictures")]
mod moving;
mod pictures;
mod sign;
mod site;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["stroke-font", kicad] => stroke_font(Path::new(kicad)),
        ["pack", symbols, footprints] => {
            pack(Path::new(symbols), Path::new(footprints), "parts.pack")
        }
        ["sheets", folder] => {
            let folder = Path::new(folder);
            pack(&folder.join("symbols"), &folder.join("footprints"), "sheets.pack")
        }
        ["standard", to @ ..] => standard(to.first().map(Path::new)),
        ["models", folder] => models(Path::new(folder), false),
        ["own-models", folder] => models(Path::new(folder), true),
        ["own-pads"] => own_pads(),
        ["linux-download"] => linux_download(true),
        ["linux-headless"] => linux_download(false),
        ["windows-download"] => windows_download(true),
        ["windows-headless"] => windows_download(false),
        ["icon"] => icon(),
        ["notices"] => notices::run(&root(), false),
        ["notices", "--check"] => notices::run(&root(), true),
        ["pictures", rest @ ..] => pictures::make(&root(), rest).map_err(|e| e as Box<dyn Error>),
        ["sign", rest @ ..] => sign::run(&root(), rest).map_err(|e| e as Box<dyn Error>),
        ["site", rest @ ..] => {
            site::build(&dunce::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))?, rest)
        }
        _ => Err("usage: xtask stroke-font KICAD_SOURCE | pack SYMBOLS FOOTPRINTS | sheets FOLDER | standard [FOLDER] | \
            models MODELS | own-models MODELS | own-pads | linux-download | linux-headless | windows-download | windows-headless | icon | notices [--check] | sign TAG KEY... | site"
            .into()),
    }
}

/// Packs the command alone, and if asked the `window` too, with a name that makes it install itself on a double click.
fn linux_download(window: bool) -> Result<(), Box<dyn Error>> {
    const TARGET: &str = "x86_64-unknown-linux-gnu";
    let root = dunce::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))?;
    notices::run(&root, true)?;
    let build = last_change(&root)?;
    // One after the other: together, the command would get the graphics code of the window.
    for &package in if window { &["ecad-app", "ecad-cli"][..] } else { &["ecad-cli"] } {
        run(Command::new("cargo")
            .args(["zigbuild", "--profile", "download", "-p", package])
            .args(["--target", &format!("{TARGET}.2.28")])
            .env("ECAD_BUILD", &build)
            .current_dir(&root))?;
    }

    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), |d| root.join(d));
    let (out, programs) = (target.join("linux-download"), target.join(TARGET).join("download"));
    if window {
        let files = [(programs.join("ecad-app"), "Install Falkonda"), (root.join("crates/app/linux/Read me.txt"), "Read me.txt")];
        wrap(&root, &out, "Falkonda", &files, "ecad-linux.tar.xz")?;
    }
    let command = [(programs.join("ecad"), "ecad"), (root.join("crates/cli/Read me.txt"), "Read me.txt")];
    wrap(&root, &out, "ecad", &command, "ecad-headless-linux.tar.xz")
}

/// Puts files, the licence and the notices into a folder, and that into one file for people to download.
fn wrap(
    root: &Path,
    out: &Path,
    folder: &str,
    files: &[(std::path::PathBuf, &str)],
    name: &str,
) -> Result<(), Box<dyn Error>> {
    let inside = out.join(folder);
    let _ = std::fs::remove_dir_all(&inside);
    std::fs::create_dir_all(&inside)?;
    for (from, to) in files {
        std::fs::copy(from, inside.join(to)).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    for text in ["LICENSE", "NOTICES.txt"] {
        std::fs::copy(root.join(text), inside.join(text))?;
    }
    let file = out.join(name);
    let _ = std::fs::remove_file(&file);
    if name.ends_with(".zip") {
        // The one of Windows writes zip files, which the one that comes with Git does not.
        run(Command::new(r"C:\Windows\System32\tar.exe").arg("-acf").arg(&file).arg(folder).current_dir(out))?;
    } else {
        run(Command::new("tar")
            .args(["--owner=0", "--group=0", "-cJf"])
            .arg(&file)
            .arg(folder)
            .env("XZ_OPT", "-9e")
            .current_dir(out))?;
    }
    println!("{} ({} MB)", file.display(), std::fs::metadata(&file)?.len() / 1_000_000);
    Ok(())
}

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The date and commit, which people see as the version.
fn last_change(root: &Path) -> Result<String, Box<dyn Error>> {
    let git = Command::new("git")
        .args(["log", "-1", "--format=%cs %h"])
        .current_dir(root)
        .output()?;
    Ok(String::from_utf8(git.stdout)?.trim().to_owned())
}

/// Packs the command alone into a file, and if asked the `window` and the command into an installer.
fn windows_download(window: bool) -> Result<(), Box<dyn Error>> {
    const TARGET: &str = "x86_64-pc-windows-msvc";
    let root = std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))?;
    notices::run(&root, true)?;
    let build = last_change(&root)?;
    // One after the other, as for Linux.
    for &package in if window { &["ecad-app", "ecad-cli"][..] } else { &["ecad-cli"] } {
        run(Command::new("cargo")
            .args(["build", "--profile", "download", "-p", package])
            .args(["--target", TARGET])
            // Without this, people would have to install a library of Microsoft first.
            .env("RUSTFLAGS", "-C target-feature=+crt-static")
            .env("ECAD_BUILD", &build)
            .current_dir(&root))?;
    }

    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), |d| root.join(d));
    let out = target.join("windows-download");
    if window {
        setup(&root, &out, &build, &target.join(TARGET).join("download"))?;
    }
    let command = [(target.join(TARGET).join("download/ecad.exe"), "ecad.exe"), (root.join("crates/cli/Read me.txt"), "Read me.txt")];
    wrap(&root, &out, "ecad", &command, "ecad-headless-windows.zip")
}

/// The installer for the window and the command in `programs`.
fn setup(root: &Path, out: &Path, build: &str, programs: &Path) -> Result<(), Box<dyn Error>> {
    let inno = std::env::var_os("ISCC").map_or_else(
        || Path::new(r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe").to_owned(),
        Into::into,
    );
    run(Command::new(inno)
        .arg("/Q")
        .arg(format!("/DBuild={build}"))
        .arg(format!("/DVersion={}", env!("CARGO_PKG_VERSION")))
        .arg(format!("/DPrograms={}", programs.display()))
        .arg(format!("/O{}", out.display()))
        .arg(root.join("crates/app/windows/setup.iss")))?;
    let file = out.join("Falkonda-Setup.exe");
    println!("{} ({} MB)", file.display(), std::fs::metadata(&file)?.len() / 1_000_000);
    Ok(())
}

#[cfg(not(feature = "icon"))]
fn icon() -> Result<(), Box<dyn Error>> {
    Err("this needs `--features icon`".into())
}

/// Draws the icon in the sizes that Windows and a Mac show, and puts them into one file for each.
#[cfg(feature = "icon")]
fn icon() -> Result<(), Box<dyn Error>> {
    use resvg::{tiny_skia, usvg};
    const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app");
    let text = std::fs::read_to_string(app.join("linux/ecad-app.svg"))?;
    let drawing = usvg::Tree::from_str(&text, &usvg::Options::default(), &usvg::Resolvers::default())?;
    let mut pictures = Vec::new();
    for size in SIZES {
        let mut picture = tiny_skia::Pixmap::new(size, size).ok_or("no room for a picture")?;
        let scale = size as f32 / drawing.size().width();
        let scale = tiny_skia::Transform::from_scale(scale, scale);
        resvg::render(&drawing, scale, &mut picture.as_mut());
        pictures.push(picture.encode_png()?);
    }
    // A head, a line of 16 bytes for each picture, then the pictures.
    let mut file: Vec<u8> = [0, 1, SIZES.len() as u16].map(u16::to_le_bytes).concat();
    let mut at = file.len() + 16 * SIZES.len();
    for (size, picture) in SIZES.iter().zip(&pictures) {
        // 256 is written as 0.
        file.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend((at as u32).to_le_bytes());
        at += picture.len();
    }
    file.extend(pictures.concat());
    std::fs::write(app.join("windows/falkonda.ico"), file)?;
    std::fs::create_dir_all(app.join("mac"))?;
    std::fs::write(app.join("mac/falkonda.icns"), mac_icon(&drawing)?)?;
    Ok(())
}

/// The same for a Mac, where each picture has a name of four letters for its size. Icons there leave more room around them.
#[cfg(feature = "icon")]
fn mac_icon(drawing: &resvg::usvg::Tree) -> Result<Vec<u8>, Box<dyn Error>> {
    use resvg::tiny_skia;
    const SIZES: [(&[u8; 4], u32); 8] = [
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic07", 128),
        (b"ic13", 256),
        (b"ic08", 256),
        (b"ic14", 512),
        (b"ic09", 512),
        (b"ic10", 1024),
    ];
    /// The square is 824 of 1024 wide there, and 232 of 256 in the drawing.
    const SMALLER: f32 = 824.0 / 1024.0 / (232.0 / 256.0);
    let mut inside = Vec::new();
    for (name, size) in SIZES {
        let mut picture = tiny_skia::Pixmap::new(size, size).ok_or("no room for a picture")?;
        let scale = size as f32 * SMALLER / drawing.size().width();
        let edge = size as f32 * (1.0 - SMALLER) / 2.0;
        let place = tiny_skia::Transform::from_scale(scale, scale).post_translate(edge, edge);
        resvg::render(drawing, place, &mut picture.as_mut());
        let picture = picture.encode_png()?;
        inside.extend(name);
        inside.extend((picture.len() as u32 + 8).to_be_bytes());
        inside.extend(picture);
    }
    Ok([&b"icns"[..], &(inside.len() as u32 + 8).to_be_bytes(), &inside].concat())
}

fn run(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let end = command.status().map_err(|e| format!("{command:?}: {e}"))?;
    if end.success() { Ok(()) } else { Err(format!("{command:?}: {end}").into()) }
}

/// Writes one line per glyph, starting at the space character, in the Hershey-like code of the
/// original: two letters per point, relative to 'R'.
fn stroke_font(kicad: &Path) -> Result<(), Box<dyn Error>> {
    let source = std::fs::read_to_string(kicad.join("common/newstroke_font.cpp"))?;
    let table = source.split_once("newstroke_font[] =").ok_or("glyph table not found")?.1;
    let mut out = String::new();
    let mut count = 0;
    for line in table.lines() {
        let line = line.trim();
        if line.starts_with("};") {
            break;
        }
        let Some(rest) = line.strip_prefix('"') else { continue };
        let mut chars = rest.chars();
        loop {
            match chars.next().ok_or_else(|| format!("unterminated glyph: {line}"))? {
                '"' => break,
                '\\' => out.push(chars.next().ok_or("dangling escape")?),
                c => out.push(c),
            }
        }
        out.push('\n');
        count += 1;
    }
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join("../text/data/newstroke.txt");
    std::fs::write(&to, out)?;
    println!("{count} glyphs written to {}", to.display());
    Ok(())
}

#[cfg(not(feature = "pack"))]
fn pack(_: &Path, _: &Path, _: &str) -> Result<(), Box<dyn Error>> {
    Err("this needs `--features pack`".into())
}

/// Packs libraries, KiCad's or those made from data sheets. Every part is taken out again and compared.
#[cfg(feature = "pack")]
fn pack(symbols: &Path, footprints: &Path, name: &str) -> Result<(), Box<dyn Error>> {
    use ecad_library::pack::{Pack, Packer, files, without_ids};
    use ecad_library::{Libraries, Places};
    use ecad_sexpr::Doc;
    use rayon::prelude::*;
    use std::collections::HashMap;

    let (symbols, footprints) = (&std::path::absolute(symbols)?, &std::path::absolute(footprints)?);
    let variables = [("KICAD10_SYMBOL_DIR", symbols), ("KICAD10_FOOTPRINT_DIR", footprints)];
    let variables = variables.map(|(name, path)| (name.to_owned(), path.display().to_string()));
    // Their own tables have the names and descriptions.
    let tables = |folder: &Path| {
        Libraries::with(&Places {
            project: folder.to_owned(),
            variables: HashMap::from(variables.clone()),
            ..Places::default()
        })
    };
    let mut packer = Packer::default();
    let mut sources = Vec::new();
    let ours = ecad_standard::symbols();
    for library in tables(symbols).symbols {
        let folder = library.path.as_ref().ok_or("a library without a folder")?;
        // Ours take the place of a whole library. Three of KiCad's have none of ours: see `part-symbols.md`.
        if ours.iter().any(|l| l.name == library.name) {
            continue;
        }
        let files = files(folder, "kicad_sym")?;
        packer.add_symbols(&library.name, &library.description, &files)?;
        sources.push(library);
    }
    let mut libraries = Vec::new();
    let ours = ecad_standard::libraries();
    for library in tables(footprints).footprints {
        let folder = library.path.as_ref().ok_or("a library without a folder")?;
        let mut files = files(folder, "kicad_mod")?;
        // What we have ourselves is in `standard.pack`.
        if let Some(ours) = ours.iter().find(|l| l.name == library.name) {
            let is_ours = |p: &Path| ours.footprints.iter().any(|(n, _)| p.file_stem().is_some_and(|s| s == &**n));
            files.retain(|p| !is_ours(p));
            if files.is_empty() {
                continue;
            }
        }
        packer.add_footprints(&library.name, &library.description, &files)?;
        libraries.push(library);
    }
    let bytes = packer.write(compress);

    let pack = Pack::open(bytes.clone().leak())?;
    let count = |l: &[ecad_library::pack::PackedLibrary]| l.iter().map(|l| l.parts.len()).sum();
    let counts: [usize; 2] = [count(&pack.symbols), count(&pack.footprints)];
    pack.symbols.par_iter().zip(&sources).try_for_each(|(packed, source)| {
        let source = source.read_symbols().map_err(|e| e.to_string())?;
        for (part, text) in packed.parts.iter().zip(pack.texts(packed).map_err(|e| e.to_string())?)
        {
            let doc = Doc::parse(text).map_err(|e| e.to_string())?;
            let same = source.is_same(&part.name, &doc);
            if !same {
                return Err(format!("{}:{} is not the same", packed.name, part.name));
            }
        }
        Ok(())
    })?;
    pack.footprints.par_iter().zip(&libraries).try_for_each(|(packed, source)| {
        let folder = source.path.as_deref().unwrap_or(Path::new(""));
        for (part, text) in packed.parts.iter().zip(pack.texts(packed).map_err(|e| e.to_string())?)
        {
            let file = std::fs::read_to_string(folder.join(format!("{}.kicad_mod", part.name)));
            let read = |t: String| Doc::parse(t).map_err(|e| e.to_string());
            let file = without_ids(&file.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            if !read(file)?.same_tokens(&read(text)?) {
                return Err(format!("{}:{} is not the same", packed.name, part.name));
            }
        }
        Ok(())
    })?;
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/data").join(name);
    std::fs::write(&to, &bytes)?;
    println!("{} symbols, {} footprints, {} bytes", counts[0], counts[1], bytes.len());
    Ok(())
}

#[cfg(not(feature = "pack"))]
fn standard(_: Option<&Path>) -> Result<(), Box<dyn Error>> {
    Err("this needs `--features pack`".into())
}

/// Packs the footprints and symbols that need no data sheet.
#[cfg(feature = "pack")]
fn standard(folder: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let mut packer = ecad_library::pack::Packer::default();
    let mut count = 0;
    let mut symbols = 0;
    for library in ecad_standard::symbols() {
        symbols += library.symbols.len();
        let mut open = ecad_library::SymbolLibrary::open(library.name, &[])?;
        for (name, text) in library.symbols {
            let to = Path::new(library.name).with_extension("kicad_symdir").join(format!("{name}.kicad_sym"));
            if let Some(folder) = folder {
                let to = folder.join(&to);
                std::fs::create_dir_all(to.parent().unwrap_or(folder))?;
                std::fs::write(to, &text)?;
            }
            open.add_text(&to, text)?;
        }
        packer.add_symbol_library(library.name, library.description, &open)?;
    }
    for library in ecad_standard::libraries() {
        count += library.footprints.len();
        if let Some(folder) = folder {
            let to = folder.join(format!("{}.pretty", library.name));
            std::fs::create_dir_all(&to)?;
            for (name, text) in &library.footprints {
                std::fs::write(to.join(format!("{name}.kicad_mod")), text)?;
            }
        }
        packer.add_footprint_texts(library.name, library.description, library.footprints.into_iter().map(Ok))?;
    }
    let bytes = packer.write(compress);
    std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/data/standard.pack"), &bytes)?;
    println!("{count} footprints, {symbols} symbols, {} bytes", bytes.len());
    Ok(())
}

#[cfg(feature = "pack")]
fn compress(piece: &[u8]) -> Vec<u8> {
    let compress = || {
        let mut c = zstd::bulk::Compressor::new(22)?;
        c.window_log(22)?;
        c.compress(piece)
    };
    compress().expect("memory is enough")
}

#[cfg(not(feature = "pack"))]
fn models(_: &Path, _: bool) -> Result<(), Box<dyn Error>> {
    Err("this needs `--features pack`".into())
}

/// Packs KiCad's 3D models, or `own` ones, which the tool `bodies` of falkonda/parts wrote. Every one is taken out again and compared.
#[cfg(feature = "pack")]
fn models(folder: &Path, own: bool) -> Result<(), Box<dyn Error>> {
    use ecad_library::pack::files;
    use ecad_models::{Models, Packer};
    use rayon::prelude::*;

    let mut all = Vec::new();
    for library in files(folder, "3dshapes")? {
        let name = library.file_name().unwrap_or_default().to_string_lossy().into_owned();
        for file in files(&library, "step")? {
            let own = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            all.push((format!("{name}/{own}"), file));
        }
    }
    let mut read = read_models(&all, own);
    let mut packer = Packer::default();
    let mut taken = Vec::new();
    for (i, (name, _)) in all.iter().enumerate() {
        match read.remove(&i).unwrap_or_else(|| Err("takes too long to read".into())) {
            Ok((solid, ready)) => {
                packer.add(ready);
                taken.push(solid);
            }
            Err(why) => println!("left out: {name}: {why}"),
        }
    }
    let bytes = packer.write(compress);
    let pack = Models::open(bytes.clone().leak())?;
    let names: Vec<&str> = pack.names().collect();
    taken.par_iter().enumerate().try_for_each(|(i, was)| {
        let now = pack.read(i).map_err(|e| e.to_string())?;
        same(&now, was).map_err(|e| format!("{}: {e}", names[i]))
    })?;
    let triangles: usize = taken.iter().map(|s| s.triangle_count()).sum();
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join(if own { "../models/data/own.pack" } else { "../models/data/models.pack" });
    std::fs::write(&to, &bytes)?;
    println!("{} models, {triangles} triangles, {} bytes", names.len(), bytes.len());
    Ok(())
}

#[cfg(not(feature = "pack"))]
fn own_pads() -> Result<(), Box<dyn Error>> {
    Err("this needs `--features pack`".into())
}

/// Packs the pads that our 3D models stand on, so that a model is also found for a footprint with another name.
#[cfg(feature = "pack")]
fn own_pads() -> Result<(), Box<dyn Error>> {
    let mut all = std::collections::BTreeMap::new();
    for library in ecad_standard::libraries() {
        for (name, text) in library.footprints {
            all.insert(format!("{}.3dshapes/{name}", library.name), text);
        }
    }
    let mut bytes = Vec::new();
    for name in ecad_models::own().names() {
        // Some are only there with larger pads, such as `NAME_HandSoldering`.
        let Some((_, text)) = all.range(name.to_owned()..).next().filter(|(n, _)| n.starts_with(name)) else {
            println!("no footprint: {name}");
            bytes.extend(ecad_space::written(None));
            continue;
        };
        let board = ecad_board::Board::parse(format!("(kicad_pcb (version 20260101) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) {text})"))?;
        bytes.extend(ecad_space::written(board.footprints.first()));
    }
    let packed = compress(&bytes);
    std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("../space/data/pads.pack"), &packed)?;
    println!("{} models, {} bytes", ecad_models::own().names().len(), packed.len());
    Ok(())
}

#[cfg(feature = "pack")]
type Model = Result<(ecad_solid::Solid, ecad_models::Ready), String>;

/// Reads these models, by their numbers. Some keep the kernel busy for ever, and are not there.
#[cfg(feature = "pack")]
fn read_models(all: &[(String, std::path::PathBuf)], own: bool) -> std::collections::HashMap<usize, Model> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};

    // Ours are looked at from close by.
    let fineness = if own { ecad_solid::Fineness { distance: 0.005, angle: 0.5 } } else { Default::default() };
    let read = move |name: &str, file: &Path| -> Model {
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        let mut solid = ecad_solid::read("model.step", &bytes, fineness).map_err(|e| e.to_string())?;
        // Hundreds of equal leads, or a coil with many turns: nobody sees all of them from close by.
        // And the larger a part, the farther away one stands to see it.
        let size = solid.bounds().map_or(0.0, |[a, b]| (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f32>().sqrt());
        let (many, large) = (solid.triangle_count() > 50_000, size > 8.0);
        if own && (many || large) {
            let coarse = ecad_solid::Fineness { distance: (size as f64 * 0.0007).clamp(0.005, 0.02), angle: if many { 0.8 } else { 0.5 } };
            solid = ecad_solid::read("model.step", &bytes, coarse).map_err(|e| e.to_string())?;
        }
        for w in std::mem::take(&mut solid.warnings) {
            // A small hole is better than no model.
            let numbers = w.split_once(" surfaces").and_then(|(n, _)| n.split_once(" of "));
            let numbers = numbers.and_then(|(n, of)| Some((n.parse().ok()?, of.parse().ok()?)));
            let is_small = numbers.is_some_and(|(n, of): (f64, f64)| n / of < 0.02);
            println!("{name}: {w}");
            if !is_small {
                return Err("too much is missing".into());
            }
        }
        let ready = ecad_models::Ready::new(name, &solid);
        Ok((solid, ready))
    };
    let all: Arc<Vec<_>> = Arc::new(all.to_vec());
    let next = Arc::new(AtomicUsize::new(0));
    let (sender, done) = mpsc::channel();
    let start = || {
        let (all, next, sender) = (all.clone(), next.clone(), sender.clone());
        std::thread::spawn(move || {
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((name, file)) = all.get(i) else { return };
                if sender.send((i, read(name, file))).is_err() {
                    return;
                }
            }
        });
    };
    (0..std::thread::available_parallelism().map_or(4, |n| n.get())).for_each(|_| start());
    let mut out = std::collections::HashMap::new();
    let mut quiet = 0;
    while out.len() < all.len() && quiet < 20 {
        match done.recv_timeout(std::time::Duration::from_secs(12)) {
            Ok((i, model)) => {
                out.insert(i, model);
                quiet = 0;
            }
            // All are busy with slow ones, so another goes on with the rest.
            Err(_) => {
                quiet += 1;
                if next.load(Ordering::Relaxed) < all.len() {
                    start();
                }
            }
        }
    }
    out
}

/// Whether each triangle has one of the same material at the same place, facing the same way.
#[cfg(feature = "pack")]
fn same(now: &ecad_solid::Solid, was: &ecad_solid::Solid) -> Result<(), String> {
    use std::collections::HashMap;
    const NEAR: f64 = ecad_models::EXACT;
    type Corners = [[f64; 3]; 3];
    for (from, to) in [(now, was), (was, now)] {
        for piece in &from.pieces {
            let corners = |p: &ecad_solid::Piece, t: &[u32; 3]| -> Corners {
                t.map(|i| p.points[i as usize].map(|c| c as f64))
            };
            let middle = |c: &Corners| -> [f64; 3] {
                std::array::from_fn(|i| (c[0][i] + c[1][i] + c[2][i]) / 3.0)
            };
            let cell = |m: [f64; 3], by: [f64; 3]| -> [i64; 3] {
                std::array::from_fn(|i| ((m[i] + by[i]) / (4.0 * NEAR)).floor() as i64)
            };
            let mut there: HashMap<[i64; 3], Vec<Corners>> = HashMap::new();
            for other in to.pieces.iter().filter(|o| o.material == piece.material) {
                for c in other.triangles.iter().map(|t| corners(other, t)) {
                    there.entry(cell(middle(&c), [0.0; 3])).or_default().push(c);
                }
            }
            for t in &piece.triangles {
                let own = corners(piece, t);
                let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < NEAR);
                // Those without an area are left out.
                if near(own[0], own[1]) || near(own[1], own[2]) || near(own[2], own[0]) {
                    continue;
                }
                let mut found = false;
                for corner in 0..8 {
                    let by =
                        std::array::from_fn(|i| if corner >> i & 1 == 1 { NEAR } else { -NEAR });
                    let all = there.get(&cell(middle(&own), by));
                    let turned =
                        |c: &Corners| (0..3).any(|q| (0..3).all(|i| near(own[i], c[(i + q) % 3])));
                    found |= all.is_some_and(|all| all.iter().any(turned));
                }
                if !found {
                    return Err(format!("a triangle at {:?} is not the same", middle(&own)));
                }
            }
        }
    }
    Ok(())
}
