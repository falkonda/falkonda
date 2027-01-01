//! `ecad coil`: a coil of tracks for a wanted inductance, as a footprint or on a board.

use ecad_art::{Needs, free_place};
use ecad_board::Board;
use ecad_geom::{Nm, Pt, format_mm, pt, round};
use ecad_simulate::{short, value};
use ecad_winding::{Form, Wanted, Winding};
use std::path::Path;
use std::process::ExitCode;

/// `ecad coil BOARD|OUT.kicad_mod [PART] [--value 4.7uH] [--turns N] [--size MM] [--width MM] [--gap MM] [--square] [--both]
/// [--at-frequency 13.56M] [--at X Y] [--try]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let is_part = file.to_lowercase().ends_with(".kicad_mod");
    let mut board = if is_part { None } else { Some(Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?) };
    let mut w = Winding::default();
    let (mut wanted, mut hertz, mut place, mut name, mut write) = (None, 100e3, None, None, true);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut number = |what: &str| -> Result<f64, String> {
            let said = words.next().map(|w| w.trim_end_matches("Hz").trim_end_matches('H')).and_then(value).filter(|v| v.is_finite() && *v >= 0.0);
            said.ok_or(format!("expected {what} after {word}"))
        };
        let mm = |v: f64| -> Nm { round(v.min(1000.0) * 1e6) };
        match word {
            "--value" => wanted = Some(number("an inductance such as 4.7uH")?),
            "--turns" => w.turns = (number("the number of turns")?.min(1000.0) * 2.0).round() / 2.0,
            "--size" => w.outer = mm(number("its diameter in mm")?),
            "--width" => w.width = mm(number("the width of its track in mm")?),
            "--gap" => w.gap = mm(number("the gap between two turns in mm")?),
            "--at-frequency" => hertz = number("a frequency such as 13.56M")?.clamp(10.0, 1e9),
            "--square" => w.form = Form::Square,
            "--both" => w.both = true,
            "--try" => write = false,
            "--at" => place = Some(pt(mm(number("two numbers")?), mm(number("two numbers")?))),
            other if other.starts_with("--") => return Err(format!("unknown option {other}").into()),
            other => name = Some(other),
        }
    }
    if let Some(b) = &board {
        w = w.on(b);
    }
    let most = w.most_turns();
    let (w, v) = match wanted {
        Some(henries) => w.for_inductance(&Wanted { henries, hertz }).map_err(|best| match best {
            Some(v) => format!(
                "a coil of {} mm has {}H at most. Make it larger with --size, take both sides with --both, or finer tracks with --width and --gap",
                format_mm(w.outer),
                short((v.henries * 1e9).round() / 1e9)
            ),
            None => "there is no room for one turn in this size".to_owned(),
        })?,
        None if !w.fits() => return Err(format!("that does not fit: {most} turns are the most on {} mm with this width and gap", format_mm(w.outer)).into()),
        None => (w, w.values(hertz)),
    };
    let three = |v: f64| if v > 0.0 { let d = 10f64.powf(2.0 - v.log10().floor()); (v * d).round() / d } else { v };
    println!(
        "{}H and {} ohms at {}Hz, {} turns{}, {} mm across with {} mm free inside, {:.0} mm of track",
        short(three(v.henries)),
        three(v.ohms),
        short(hertz),
        w.turns,
        if w.both { " on each side" } else { "" },
        format_mm(w.outer),
        format_mm(round(f64::from(w.inner()) / 1e4) * 10_000),
        v.length
    );
    println!("calculated without other copper near it: ground below it takes much of that away");
    let text = format!("{}H", short(three(v.henries)));
    if !write {
        return Ok(ExitCode::SUCCESS);
    }
    let Some(board) = &mut board else {
        ecad_save::write(Path::new(file), w.footprint(&text))?;
        println!("wrote {file}");
        return Ok(ExitCode::SUCCESS);
    };
    let old = match name {
        Some(name) => {
            let part = board.footprints.iter().find(|f| f.reference().eq_ignore_ascii_case(name));
            let part = part.ok_or(format!("there is no part {name} on the board"))?;
            if part.pads.iter().filter(|p| !matches!(p.number.as_str(), "1" | "2" | "3" | "")).count() > 0 {
                return Err(format!("{name} has other pads than 1 and 2, so it is no coil").into());
            }
            Some(part.node)
        }
        None => None,
    };
    let edge = ecad_draft::board_edge(board);
    let middle = if edge.is_empty() { Pt::default() } else { pt(edge.min.x / 2 + edge.max.x / 2, edge.min.y / 2 + edge.max.y / 2) };
    let side = w.outer + 2 * w.width + 2_000_000;
    let at = match (place, old) {
        (Some(at), _) => at,
        (None, Some(_)) => Pt::default(),
        (None, None) => {
            let needs = Needs { size: [side; 2], is_back: false, no_tracks: true, room: 200_000 };
            free_place(board, &needs, middle).ok_or("there is no free place of this size on the board. Say where with --at X Y")?
        }
    };
    board.edit("Coil of tracks", |e| ecad_winding::add(e, &w, &text, at, old))?;
    crate::track::save(board, file)
}
