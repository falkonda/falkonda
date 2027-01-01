//! Reads the boards that PADS Layout itself saves (`.pcb`).
//!
//! After the version comes a table of lists: how many records each one holds and their bytes. The
//! lists follow right behind it, but the ones about rules are not counted there. Lengths are in
//! units of BASIC, places are measured from a corner far away and angles are 1/1 800 000 degree.
//! All this was learned by comparing files with their text form.

mod drawings;
mod file;
mod layers;
pub mod library;
mod parts;
mod pours;
mod rules;
mod tracks;

use ecad_say::{Said, say};
use crate::design::{Design, Unit};
use crate::text::BASIC;
use crate::tree::{Node, Tree};
use ecad_geom::Vec2;
use file::{File, Record, list};
use std::cell::Cell;

const DEGREE: f64 = 1_800_000.0;

/// Whether a file that begins like this is a board as PADS Layout saves it.
pub fn is_board(head: &[u8]) -> bool {
    head.starts_with(&file::HEAD) && head.len() > 8
}

/// Why a file can't be read, in words for its owner.
pub fn trouble(data: &[u8]) -> Option<Said> {
    let version = file::version(data);
    match (file::is_known(version), File::open(data)) {
        (_, Some(_)) => None,
        (true, None) => Some(say!("This board of PADS Layout is damaged or not complete. In PADS Layout, File > Export saves it as text (.asc), which can be read")),
        (false, None) => {
            let version = format!("{version:x}");
            Some(say!("This board of PADS Layout is of version {version}, and only 2021 to 2027 can be read so far. In PADS Layout, File > Export saves it as text (.asc), which can be read"))
        }
    }
}

pub fn read(data: &[u8]) -> Option<Design> {
    let file = File::open(data)?;
    let setup = file.get(list::SETUP, 0)?;
    let mut r = Reader {
        origin: Vec2::new(f64::from(setup.int(12)), f64::from(setup.int(13))),
        design: Design {
            version: format!("{:x}", file.version),
            unit: Unit::Mil,
            step: BASIC,
            copper: setup.int(1).clamp(1, 64),
            job: setup.text(132, 64),
            ..Design::default()
        },
        left: 100_000 + 4 * (file.count(list::PIECES) + file.count(list::CORNERS)),
        file,
    };
    r.settings(setup);
    r.layers();
    r.drawings();
    r.vias();
    r.decals();
    r.types();
    r.parts();
    r.nets();
    r.tracks();
    r.pours();
    // Each word is in one place only, or a damaged tree would grow without an end.
    let left = Cell::new(r.file.count(list::TREE));
    let nodes = r.nodes(None, 0, &left);
    Tree { design: &mut r.design, unit: BASIC }.read(&nodes);
    r.clusters();
    r.rules();
    // There is always one net for what has none.
    r.design.nets.retain(|n| !n.pins.is_empty() || !n.routes.is_empty());
    Some(r.design)
}

struct Reader<'a> {
    file: File<'a>,
    /// Where the user put the corner of the board's coordinates.
    origin: Vec2,
    design: Design,
    /// How many corners and pieces of drawings may still be read. In a damaged file thousands of drawings can say that
    /// all corners are theirs.
    left: usize,
}

fn length(n: i32) -> f64 {
    f64::from(n) * BASIC
}

fn angle(n: i32) -> f64 {
    f64::from(n) / DEGREE
}

/// How far an arc goes. The lower half of the word says where it begins.
fn sweep(word: i32) -> f64 {
    f64::from(word >> 16) / 10.0
}

fn net_name(r: Record) -> String {
    r.text(32, 48)
}

fn offset(r: Record, i: usize) -> Vec2 {
    Vec2::new(length(r.int(i)), length(r.int(i + 1)))
}

/// Deeper than any tree goes.
const DEEPEST: usize = 40;

impl Reader<'_> {
    fn skip(&mut self, what: impl Into<Said>) {
        crate::skip(&mut self.design.skipped, what.into());
    }

    fn place(&self, x: i32, y: i32) -> Vec2 {
        Vec2::new(
            (f64::from(x) - self.origin.x) * BASIC,
            (f64::from(y) - self.origin.y) * BASIC,
        )
    }

    fn settings(&mut self, setup: Record) {
        let at = |i: usize| length(setup.int(i));
        self.design.hatch_grid = at(507);
        self.design.spokes = (at(545), at(588));
        self.design.drill_oversize = at(613);
    }

    /// The words below one of the tree, or those at its foot.
    fn nodes(&self, parent: Option<usize>, depth: usize, left: &Cell<usize>) -> Vec<Node> {
        const NONE: usize = 0xffff;
        let short = |r: Record, at: usize| {
            usize::from(u16::from_le_bytes([r.byte(at), r.byte(at + 1)]))
        };
        let mut out = Vec::new();
        let mut at = match parent {
            Some(p) => self.file.get(list::TREE, p).map_or(NONE, |r| short(r, 10)),
            None => 0,
        };
        while at != NONE && left.get() > 0 {
            left.set(left.get() - 1);
            let Some(r) = self.file.get(list::TREE, at) else { break };
            let (from, long) = (r.index(0).unwrap_or(usize::MAX), short(r, 4));
            let key = self.file.text(list::WORDS, from, long);
            let behind = key.chars().count() + 1;
            let value = self.file.text(
                list::WORDS,
                from.saturating_add(behind),
                long.saturating_sub(behind),
            );
            let children = match short(r, 10) {
                NONE => Vec::new(),
                _ if depth >= DEEPEST => Vec::new(),
                _ => self.nodes(Some(at), depth + 1, left),
            };
            out.push(Node { key, value: value.trim().to_owned(), children });
            at = short(r, 8);
        }
        out
    }
}
