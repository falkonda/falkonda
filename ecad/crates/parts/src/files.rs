//! Libraries of KiCad as one packed file, and a packed file as libraries again: packed to hand on and to load fast,
//! as files to work on and to follow changes.

use crate::share::{Shared, file_name, for_others, read_all};
use ecad_library::pack::{About, Pack, PackedLibrary, Packer, compress, files};
use ecad_library::{LibraryError, SymbolLibrary};
use ecad_sexpr::{Doc, Style};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

fn ending(path: &Path) -> &str {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default()
}

fn is_library(path: &Path) -> bool {
    matches!(ending(path), "pretty" | "kicad_symdir" | "kicad_sym")
}

/// Packs libraries as they are: folders `.pretty`, files or folders with symbols, and folders with several of these.
/// 3D files of this computer go in, and no path of it is left.
pub fn pack_files(paths: &[PathBuf], about: About) -> Result<Shared, LibraryError> {
    let failed = |path: &Path| {
        let path = path.to_owned();
        move |e| LibraryError::File(path, e)
    };
    let mut all = Vec::new();
    for path in paths {
        if is_library(path) {
            all.push(path.clone());
            continue;
        }
        let there = path.read_dir().map_err(failed(path))?;
        let mut there: Vec<PathBuf> = there.filter_map(|f| Some(f.ok()?.path())).filter(|p| is_library(p)).collect();
        there.sort();
        all.extend(there);
    }
    let (mut packer, mut out) = (Packer::growing(about), Shared::default());
    for path in &all {
        let name = file_name(path);
        if ending(path) == "pretty" {
            let mut footprints = Vec::new();
            for (file, mut doc) in read_all(path, "kicad_mod")? {
                let own = file_name(&file);
                out.models += for_others(&mut doc, &own, &mut out.notes);
                footprints.push(Ok((own, doc.write(Style::Normal))));
            }
            out.footprints += footprints.len();
            packer.add_footprint_texts(&name, "", footprints).map_err(failed(path))?;
        } else {
            let own = if path.is_dir() { files(path, "kicad_sym").map_err(failed(path))? } else { vec![path.clone()] };
            let mut symbols = SymbolLibrary::open(&name, &[])?;
            for file in own {
                let text = std::fs::read_to_string(&file).map_err(failed(&file))?;
                let invalid = |e| failed(&file)(io::Error::new(ErrorKind::InvalidData, e));
                let mut doc = Doc::parse(text).map_err(invalid)?;
                for_others(&mut doc, &name, &mut out.notes);
                symbols.add_text(&file, doc.write(Style::Normal))?;
            }
            out.symbols += symbols.names().count();
            packer.add_symbol_library(&name, "", &symbols)?;
        }
    }
    out.bytes = packer.write(compress);
    Ok(out)
}

/// What came out of a pack.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Unpacked {
    pub libraries: Vec<PathBuf>,
    pub symbols: usize,
    pub footprints: usize,
}

/// Writes a pack as libraries that every KiCad reads: a folder `.pretty` with a file for each footprint, and a file
/// `.kicad_sym` for each library of symbols. Nothing that is there already is touched: then it is an error.
pub fn unpack(pack: &Pack, to: &Path) -> io::Result<Unpacked> {
    let place = |l: &PackedLibrary, ending: &str| to.join(format!("{}.{ending}", crate::file_name(&l.name)));
    let mut out = Unpacked::default();
    out.libraries.extend(pack.footprints.iter().map(|l| place(l, "pretty")));
    out.libraries.extend(pack.symbols.iter().map(|l| place(l, "kicad_sym")));
    if let Some(there) = out.libraries.iter().find(|p| p.exists()) {
        return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{} is there already", there.display())));
    }
    std::fs::create_dir_all(to)?;
    let invalid = |e| io::Error::new(ErrorKind::InvalidData, e);
    for l in &pack.footprints {
        let folder = place(l, "pretty");
        std::fs::create_dir_all(&folder)?;
        for (part, text) in l.parts.iter().zip(pack.texts(l)?) {
            let text = Doc::parse(text).map_err(invalid)?.write(Style::Normal);
            std::fs::write(folder.join(format!("{}.kicad_mod", crate::file_name(&part.name))), text)?;
            out.footprints += 1;
        }
    }
    for l in &pack.symbols {
        let mut whole: Option<Doc> = None;
        for text in pack.texts(l)? {
            let one = Doc::parse(text).map_err(invalid)?;
            out.symbols += 1;
            let Some(whole) = &mut whole else {
                whole = Some(one);
                continue;
            };
            let symbols: Vec<_> = one.find_all(one.root(), "symbol").collect();
            for s in symbols {
                let copy = whole.import(&one, s);
                whole.append(whole.root(), copy);
            }
        }
        if let Some(whole) = whole {
            ecad_save::write(&place(l, "kicad_sym"), &whole.write(Style::Normal))?;
        }
    }
    Ok(out)
}
