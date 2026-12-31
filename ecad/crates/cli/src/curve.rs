use crate::drag::at;
use crate::track::{copper_layer, place, put, spot};
use ecad_board::{Board, Layer};
use ecad_geom::{Nm, parse_mm};
use ecad_route::{Curves, Place, Router, Settings};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::iter::Peekable;
use std::path::Path;
use std::process::ExitCode;

/// What stands after `--curved`: a radius, or nothing for the usual one.
pub fn curves<'a>(words: &mut Peekable<impl Iterator<Item = &'a str>>) -> Curves {
    let radius = words.peek().and_then(|w| parse_mm(w)).filter(|&r| r > 0);
    if radius.is_some() {
        words.next();
    }
    Curves { radius }
}

#[derive(Default)]
struct Options<'a> {
    out: Option<&'a str>,
    radius: Option<Nm>,
    layer: Option<Layer>,
    is_sharp: bool,
    only_try: bool,
}

/// `ecad curve BOARD [SIGNAL|U1.3|X,Y...] [options]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (names, options) = read(&board, words)?;
    let mut tracks: Vec<Place> = Vec::new();
    for name in &names {
        tracks.extend(tracks_of(&board, name, options.layer)?);
    }
    if let Some(layer) = options.layer.filter(|_| names.is_empty()) {
        tracks.extend(on_layer(&board, |t| t.layer == layer));
    }
    let chosen = (!names.is_empty() || options.layer.is_some()).then_some(&*tracks);
    if chosen.is_some_and(<[Place]>::is_empty) || board.tracks.is_empty() {
        return Err("there are no tracks".into());
    }
    let rules = Rules::load(&board, &Places::new(&board));
    let places = Places::with_rules(&board, &rules);
    let mut router = Router::new(rules.on(&board, &places), Settings::default());
    let done = match options.is_sharp {
        true => router.square_off(chosen),
        false => router.round_off(chosen, Curves { radius: options.radius }),
    };
    let changes = router.changes();
    drop(router);
    drop(places);
    drop(rules);
    let corners = |n: usize| if n == 1 { "1 corner".to_owned() } else { format!("{n} corners") };
    println!("made {} {}", corners(done.done), if options.is_sharp { "sharp" } else { "round" });
    if done.left > 0 {
        let are = if done.left == 1 { "has" } else { "have" };
        println!("  {} {are} no room for that", corners(done.left));
    }
    if options.only_try || changes.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let label = if options.is_sharp { "Make corners sharp" } else { "Make corners round" };
    put(&mut board, label, &changes, options.out.unwrap_or(file))
}

fn on_layer(board: &Board, is_one: impl Fn(&ecad_board::Track) -> bool) -> Vec<Place> {
    let all = board.tracks.iter().enumerate().filter(|(_, t)| is_one(t));
    all.map(|(i, _)| Place::Track(i as u32)).collect()
}

/// The track at a point, or all of the signal at a pad or with that name.
fn tracks_of(board: &Board, name: &str, layer: Option<Layer>) -> Result<Vec<Place>, String> {
    let is_on = |t: &ecad_board::Track| layer.is_none_or(|l| t.layer == l);
    if let Some(p) = place(name) {
        return match at(board, (name, p), layer)? {
            Place::Track(i) => Ok(vec![Place::Track(i)]),
            _ => Err(format!("there is a via at {name}, not a corner")),
        };
    }
    let net = match board.nets.iter().position(|n| n == name && !n.is_empty()) {
        Some(net) => net as u32,
        None => {
            let Ok(p) = spot(board, name) else {
                return Err(format!("{name} is no signal, no pad such as U1.3 and no point such as 120.5,80"));
            };
            let pads = board.footprints.iter().flat_map(|f| &f.pads);
            pads.filter(|pad| pad.position == p).map(|pad| pad.net.0).next().unwrap_or(0)
        }
    };
    if net == 0 {
        return Err(format!("{name} is connected to nothing"));
    }
    let tracks = on_layer(board, |t| t.net.0 == net && is_on(t));
    if tracks.is_empty() { Err(format!("{name} has no tracks")) } else { Ok(tracks) }
}

fn read<'a>(board: &Board, words: &[&'a str]) -> Result<(Vec<&'a str>, Options<'a>), String> {
    let (mut names, mut options) = (Vec::new(), Options::default());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "-o" => options.out = Some(value()?),
            "--radius" => {
                let word = value()?;
                let radius = parse_mm(word).filter(|&r| r > 0);
                options.radius = Some(radius.ok_or(format!("{word} is no length in mm"))?);
            }
            "--layer" => options.layer = Some(copper_layer(board, value()?)?),
            "--sharp" => options.is_sharp = true,
            "--try" => options.only_try = true,
            _ if word.starts_with("--") => return Err(format!("what is {word}?")),
            _ => names.push(word),
        }
    }
    Ok((names, options))
}
