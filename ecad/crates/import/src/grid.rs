//! The grid that pins and wires of a schematic are on.

use crate::schematic::{Schematic, SymbolThing};
use ecad_geom::{Nm, Pt, pt};

/// KiCad's own, 50 mil.
const USUAL: Nm = 1_270_000;

/// Finer ones are none.
const FINEST: Nm = 100_000;

/// Grids that people draw on, for drawings that would fit a coarser one.
const KNOWN: [Nm; 3] = [USUAL, 1_250_000, 1_000_000];

fn common(a: Nm, b: Nm) -> Nm {
    if b == 0 { a.abs() } else { common(b, a % b) }
}

impl Schematic {
    /// Finds the grid that everything is on, where it is not the usual one, such as in drawings
    /// made in millimetres. KiCad complains about all pins beside its grid.
    pub fn settle_grid(&mut self) {
        let ends: Vec<Vec<Pt>> = (0..self.pages.len()).map(|i| self.ends(i)).collect();
        let mut grid: Nm = 0;
        for page in &ends {
            let Some(first) = page.first() else { continue };
            for p in page {
                let d = *p - *first;
                grid = common(common(grid, d.x), d.y);
            }
        }
        let is_on = |p: &Pt, grid: Nm| p.x % grid == 0 && p.y % grid == 0;
        if grid < FINEST || ends.iter().flatten().all(|p| is_on(p, USUAL)) {
            return;
        }
        let grid = KNOWN.into_iter().find(|k| grid % k == 0).unwrap_or(grid);
        for (page, ends) in self.pages.iter_mut().zip(&ends) {
            if let Some(p) = ends.first() {
                page.shift(pt(-p.x.rem_euclid(grid), -p.y.rem_euclid(grid)));
            }
        }
        self.grid = Some(grid).filter(|g| *g != USUAL);
    }

    /// Where wires end, and all pins.
    fn ends(&self, page: usize) -> Vec<Pt> {
        let page = &self.pages[page];
        let mut out: Vec<Pt> = page.wires.iter().flat_map(|w| [w.from, w.to]).collect();
        for p in &page.parts {
            for i in self.symbols[p.symbol].items.iter().filter(|i| i.unit == 0 || i.unit == p.unit) {
                if let SymbolThing::Pin(pin) = &i.thing {
                    out.push(p.at + p.turn.apply(pin.at));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::schematic::{Page, Pen, Schematic, Wire};
    use ecad_geom::pt;

    #[test]
    fn millimetres() {
        let of = |x: [i32; 3]| {
            let wire = |from, to| Wire { from: pt(from, 5_000), to: pt(to, 5_000), bus: false, pen: Pen::default() };
            let page = Page { wires: vec![wire(x[0], x[1]), wire(x[1], x[2])], ..Page::default() };
            let mut s = Schematic { pages: vec![page], ..Schematic::default() };
            s.settle_grid();
            (s.grid, s.pages[0].wires[0].from)
        };
        assert_eq!(of([10_000, 2_510_000, 6_260_000]), (Some(1_250_000), pt(0, 0)));
        assert_eq!(of([10_000, 2_550_000, 5_090_000]), (None, pt(0, 0)));
        // On no grid at all.
        assert_eq!(of([10_000, 2_550_300, 5_090_000]), (None, pt(10_000, 5_000)));
    }
}
