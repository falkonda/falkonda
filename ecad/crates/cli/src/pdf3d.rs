use ecad_compute::{Choice, Compute};
use ecad_space::{Finder, Shelf, Space};
use ecad_u3d::{Options, Shot, Written};
use std::path::Path;
use std::process::ExitCode;

/// What becomes of the board with its parts.
#[derive(Clone, Copy, PartialEq)]
pub enum To {
    Pdf,
    Photo,
    Gltf,
}

impl To {
    fn ending(self) -> &'static str {
        match self {
            To::Pdf => "pdf",
            To::Photo => "png",
            To::Gltf => "glb",
        }
    }
}

/// `ecad pdf3d BOARD OUT.pdf`, `ecad glb BOARD OUT.glb` and `ecad photo BOARD OUT.png [--back|--angle] [--turn DEGREES]
/// [--tilt DEGREES] [--width POINTS] [--on COLOR]`, each with `[--no-parts] [--all-parts] [--flat] [--fold PERCENT]`
pub fn run(to: To, file: &str, out: &str, words: &[&str]) -> crate::Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let (mut o, mut shot) = (Options::default(), Shot::FRONT);
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        let mut number = |what: &str| -> Result<f32, String> {
            let said = words.next().and_then(|w| w.parse().ok()).filter(|v: &f32| v.is_finite());
            said.ok_or(format!("expected {what} after {word}"))
        };
        match word {
            "--no-parts" => o.parts = false,
            "--all-parts" => o.left_out = true,
            "--flat" => o.fold = 0.0,
            "--fold" => o.fold = crate::step::fold(words.next())?,
            "--front" if to == To::Photo => shot = Shot { width: shot.width, ground: shot.ground, ..Shot::FRONT },
            "--back" if to == To::Photo => shot = Shot { width: shot.width, ground: shot.ground, ..Shot::BACK },
            "--angle" if to == To::Photo => shot = Shot { width: shot.width, ground: shot.ground, ..Shot::ANGLE },
            "--turn" if to == To::Photo => shot.turn = number("degrees")?,
            "--tilt" if to == To::Photo => shot.tilt = number("degrees")?.clamp(-90.0, 90.0),
            "--width" if to == To::Photo => shot.width = number("a number of points")?.clamp(100.0, 8000.0) as usize,
            "--on" if to == To::Photo => shot.ground = Some(ground(words.next())?),
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    let out = Path::new(out);
    if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case(to.ending())) {
        return Err(format!("the file to write has to end in .{}", to.ending()).into());
    }
    let board = crate::variants::board(file.as_ref(), variant)?;
    let folder = Path::new(file).parent().unwrap_or(Path::new("."));
    let mut finder = Finder::new(ecad_library::Places::of_user(folder));
    let space = Space::new(&board, &mut finder);
    let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
    if o.parts {
        shelf.fetch(&board, &space);
        shelf.finish();
    }
    let name = Path::new(file).file_stem().unwrap_or_default().to_string_lossy();
    let (data, done) = match to {
        To::Pdf => {
            let mut done = ecad_u3d::write(&board, &space, &shelf, &name, &ecad_fab::Stamp::now().time[..10], o);
            (std::mem::take(&mut done.pdf), done)
        }
        To::Photo | To::Gltf => {
            let mut done = Written::default();
            let model = ecad_u3d::model(&board, &space, &shelf, o, &mut done);
            done.triangles = model.triangle_count();
            (if to == To::Photo { ecad_u3d::photo(&model, &shot)?.0 } else { ecad_u3d::glb(&model, &name) }, done)
        }
    };
    ecad_save::write(out, &data)?;
    let size = data.len() as f64 / 1e6;
    println!("wrote {}: the board and {} parts, {} triangles, {size:.1} MB", out.display(), done.parts, done.triangles);
    match to {
        To::Pdf => println!("  To turn it, open it in Adobe Acrobat Reader and click the picture. Other programs show a still picture"),
        To::Gltf => println!("  Blender: File, Import, glTF 2.0. Each part is a thing of its own with its name"),
        To::Photo => {}
    }
    done.says().iter().for_each(|l| println!("  {l}"));
    Ok(ExitCode::SUCCESS)
}

/// A colour as `white`, `black` or `#RRGGBB`.
pub fn ground(word: Option<&str>) -> Result<[f32; 3], String> {
    let six = match word.unwrap_or("") {
        "white" => "ffffff",
        "black" => "000000",
        own => own.trim_start_matches('#'),
    };
    let all = u32::from_str_radix(six, 16).ok().filter(|_| six.len() == 6);
    let all = all.ok_or("expected a colour after --on: white, black or #RRGGBB")?;
    Ok([16, 8, 0].map(|by| (all >> by & 255) as f32 / 255.0))
}
