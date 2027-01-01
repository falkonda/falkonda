//! Rounds whose radius changes along the edge: which size stands where.
use ecad_say::say;
use crate::fault::{Do, Fault, Mend, no};
use crate::run::{Run, mm};
use app_doc::steps::{Key, Num, Vary};
use app_doc::At;
use kern_script::kernel::Law;

/// The sizes along a run of edges, and along one that comes back to its start.
pub struct Widths { pub open: Law, pub rim: Law }

impl Widths {
    pub fn of(&self, rim: bool) -> Law { if rim { self.rim.clone() } else { self.open.clone() } }
}

/// From the numbers at the start, at the end and between, these with their places from 0 to 1 in any order.
pub fn widths(r: f64, to: f64, by: &[[f64; 2]], soft: bool) -> Widths {
    let mut by = by.to_vec();
    by.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let law = |end: f64| Law { at: std::iter::once([0.0, r]).chain(by.iter().copied()).chain([[1.0, end]]).collect(), smooth: soft };
    Widths { open: law(to), rim: law(r) }
}

impl Run<'_> {
    pub(crate) fn widths(&self, id: u32, r: f64, v: &Vary) -> Do<Widths> {
        let size = |k: Key, n: &Num| -> Do<f64> {
            let x = self.num(n)?;
            if x > 1e-6 { return Ok(x); }
            Err(Fault::new(say!("The size has to be more than zero")).fix(say!("Use {}", mm(1.0)), Mend::Set(At::Step(id, k), 1.0)).into())
        };
        let to = size(Key::new("r2"), &v.to)?;
        let mut by: Vec<[f64; 2]> = vec![];
        for (i, w) in v.by.iter().enumerate() {
            let at = self.num(&w.at)?;
            if !(at > 1e-6 && at < 100.0 - 1e-6) { return Err(Fault::new(say!("A place between the ends is more than 0 and less than 100 percent")).fix(say!("Put it in the middle"), Mend::Set(At::Step(id, Key("at", i as u32)), 50.0)).into()); }
            if by.iter().any(|b| (b[0] - at / 100.0).abs() < 1e-6) { return no(say!("Two radii stand at {} percent", app_doc::sums::number(at))); }
            by.push([at / 100.0, size(Key("wide", i as u32), &w.r)?]);
        }
        Ok(widths(r, to, &by, v.soft))
    }
}
