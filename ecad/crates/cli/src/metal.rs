//! Boards on a sheet of aluminium: `ecad aluminium`.

use crate::Outcome;
use ecad_board::Board;
use ecad_metal::{COPPERS, CONDUCTS, INSULATIONS, Metal, THICKNESSES, check, make, settle, unmake, warnings};
use serde_json::json;
use std::path::Path;
use std::process::ExitCode;

/// What a person says about such a board. The rest is usual.
#[derive(Default)]
pub struct Taken {
    metal: Metal,
    mask: Option<String>,
    is_said: bool,
}

impl Taken {
    /// Takes an option, if it is about such a board.
    pub fn option(&mut self, name: &str, value: &str) -> Result<bool, Box<dyn std::error::Error>> {
        let number = |least: f64, most: f64, usual: &[f64]| {
            let v = value.trim_end_matches("mm").parse::<f64>().ok().filter(|v| (least..=most).contains(v));
            v.ok_or(format!("{name} goes from {least} to {most}; usual are {}", usual.iter().map(f64::to_string).collect::<Vec<_>>().join(", ")))
        };
        match name {
            "--thickness" => self.metal.thickness = number(0.4, 3.2, &THICKNESSES)?,
            "--insulation" => self.metal.insulation = number(0.03, 0.3, &INSULATIONS)?,
            "--conducts" => self.metal.conducts = number(0.3, 12.0, &CONDUCTS)?,
            "--copper" => self.metal.copper = number(0.018, 0.4, &COPPERS)?,
            "--mask" => {
                let mut letters = value.chars();
                self.mask = letters.next().map(|c| c.to_uppercase().chain(letters).collect());
            }
            _ => return Ok(false),
        }
        self.is_said = true;
        Ok(true)
    }

    /// The same board on aluminium.
    pub fn make(&self, board: &Board) -> Result<Board, String> {
        make(board, &self.metal, self.mask.as_deref())
    }

    pub fn is_said(&self) -> bool {
        self.is_said
    }
}

/// Whether a word for `--layers` means a board on aluminium.
pub fn is_word(word: &str) -> bool {
    matches!(word.to_lowercase().as_str(), "aluminium" | "aluminum" | "alu" | "al" | "metal")
}

/// `ecad aluminium BOARD [on|off] [--thickness MM] [--insulation MM] [--conducts W/mK] [--copper MM] [--mask COLOUR] [-o OUT] [--json]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut taken, mut to, mut out, mut is_json) = (Taken::default(), None, None, false);
    if let Some(old) = Metal::of(&board) {
        taken.metal = old;
    }
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "on" => to = Some(true),
            "off" => to = Some(false),
            "--json" => is_json = true,
            "-o" => out = Some(words.next().ok_or("expected a file after -o")?),
            _ if word.starts_with("--") => {
                let value = words.next().ok_or(format!("expected something after {word}"))?;
                if !taken.option(word, value)? {
                    return Err(format!("ecad aluminium does not know {word}").into());
                }
            }
            _ => return Err(format!("say on or off, not {word}").into()),
        }
    }
    if taken.is_said() && to.is_none() {
        to = Some(true);
    }
    if let Some(is_on) = to {
        board = if is_on { taken.make(&board)? } else { unmake(&board)? };
        board.edit("Keep off the metal", |e| settle(e).map(drop))?;
        let path = Path::new(out.unwrap_or(file));
        ecad_finish::bring(&board.path, path)?;
        crate::files::save(&board, path)?;
        ecad_metal::keep(&board, path)?;
    }
    let (metal, faults, warnings) = (Metal::of(&board), check(&board), warnings(&board));
    if is_json {
        let own = metal.map(|m| json!({ "thickness": m.thickness, "copper": m.copper, "insulation": m.insulation, "conducts": m.conducts }));
        let all: Vec<_> = faults.iter().map(|f| json!({ "kind": format!("{:?}", f.kind), "text": f.text })).collect();
        println!("{}", json!({ "aluminium": own, "faults": all, "warnings": warnings }));
        return Ok(if faults.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let Some(m) = metal else {
        println!("The board is not on aluminium. `ecad aluminium {file} on` makes it so");
        return Ok(ExitCode::SUCCESS);
    };
    println!("On aluminium, {} mm in all: {} mm of copper on the front, {} mm of insulation that passes {} W/mK on", m.thickness, m.copper, m.insulation, m.conducts);
    println!("Each watt under 10 mm² of copper makes that {:.1} °C warmer than the metal", m.resistance() / 10.0);
    faults.iter().for_each(|f| println!("  {}", f.text));
    warnings.iter().for_each(|w| println!("  {w}"));
    if faults.is_empty() {
        println!("Nothing on it touches the metal");
    }
    Ok(if faults.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
