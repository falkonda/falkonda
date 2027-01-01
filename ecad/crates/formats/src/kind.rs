//! Tells what a file is without turning it into anything.

use ecad_say::word;
use crate::library::PIECES;
use crate::partner::{copies, partner};
use crate::{find, is_library, is_piece, orcad, read_library, title, twin};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// What a file is good for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    Design(Files),
    /// A library of parts, which [`read_library`] can read.
    Library,
    /// A schematic or board that opens as it is.
    Own,
    /// A file of a program that we cannot read, by the name of the program.
    Other(&'static str),
    /// A file for a factory, such as a Gerber file. All in a folder are one board.
    Factory(ecad_gerber::open::Kind),
}

/// Endings of large or common files that no factory gets, so that they are not even opened.
const NEVER: &[&str] = &[
    "step", "stp", "wrl", "stl", "pdf", "png", "jpg", "jpeg", "gif", "svg", "bmp", "exe", "dll", "so", "o", "a",
    "rlib", "json", "html", "js", "ts", "rs", "cpp", "h", "hpp", "py", "docx", "xlsx", "pptx", "mp3", "mp4", "mov",
    "avi", "mkv", "iso", "kicad_sym", "kicad_mod", "kicad_pro",
];

/// Which files belong to a design besides the one that was asked for.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Files {
    /// They come along when it is imported.
    pub with: Vec<PathBuf>,
    /// Lower for those that can be expected to bring others along: projects, then boards.
    pub order: u8,
}

/// The endings of parts libraries.
const LIBRARIES: &[&str] =
    &["schlib", "pcblib", "intlib", "lbr", "olb", "elibz", "elibz2", "esym", "efoo", "dra", "eli", "lia", "asy", "lmk"];

/// Endings that only one program has, or that say something else in the files we know.
const OTHERS: &[(&str, &str)] = &[
    ("brd", "Allegro"),
    ("mcm", "Allegro"),
    ("max", "OrCAD Layout"),
    ("ddb", "Protel 99"),
    ("t3001", "TARGET 3001!"),
    ("lay", "Sprint-Layout"),
    ("lay6", "Sprint-Layout"),
    ("lmk", "Sprint-Layout"),
    ("fzz", "Fritzing"),
    ("pdsprj", "Proteus"),
    ("pdsbak", "Proteus"),
    ("ewprj", "Ultiboard"),
    ("ms14", "Multisim"),
    ("lht", "pcb-rnd"),
];

/// What is known by how a file begins, for endings that many programs use.
const STARTS: &[(&[u8], &str)] = &[
    (b"!PADS-", "PADS"),
    (b"*PADS", "PADS"),
    (b"\0\xfe", "PADS"),
    (b"v 19", "gEDA"),
    (b"v 20", "gEDA"),
    (b"PCB FILE", "Protel Autotrax"),
];

const HEAD: u64 = 1 << 16;

/// Looks at a file. `None` if it has nothing to do with boards, as far as we know.
pub fn kind(path: &Path) -> io::Result<Option<Kind>> {
    let by_program = of_a_program(path)?;
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if by_program.is_some() || NEVER.contains(&ending.as_str()) {
        return Ok(by_program);
    }
    Ok(ecad_gerber::open::kind(path)?.map(Kind::Factory))
}

/// A board or a schematic of gEDA, with its other half and the pages that belong to it.
fn geda(path: &Path, order: u8) -> io::Result<Kind> {
    let data = fs::read(path)?;
    let mut with = Vec::new();
    if !ecad_geda::pcb::is_board(&data) {
        with = ecad_geda::sch::others(&title(path), &data, path);
    }
    if let Some((other, data)) = partner(path, &data) {
        // A board brings the pages of its schematic along.
        if with.is_empty() && !ecad_geda::pcb::is_board(&data) {
            with = ecad_geda::sch::others(&title(&other), &data, &other);
        }
        with.push(other);
    }
    Ok(Kind::Design(Files { with, order }))
}

fn of_a_program(path: &Path) -> io::Result<Option<Kind>> {
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let head = || {
        let mut head = Vec::new();
        File::open(path)?.take(HEAD).read_to_end(&mut head)?;
        io::Result::Ok(head)
    };
    let folder = path.parent().unwrap_or(Path::new(""));
    let kind = match ending.as_str() {
        "prjpcb" | "schdoc" | "pcbdoc" | "cmpcbdoc" | "cspcbdoc" | "swpcbdoc" => {
            let look = ecad_altium::look(&fs::read(path)?);
            let order = look.as_ref().map_or(0, |(kind, _)| *kind as u8);
            let with = look.into_iter().flat_map(|(_, files)| files);
            let with = with.filter_map(|f| find(folder, &f)).collect();
            Kind::Design(Files { with, order })
        }
        "sch" | "brd" => {
            let head = head()?;
            let is_board = ending == "brd";
            if ecad_cadence::is_one(&head) {
                let with = partner(path, &fs::read(path)?).map(|p| p.0);
                Kind::Design(Files { with: with.into_iter().collect(), order: 2 })
            } else if ecad_pads::is_one(&head) {
                pads(path, &fs::read(path)?)
            } else if ecad_pcad::is_one(&head) {
                pcad(path, 2)?
            } else if ecad_eagle::is_one(&head) {
                let twin = path.with_extension("sch");
                let twin = twin.file_name().filter(|_| is_board).unwrap_or_default();
                let with = find(folder, &twin.to_string_lossy()).into_iter().collect();
                Kind::Design(Files { with, order: if is_board { 1 } else { 2 } })
            } else if ecad_geda::is_one(&head) {
                geda(path, 2)?
            } else if head.starts_with(b"EESchema") || head.starts_with(b"PCBNEW") {
                Kind::Own
            } else {
                Kind::Other(other(&ending, &head).unwrap_or(word!("another program")))
            }
        }
        "kicad_sch" | "kicad_pcb" => Kind::Own,
        "dip" | "dch" if ecad_diptrace::is_one(&head()?) => {
            let with = partner(path, &fs::read(path)?).map(|p| p.0);
            Kind::Design(Files { with: with.into_iter().collect(), order: if ending == "dip" { 1 } else { 2 } })
        }
        "lib" => {
            let head = head()?;
            if !is_library(&head) && !is_piece(&path.to_string_lossy(), &head) {
                return Ok(None);
            }
            Kind::Library
        }
        "cpa" | "csa" => {
            let data = fs::read(path)?;
            if is_piece(&path.to_string_lossy(), &data) {
                Kind::Library
            } else if ecad_cadstar::is_one(&data) {
                let with = partner(path, &data).map(|p| p.0);
                Kind::Design(Files { with: with.into_iter().collect(), order: if ending == "cpa" { 1 } else { 2 } })
            } else {
                Kind::Other(word!("another program"))
            }
        }
        "asc" if ecad_ltspice::is_one(&head()?) => {
            let files = |other: &str| fs::read(find(folder, other)?).ok();
            let with = ecad_ltspice::below(&fs::read(path)?, &files);
            let with = with.iter().filter_map(|f| find(folder, f)).collect();
            Kind::Design(Files { with, order: 2 })
        }
        "pcb" if ecad_geda::is_one(&head()?) => geda(path, 1)?,
        "fp" | "sym" if ecad_geda::is_part(&head()?) => Kind::Library,
        "lay6" | "lay" if ecad_sprint::is_one(&head()?) => Kind::Design(Files::default()),
        "lmk" if ecad_sprint::is_one(&head()?) => Kind::Library,
        "epro" | "epro2" | "epcb" | "esch" => Kind::Design(Files::default()),
        "json" => {
            // Many programs write such files, and some are large.
            let head = head()?;
            if !head.windows(9).any(|w| w == b"\"docType\"") {
                return Ok(None);
            }
            return both(path);
        }
        "zip" => return both(path),
        e if LIBRARIES.contains(&e) => Kind::Library,
        // Our own program writes such files for routers, and Proteus calls its schematics so.
        "dsn" if head()?.starts_with(&[0xd0, 0xcf]) => {
            let data = fs::read(path)?;
            match orcad::parts_of(path, &data) {
                Some(mut with) => {
                    with.extend(partner(path, &data).map(|p| p.0));
                    Kind::Design(Files { with, order: 1 })
                }
                None => Kind::Other(word!("another program")),
            }
        }
        "dsn" if head()?.starts_with(b"ISIS SCHEMATIC FILE") => Kind::Other("Proteus"),
        "opj" => {
            let data = fs::read(path)?;
            let with = orcad::schematic_of(folder, &data).into_iter().collect();
            Kind::Design(Files { with, order: 0 })
        }
        e if PIECES.contains(&e) && (!matches!(e, "asc" | "txt") || ecad_pads::is_one(&head()?)) => {
            // Texts and programs in C have such endings too.
            let is_text = e.len() < 3;
            if is_text && !head()?.trim_ascii_start().starts_with(b"*PADS") {
                return Ok(None);
            }
            let data = fs::read(path)?;
            match is_piece(&path.to_string_lossy(), &data) {
                true => Kind::Library,
                false if matches!(e, "asc" | "txt") => pads(path, &data),
                false => return Ok(None),
            }
        }
        "pcb" if ecad_pads::is_one(&head()?) => pads(path, &fs::read(path)?),
        "pcb" if ecad_pcad::is_one(&head()?) => pcad(path, 1)?,
        "pcb" | "asc" | "txt" => match other(&ending, &head()?) {
            Some(program) => Kind::Other(program),
            None if ending == "pcb" => Kind::Other(word!("another program")),
            None => return Ok(None),
        },
        _ => match OTHERS.iter().find(|(e, _)| *e == ending) {
            Some((_, program)) => Kind::Other(program),
            None => return Ok(None),
        },
    };
    Ok(Some(kind))
}

/// A design of PADS, whose board and schematic do not name each other. Many people keep the file of
/// PADS and its export as text side by side, and one of them is enough.
fn pads(path: &Path, data: &[u8]) -> Kind {
    let mut with = copies(path, data);
    if let Some((other, content)) = partner(path, data) {
        with.extend(copies(&other, &content));
        with.push(other);
    }
    let is_text = data.starts_with(b"*") || data.starts_with(b"!");
    Kind::Design(Files { with, order: if is_text { 1 } else { 2 } })
}

/// A design of P-CAD, whose board and schematic do not name each other.
fn pcad(path: &Path, order: u8) -> io::Result<Kind> {
    let with = partner(path, &fs::read(path)?).map(|p| p.0);
    Ok(Kind::Design(Files { with: with.into_iter().collect(), order }))
}

/// Of files that can hold designs or parts.
fn both(path: &Path) -> io::Result<Option<Kind>> {
    let data = fs::read(path)?;
    if ecad_easyeda::has_design(&data) {
        let with: Vec<_> = twin(path, &data).map(|(_, other, _)| other).into_iter().collect();
        return Ok(Some(Kind::Design(Files { with, order: 0 })));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(read_library(&name, &data).map(|_| Kind::Library))
}

fn other(ending: &str, head: &[u8]) -> Option<&'static str> {
    let start = STARTS.iter().find(|(s, _)| head.starts_with(s)).map(|(_, program)| *program);
    let by_ending = || OTHERS.iter().find(|(e, _)| *e == ending).map(|(_, program)| *program);
    // Most of its files are not texts.
    start.or_else(|| ecad_pcad::trouble(head).map(|_| ecad_pcad::PROGRAM)).or_else(by_ending)
}
