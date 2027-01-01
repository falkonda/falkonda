//! Why a file could not be opened or saved, for people who do not know what is in it.

use ecad_say::{Said, say};
use ecad_board::ReadError as NoBoard;
use ecad_schematic::{LoadError, ReadError as NoPage};
use ecad_sexpr::ErrorKind;
use std::io;
use std::path::Path;

pub(crate) fn on_disk(e: &io::Error) -> Said {
    match e.kind() {
        io::ErrorKind::NotFound => say!("it is not there any more"),
        io::ErrorKind::PermissionDenied => say!("you may not read it"),
        _ => e.to_string().into(),
    }
}

fn in_text(e: &ecad_sexpr::Error) -> Said {
    match e.kind {
        ErrorKind::Empty => say!("the file is empty"),
        ErrorKind::ExpectedList => {
            say!("it is not a board or schematic that {} can read", crate::NAME)
        }
        ErrorKind::UnclosedList | ErrorKind::UnterminatedString => {
            say!("its end is missing, as if it was not copied or saved completely")
        }
        ErrorKind::TooLarge => say!("the file is larger than 4 GiB"),
        ErrorKind::TooDeep => say!("line {}: there are more brackets inside of brackets here than any real file has", e.line),
        ErrorKind::TrailingText => say!("line {}: there is text after the end of the file's list", e.line),
    }
}

pub(crate) fn board(e: &NoBoard) -> Said {
    match e {
        NoBoard::File(e) => Said::from(on_disk(e)),
        NoBoard::Syntax(e) => in_text(e),
        NoBoard::NotABoard(_) => say!("there is no board in it"),
        NoBoard::TooOld(v) => say!("board format {} is too old to read", v.to_string()),
    }
}

/// `opened` is the file that was asked for. The trouble may be with a page below it.
pub(crate) fn schematic(e: &LoadError, opened: &Path) -> Said {
    let (path, why) = match e {
        LoadError::Io(path, e) => (path, on_disk(e)),
        LoadError::Read(path, NoPage::Syntax(e)) => (path, in_text(e)),
        LoadError::Read(path, NoPage::NotASchematic(_)) => {
            (path, say!("there is no schematic in it"))
        }
        LoadError::Old(e) => return e.said(),
    };
    match path.file_name() == opened.file_name() {
        true => why,
        false => {
            let page = path.file_name().unwrap_or_default().to_string_lossy();
            say!("trouble with its page {page}: {why}")
        }
    }
}

/// Why a file could not be written.
pub(crate) fn unwritten(e: &io::Error) -> Said {
    match e.kind() {
        io::ErrorKind::NotFound => say!("its folder is not there any more"),
        io::ErrorKind::PermissionDenied => say!("you may not write in this folder"),
        io::ErrorKind::ReadOnlyFilesystem => say!("this disk can only be read"),
        io::ErrorKind::StorageFull => say!("the disk is full"),
        _ => e.to_string().into(),
    }
}
