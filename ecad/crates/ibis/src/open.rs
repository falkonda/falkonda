//! IBIS files as makers give them out: alone, or several in a zip.

use ecad_say::word;
use crate::file::File;
use std::io::{Cursor, Read};
use std::path::Path;

/// No file of a maker is larger than this: 256 MB.
const LARGEST: u64 = 1 << 28;
/// How deep zips lie in zips.
const DEEP: usize = 2;

/// All IBIS files of one download.
#[derive(Clone, Debug, Default)]
pub struct Opened {
    pub files: Vec<File>,
    /// What was in it and could not be read, by name.
    pub failed: Vec<String>,
}

/// Reads an `.ibs` file with the package files beside it, or a zip.
pub fn open(path: &Path) -> std::io::Result<Opened> {
    let length = std::fs::metadata(path)?.len();
    if length > LARGEST {
        return Err(std::io::Error::other(word!("this is too large for an IBIS file")));
    }
    let bytes = std::fs::read(path)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = Opened::default();
    gather(&name, &bytes, DEEP, &mut out);
    // `[Package Model]` can name something in a file of its own, in the same folder.
    let is_missing = |f: &File| f.components.iter().any(|c| !has_package(f, &c.package_model));
    if !name.to_ascii_lowercase().ends_with(".zip") && out.files.iter().any(is_missing) {
        let folder = path.parent().map(std::fs::read_dir).and_then(Result::ok);
        for beside in folder.into_iter().flatten().flatten().map(|e| e.path()) {
            let is_package = beside.extension().is_some_and(|e| e.eq_ignore_ascii_case("pkg"));
            let is_small = std::fs::metadata(&beside).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
            if let Some(bytes) = (is_package && is_small).then(|| std::fs::read(&beside).ok()).flatten() {
                let name = beside.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                gather(&name, &bytes, 0, &mut out);
            }
        }
    }
    Ok(joined(out))
}

/// The same for something that is no file yet.
pub fn open_bytes(name: &str, bytes: &[u8]) -> Opened {
    let mut out = Opened::default();
    gather(name, bytes, DEEP, &mut out);
    joined(out)
}

fn has_package(f: &File, name: &str) -> bool {
    name.is_empty() || f.packages.iter().any(|p| p.name.eq_ignore_ascii_case(name))
}

fn gather(name: &str, bytes: &[u8], deep: usize, out: &mut Opened) {
    if !bytes.starts_with(b"PK\x03\x04") {
        match File::read(name, bytes) {
            Some(f) => out.files.push(f),
            None => out.failed.push(name.to_owned()),
        }
        return;
    }
    let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) else {
        return out.failed.push(name.to_owned());
    };
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else { continue };
        let Ok(name) = entry.name() else { continue };
        let inner = name.replace('\\', "/");
        let inner = inner.rsplit('/').next().unwrap_or("").to_owned();
        let ending = inner.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let is_wanted = matches!(ending.as_str(), "ibs" | "ibis" | "pkg") || (ending == "zip" && deep > 0);
        // What macOS puts beside each file.
        if !entry.is_file() || !is_wanted || inner.starts_with("._") {
            continue;
        }
        let mut bytes = Vec::new();
        match entry.take(LARGEST).read_to_end(&mut bytes) {
            Ok(_) => gather(&inner, &bytes, deep.saturating_sub(1), out),
            Err(_) => out.failed.push(inner),
        }
    }
}

/// Gives package models to the files that name them.
fn joined(mut out: Opened) -> Opened {
    let (packages, mut files): (Vec<File>, Vec<File>) =
        out.files.into_iter().partition(|f| f.components.is_empty() && f.models.is_empty());
    for f in &mut files {
        let wanted: Vec<String> = f.components.iter().map(|c| c.package_model.clone()).collect();
        for name in wanted {
            if has_package(f, &name) {
                continue;
            }
            let found = packages.iter().flat_map(|p| &p.packages).find(|p| p.name.eq_ignore_ascii_case(&name));
            f.packages.extend(found.cloned());
        }
    }
    out.files = files;
    out
}

/// Whether a zip has such files, without reading them. Zips in it count as if they had some if they say so in their name.
pub fn is_inside(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let Ok(zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else { return false };
    let is_one = |name: &str| {
        let name = name.to_ascii_lowercase();
        let inner = name.rsplit(['/', '\\']).next().unwrap_or("");
        !inner.starts_with("._") && (inner.ends_with(".ibs") || inner.ends_with(".zip") && inner.contains("ibis"))
    };
    zip.file_names().any(|n| n.is_ok_and(|n| is_one(&n)))
}
