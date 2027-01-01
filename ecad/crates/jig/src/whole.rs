//! From a board to the folder with all that somebody prints, buys, solders and drops on the controller board.

use crate::{Ask, Frame, Tester, Wants};
use ecad_bench::{GoesOn, Settings, filled};
use ecad_board::{Board, NetId};
use ecad_compute::Compute;
use ecad_library::Places;
use ecad_schematic::Design;
use ecad_space::{Finder, Shelf, Space};
use std::collections::BTreeMap;
use std::path::Path;

/// A frame with its wires and its program, before it is written.
pub struct Made {
    pub frame: Frame,
    pub tester: Tester,
    /// `Needles reach 23 of 24 nets, 95 %`.
    pub reach: String,
    /// The nets without a needle, by the reason.
    pub missed: Vec<(String, Vec<String>)>,
    /// A frame with the board in it, for a 3D program.
    step: String,
}

/// Works all out. `time` goes into the 3D file, such as `2027-01-01T00:00:00`.
pub fn make(
    board: Board, design: Option<&Design>, know: &Settings, ask: &Ask, wants: &Wants, compute: Compute, time: &str, goes_on: &GoesOn,
) -> Result<Made, String> {
    let board = filled(board)?;
    let name = |n: NetId| board.nets[n.0 as usize].clone();
    let mut wish = ask.wish();
    wish.without.extend(wants.without.iter().map(|n| name(*n)));
    let plan = ecad_probes::plan(&board, &wish);
    if plan.probes.is_empty() {
        return Err("no needle reaches this board from that side. Make new spots for them first".into());
    }
    let space = Space::new(&board, &mut Finder::new(Places::of_user(board.path.parent().unwrap_or(Path::new(".")))));
    let mut shelf = Shelf::new(None, compute, || {});
    shelf.fetch(&board, &space);
    shelf.finish();
    let mut frame = Frame::new(&board, &space, &shelf, &plan, ask)?;
    if let Some(open) = frame.printed().iter().find(|p| !p.is_closed()) {
        return Err(format!("the {} came out with a gap in its skin, so no printer could make it. Please report this board", open.name));
    }
    let touched = frame.touches(&board, 0.1);
    if !touched.is_empty() {
        frame.cautions.push(format!("The frame comes closer than 0.1 mm to {}. Look at frame.step before you print.", touched.join(", ")));
    }
    let guessed = space.parts.iter().filter(|p| p.is_guess && !p.is_left_out).map(|p| board.footprints[p.footprint as usize].reference());
    let guessed: Vec<&str> = guessed.filter(|n| !n.is_empty()).collect();
    if !guessed.is_empty() {
        frame.cautions.push(format!("Nothing tells how tall these are, so measure them before you print: {}.", guessed.join(", ")));
    }
    let tester = Tester::new(&board, design, know, &frame, wants, goes_on)?;
    let member = ecad_step::Member { name: &tester.name, board: &board, space: &space, shelf: &shelf, place: Default::default() };
    let step = ecad_step::write_all(&[member], &frame.solids(), "frame", time, Default::default()).text;
    let missed: BTreeMap<String, Vec<String>> = plan.missed_by_reason().into_iter().map(|(w, n)| (w.words().to_string(), n.into_iter().map(name).collect())).collect();
    Ok(Made { frame, tester, reach: plan.says(), missed: missed.into_iter().collect(), step })
}

impl Made {
    /// Writes the files into a folder and gives their names.
    pub fn save(&self, folder: &Path) -> std::io::Result<Vec<String>> {
        std::fs::create_dir_all(folder)?;
        let mut files: Vec<(String, Vec<u8>)> = vec![("BUILD.md".into(), self.guide().into_bytes())];
        files.extend(self.frame.printed().map(|p| (format!("{}.stl", p.name), p.stl())));
        files.push(("wires.csv".into(), self.tester.wires(&self.frame).into_bytes()));
        files.push(("wires.svg".into(), self.tester.drawing(&self.frame).into_bytes()));
        files.push(("tester.uf2".into(), self.tester.uf2()));
        files.push(("frame.step".into(), self.step.clone().into_bytes()));
        let paths: Vec<_> = files.iter().map(|(n, t)| (folder.join(n), t)).collect();
        ecad_save::write_all(&paths)?;
        Ok(files.into_iter().map(|f| f.0).collect())
    }

    fn guide(&self) -> String {
        let mut out = self.tester.guide(&self.frame);
        if !self.missed.is_empty() {
            out += "\n## Nets without a needle\n\n";
            self.missed.iter().for_each(|(why, nets)| out += &format!("- {}: {why}\n", nets.join(", ")));
        }
        out
    }

    pub fn cautions(&self) -> impl Iterator<Item = &String> {
        self.frame.cautions.iter().chain(&self.tester.cautions)
    }
}
