//! The lists that a board file is made of.

use super::rules::CLASS;
use ecad_import::letters::latin;

/// `00 FF`, then the version.
pub const HEAD: [u8; 2] = [0x00, 0xff];
/// The versions there were files of. In between lie PADS 9.5 and VX.2.
const VERSIONS: std::ops::RangeInclusive<u16> = 0x2021..=0x2027;
/// Where the table of lists begins, and how long its entries are.
const TABLE: usize = 6;
const ENTRY: usize = 16;
/// The list that begins behind the ones about rules, which the table does not count.
const BEHIND_RULES: usize = 49;
/// How many bytes of rules there can be at most.
const MOST_RULES: usize = 4_000_000;

/// The lists whose use is known.
pub mod list {
    pub const SETUP: usize = 3;
    pub const STACKS: usize = 4;
    pub const PADS: usize = 5;
    pub const TEXTS: usize = 8;
    pub const LETTERS: usize = 9;
    pub const DRAWINGS: usize = 10;
    pub const PIECES: usize = 11;
    pub const CORNERS: usize = 12;
    pub const ARCS: usize = 13;
    pub const DECALS: usize = 14;
    pub const PINS: usize = 15;
    pub const PIN_STACKS: usize = 16;
    pub const TYPES: usize = 17;
    pub const GATES: usize = 18;
    pub const GATE_PINS: usize = 19;
    /// Pins that have the same net in every part of a type. Never filled in the files seen.
    pub const NET_PINS: usize = 20;
    pub const PIN_NAMES: usize = 21;
    pub const PARTS: usize = 22;
    pub const NETS: usize = 23;
    pub const LINKS: usize = 24;
    /// The pages of memory that things lay on.
    pub const PAGES: usize = 26;
    /// How many ends of tracks each layer has, and where they are.
    pub const LAYER_ENDS: usize = 27;
    pub const ENDS_ON_LAYERS: usize = 29;
    /// The numbers of the layers, one after the other.
    pub const COUNT: usize = 50;
    pub const POURS: usize = 52;
    pub const POUR_PIECES: usize = 53;
    pub const POUR_CORNERS: usize = 54;
    pub const POUR_ARCS: usize = 55;
    pub const TREE: usize = 56;
    pub const WORDS: usize = 57;
    pub const JOINTS: usize = 60;
    pub const ENDS: usize = 61;
    pub const TRACKS: usize = 62;
    pub const TRACK_POINTS: usize = 64;
    pub const RULES: usize = 67;
    pub const CLUSTERS: usize = 68;
    pub const LAYERS: usize = 69;
}

/// One record. What lies behind its end is nought.
#[derive(Clone, Copy)]
pub struct Record<'a>(pub &'a [u8]);

impl Record<'_> {
    pub fn byte(self, at: usize) -> u8 {
        self.0.get(at).copied().unwrap_or_default()
    }

    /// The number at a word of four bytes.
    pub fn int(self, i: usize) -> i32 {
        i32::from_le_bytes([0, 1, 2, 3].map(|b| self.byte(4 * i + b)))
    }

    pub fn float(self, i: usize) -> f64 {
        // The shortest number that means the same: 3.3 and not 3.299999952.
        f32::from_bits(self.int(i) as u32).to_string().parse().unwrap_or_default()
    }

    /// As a place in a list, if it is one.
    pub fn index(self, i: usize) -> Option<usize> {
        usize::try_from(self.int(i)).ok()
    }

    /// Up to the first zero.
    pub fn text(self, from: usize, most: usize) -> String {
        let all = self.0.get(from..self.0.len().min(from.saturating_add(most)));
        latin(all.unwrap_or_default().split(|b| *b == 0).next().unwrap_or_default())
    }
}

pub struct File<'a> {
    pub version: u16,
    lists: Vec<(&'a [u8], usize)>,
    /// The rules and the classes of nets, which the table does not count.
    pub rules: &'a [u8],
    pub classes: &'a [u8],
}

pub fn version(data: &[u8]) -> u16 {
    u16::from_le_bytes([2, 3].map(|i| data.get(i).copied().unwrap_or_default()))
}

pub fn is_known(version: u16) -> bool {
    VERSIONS.contains(&version)
}

impl<'a> File<'a> {
    pub fn open(data: &'a [u8]) -> Option<File<'a>> {
        let version = version(data);
        if !data.starts_with(&HEAD) || !is_known(version) {
            return None;
        }
        let entry = |i: usize| {
            let at = TABLE + i * ENTRY;
            data.get(at..at + ENTRY).map(Record)
        };
        // The second entry is about the table itself.
        let count = entry(1)?.index(1).filter(|n| (70..=128).contains(n))?;
        let mut at = TABLE + count * ENTRY;
        let mut places = vec![(0, 0, 1)];
        places.push((0, 0, 1));
        for i in 2..count {
            let e = entry(i)?;
            let (records, bytes) = (e.index(1)?, if e.int(1) == 0 { 0 } else { e.index(2)? });
            let step = bytes.checked_div(records).unwrap_or(1);
            if step == 0 || step * records != bytes || at.checked_add(bytes)? > data.len() {
                return None;
            }
            places.push((at, bytes, step));
            at += bytes;
        }
        let end = data.len();
        let shifted = |list: usize, by: usize| {
            let (at, bytes, step) = places[list];
            Some((data.get(at + by..(at + by).checked_add(bytes)?)?, step))
        };
        // Rules have no count, so what comes after them is found by what it must look like.
        let rules = (0..MOST_RULES.min(end)).step_by(4).find(|by| {
            let numbered = |(d, _): (&[u8], usize)| {
                d.as_chunks::<2>().0.iter().enumerate().all(|(i, b)| *b == (i as u16).to_le_bytes())
            };
            shifted(list::COUNT, *by).is_some_and(numbered)
                && is_tree(shifted(list::TREE, *by), shifted(list::WORDS, *by))
        })?;
        let classes = (0..4096).map(|n| rules + n * CLASS).find(|by| {
            let Some((d, step)) = shifted(list::RULES, *by) else { return false };
            d.chunks_exact(step).map(Record).all(|r| {
                (40..49).contains(&r.int(0)) && (1..=128).contains(&r.int(2)) && r.int(6) >= 0
            })
        });
        let mut lists = Vec::with_capacity(count);
        for i in 0..count {
            let by = match i {
                ..BEHIND_RULES => 0,
                BEHIND_RULES..list::RULES => rules,
                _ => classes.unwrap_or(rules),
            };
            lists.push(shifted(i, by).unwrap_or_default());
        }
        let behind = |list: usize, by: usize| places[list].0 + by;
        let start = places[BEHIND_RULES].0;
        let classes_at = behind(list::RULES, rules);
        Some(File {
            version,
            lists,
            rules: data.get(start..behind(BEHIND_RULES, rules)).unwrap_or_default(),
            classes: classes.and_then(|c| data.get(classes_at..behind(list::RULES, c))).unwrap_or_default(),
        })
    }

    pub fn all(&self, list: usize) -> impl ExactSizeIterator<Item = Record<'a>> + use<'a> {
        let (data, step) = self.lists.get(list).copied().unwrap_or_default();
        data.chunks_exact(step.max(1)).map(Record)
    }

    pub fn get(&self, list: usize, i: usize) -> Option<Record<'a>> {
        let (data, step) = self.lists.get(list).copied()?;
        let at = i.checked_mul(step)?;
        data.get(at..at.checked_add(step)?).filter(|r| !r.is_empty()).map(Record)
    }

    /// The record that a word of another one says.
    pub fn of(&self, list: usize, r: Record, word: usize) -> Option<Record<'a>> {
        self.get(list, r.index(word)?)
    }

    pub fn some(
        &self,
        list: usize,
        first: Option<usize>,
        count: Option<usize>,
    ) -> impl Iterator<Item = Record<'a>> + '_ {
        let first = first.unwrap_or(usize::MAX);
        let count = count.unwrap_or_default();
        (first..first.saturating_add(count)).map_while(move |i| self.get(list, i))
    }

    pub fn count(&self, list: usize) -> usize {
        self.all(list).len()
    }

    /// A text in a list of letters.
    pub fn text(&self, list: usize, at: usize, most: usize) -> String {
        let data = self.lists.get(list).map_or(&[][..], |l| l.0);
        Record(data).text(at, most)
    }
}

/// Whether two lists are a tree and its words.
fn is_tree(tree: Option<(&[u8], usize)>, words: Option<(&[u8], usize)>) -> bool {
    let (Some((tree, step)), Some((words, _))) = (tree, words) else { return false };
    let count = tree.len() / step.max(1);
    tree.chunks_exact(step.max(1)).map(Record).all(|r| {
        let short = |at: usize| usize::from(u16::from_le_bytes([r.byte(at), r.byte(at + 1)]));
        let linked = |at: usize| short(at) == 0xffff || short(at) < count;
        let end = r.index(0).map(|o| o + short(4));
        end.is_some_and(|e| e <= words.len()) && [6, 8, 10].into_iter().all(linked)
    })
}
