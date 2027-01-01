use ecad_compute::{Choice, Compute};
use ecad_space::{Finder, Shelf, Space};
use ecad_u3d::{Options, Turn};
use std::path::Path;
use std::process::ExitCode;

/// `ecad turn BOARD OUT.gif [--over] [--size 640x480] [--seconds 6] [--rate 12.5] [--tilt 47] [--ground black] [--no-parts] [--all-parts] [--fold PERCENT]`
pub fn run(file: &str, out: &str, words: &[&str]) -> crate::Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let (mut o, mut turn) = (Options::default(), Turn::default());
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        let mut number = || {
            let v = words.next().and_then(|w| w.parse::<f64>().ok());
            v.ok_or_else(|| format!("{word} needs a number"))
        };
        match word {
            "--over" => turn.over = true,
            "--no-parts" => o.parts = false,
            "--all-parts" => o.left_out = true,
            "--seconds" => turn.seconds = number()?,
            "--rate" => turn.rate = number()?,
            "--tilt" => turn.tilt = number()? as f32,
            "--fold" => o.fold = crate::step::fold(words.next())?,
            "--size" => {
                let size = words.next().and_then(|w| w.split_once('x')).and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
                turn.size = size.ok_or("--size needs width and height, such as 640x480")?;
            }
            "--ground" => turn.ground = ground(words.next())?,
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    turn.check()?;
    let out = Path::new(out);
    if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
        return Err("the file to write has to end in .gif".into());
    }
    let board = crate::variants::board(file.as_ref(), variant)?;
    let folder = Path::new(file).parent().unwrap_or(Path::new("."));
    let space = Space::new(&board, &mut Finder::new(ecad_library::Places::of_user(folder)));
    let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
    if o.parts {
        shelf.fetch(&board, &space);
        shelf.finish();
    }
    let (gif, done) = ecad_u3d::turning(&board, &space, &shelf, o, &turn);
    ecad_save::write(out, &gif)?;
    println!("wrote {}: the board with {} parts, once around in {} s, {:.1} MB", out.display(), done.parts, turn.seconds, gif.len() as f64 / 1e6);
    done.says().iter().for_each(|l| println!("  {l}"));
    Ok(ExitCode::SUCCESS)
}

fn ground(word: Option<&str>) -> Result<[f32; 3], String> {
    let wrong = || "--ground is white, black or a colour such as #1e2226".to_owned();
    let word = match word.ok_or_else(wrong)? {
        "white" => "ffffff",
        "black" => "000000",
        own => own.trim_start_matches('#'),
    };
    let all = u32::from_str_radix(word, 16).ok().filter(|_| word.len() == 6).ok_or_else(wrong)?;
    Ok([all >> 16, all >> 8, all].map(|v| (v & 255) as f32 / 255.0))
}
