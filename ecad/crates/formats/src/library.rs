//! Libraries of other programs.

use ecad_import::Report;
use ecad_sexpr::Doc;
use std::fs;
use std::path::Path;

/// The parts of a library, as files of ours.
#[derive(Clone, Debug, Default)]
pub struct Library {
    /// The program it comes from.
    pub source: String,
    /// Each symbol by its name, in a library of its own. Its field names the footprint without a
    /// library.
    pub symbols: Vec<(String, Doc)>,
    /// Footprints by their names. They name their 3D models without a folder.
    pub footprints: Vec<(String, Doc)>,
    /// The files of the 3D models.
    pub models: Vec<(String, Vec<u8>)>,
    /// What the user has to know.
    pub report: Report,
}

/// Reads a library of another program. `None` if it is not one that we know, so also for those of
/// KiCad. The name of the file is only for programs whose files do not say what they are. A design
/// of EasyEDA is a library too, because people can only save all their parts as one.
pub fn read_library(name: &str, bytes: &[u8]) -> Option<Library> {
    if is_piece(name, bytes) {
        return join(&[(name, bytes)], None).pop().map(|l| l.1);
    }
    let library = ecad_eagle::import_library(bytes)
        .or_else(|| ecad_easyeda::import_library(bytes))
        .or_else(|| ecad_cadence::import_library(name, bytes))
        .or_else(|| ecad_altium::import_library(bytes))
        .or_else(|| ecad_diptrace::import_library(bytes))
        .or_else(|| ecad_pcad::import_library(bytes))
        .or_else(|| ecad_ltspice::import_library(name, bytes))
        .or_else(|| ecad_sprint::import_library(name, bytes))
        .or_else(|| ecad_geda::import_library(name, bytes))?;
    Some(library.into())
}

/// Whether a file with an ending that many programs use, such as `.lib`, is a library that
/// [`read_library`] knows.
pub fn is_library(head: &[u8]) -> bool {
    ecad_diptrace::is_library(head)
}

impl From<ecad_import::Library> for Library {
    fn from(library: ecad_import::Library) -> Library {
        Library {
            symbols: library.symbol_docs(),
            footprints: library.footprint_docs(),
            source: library.source,
            models: library.models.into_files(),
            report: library.report,
        }
    }
}

/// Endings of files that can be a piece of a library, as [`is_piece`] tells: those of PADS, of which
/// some are used for programs in C too, and those of CADSTAR.
pub const PIECES: [&str; 13] =
    ["p", "d", "c", "l", "pt9", "pd9", "ld9", "ln9", "asc", "txt", "cpa", "csa", "lib"];

/// Whether a file is a piece of a library: PADS and CADSTAR keep footprints, symbols and what ties
/// them in files of their own.
pub fn is_piece(name: &str, bytes: &[u8]) -> bool {
    let ending = name.rsplit_once('.').map_or("", |n| n.1);
    PIECES.iter().any(|e| e.eq_ignore_ascii_case(ending))
        && (ecad_pads::library::is_one(name, bytes) || ecad_cadstar::library::is_one(name, bytes))
}

/// The program whose pieces of libraries have this ending. `.lib` says nothing by itself: old KiCad
/// and models for simulation have it too.
pub fn program_of(ending: &str) -> Option<&'static str> {
    match ending.to_ascii_lowercase().as_str() {
        "cpa" | "csa" | "lib" => Some(ecad_cadstar::PROGRAM),
        e if PIECES.contains(&e) => Some(ecad_pads::PROGRAM),
        _ => None,
    }
}

/// Makes libraries of such pieces, each with the path of its first file. Those of the same name in
/// a folder make up one, and use what they need from others in that folder. `only` is the path of
/// a file whose library is wanted alone.
pub fn join(pieces: &[(&str, &[u8])], only: Option<&str>) -> Vec<(String, Library)> {
    let mut all = ecad_pads::library::import(pieces, only);
    all.extend(ecad_cadstar::library::import(pieces, only));
    all.into_iter().map(|(path, library)| (path, library.into())).collect()
}

/// Makes one library of such pieces, whatever they are called.
pub fn join_as_one(pieces: &[(&str, &[u8])]) -> Option<Library> {
    let library = ecad_pads::library::import_as_one(pieces);
    library.or_else(|| ecad_cadstar::library::import_as_one(pieces)).map(Library::from)
}

/// Reads the library that a file is a piece of, with those next to it that it needs.
pub fn read_piece(path: &Path, bytes: &[u8]) -> Option<Library> {
    let name = path.to_string_lossy();
    type Test<'a> = &'a dyn Fn(&[(&str, &[u8])]) -> bool;
    let with = |others: &[(String, Vec<u8>)], use_it: Test<'_>| {
        let others = others.iter().map(|(name, data)| (name.as_str(), data.as_slice()));
        let all: Vec<_> = std::iter::once((&*name, bytes)).chain(others).collect();
        let done = use_it(&all).then(|| join(&all, Some(&name)));
        done.and_then(|mut d| d.pop()).map(|d| d.1)
    };
    let is_whole = |all: &[(&str, &[u8])]| match ecad_cadstar::library::is_one(&name, bytes) {
        true => ecad_cadstar::library::is_whole(all, &name),
        false => ecad_pads::library::is_whole(all, &name),
    };
    with(&siblings(path, false), &is_whole).or_else(|| with(&siblings(path, true), &|_| true))
}

/// The other pieces next to one. `all` also has those of other names.
fn siblings(path: &Path, all: bool) -> Vec<(String, Vec<u8>)> {
    /// More than that are no longer one place for the parts of a design.
    const MOST: u64 = 1 << 26;
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let files = fs::read_dir(folder).into_iter().flatten().filter_map(|f| Some(f.ok()?.path()));
    let mut files: Vec<_> = files
        .filter(|p| p.file_name() != path.file_name())
        .filter(|p| {
            let ending = p.extension().unwrap_or_default();
            PIECES.iter().any(|e| ending.eq_ignore_ascii_case(e))
        })
        .filter(|p| all || stem(p) == stem(path))
        .collect();
    // Those of the same name are the most important ones.
    files.sort_by_key(|p| (stem(p) != stem(path), p.clone()));
    let mut left = MOST;
    let mut out = Vec::new();
    for file in files {
        let size = fs::metadata(&file).map_or(0, |m| m.len());
        if size == 0 || size > left {
            continue;
        }
        let name = file.to_string_lossy().into_owned();
        if let Some(data) = fs::read(&file).ok().filter(|d| is_piece(&name, d)) {
            left -= size;
            out.push((name, data));
        }
    }
    out
}

/// Whether a zip is one file of another program, whose parts only make sense together.
pub fn is_archive(bytes: &[u8]) -> bool {
    ecad_easyeda::is_archive(bytes)
}
