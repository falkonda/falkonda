//! `ecad body`: 3D models that belong to no part, such as a screw, a cable or a display.

use crate::track::{place, spot};
use ecad_board::{Board, Layer};
use ecad_geom::Angle;
use ecad_space::Loose;
use std::path::Path;
use std::process::ExitCode;

/// `ecad body BOARD [FILE X,Y] [--rise MM] [--turn X,Y] [--angle DEGREES] [--back] [-o OUT]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut out, mut rise, mut turn, mut angle, mut side) = (file, 0.0, [0.0; 2], 0.0, Layer::F_CU);
    let (mut model, mut at) = (None, None);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        let number = |v: &str| v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("{v} is no number"));
        match word {
            "-o" => out = value()?,
            "--back" => side = Layer::B_CU,
            "--rise" => rise = number(value()?)?,
            "--angle" => angle = number(value()?)?,
            "--turn" => {
                let v = value()?;
                let (x, y) = v.split_once(',').ok_or(format!("{v}: write the turns around x and y, such as 90,0"))?;
                turn = [number(x)?, number(y)?];
            }
            _ if word.starts_with("--") => return Err(format!("ecad body does not know {word}").into()),
            _ if model.is_none() => model = Some(word),
            _ if at.is_none() => at = Some(place(word).map_or_else(|| spot(&board, word), Ok)?),
            _ => return Err(format!("{word}: one model at a time").into()),
        }
    }
    let Some(model) = model else {
        list(&board);
        return Ok(ExitCode::SUCCESS);
    };
    let at = at.ok_or("name the place of its middle, such as 100,80")?;
    if !ecad_space::is_model(Path::new(model)) {
        return Err(format!("{model}: a STEP or VRML file is needed").into());
    }
    let bytes = std::fs::read(model).map_err(|e| format!("{model}: {e}"))?;
    let name = Path::new(model).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut loose = Loose::read(&name, &bytes).map_err(|why| format!("{model}: {}", why.english()))?;
    (loose.rise, loose.turn) = (rise, turn);
    board.edit("3D model", |e| {
        let node = loose.add(e, &name, &bytes, at, side)?;
        e.rotate(&[node], at, Angle(angle))
    })?;
    println!("{name}, {}", size(&loose));
    crate::track::save(&mut board, out)
}

fn size(l: &Loose) -> String {
    let [x, y, z] = l.size();
    format!("{x:.1} × {y:.1} × {z:.1} mm, {} mm over the board", l.rise)
}

fn list(board: &Board) {
    let all: Vec<_> = board.footprints.iter().filter_map(|f| Some((f, Loose::of(board, f)?))).collect();
    for (f, l) in &all {
        let side = if f.side == Layer::B_CU { "back" } else { "front" };
        println!("{}\t{}\t{}\t{side}", f.value(), crate::track::point(f.transform.translate), size(l));
    }
    if all.is_empty() {
        println!("Every 3D model on this board belongs to a part");
    }
}
