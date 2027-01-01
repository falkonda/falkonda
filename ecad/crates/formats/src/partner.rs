//! Finds the board of a schematic and the schematic of a board where neither names the other, by what
//! both call their parts and nets.

use ecad_import::pair::Names;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// So many files are looked at.
const MOST: usize = 12;

/// A program that keeps the two apart.
struct Program {
    names: fn(&[u8]) -> Option<Names>,
    /// Whether a file that begins like this can be one of it. Many programs use the same endings.
    begins_well: fn(&[u8]) -> bool,
    /// The endings of schematics and of boards. The first tells the most.
    endings: [&'static [&'static str]; 2],
}

const PROGRAMS: &[Program] = &[
    Program {
        names: ecad_cadence::names,
        begins_well: |head| ecad_cadence::is_one(head) || head.starts_with(&[0xd0, 0xcf]),
        endings: [&["dsn"], &["brd"]],
    },
    Program {
        names: ecad_pads::names,
        begins_well: ecad_pads::is_one,
        endings: [&["txt", "asc", "sch"], &["asc", "txt", "pcb"]],
    },
    Program {
        names: ecad_diptrace::names,
        begins_well: ecad_diptrace::is_one,
        endings: [&["dch"], &["dip"]],
    },
    Program {
        names: ecad_cadstar::names,
        begins_well: ecad_cadstar::is_one,
        endings: [&["csa"], &["cpa"]],
    },
    Program {
        names: ecad_pcad::names,
        begins_well: ecad_pcad::is_one,
        endings: [&["sch"], &["pcb"]],
    },
    Program {
        names: ecad_geda::names,
        begins_well: ecad_geda::is_one,
        endings: [&["sch"], &["pcb"]],
    },
];

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    path.extension().is_some_and(|e| endings.iter().any(|o| e.eq_ignore_ascii_case(o)))
}

fn begins_well(path: &Path, program: &Program) -> bool {
    let mut head = Vec::new();
    let read = File::open(path).and_then(|f| f.take(64).read_to_end(&mut head));
    read.is_ok() && (program.begins_well)(&head)
}

fn own(data: &[u8]) -> Option<(&'static Program, Names)> {
    PROGRAMS.iter().find_map(|p| Some((p, (p.names)(data)?)))
}

fn inside(folder: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut all: Vec<PathBuf> = all.map(|f| f.path()).collect();
    all.sort();
    all
}

fn stem(path: &Path) -> Option<std::ffi::OsString> {
    path.file_stem().map(|n| n.to_ascii_lowercase())
}

/// The board of a schematic or the schematic of a board. It can be next to it, or in a folder
/// beside, above or below.
pub fn partner(path: &Path, data: &[u8]) -> Option<(PathBuf, Vec<u8>)> {
    let (program, own) = own(data)?;
    let endings = program.endings[!own.is_board() as usize];
    let path = dunce::canonicalize(path).ok()?;
    let mut all: Vec<PathBuf> = Vec::new();
    for folder in path.ancestors().skip(1).take(2) {
        let here = inside(folder);
        let below = here.iter().filter(|p| p.is_dir()).flat_map(|p| inside(p));
        let below: Vec<PathBuf> = below.filter(|p| has_ending(p, endings)).collect();
        for p in here.into_iter().filter(|p| has_ending(p, endings)).chain(below) {
            if p.is_file() && !all.contains(&p) {
                all.push(p);
            }
        }
    }
    all.retain(|p| *p != path && begins_well(p, program));
    let (named, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| stem(p) == stem(&path));
    let mut left = MOST;
    for (is_named, mut group) in [(true, named), (false, others)] {
        group.sort_by_key(|p| endings.iter().position(|e| has_ending(p, &[e])));
        let mut best: Option<(f64, PathBuf, Vec<u8>)> = None;
        for p in group {
            if left == 0 {
                break;
            }
            left -= 1;
            let Ok(other) = fs::read(&p) else { continue };
            let likeness = (program.names)(&other).and_then(|n| own.likeness(&n, is_named));
            if let Some(l) = likeness.filter(|l| best.as_ref().is_none_or(|b| *l > b.0)) {
                best = Some((l, p, other));
            }
        }
        if let Some((_, p, other)) = best {
            return Some((p, other));
        }
    }
    None
}

/// The same schematic or board saved in another way, such as a file of PADS and its export as
/// text: files of the same name next to it.
pub fn copies(path: &Path, data: &[u8]) -> Vec<PathBuf> {
    let Some((program, own)) = own(data) else { return Vec::new() };
    let endings = program.endings[own.is_board() as usize];
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut all = inside(folder);
    all.retain(|p| {
        stem(p) == stem(path)
            && p.file_name() != path.file_name()
            && has_ending(p, endings)
            && begins_well(p, program)
            && fs::read(p).ok().and_then(|d| (program.names)(&d)).is_some_and(|n| own.is_same(&n))
    });
    all
}
