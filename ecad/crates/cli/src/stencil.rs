//! `ecad stencil`: a stencil for solder paste to print in 3D, or to cut out of foil.

use ecad_board::Board;
use ecad_geom::{Nm, format_mm, round};
use ecad_stencil::{How, stencil};
use std::path::Path;
use std::process::ExitCode;

/// `ecad stencil BOARD OUT.stl|OUT.svg [--back] [--thick MM] [--gap MM] [--wall MM] [--high MM] [--flat]`
pub fn run(file: &str, out: &str, words: &[&str]) -> crate::Outcome {
    let (out, mut how) = (Path::new(out), How::default());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut mm = |least: f64, most: f64| -> Result<Nm, String> {
            let said = words.next().and_then(|w| w.parse::<f64>().ok()).filter(|v| (least..=most).contains(v));
            said.map(|v| round(v * 1e6)).ok_or(format!("expected {least} to {most} mm after {word}"))
        };
        match word {
            "--back" => how.is_back = true,
            "--thick" => how.thick = mm(0.05, 1.0)?,
            "--gap" => how.gap = mm(0.05, 2.0)?,
            "--wall" => how.wall = mm(1.0, 50.0)?,
            "--high" => how.high = mm(0.2, 5.0)?,
            "--flat" => how.wall = 0,
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    let is = |ending: &str| out.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending));
    if !is("stl") && !is("svg") {
        return Err("the file to write has to end in .stl for a 3D printer or .svg for a cutter".into());
    }
    let board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let side = if how.is_back { "back" } else { "front" };
    let s = stencil(&board, how).ok_or(format!("there is no solder paste on the {side}, or the board has no closed outline"))?;
    let name = Path::new(file).file_stem().unwrap_or_default().to_string_lossy();
    if is("svg") { ecad_save::write(out, s.svg())? } else { ecad_save::write(out, s.stl(&name))? }
    let [w, h] = s.size().map(|v| format_mm(round(f64::from(v) / 1e5) * 100_000));
    println!("wrote {}: {} openings on the {side}, {w} × {h} mm", out.display(), s.count());
    if is("stl") {
        s.says().iter().for_each(|l| println!("  {l}"));
    }
    Ok(ExitCode::SUCCESS)
}
