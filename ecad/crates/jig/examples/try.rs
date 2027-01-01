//! Makes the frames of boards and tells what is wrong with them: `try OUT BOARD...`. With `--spots` new places for
//! needles are put on each board first, in memory.
use ecad_board::Board;
use ecad_compute::{Choice, Compute};
use ecad_jig::{Ask, Frame};
use ecad_library::Places;
use ecad_space::{Finder, Shelf, Space};
use std::path::Path;

fn main() {
    let (flags, words): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let out = Path::new(&words[0]);
    for file in &words[1..] {
        let path = Path::new(file);
        let name = path.file_stem().unwrap().to_string_lossy();
        let mut board = Board::open(path).unwrap();
        let ask = Ask { side: if flags.iter().any(|f| f == "--front") { ecad_board::Layer::F_CU } else { Ask::default().side }, needles: if flags.iter().any(|f| f == "--long") { ecad_jig::Needles::Long } else { ecad_jig::Needles::Short }, ..Ask::default() };
        let mut wish = ask.wish();
        if flags.iter().any(|f| f == "--spots") {
            wish.add = Some(5_000_000);
            let plan = ecad_probes::plan(&board, &wish);
            ecad_probes::add(&mut board, &plan).unwrap();
            wish.add = None;
        }
        let plan = ecad_probes::plan(&board, &wish);
        let space = Space::new(&board, &mut Finder::new(Places::of_user(path.parent().unwrap())));
        let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
        shelf.fetch(&board, &space);
        shelf.finish();
        println!("{name}: {}", plan.says());
        let start = std::time::Instant::now();
        let frame = match Frame::new(&board, &space, &shelf, &plan, &ask) {
            Ok(f) => f,
            Err(e) => { println!("  {e}"); continue }
        };
        let (off, play) = frame.off(ask.wider);
        println!("  {} needles, {:.0} N, {:?}, {} fingers, {} stops, rods {} mm, off {off:.4} mm, play {play:.2} mm, {:.1} s", frame.needles.len(), frame.force, frame.held, frame.fingers, frame.stops, frame.rods, start.elapsed().as_secs_f32());
        for p in frame.printed() {
            let [x, y, z] = p.size();
            println!("  {:6} closed {} pieces {} hangs {:.3} mm², {x:.1} x {y:.1} x {z:.1} mm, {:.0} cm³", p.name, p.is_closed(), p.pieces(), p.hangs(), p.volume());
            std::fs::create_dir_all(out.join(&*name)).unwrap();
            std::fs::write(out.join(&*name).join(format!("{}.stl", p.name)), p.stl()).unwrap();
        }
        let touches = frame.touches(&board, 0.2);
        println!("  touches: {touches:?}");
        frame.cautions.iter().for_each(|c| println!("  ! {c}"));
        let loose = frame.solids();
        let member = ecad_step::Member { name: &name, board: &board, space: &space, shelf: &shelf, place: Default::default() };
        let w = ecad_step::write_all(&[member], &loose, "frame", "2027-01-01T00:00:00", Default::default());
        std::fs::write(out.join(&*name).join("frame.step"), w.text).unwrap();
    }
}
