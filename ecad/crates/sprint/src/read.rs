//! The files of Sprint-Layout 6, as they are. Everything is little endian, lengths are in
//! 1/10000 mm, and y points up. What is known of them is in `docs/notes/sprint-layout-format.md`.

use ecad_import::letters;

/// How a file of version 6 begins. The first byte is the version.
pub const START: [u8; 4] = [6, 0x33, 0xaa, 0xff];

/// The most that one thing can sensibly have, so that a damaged file ends early.
const MANY: usize = 1_000_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub boards: Vec<Design>,
    pub project: Project,
}

/// What a project says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub name: String,
    pub author: String,
    pub company: String,
    pub comment: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Design {
    pub name: String,
    pub width: f64,
    pub height: f64,
    /// Whether the rest of a layer is copper, by its number from 1 up.
    pub planes: [bool; 7],
    /// It has the two inner layers.
    pub has_inside: bool,
    pub origin: (f64, f64),
    /// Pictures under the board, by the names of their files.
    pub pictures: Vec<String>,
    pub things: Vec<Thing>,
    /// Pads that are to be joined, by the numbers of their things.
    pub wires: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    /// A round, square or eight-sided pad, most often with a hole.
    #[default]
    Pad,
    Area,
    Circle,
    Track,
    Text,
    /// A pad that lies on one side.
    Flat,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    /// Radius of a pad or a circle, height of a text, width of a flat pad.
    pub outer: f64,
    /// Radius of the hole, inner radius of a circle, height of a flat pad.
    pub inner: f64,
    /// Width of a line or of the spokes of a pad. Where a circle begins, in 1/1000 degrees.
    pub width: u32,
    /// 1 and 3 are the copper of the top and the bottom, 2 and 4 what is printed on them, 5 and 6 the
    /// copper inside, 7 is the outline.
    pub layer: u8,
    /// Pads: 1 round, 2 eight-sided, 3 square, then the same twice as long. Circles: 1 is a disc.
    /// Texts: 1 is a designator, 2 a value. Tracks: which ends are flat.
    pub shape: u8,
    /// Things with the same number are one part. 0 is no part.
    pub part: u16,
    /// Where a circle ends, in 1/1000 degrees.
    pub end: u32,
    /// Directions of the spokes on each copper layer, a bit for every 45 degrees.
    pub spokes: [u8; 4],
    pub is_shown: bool,
    /// How far the copper of a plane stays away. 0 joins it.
    pub apart: u32,
    /// Pads: joined to the plane with spokes. Texts: mirrored left to right.
    pub first: bool,
    /// Texts: mirrored upside down.
    pub second: bool,
    /// An area that is cut out of the plane.
    pub is_cut: bool,
    /// How far a text is turned clockwise, in degrees.
    pub turn: u32,
    /// The hole has copper in it.
    pub is_plated: bool,
    /// There is no solder mask on it.
    pub is_open: bool,
    pub text: String,
    pub groups: Vec<u32>,
    /// The lines of a text.
    pub lines: Vec<Thing>,
    pub points: Vec<(f64, f64)>,
    pub place: Option<Place>,
}

/// What a designator says about its part, for the machine that places it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub turn: f64,
    pub package: String,
    pub comment: String,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    is_russian: bool,
    /// All texts so far, as they are in the file.
    seen: Vec<u8>,
}

impl Reader<'_> {
    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.data.get(self.at..)?.first_chunk::<N>()?;
        self.at += N;
        Some(*out)
    }

    fn u32(&mut self) -> Option<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    fn f32(&mut self) -> Option<f64> {
        self.bytes().map(|b| f64::from(f32::from_le_bytes(b))).filter(|v| v.is_finite())
    }

    /// How many things of some bytes follow.
    fn count(&mut self, size: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        (n <= MANY && n * size <= self.data.len() - self.at).then_some(n)
    }

    fn text(&mut self) -> Option<String> {
        let n = self.count(1)?;
        let out = self.data.get(self.at..self.at + n)?;
        self.at += n;
        Some(self.words(out))
    }

    fn words(&mut self, bytes: &[u8]) -> String {
        self.seen.extend(bytes);
        self.seen.push(b' ');
        let text = if self.is_russian { letters::cyrillic(bytes) } else { letters::latin(bytes) };
        text.replace("\r\n", "\n").replace('\r', "\n").trim_end_matches(['\0', '\n']).to_owned()
    }

    /// A text in a field of a fixed size, after its length.
    fn short(&mut self, field: &[u8]) -> String {
        let Some((n, rest)) = field.split_first() else { return String::new() };
        self.words(&rest[..usize::from(*n).min(rest.len())])
    }

    /// A thing with all that belongs to it. Those inside of a text have no names and no groups.
    fn thing(&mut self, is_inside: bool) -> Option<Thing> {
        let h: [u8; 77] = self.bytes()?;
        let u = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        let f = |i: usize| f64::from(f32::from_bits(u(i)));
        let mut t = Thing {
            kind: match h[0] {
                2 => Kind::Pad,
                4 => Kind::Area,
                5 => Kind::Circle,
                6 => Kind::Track,
                7 => Kind::Text,
                8 => Kind::Flat,
                _ => return None,
            },
            x: f(1),
            y: f(5),
            outer: f(9),
            inner: f(13),
            width: u(17),
            layer: h[22],
            shape: h[23],
            part: u16::from_le_bytes([h[28], h[29]]),
            end: u(31),
            spokes: [h[31], h[32], h[33], h[34]],
            is_shown: h[40] != 0,
            apart: u(41),
            first: h[50] != 0,
            second: h[51] != 0,
            is_cut: h[52] != 0,
            turn: u(53),
            is_plated: h[57] != 0,
            is_open: h[58] != 0,
            ..Thing::default()
        };
        if [t.x, t.y].iter().any(|v| !v.is_finite() || v.abs() > 1e8) {
            return None;
        }
        if !is_inside {
            t.text = self.text()?;
            // The name of its part once more.
            self.text()?;
            let n = self.count(4)?;
            t.groups = (0..n).map(|_| self.u32()).collect::<Option<_>>()?;
        }
        match t.kind {
            Kind::Circle => {}
            Kind::Text => {
                let n = self.count(77)?;
                t.lines = (0..n).map(|_| self.thing(true)).collect::<Option<_>>()?;
                if t.shape == 1 {
                    let _middle: [u8; 9] = self.bytes()?;
                    let turn = f64::from_le_bytes(self.bytes()?);
                    let (package, comment) = (self.text()?, self.text()?);
                    let _is_placed_by_machine: [u8; 1] = self.bytes()?;
                    t.place = Some(Place { turn: if turn.is_finite() { turn } else { 0.0 }, package, comment });
                }
            }
            _ => {
                let mut n = self.count(8)?;
                // Some of these areas say one more than they have.
                let next = self.data.get(self.at + n * 8);
                if t.kind == Kind::Area && h[74] == 1 && n > 0 && !is_inside && !next.is_some_and(|k| (2..=8).contains(k)) {
                    n -= 1;
                }
                t.points = (0..n).map(|_| Some((self.f32()?, self.f32()?))).collect::<Option<_>>()?;
            }
        }
        Some(t)
    }

    fn things(&mut self, n: usize) -> Option<(Vec<Thing>, Vec<(usize, usize)>)> {
        let all = (0..n).map(|_| self.thing(false)).collect::<Option<Vec<_>>>()?;
        let mut wires = Vec::new();
        for i in (0..n).filter(|i| matches!(all[*i].kind, Kind::Pad | Kind::Flat)) {
            for _ in 0..self.count(4)? {
                let other = self.u32()? as usize;
                // Both ends say it.
                if other > i && other < n {
                    wires.push((i, other));
                }
            }
        }
        Some((all, wires))
    }

    fn board(&mut self) -> Option<Design> {
        let h: [u8; 534] = self.bytes()?;
        let u = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        let whole = |i: usize| f64::from(u(i) as i32);
        let mut out = Design {
            name: self.short(&h[..31]),
            width: whole(35),
            height: whole(39),
            planes: std::array::from_fn(|i| h[43 + i] != 0),
            has_inside: h[529] != 0,
            origin: (whole(521), whole(525)),
            // The two flags say whether they are shown.
            pictures: [87, 288].map(|i| self.short(&h[i..i + 201])).into_iter().filter(|p| !p.is_empty()).collect(),
            ..Design::default()
        };
        let n = u(530) as usize;
        (n <= MANY).then_some(())?;
        (out.things, out.wires) = self.things(n)?;
        Some(out)
    }
}

/// Whether it is a file of version 6. A part of the library begins in the same way.
pub fn is_one(data: &[u8]) -> bool {
    data.starts_with(&START)
}

/// `is_part` for a part of the library, which is a board without a frame.
pub fn read(data: &[u8], is_part: bool) -> Option<File> {
    if !is_one(data) {
        return None;
    }
    let mut r = Reader { data, at: 4, is_russian: false, seen: Vec::new() };
    let first = r.file(is_part)?;
    if !letters::is_cyrillic(&r.seen) {
        return Some(first);
    }
    Reader { data, at: 4, is_russian: true, seen: Vec::new() }.file(is_part)
}

impl Reader<'_> {
    fn file(&mut self, is_part: bool) -> Option<File> {
    let r = self;
    let n = r.u32()? as usize;
    (n <= MANY).then_some(())?;
    if is_part {
        let (things, wires) = r.things(n)?;
        let board = Design { things, wires, ..Design::default() };
        return Some(File { boards: vec![board], project: Project::default() });
    }
    let boards = (0..n).map(|_| r.board()).collect::<Option<Vec<_>>>()?;
    // Files by other programs may end here.
    let project = r.project().unwrap_or_default();
    (!boards.is_empty()).then_some(File { boards, project })
    }

    fn project(&mut self) -> Option<Project> {
        let _shown_board = self.u32()?;
        let mut field = || {
            let f = self.bytes::<101>()?;
            Some(self.short(&f))
        };
        let (name, author, company) = (field()?, field()?, field()?);
        Some(Project { name, author, company, comment: self.text()? })
    }
}
