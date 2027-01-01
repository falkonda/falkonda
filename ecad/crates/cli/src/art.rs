use ecad_art::{Art, As, Code, End, How, Label, Needs, Palette};
use ecad_barcode::{Correction, Kind};
use ecad_board::Board;
use ecad_geom::{Nm, Pt};
use std::path::Path;
use std::process::ExitCode;

/// `ecad art BOARD PICTURE [--as print|bare|colors|copper|open] [--width MM] [--at X Y] [--back] [--dots] [--dark PERCENT]
/// [--invert] [-o FILE]`, and `ecad art PICTURE NAME.kicad_mod ...` for a footprint.
pub fn run(first: &str, second: &str, options: &[&str]) -> crate::Outcome {
    let is_part = second.to_lowercase().ends_with(".kicad_mod");
    let (board, picture) = if is_part { (None, first) } else { (Some(first), second) };
    let mut board = board.map(|b| Board::open(Path::new(b))).transpose()?;
    let art = Art::read(&std::fs::read(picture).map_err(|e| format!("{picture}: {e}"))?).map_err(|e| format!("{picture}: {e}"))?;
    let (mut how, mut width, mut at, mut is_back, mut out) = (How::default(), None, None, false, None);
    let mut words = options.iter().copied();
    while let Some(word) = words.next() {
        let mut number = |what: &str| -> Result<f64, String> {
            let said = words.next().and_then(|w| w.parse().ok()).filter(|v: &f64| v.is_finite());
            said.ok_or(format!("expected {what} after {word}"))
        };
        match word {
            "--width" => width = Some(mm(number("millimetres")?)).filter(|w| *w > 0),
            "--at" => at = Some(Pt { x: mm(number("X and Y in mm")?), y: mm(number("X and Y in mm")?) }),
            "--dark" => how.dark = Some((number("a percentage")? / 100.0) as f32),
            "--as" => {
                let all = As::ALL.map(As::word).join(", ");
                let said = words.next().and_then(|w| As::ALL.into_iter().find(|a| a.word() == w));
                how.what = said.ok_or(format!("expected one of these after --as: {all}"))?;
            }
            "--back" => is_back = true,
            "--dots" => how.dots = true,
            "--invert" => how.inverted = true,
            "-o" => out = Some(words.next().ok_or("expected a file after -o")?),
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    // Without a wish it fills half of the board, or has the size that a drawing asks for.
    let edge = board.as_ref().map(ecad_draft::board_edge).filter(|e| !e.is_empty());
    let half = edge.map(|e| {
        let (w, h) = (e.size().0 as f64 / 2.0, e.size().1 as f64 / 2.0);
        w.min(h / art.shape()) as Nm
    });
    let wanted = width.or(half).or(art.own_width()).unwrap_or(How::default().width);
    how.width = wanted;
    if let Some(board) = &board {
        how.palette = Palette::of(&ecad_space::Look::new(board), is_back);
    }
    let shapes = art.shapes(&how);
    if shapes.is_empty() {
        return Err("nothing of it is dark enough to be drawn. --invert takes the light places, --dark 80 more shades".into());
    }
    let name = Path::new(picture).file_stem().unwrap_or_default().to_string_lossy();
    let (w, h) = (f64::from(how.width) / 1e6, f64::from(how.width) / 1e6 * art.shape());
    println!("{name}: {w:.1} x {h:.1} mm, {} corners", shapes.count());
    let fine = shapes.too_fine();
    if fine > 0.05 {
        println!("  {:.0} % of it is thinner than 0.12 mm, which factories often lose. Make it larger, or take a simpler one", fine * 100.0);
    }
    art.left_out().iter().for_each(|l| println!("  left out: {l}"));
    match &mut board {
        None => {
            let out = out.unwrap_or(second);
            ecad_save::write(out, ecad_art::footprint(&shapes, &name))?;
            println!("wrote {out}");
            Ok(ExitCode::SUCCESS)
        }
        Some(board) => {
            let needs = Needs { size: [how.width, mm(h)], is_back, no_tracks: how.what != As::Print, room: ROOM };
            let at = at.unwrap_or_else(|| free(board, &needs));
            board.edit("Logo", |e| ecad_art::add(e, &shapes, &name, at, is_back))?;
            crate::track::save(board, out.unwrap_or(first))
        }
    }
}

fn mm(v: f64) -> Nm {
    ecad_geom::round(v * 1e6)
}

/// `ecad label BOARD TEXT [--ends round|square|pointed|left|right|none] [--height MM] [--as print|bare|copper|open]
/// [--at X Y] [--back] [--thin] [--font NAME] [-o FILE]`
pub fn label(file: &str, words: &str, options: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file))?;
    let mut label = Label::new(&words.replace("\\n", "\n"));
    let (mut how, mut height, mut place) = (How::default(), 3.0, Place::default());
    let mut words = options.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "--ends" => {
                label.ends = match words.next() {
                    Some("round") => Some([End::Round; 2]),
                    Some("square") => Some([End::Square; 2]),
                    Some("pointed") => Some([End::Pointed; 2]),
                    Some("left") => Some([End::Pointed, End::Square]),
                    Some("right") => Some([End::Square, End::Pointed]),
                    Some("none") => None,
                    _ => return Err("expected round, square, pointed, left, right or none after --ends".into()),
                }
            }
            "--height" => height = number(&mut words, word)?.clamp(0.5, 200.0),
            "--as" => {
                let said = words.next().and_then(|w| As::ALL.into_iter().find(|a| a.word() == w && *a != As::Colors));
                how.what = said.ok_or("expected print, bare, copper or open after --as")?;
            }
            "--font" => label.font = words.next().ok_or("expected the name of a font after --font")?.to_owned(),
            "--thin" => label.bold = false,
            _ => place.take(word, &mut words)?,
        }
    }
    let art = label.art()?;
    how.width = mm(height / art.shape());
    let shapes = art.shapes(&how);
    println!("{}: {:.1} x {height:.1} mm", label.text.replace('\n', " / "), height / art.shape());
    if shapes.too_fine() > 0.1 {
        println!("  its letters are thinner than factories print. --height {:.1} would do", height * 1.5);
    }
    let needs = Needs { size: [how.width, mm(height)], is_back: place.is_back, no_tracks: how.what != As::Print, room: ROOM };
    let at = place.at.unwrap_or_else(|| free(&board, &needs));
    board.edit("Label", |e| ecad_art::add(e, &shapes, &label.text, at, place.is_back))?;
    crate::track::save(&mut board, place.out.unwrap_or(file))
}

/// `ecad code BOARD TEXT [--type qr|microqr|datamatrix|code128|code39] [--width MM] [--at X Y] [--back] [--dark] [-o FILE]`
pub fn code(file: &str, text: &str, options: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file))?;
    let (mut kind, mut width, mut is_dark, mut place) = (Kind::Qr(Correction::Medium), None, None, Place::default());
    let mut words = options.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "--type" => {
                kind = match words.next() {
                    Some("qr") => Kind::Qr(Correction::Medium),
                    Some("microqr") => Kind::MicroQr(Correction::Low),
                    Some("datamatrix") => Kind::DataMatrix,
                    Some("code128") => Kind::Code128,
                    Some("code39") => Kind::Code39,
                    _ => return Err("expected qr, microqr, datamatrix, code128 or code39 after --type".into()),
                }
            }
            "--width" => width = Some(mm(number(&mut words, word)?)).filter(|w| *w > 0),
            "--dark" => is_dark = Some(true),
            _ => place.take(word, &mut words)?,
        }
    }
    let least = ecad_art::least_width(kind, text).ok_or("this kind of code can't hold the text. qr holds the most")?;
    let width = width.unwrap_or(least);
    let palette = Palette::of(&ecad_space::Look::new(&board), place.is_back);
    let code = Code { kind, text: text.to_owned(), width, on_dark: is_dark.map_or(palette.prints_light(), |d: bool| !d) };
    println!("{:.1} mm wide with the frame around it, which has to stay free", f64::from(width) / 1e6);
    if width < least {
        println!("  a phone may not read it: its cells are smaller than factories print well. From {:.1} mm on they are not", f64::from(least) / 1e6);
    }
    let (w, h) = code.shapes().map_or((0, 0), |s| s.print.bounds().size());
    let needs = Needs { size: [w as Nm, h as Nm], is_back: place.is_back, no_tracks: false, room: 1_000_000 };
    let at = place.at.unwrap_or_else(|| free(&board, &needs));
    board.edit("Code", |e| code.add(e, at, place.is_back))?;
    crate::track::save(&mut board, place.out.unwrap_or(file))
}

/// Between a picture and everything else.
const ROOM: Nm = 200_000;

/// The free place closest to the middle.
fn free(board: &Board, needs: &Needs) -> Pt {
    let middle = ecad_art::middle_of(board);
    let place = ecad_art::free_place(board, needs, middle);
    if place.is_none() {
        println!("  no place on this side is free and large enough, so it lies in the middle, over other things");
    }
    place.unwrap_or(middle)
}

/// Where it goes, and into which file.
#[derive(Default)]
struct Place<'a> {
    at: Option<Pt>,
    is_back: bool,
    out: Option<&'a str>,
}

impl<'a> Place<'a> {
    fn take(&mut self, word: &str, words: &mut impl Iterator<Item = &'a str>) -> Result<(), String> {
        match word {
            "--at" => self.at = Some(Pt { x: mm(number(words, word)?), y: mm(number(words, word)?) }),
            "--back" => self.is_back = true,
            "-o" => self.out = Some(words.next().ok_or("expected a file after -o")?),
            _ => return Err(format!("unknown option {word}")),
        }
        Ok(())
    }
}

fn number<'a>(words: &mut impl Iterator<Item = &'a str>, after: &str) -> Result<f64, String> {
    let said = words.next().and_then(|w| w.parse().ok()).filter(|v: &f64| v.is_finite());
    said.ok_or(format!("expected a number after {after}"))
}
