//! What is where in an ECP5: tiles, wires, what can drive them, and pins. The files in `data` are written by the
//! example `describe_ecp5`.

use super::Bits;
use super::bits::Die;
use flate2::read::GzDecoder;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

/// The number of a name among [`Tables::names`].
pub type Name = u32;

/// A wire: the tile where it begins, and its name there. Those of the whole chip stand at 0,0.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Wire {
    pub x: i16,
    pub y: i16,
    pub name: Name,
}

/// A bit of a tile, and whether it has to be low.
#[derive(Clone, Copy, Debug)]
struct Bit {
    frame: u8,
    bit: u8,
    is_low: bool,
}

/// A wire as a tile names it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    x: i8,
    y: i8,
    name: Name,
    /// It is the same in the whole chip.
    is_wide: bool,
    /// Only chips of this size have it, if it isn't 0.
    only: u8,
}

/// What can drive a wire. Without bits it does so always, or if nothing else does.
#[derive(Debug)]
struct Way {
    from: Seen,
    bits: Vec<Bit>,
}

/// A wire that a kind of tile drives.
#[derive(Debug)]
struct Sink {
    kind: u16,
    to: Seen,
    ways: Vec<Way>,
}

#[derive(Debug, Default)]
struct Kind {
    words: HashMap<String, Vec<Vec<Bit>>>,
    choices: HashMap<String, Vec<(String, Vec<Bit>)>>,
}

/// What all chips have in common.
#[derive(Debug, Default)]
pub struct Tables {
    pub names: Vec<String>,
    by_name: HashMap<String, Name>,
    kinds: Vec<Kind>,
    by_kind: HashMap<String, u16>,
    /// By the name of the wire.
    sinks: Vec<Vec<Sink>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Tile {
    kind: Option<u16>,
    frame: u32,
    bit: u32,
}

/// A pin of the chip itself.
#[derive(Clone, Debug)]
pub struct Site {
    pub x: usize,
    pub y: usize,
    pub letter: char,
    pub bank: usize,
    /// What else it is for.
    pub does: String,
}

/// A rectangle of tiles, its ends included.
#[derive(Clone, Copy, Debug)]
struct Area {
    x: (usize, usize),
    y: (usize, usize),
}

/// The columns to the left and to the right of a tap for the wide clocks.
#[derive(Clone, Copy, Debug)]
struct Tap {
    at: usize,
    left: (usize, usize),
    right: (usize, usize),
}

#[derive(Debug)]
pub struct Chip {
    pub die: Die,
    /// The last row and column.
    pub rows: usize,
    pub columns: usize,
    tiles: Vec<Tile>,
    /// The names of their kinds.
    kinds: Vec<String>,
    /// The tiles at each place, column by column.
    at: Vec<Vec<u32>>,
    quarters: Vec<(String, Area)>,
    taps: Vec<Tap>,
    /// By quarter and tap.
    spines: Vec<(String, usize, usize, usize)>,
    pub sites: Vec<Site>,
    packages: Vec<(String, Vec<(String, usize)>)>,
}

fn unpacked(packed: &[u8]) -> String {
    let mut out = String::new();
    GzDecoder::new(packed).read_to_string(&mut out).expect("a description that fits");
    out
}

fn bits<'a>(words: impl Iterator<Item = &'a str>) -> Vec<Bit> {
    let of = |word: &str| {
        let bare = word.trim_start_matches('!');
        let (frame, bit) = bare.split_once(',')?;
        Some(Bit { frame: frame.parse().ok()?, bit: bit.parse().ok()?, is_low: bare != word })
    };
    words.filter_map(of).collect()
}

impl Tables {
    pub fn get() -> &'static Tables {
        static ALL: OnceLock<Tables> = OnceLock::new();
        ALL.get_or_init(|| Tables::read(&unpacked(include_bytes!("../../data/ecp5.gz"))))
    }

    pub fn name(&self, name: &str) -> Option<Name> {
        self.by_name.get(name).copied()
    }

    fn named(&mut self, name: &str) -> Name {
        if let Some(own) = self.by_name.get(name) {
            return *own;
        }
        self.names.push(name.to_owned());
        self.sinks.push(Vec::new());
        self.by_name.insert(name.to_owned(), self.names.len() as Name - 1);
        self.names.len() as Name - 1
    }

    /// `25K_N3E1_JA0` is in chips of this size the wire `JA0` three tiles further up and one to the right.
    fn seen(&mut self, full: &str) -> Seen {
        let (only, mut name) = match full.split_once("K_") {
            Some((size, rest)) if size.len() == 2 => (size.parse().unwrap_or(0), rest),
            _ => (0, full),
        };
        let (mut x, mut y) = (0i8, 0i8);
        let is_wide = name.starts_with("G_") && !["VPTX", "HPBX", "HPRX"].iter().any(|w| name.contains(w));
        if let Some((ahead, rest)) = name.split_once('_') {
            let mut left = ahead;
            let mut moved = (0i8, 0i8);
            while let Some(side) = left.chars().next().filter(|c| "NSEW".contains(*c)) {
                let digits = left[1..].bytes().take_while(u8::is_ascii_digit).count();
                let Ok(by) = left[1..1 + digits].parse::<i8>() else { break };
                match side {
                    'N' => moved.1 -= by,
                    'S' => moved.1 += by,
                    'W' => moved.0 -= by,
                    _ => moved.0 += by,
                }
                left = &left[1 + digits..];
            }
            if left.is_empty() && !ahead.is_empty() {
                (x, y) = moved;
                name = rest;
            }
        }
        Seen { x, y, name: self.named(name), is_wide, only }
    }

    fn read(text: &str) -> Tables {
        let mut all = Tables::default();
        for part in text.split('=').skip(1) {
            let mut lines = part.lines().peekable();
            let names: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
            let kind = all.kinds.len() as u16;
            for name in names {
                all.by_kind.insert(name.to_owned(), kind);
            }
            let mut own = Kind::default();
            let mut joints: HashMap<Name, Vec<Sink>> = HashMap::new();
            while let Some(line) = lines.next() {
                let mut words = line.split(' ');
                let (Some(what), Some(name)) = (words.next(), words.next()) else { continue };
                let mut rows = Vec::new();
                while let Some(row) = lines.next_if(|l| !matches!(l.as_bytes(), [b'm' | b'w' | b'e' | b'f', b' ', ..])) {
                    rows.push(row);
                }
                match what {
                    "m" => {
                        let to = all.seen(name);
                        let ways = rows.iter().map(|r| {
                            let mut words = r.split(' ');
                            Way { from: all.seen(words.next().unwrap_or("")), bits: bits(words) }
                        });
                        let ways = ways.collect();
                        joints.entry(to.name).or_default().push(Sink { kind, to, ways });
                    }
                    // The outputs of a block for tests, which no design can have, on the same lines as the real ones.
                    "f" if line.ends_with("_CIBTEST") => {}
                    "f" => {
                        let (to, from) = (all.seen(name), all.seen(words.next().unwrap_or("")));
                        let way = Way { from, bits: Vec::new() };
                        let own = joints.entry(to.name).or_default();
                        match own.iter_mut().find(|s| (s.to.x, s.to.y, s.to.only) == (to.x, to.y, to.only)) {
                            Some(sink) => sink.ways.push(way),
                            None => own.push(Sink { kind, to, ways: vec![way] }),
                        }
                    }
                    "w" => {
                        own.words.insert(name.to_owned(), rows.iter().map(|r| bits(r.split(' ').skip(1))).collect());
                    }
                    _ => {
                        let of = |r: &&str| {
                            let mut words = r.split(' ');
                            (words.next().unwrap_or("").to_owned(), bits(words))
                        };
                        own.choices.insert(name.to_owned(), rows.iter().map(of).collect());
                    }
                }
            }
            for (name, sinks) in joints {
                all.sinks[name as usize].extend(sinks);
            }
            all.kinds.push(own);
        }
        all
    }
}

impl Chip {
    pub fn of(die: Die) -> &'static Chip {
        static ALL: [OnceLock<Chip>; 3] = [const { OnceLock::new() }; 3];
        let (at, packed): (usize, &[u8]) = match die {
            Die::D25 => (0, include_bytes!("../../data/ecp5-25.gz")),
            Die::D45 => (1, include_bytes!("../../data/ecp5-45.gz")),
            Die::D85 => (2, include_bytes!("../../data/ecp5-85.gz")),
        };
        ALL[at].get_or_init(|| Chip::read(die, &unpacked(packed)).expect("a description that fits"))
    }

    fn read(die: Die, text: &str) -> Option<Chip> {
        let tables = Tables::get();
        let mut chip = Chip {
            die,
            rows: 0,
            columns: 0,
            tiles: Vec::new(),
            kinds: Vec::new(),
            at: Vec::new(),
            quarters: Vec::new(),
            taps: Vec::new(),
            spines: Vec::new(),
            sites: Vec::new(),
            packages: Vec::new(),
        };
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            let n = |k: usize| words.get(k).and_then(|w| w.parse::<usize>().ok());
            match words[0] {
                "size" => {
                    (chip.rows, chip.columns) = (n(4)?, n(5)?);
                    chip.at = vec![Vec::new(); (chip.rows + 1) * (chip.columns + 1)];
                }
                "t" => {
                    let place = n(2)? * (chip.rows + 1) + n(3)?;
                    let kind = tables.by_kind.get(words[1]).copied();
                    chip.at.get_mut(place)?.push(chip.tiles.len() as u32);
                    chip.tiles.push(Tile { kind, frame: n(4)? as u32, bit: n(5)? as u32 });
                    chip.kinds.push(words[1].to_owned());
                }
                "q" => chip.quarters.push((words[1].to_owned(), Area { x: (n(2)?, n(3)?), y: (n(4)?, n(5)?) })),
                "p" => chip.taps.push(Tap { at: n(1)?, left: (n(2)?, n(3)?), right: (n(4)?, n(5)?) }),
                "s" => chip.spines.push((words[1].to_owned(), n(2)?, n(3)?, n(4)?)),
                "b" => chip.sites.push(Site { x: n(1)?, y: n(2)?, letter: words[3].chars().next()?, bank: n(4)?, does: words[5].to_owned() }),
                "package" => chip.packages.push((words[1].to_owned(), Vec::new())),
                name => {
                    let site = chip.site(n(1)?, n(2)?, words[3].chars().next()?);
                    // A few pins are in no list of banks.
                    chip.packages.last_mut()?.1.extend(site.map(|s| (name.to_owned(), s)));
                }
            }
        }
        Some(chip)
    }

    /// The number that [`crate::design::Pad::pad`] has for a pin of the chip.
    pub fn site(&self, x: usize, y: usize, letter: char) -> Option<usize> {
        self.sites.iter().position(|s| (s.x, s.y, s.letter) == (x, y, letter))
    }

    /// The pins of a package with their sites.
    pub fn package(&self, name: &str) -> Option<&(String, Vec<(String, usize)>)> {
        self.packages.iter().find(|p| p.0.eq_ignore_ascii_case(name))
    }

    pub fn packages(&self) -> impl Iterator<Item = &(String, Vec<(String, usize)>)> {
        self.packages.iter()
    }

    fn here(&self, x: i32, y: i32) -> &[u32] {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else { return &[] };
        if x > self.columns || y > self.rows { &[] } else { &self.at[x * (self.rows + 1) + y] }
    }

    /// All tiles in a row of columns, in some lines.
    pub fn around(&self, x: std::ops::RangeInclusive<i32>, y: std::ops::RangeInclusive<i32>) -> Vec<&Tile> {
        let all = x.flat_map(|x| y.clone().map(move |y| (x, y)));
        all.flat_map(|(x, y)| self.here(x, y)).map(|t| &self.tiles[*t as usize]).collect()
    }

    /// The name of its kind.
    pub fn kind(&self, x: i32, y: i32, begin: &str) -> Option<&str> {
        self.here(x, y).iter().map(|t| self.kinds[*t as usize].as_str()).find(|k| k.starts_with(begin))
    }

    /// The first tile at a place whose kind begins so.
    pub fn tile(&self, x: usize, y: usize, kind: &str) -> Option<&Tile> {
        let own = self.here(x as i32, y as i32).iter().map(|t| *t as usize);
        own.filter(|t| self.kinds[*t].starts_with(kind)).map(|t| &self.tiles[t]).next()
    }

    /// All tiles whose kind begins so, with their places.
    pub fn all(&self, kind: &str) -> impl Iterator<Item = (usize, usize, &Tile)> {
        let high = self.rows + 1;
        self.at.iter().enumerate().flat_map(move |(place, all)| {
            let own = all.iter().map(|t| *t as usize).filter(move |t| self.kinds[*t].starts_with(kind));
            own.map(move |t| (place / high, place % high, &self.tiles[t]))
        })
    }

    fn fits(&self, bits: &Bits, tile: &Tile, all: &[Bit]) -> bool {
        all.iter().all(|b| bits.at(tile.frame + u32::from(b.frame), tile.bit + u32::from(b.bit)) != b.is_low)
    }

    /// What is chosen in tiles that belong together: what fits in all of them, and has most of the bits.
    pub fn choice<'a>(&self, bits: &Bits, tiles: &[&Tile], name: &str) -> Option<&'a str> {
        let tables = Tables::get();
        let own: Vec<(&Tile, &Vec<(String, Vec<Bit>)>)> =
            tiles.iter().filter_map(|t| Some((*t, tables.kinds[usize::from(t.kind?)].choices.get(name)?))).collect();
        let (_, first) = own.first()?;
        let mut best: Option<(usize, &str)> = None;
        for (value, _) in first.iter() {
            let counts = own.iter().map(|(tile, all)| {
                let (_, need) = all.iter().find(|a| a.0 == *value)?;
                self.fits(bits, tile, need).then_some(need.len())
            });
            if let Some(count) = counts.sum::<Option<usize>>()
                && best.is_none_or(|b| b.0 < count)
            {
                best = Some((count, value));
            }
        }
        best.map(|b| b.1)
    }

    /// Whether a pin can drive, and whether it is one of a pair. The bits for its strength stand among those that tell it.
    pub fn pin_kind(&self, bits: &Bits, tile: &Tile, pin: &str) -> Option<(bool, bool)> {
        let kind = &Tables::get().kinds[usize::from(tile.kind?)];
        let own = kind.choices.get(&format!("{pin}.BASE_TYPE"))?;
        let other: Vec<(u8, u8)> = ["DRIVE", "OPENDRAIN", "SLEWRATE", "PULLMODE", "HYSTERESIS", "CLAMP", "DIFFRESISTOR"]
            .iter()
            .filter_map(|n| kind.choices.get(&format!("{pin}.{n}")))
            .flat_map(|c| c.iter().flat_map(|(_, b)| b.iter().map(|b| (b.frame, b.bit))))
            .collect();
        let mut best: Option<(usize, &str)> = None;
        for (name, need) in own {
            let need: Vec<Bit> = need.iter().filter(|b| !other.contains(&(b.frame, b.bit))).copied().collect();
            if best.is_none_or(|b| b.0 < need.len()) && self.fits(bits, tile, &need) {
                best = Some((need.len(), name));
            }
        }
        let (count, name) = best?;
        let (way, kind) = name.split_once('_')?;
        let is_pair = kind.contains("LVDS") || kind.contains("LVPECL") || kind.contains("LVTTL33D") || kind.ends_with('D');
        Some((count > 0 && way != "INPUT", count > 0 && is_pair))
    }

    pub fn is(&self, bits: &Bits, tiles: &[&Tile], name: &str, value: &str) -> bool {
        self.choice(bits, tiles, name) == Some(value)
    }

    /// A number in tiles that belong together.
    pub fn word(&self, bits: &Bits, tiles: &[&Tile], name: &str) -> Option<u64> {
        let tables = Tables::get();
        let own: Vec<(&Tile, &Vec<Vec<Bit>>)> =
            tiles.iter().filter_map(|t| Some((*t, tables.kinds[usize::from(t.kind?)].words.get(name)?))).collect();
        let count = own.first()?.1.len();
        // Each tile may know only some of its bits.
        let is_high = |k: &usize| {
            let need: Vec<(&Tile, &Vec<Bit>)> = own.iter().filter_map(|(t, all)| Some((*t, all.get(*k)?))).filter(|(_, b)| !b.is_empty()).collect();
            !need.is_empty() && need.iter().all(|(t, b)| self.fits(bits, t, b))
        };
        Some((0..count).filter(is_high).fold(0, |v, k| v | 1 << k))
    }

    /// The wire that drives another one.
    pub fn driver(&self, bits: &Bits, to: Wire) -> Option<Wire> {
        let tables = Tables::get();
        if let Some(from) = self.wide(to) {
            return Some(from);
        }
        // Without bits it is only what is left if nothing was chosen.
        let mut best: Option<(usize, Wire)> = None;
        let size = self.die as u8;
        for sink in &tables.sinks[to.name as usize] {
            if sink.to.only != 0 && sink.to.only != size {
                continue;
            }
            let mut look = |x: i32, y: i32, tile: &Tile| {
                if tile.kind != Some(sink.kind) {
                    return;
                }
                for way in &sink.ways {
                    if best.is_some_and(|b| b.0 >= way.bits.len()) || !self.fits(bits, tile, &way.bits) {
                        continue;
                    }
                    let from = way.from;
                    if from.only != 0 && from.only != size {
                        continue;
                    }
                    let (x, y) = if from.is_wide { (0, 0) } else { (x + i32::from(from.x), y + i32::from(from.y)) };
                    best = Some((way.bits.len(), Wire { x: x as i16, y: y as i16, name: from.name }));
                }
            };
            if sink.to.is_wide {
                let high = self.rows as i32 + 1;
                for (place, all) in self.at.iter().enumerate() {
                    for t in all {
                        look(place as i32 / high, place as i32 % high, &self.tiles[*t as usize]);
                    }
                }
            } else {
                let (x, y) = (i32::from(to.x) - i32::from(sink.to.x), i32::from(to.y) - i32::from(sink.to.y));
                for t in self.here(x, y) {
                    look(x, y, &self.tiles[*t as usize]);
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The clock lines that go through a quarter of the chip, from tap to tap.
    fn wide(&self, to: Wire) -> Option<Wire> {
        let tables = Tables::get();
        let name = tables.names[to.name as usize].as_str();
        let (x, y) = (to.x as usize, to.y as usize);
        let quarter = |x: usize, y: usize| {
            self.quarters.iter().find(|(_, a)| (a.x.0..=a.x.1).contains(&x) && (a.y.0..=a.y.1).contains(&y)).map(|q| q.0.as_str())
        };
        let wire = |x: usize, y: usize, name: String| Some(Wire { x: x as i16, y: y as i16, name: tables.name(&name)? });
        if let Some(which) = name.strip_prefix("G_HPBX") {
            let (tap, side) = self.taps.iter().find_map(|t| {
                let of = |r: (usize, usize)| (r.0..=r.1).contains(&x);
                if of(t.left) { Some((t.at, 'L')) } else { of(t.right).then_some((t.at, 'R')) }
            })?;
            wire(tap, y, format!("{side}_HPBX{which}"))
        } else if name.starts_with("G_VPTX") {
            let quarter = quarter(x, y)?;
            let spine = self.spines.iter().find(|s| s.0 == quarter && s.1 == x)?;
            ((spine.2, spine.3) != (x, y)).then(|| Wire { x: spine.2 as i16, y: spine.3 as i16, name: to.name })
        } else if let Some(which) = name.strip_prefix("G_HPRX") {
            let which: usize = which.parse().ok()?;
            wire(0, 0, format!("G_{}PCLK{}", quarter(x, y)?, which / 100))
        } else {
            None
        }
    }
}
