//! `ecad keyboard`: the switches of a board go where a layout says.

use ecad_board::Board;
use ecad_geom::format_mm;
use ecad_switches::How;
use std::path::Path;

/// `ecad keyboard BOARD LAYOUT.json [--pitch X [Y]] [--leave-diodes] [--leave-tracks] [--try] [--anyway]`
pub fn run(file: &str, layout: &str, words: &[&str]) -> crate::Outcome {
    let old = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let text = std::fs::read(layout).map_err(|e| format!("{layout}: {e}"))?;
    let keys = ecad_switches::read(&String::from_utf8_lossy(&text)).map_err(|e| format!("{layout}: {e}"))?;
    let mut how = How { pitch: ecad_switches::usual_pitch(&old), diodes: true };
    let (mut follow, mut write, mut anyway) = (true, true, false);
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        match *word {
            "--pitch" => {
                let mut mm = || words.next_if(|w| w.parse::<f64>().is_ok_and(|v| (5.0..=100.0).contains(&v)))?.parse::<f64>().ok();
                let x = mm().ok_or("expected a distance in mm after --pitch, from 5 to 100")?;
                how.pitch = [x, mm().unwrap_or(x)].map(|v| ecad_geom::round(v * 1e6));
            }
            "--leave-diodes" => how.diodes = false,
            "--leave-tracks" => follow = false,
            "--try" => write = false,
            "--anyway" => anyway = true,
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let plan = ecad_switches::plan(&old, &keys, &how)?;
    if plan.switches == 0 {
        return Err("there are no switches on this board. `ecad update` brings them over from the schematic".into());
    }
    let by = if plan.by_matrix { "by the rows and columns of the matrix" } else { "in the order of their numbers" };
    println!("{} switches and {} diodes, {by}", plan.switches, plan.diodes);
    println!("{:.1} x {:.1} mm, {} x {} mm from key to key", f64::from(plan.size[0]) / 1e6, f64::from(plan.size[1]) / 1e6, format_mm(how.pitch[0]), format_mm(how.pitch[1]));
    if keys.others > 0 {
        println!("{} keys of other choices in the file are left out", keys.others);
    }
    if !plan.open.is_empty() {
        println!("no switch on the board for: {}", plan.open.join(", "));
    }
    if !plan.over.is_empty() {
        println!("no key in the layout for: {}", plan.over.join(", "));
    }
    crate::line_up::finish(&old, &plan.moves, "Keyboard layout", file, [follow, write, anyway])
}
