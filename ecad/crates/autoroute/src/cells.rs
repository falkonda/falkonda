//! What is at each point of all sheets of tracks and maps of vias. A board with 22 layers has more than a billion of them, so
//! each takes two bytes, and the nets that have points for themselves stand in tables that sheets share.

use rayon::prelude::*;

/// Stands for all nets, and for none.
pub const FREE: u32 = 0;
pub const BLOCKED: u32 = 0xffff;

/// The lower two bits of a cell say who can be there: all nets, only the one in the table of its sheet, only the one in
/// the list of its sheet, or none.
const WHO: u16 = 3;
const ALL: u16 = 0;
const IN_TABLE: u16 = 1;
const IN_LIST: u16 = 2;
const NONE: u16 = 3;
/// Above that, one bit for each step to a neighbour that something is in the way of: right, down right, down, and down left.
const STEPS_AT: u32 = 2;
/// And above, how many other nets are in the way.
const USES_AT: u32 = 6;
const ONE_USE: u16 = 1 << USES_AT;

/// While they are drawn, cells have the net in the lower 16 bits, or one of the two above, and from here on those for steps.
pub const STEP_BITS: u32 = 16;

#[derive(Clone, Debug, Default)]
pub struct Cells {
    /// Points on each sheet.
    size: usize,
    /// In one piece, the system gets it back right away.
    cells: Vec<u16>,
    /// What they are while it is [packed](Cells::pack): for each sheet, how many of the same cell follow each other.
    packed: Vec<Vec<(u16, u32)>>,
    /// Nets that have points for themselves, with the group of sheets that they are for.
    tables: Vec<(usize, Vec<u16>)>,
    /// For each sheet, its table.
    table_of: Vec<u16>,
    /// For each sheet, the points with another net than the table has, in order.
    lists: Vec<Vec<(u32, u16)>>,
}

/// The cells of one sheet.
#[derive(Clone, Copy)]
pub struct Points<'a> {
    cells: &'a [u16],
    table: &'a [u16],
    list: &'a [(u32, u16)],
}

impl Points<'_> {
    /// The net that can be at a point, or [`FREE`] or [`BLOCKED`].
    #[inline]
    pub fn owner(&self, i: usize) -> u32 {
        match self.cells[i] & WHO {
            ALL => FREE,
            IN_TABLE => self.table[i] as u32,
            IN_LIST => self.list.binary_search_by_key(&(i as u32), |l| l.0).map_or(BLOCKED, |k| self.list[k].1 as u32),
            _ => BLOCKED,
        }
    }

    /// Whether nothing that does not move keeps a net from a point.
    #[inline]
    pub fn is_open(&self, i: usize, net: u32) -> bool {
        match self.cells[i] & WHO {
            ALL => true,
            NONE => false,
            _ => self.owner(i) == net,
        }
    }

    /// Whether that is so for all nets.
    #[inline]
    pub fn is_free(&self, i: usize) -> bool {
        self.cells[i] & WHO == ALL
    }

    /// How many nets are counted there.
    #[inline]
    pub fn uses(&self, i: usize) -> u32 {
        (self.cells[i] >> USES_AT) as u32
    }

    /// Whether something that does not move is in the way of one of the first four steps from there.
    #[inline]
    pub fn is_shut(&self, i: usize, step: usize) -> bool {
        self.cells[i] >> (STEPS_AT + step as u32) & 1 == 1
    }
}

impl Cells {
    pub fn new(size: usize, sheets: usize) -> Cells {
        Cells { size, cells: vec![0; sheets * size], table_of: vec![0; sheets], lists: vec![Vec::new(); sheets], ..Cells::default() }
    }

    #[inline]
    pub fn sheet(&self, number: usize) -> Points<'_> {
        let table = self.tables.get(self.table_of[number] as usize).map_or(&[][..], |t| &t.1);
        Points { cells: &self.cells[number * self.size..][..self.size], table, list: &self.lists[number] }
    }

    /// Takes over a sheet as it was drawn. Those of a group mostly have the same nets at the same points.
    pub fn set(&mut self, number: usize, group: usize, drawn: &[u32]) {
        /// Of so many points, one may stand in the list.
        const FEW: usize = 500;
        let net_of = |cell: u32| Some((cell & BLOCKED) as u16).filter(|&n| n as u32 != FREE && n as u32 != BLOCKED);
        let has_other = |&(&cell, &net): &(&u32, &u16)| net != 0 && net_of(cell).is_some_and(|n| n != net);
        let others = |table: &[u16]| drawn.par_iter().zip(table).with_min_len(10_000).filter(has_other).count();
        let known = self.tables.iter().enumerate().filter(|t| t.1.0 == group).map(|(k, t)| (others(&t.1), k)).min();
        let k = known.filter(|k| k.0 <= self.size / FEW).map_or(self.tables.len(), |k| k.1);
        if k == self.tables.len() {
            self.tables.push((group, vec![0; self.size]));
        }
        self.table_of[number] = k as u16;
        let table = &mut self.tables[k].1;
        let mut list = Vec::new();
        for (i, (cell, &from)) in self.cells[number * self.size..][..self.size].iter_mut().zip(drawn).enumerate() {
            let who = match net_of(from) {
                None if from & BLOCKED == FREE => ALL,
                None => NONE,
                Some(net) if table[i] == 0 || table[i] == net => {
                    table[i] = net;
                    IN_TABLE
                }
                Some(net) => {
                    list.push((i as u32, net));
                    IN_LIST
                }
            };
            *cell = who | ((from >> STEP_BITS & 15) as u16) << STEPS_AT;
        }
        list.shrink_to_fit();
        self.lists[number] = list;
    }

    /// The bytes of the cells, of the tables, and of the lists.
    pub fn bytes(&self) -> [usize; 3] {
        let packed = self.packed.iter().map(|p| p.len() * 8).sum::<usize>();
        [self.cells.len() * 2 + packed, self.tables.iter().map(|t| t.1.len() * 2).sum(), self.lists.iter().map(|l| l.len() * 8).sum()]
    }

    /// Counts one net more or less at some points, which go on through the sheets.
    pub fn count(&mut self, points: std::ops::Range<usize>, more: bool) {
        let one = if more { ONE_USE } else { ONE_USE.wrapping_neg() };
        self.cells[points].iter_mut().for_each(|c| *c = c.wrapping_add(one));
    }

    /// Closes points for all nets, and notes who could be there.
    pub fn block(&mut self, points: std::ops::Range<usize>, before: &mut Vec<u8>) {
        let cells = &mut self.cells[points];
        before.extend(cells.iter().map(|&c| (c & WHO) as u8));
        cells.iter_mut().for_each(|c| *c |= NONE);
    }

    /// Lets those in again that could be there before.
    pub fn unblock(&mut self, points: std::ops::Range<usize>, before: &[u8]) {
        self.cells[points].iter_mut().zip(before).for_each(|(c, &was)| *c = *c & !WHO | was as u16);
    }

    /// Makes itself small while nobody needs it. A row mostly has many of the same cells next to each other.
    pub fn pack(&mut self) {
        let cells = std::mem::take(&mut self.cells);
        let runs = |sheet: &[u16]| {
            let mut runs: Vec<(u16, u32)> = sheet.chunk_by(|a, b| a == b).map(|run| (run[0], run.len() as u32)).collect();
            runs.shrink_to_fit();
            runs
        };
        if !cells.is_empty() {
            self.packed = cells.par_chunks(self.size).map(runs).collect();
        }
    }

    /// Makes it usable again after that.
    pub fn unpack(&mut self) {
        let packed = std::mem::take(&mut self.packed);
        if packed.is_empty() {
            return;
        }
        self.cells = vec![0; packed.len() * self.size];
        self.cells.par_chunks_mut(self.size).zip(packed).for_each(|(mut cells, runs)| {
            for (cell, count) in runs {
                let (now, rest) = cells.split_at_mut(count as usize);
                now.fill(cell);
                cells = rest;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two sheets of a group: free, one net, another net on the second, and closed with a step in the way.
    fn two() -> Cells {
        let mut cells = Cells::new(1000, 2);
        let mut drawn = vec![FREE; 1000];
        drawn[1] = 7;
        drawn[2] = 7;
        drawn[3] = BLOCKED | 0b0100 << STEP_BITS;
        cells.set(0, 0, &drawn);
        drawn[2] = 9;
        cells.set(1, 0, &drawn);
        cells
    }

    #[test]
    fn sheets_share_a_table() {
        let cells = two();
        assert_eq!(cells.tables.len(), 1);
        assert_eq!([0, 1, 2, 3].map(|i| cells.sheet(0).owner(i)), [FREE, 7, 7, BLOCKED]);
        assert_eq!([0, 1, 2, 3].map(|i| cells.sheet(1).owner(i)), [FREE, 7, 9, BLOCKED]);
        assert_eq!([0, 1, 2, 3].map(|i| cells.sheet(1).is_open(i, 9)), [true, false, true, false]);
        assert_eq!([0, 1, 2, 3].map(|step| cells.sheet(1).is_shut(3, step)), [false, false, true, false]);
    }

    #[test]
    fn nets_come_and_go() {
        let mut cells = two();
        cells.count(1000..1004, true);
        cells.count(1002..1004, true);
        assert_eq!([0, 1, 2, 3, 4].map(|i| cells.sheet(1).uses(i)), [1, 1, 2, 2, 0]);
        let mut before = Vec::new();
        cells.block(1000..1003, &mut before);
        assert!((0..3).all(|i| cells.sheet(1).owner(i) == BLOCKED));
        cells.pack();
        cells.unpack();
        cells.unblock(1000..1003, &before);
        assert_eq!([0, 1, 2, 3].map(|i| cells.sheet(1).owner(i)), [FREE, 7, 9, BLOCKED]);
        cells.count(1002..1004, false);
        assert_eq!([0, 1, 2, 3, 4].map(|i| cells.sheet(1).uses(i)), [1, 1, 1, 1, 0]);
        assert_eq!(cells.sheet(0).uses(0), 0);
    }
}
