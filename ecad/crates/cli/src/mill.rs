//! `ecad mill`: G-code for a board that is milled at home.

use ecad_board::Board;
use ecad_geom::{Nm, format_mm, round};
use ecad_mill::How;
use std::path::Path;
use std::process::ExitCode;

/// `ecad mill BOARD [FOLDER] [--cut MM | --bit DEGREES TIP] [--depth MM] [--clear MM] [--edge MM] [--step MM] [--tabs N]
/// [--widest-drill MM] [--feeds COPPER BOARD DOWN] [--spindle N] [--anyway]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut how, mut folder, mut bit, mut anyway) = (How::default(), None, None, false);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut number = || -> Result<f64, String> {
            let said = words.next().and_then(|w| w.parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
            said.ok_or(format!("expected a number after {word}"))
        };
        let mm = |v: f64| -> Nm { round(v.min(1000.0) * 1e6) };
        match word {
            "--cut" => how.cut = mm(number()?),
            "--bit" => bit = Some([number()?, number()?]),
            "--depth" => how.depth = mm(number()?),
            "--clear" => how.clear = mm(number()?),
            "--edge" => how.edge = mm(number()?),
            "--step" => how.step = mm(number()?),
            "--tabs" => how.tabs = number()?.min(100.0) as usize,
            "--widest-drill" => how.drill = mm(number()?),
            "--feeds" => how.feeds = [number()? as u32, number()? as u32, number()? as u32],
            "--spindle" => how.spindle = number()? as u32,
            "--anyway" => anyway = true,
            other if other.starts_with("--") => return Err(format!("unknown option {other}").into()),
            other => folder = Some(Path::new(other).to_owned()),
        }
    }
    if let Some([degrees, tip]) = bit {
        how = how.with_bit(degrees, tip);
    }
    if how.cut < 20_000 || how.edge < 200_000 || how.step < 50_000 {
        return Err("a cutter that narrow, or a step that small, can't be meant".into());
    }
    let job = ecad_mill::job(&board, &how).ok_or("the board has no closed outline, so nobody knows where it ends")?;
    let side = |s: ecad_mill::Side| s.word();
    for j in job.joined.iter().take(20) {
        println!(
            "{}: {} and {} are only {} mm apart at {}, {}, and the cut is {} mm wide",
            side(j.side),
            j.nets[0],
            j.nets[1],
            format_mm(j.gap / 1000 * 1000),
            format_mm(j.at.x),
            format_mm(j.at.y),
            format_mm(how.cut)
        );
    }
    if !job.joined.is_empty() && !anyway {
        return Err(format!("{} places would stay joined, so nothing was written. Take a finer bit, cut less deep, or say --anyway", job.joined.len()).into());
    }
    let path = Path::new(file);
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let folder = folder.unwrap_or_else(|| path.with_file_name(format!("{name} milling")));
    std::fs::create_dir_all(&folder)?;
    for f in &job.files {
        let to = folder.join(format!("{name}-{}.nc", f.name));
        ecad_save::write(&to, &f.text)?;
        println!("{}: {}, about {:.0} min", to.display(), f.tool, f.minutes.max(1.0));
    }
    job.says().iter().for_each(|s| println!("{s}"));
    Ok(ExitCode::SUCCESS)
}
