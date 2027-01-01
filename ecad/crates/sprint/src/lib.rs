//! Reads the files of Sprint-Layout 6: boards (`.lay6`) and parts of its library (`.lmk`).

mod board;
mod pads;
mod parts;
mod plane;
pub mod read;
#[cfg(test)]
mod tests;
mod texts;

use ecad_say::{Said, say};
use ecad_geom::{Nm, Pt, pt};
use ecad_import::board::Layer;
use ecad_import::{Import, Library};

pub const PROGRAM: &str = "Sprint-Layout";

/// A length of the file in ours. Boards there are half a metre at most, so nothing real is longer.
fn far(v: f64) -> Nm {
    (v * 100.0).round().clamp(-5e8, 5e8) as Nm
}

/// A place of the file, where y points up.
fn place((x, y): (f64, f64)) -> Pt {
    let to = |v: f64| (v * 100.0).round().clamp(-9e8, 9e8) as Nm;
    pt(to(x), -to(y))
}

fn layer(number: u8) -> Option<Layer> {
    Some(match number {
        1 => Layer::F_CU,
        2 => Layer::F_SILK,
        3 => Layer::B_CU,
        4 => Layer::B_SILK,
        5 => Layer::inner(1)?,
        6 => Layer::inner(2)?,
        7 => Layer::EDGE,
        _ => return None,
    })
}

/// Whether a file begins like one of Sprint-Layout 6.
pub fn is_one(head: &[u8]) -> bool {
    read::is_one(head)
}

/// Whether it is one of the library. Only its name says so.
pub fn is_part(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".lmk")
}

/// The boards of a file. `None` if it is something else or damaged.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    let file = read::read(data, false)?;
    let many = file.boards.len() > 1;
    let mut all = file.boards.iter().map(|b| {
        let own = b.name.trim();
        let name = if many && !own.is_empty() { own } else { name };
        board::import(name, b, &file.project)
    });
    let mut first = all.next()?;
    first.more = all.collect();
    Some(first)
}

/// A part of the library, which is one file.
pub fn import_library(name: &str, data: &[u8]) -> Option<Library> {
    if !is_part(name) {
        return None;
    }
    let own = name.rsplit(['/', '\\']).next().unwrap_or(name);
    parts::library(&own[..own.len() - ".lmk".len()], &read::read(data, true)?.boards[0])
}

/// Why a file of Sprint-Layout can't be read, in words for its owner. `None` if it can, or if it is
/// not one of it.
pub fn trouble(name: &str, data: &[u8]) -> Option<Said> {
    if !data.get(1..4).is_some_and(|b| b == &read::START[1..]) {
        return None;
    }
    if data[0] < read::START[0] {
        return Some(say!("This file is from Sprint-Layout {}. Version 6 opens it and saves it anew, and that file can be read here", data[0]));
    }
    if is_part(name) && read::read(data, true).is_some() {
        return Some(say!("This is a part for the library of Sprint-Layout. Drop it on the window while a project is open, or add it with: ecad parts add FILE"));
    }
    read::read(data, false).is_none().then(|| say!("This file of Sprint-Layout is damaged, or ends too early. Open it there and save it again"))
}


