use crate::bench::{Options, known, table};
use ecad_bench::{Bench, Settings, degrees, three};
use ecad_board::{Board, Layer};
use ecad_compute::{Choice, Compute};
use ecad_enclosure::{About, Case, Finding, Fitted, Inside, Level, Look, Matter, P, Seat, Setup, of_heat, turned};
use ecad_heat::{Air, Around, Body, Enclose, Flow, Source, Warmth};
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_space::{Finder, Shelf, Space};
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

const ABOUT: &str = "\
How sure this is: openings are measured in the STEP file, to a tenth of a millimetre. How far a plug goes in and how thick
its grip is, is usual for its kind, and cables differ. The warmth was compared with sums by hand and with what a maker of
cases tells its customers: mostly within 10 %, up to 22 % off for a few watts. That holds for a case, not for each part.";

/// Three numbers such as `1,-2.5,0`.
fn point(text: Option<&str>, what: &str) -> Result<P, String> {
    let all: Vec<f64> = text.unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).filter(|v: &f64| v.is_finite()).collect();
    all.try_into().map_err(|_| format!("{what} wants three numbers in millimetres, such as 0,1.5,-2"))
}

/// `z`, `-x`: which way is up in the file of the case.
fn way(text: &str) -> Option<P> {
    let (sign, axis) = text.strip_prefix('-').map_or((1.0, text.trim_start_matches('+')), |t| (-1.0, t));
    let k = ["x", "y", "z"].iter().position(|a| a.eq_ignore_ascii_case(axis))?;
    Some(std::array::from_fn(|i| if i == k { sign } else { 0.0 }))
}

/// The board as it stands in space, with the models of its parts.
pub struct Solids {
    space: Space,
    shelf: Shelf,
}

impl Solids {
    pub fn new(file: &str, board: &Board) -> Solids {
        let folder = Path::new(file).parent().unwrap_or(Path::new("."));
        let space = Space::new(board, &mut Finder::new(ecad_library::Places::of_user(folder)));
        let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
        shelf.fetch(board, &space);
        shelf.finish();
        Solids { space, shelf }
    }

    pub fn fitted<'a>(&'a self, board: &'a Board, roles: &'a Roles) -> Fitted<'a> {
        Fitted::new(board, roles, &self.space, &self.shelf)
    }
}

/// What was said about the case of a board before, or a new one for a STEP file.
fn setup(file: &str, case: Option<&str>) -> Result<Setup, String> {
    let board = Path::new(file);
    let mut setup = match Setup::load(board) {
        Some(s) => s?,
        None if case.is_none() => {
            return Err(format!("which case? Give its STEP file: ecad case {file} CASE.step"));
        }
        None => Setup::default(),
    };
    if let Some(case) = case {
        setup.choose(board, Path::new(case));
    }
    Ok(setup)
}

/// The case for `ecad simulate BOARD --case [CASE.step]`.
pub fn around(file: &str, case: Option<&str>, board: &Board, roles: &Roles) -> Result<Arc<dyn Enclose>, String> {
    let setup = setup(file, case)?;
    let solids = Solids::new(file, board);
    let fitted = solids.fitted(board, roles);
    let look = Look::new(Case::open(&setup.case_path(Path::new(file)))?, &fitted, &setup)?;
    println!("In the case {}. Place of the board: {}", setup.file, look.found.how.says(&look.case));
    Ok(Arc::new(look.inside(&fitted, &setup)?))
}

/// `ecad case BOARD [CASE.step] [options]`
pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let mut options = options.into_iter().peekable();
    let case = options.next_if(|o| !o.starts_with('-'));
    let mut setup = setup(file, case)?;
    let (mut turn, mut flip, mut by, mut place) = (0.0, false, [0.0; 3], None);
    let (mut keep, mut as_json, mut all, mut warm, mut rest) = (false, false, false, true, Vec::new());
    while let Some(o) = options.next() {
        match o {
            "--at" => {
                let origin = point(options.next(), "--at")?;
                let axes = setup.seat.map_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], |s| s.axes);
                setup.seat = Some(Seat { axes, origin });
            }
            "--move" => by = point(options.next(), "--move")?,
            "--turn" => {
                turn = options.next().and_then(|t| t.parse().ok()).filter(|t: &f64| t.is_finite()).ok_or("--turn wants degrees to the left, such as 90")?;
            }
            "--flip" => flip = true,
            "--place" => {
                place = Some(options.next().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0).ok_or("--place wants the number of a place, such as 2")?);
                setup.seat = None;
            }
            "--find" => setup.seat = None,
            "--made-of" => {
                let text = options.next().ok_or_else(|| format!("--made-of wants a material: {}", Matter::names()))?;
                let (piece, matter) = text.split_once('=').unwrap_or(("", text));
                if Matter::named(matter).is_none() {
                    return Err(format!("\"{matter}\" is no material that is known here. There are: {}", Matter::names()).into());
                }
                setup.say_made_of(piece, matter);
            }
            "--pad" => {
                let mut any = false;
                while let Some(part) = options.next_if(|o| !o.starts_with('-')) {
                    if !setup.pads.iter().any(|p| p == part) {
                        setup.pads.push(part.to_owned());
                    }
                    any = true;
                }
                if !any {
                    return Err("--pad wants the names of parts that a pad joins to the case, such as U1".into());
                }
            }
            "--no-pads" => setup.pads.clear(),
            "--fan" => {
                setup.fan = options.next().and_then(|n| n.parse().ok()).filter(|f| (0.0..1e4).contains(f)).ok_or("--fan wants cubic metres an hour, such as 10")?;
            }
            "--up" => setup.up = options.next().and_then(way).ok_or("--up wants an axis of the case: x, -x, y, -y, z or -z")?,
            "--hangs" => setup.on_table = false,
            "--stands" => setup.on_table = true,
            "--no-screws" => setup.screws = false,
            "--no-warmth" => warm = false,
            "--keep" => keep = true,
            "--json" => as_json = true,
            "--all" => all = true,
            _ => {
                rest.push(o);
                rest.extend(options.next_if(|n| !n.starts_with('-')));
            }
        }
    }
    let simulated = Options::read(&rest)?;
    let mut board = crate::variants::board(Path::new(file), variant)?;
    if warm {
        board = ecad_bench::filled(board)?;
    }
    let (roles, intent) = known(file, &board);
    let solids = Solids::new(file, &board);
    let fitted = solids.fitted(&board, &roles);
    let case = Case::open(&setup.case_path(Path::new(file)))?;
    let mut look = Look::new(case.clone(), &fitted, &setup)?;
    let is_moved = place.is_some() || flip || turn != 0.0 || by != [0.0; 3];
    if is_moved {
        let seat = match place {
            Some(1) | None => look.found.seat,
            Some(n) => look.others.get(n - 2).ok_or_else(|| format!("there are only {} places", look.others.len() + 1))?.seat,
        };
        let middle = ecad_enclosure::middle(fitted.plate);
        setup.seat = Some(turned(&seat, middle, turn, flip).moved(by));
        look = Look::new(case, &fitted, &setup)?;
    }
    let mut findings = look.findings.clone();
    let heat = if warm { Some(Heat::new(&look, &fitted, &setup, &intent, &simulated, &mut findings)) } else { None };
    findings.sort_by(|a, b| b.level.cmp(&a.level));
    let is_wrong = findings.iter().any(|f| f.level == Level::Wrong);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&told(&look, &fitted, &setup, &findings, &heat))?);
    } else {
        print(file, &look, &fitted, &setup, &findings, &heat, all);
    }
    if keep {
        setup.save(Path::new(file))?;
        if !as_json {
            println!("\nKept in {}. From now on `ecad case {file}` is enough.", Setup::path(Path::new(file)).display());
        }
    }
    Ok(if is_wrong { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

/// The board powered up in the open air and in its case.
struct Heat {
    watts: f64,
    around: Around,
    /// Of each part, in the open air and in the case.
    parts: Vec<(u32, f64, f64)>,
    /// The warmest place of the board itself, the same way.
    board: [f64; 2],
    about: Arc<Inside>,
    /// Only the heat that somebody told, as nothing feeds the board.
    is_told: bool,
}

/// Parts with their warmth, that of the board, and what became of the case.
type Warm = (Vec<(u32, f64)>, f64, f64, Option<Around>);

impl Heat {
    fn new(look: &Look, fitted: &Fitted, setup: &Setup, intent: &Intent, simulated: &Options, findings: &mut Vec<Finding>) -> Result<Heat, String> {
        let about = Arc::new(look.inside(fitted, setup)?);
        let mut settings = simulated.settings(fitted.board, fitted.roles)?;
        // Wind outside is no wind for the board, so there is none in the open air either.
        let wind = std::mem::replace(&mut settings.wind, 0.0);
        let is_told = Bench::new(fitted.board, fitted.roles, intent, &settings).inputs.is_empty();
        if is_told && settings.heat.is_empty() {
            return Err("nothing was found that feeds this board. Say what gets warm, such as --load U1=2W".to_owned());
        }
        let run = |settings: &Settings| if is_told { by_word(fitted, settings) } else { powered(fitted, intent, settings) };
        let (first, open, _, _) = run(&settings)?;
        settings.wind = wind;
        settings.case = Some(about.clone());
        let (second, inside, watts, around) = run(&settings)?;
        let around = around.ok_or("the case has no size")?;
        let open_at = |part: u32| first.iter().find(|f| f.0 == part).map_or(settings.around, |f| f.1);
        let mut parts: Vec<(u32, f64, f64)> = second.iter().map(|&(p, c)| (p, open_at(p), c)).collect();
        parts.sort_by(|a, b| b.2.total_cmp(&a.2));
        findings.extend(of_heat(&about, &around, settings.around));
        Ok(Heat { watts, around, parts, board: [open, inside], about, is_told })
    }
}

fn warmest(warmth: &Warmth, body: &Body, around: f64) -> f64 {
    [Layer::F_CU, Layer::B_CU].iter().filter_map(|l| warmth.warmest(body, *l)).map(|w| w.1).fold(around, f64::max)
}

fn powered(fitted: &Fitted, intent: &Intent, settings: &Settings) -> Result<Warm, String> {
    let bench = Bench::new(fitted.board, fitted.roles, intent, settings);
    let body = bench.warm_body().ok_or(NO_OUTLINE)?;
    let runs = bench.run_all(&body)?;
    let hot = bench.hot(&runs).iter().map(|h| (h.part, h.celsius)).collect();
    let board = warmest(&runs.warmth, &body, settings.around);
    Ok((hot, board, runs.warmth.watts, runs.warmth.around))
}

/// Only with the heat of parts that somebody told.
fn by_word(fitted: &Fitted, settings: &Settings) -> Result<Warm, String> {
    let mut body = Body::new(fitted.board).ok_or(NO_OUTLINE)?;
    if let Some(case) = &settings.case {
        body = body.within(&**case);
    }
    let sources: Vec<Source> = settings.heat.iter().map(|&(p, watts)| Source::new(p, &fitted.board.footprints[p as usize], watts)).collect();
    let flow = if settings.wind > 0.0 { Flow::Wind(settings.wind) } else { Flow::Still };
    let warmth = body.warmth(Air { celsius: settings.around, flow }, &sources, &[]);
    let hot = settings.heat.iter().filter_map(|h| Some((h.0, *warmth.parts.get(&h.0)?))).collect();
    let board = warmest(&warmth, &body, settings.around);
    Ok((hot, board, warmth.watts, warmth.around))
}

const NO_OUTLINE: &str = "this board has no outline yet";

fn mark(level: Level) -> &'static str {
    match level {
        Level::Good => "fits",
        Level::Note => "note",
        Level::Doubt => "LOOK",
        Level::Wrong => "WRONG",
    }
}

fn print(file: &str, look: &Look, fitted: &Fitted, setup: &Setup, findings: &[Finding], heat: &Option<Result<Heat, String>>, all: bool) {
    let of_case: Vec<usize> = (0..look.case.pieces.len()).filter(|i| !look.found.own.contains(i)).collect();
    let wide = ecad_enclosure::size(look.case.room).map(|v| three(v));
    println!("{file} in {}: {} pieces, {} mm", setup.file, of_case.len(), wide.join(" × "));
    println!("Place of the board: {}.", look.found.how.says(&look.case));
    if !look.others.is_empty() && (all || !look.found.is_sure) {
        println!("Other places:");
        for (i, o) in look.others.iter().enumerate().take(if all { 8 } else { 3 }) {
            println!("  --place {}  {}", i + 2, o.how.says(&look.case));
        }
    }
    if all {
        for &i in &of_case {
            let p = &look.case.pieces[i];
            println!("  {}: {}{}", p.name, p.matter.name, if p.is_guess { " (a guess)" } else { "" });
        }
    }
    look.case.warnings.iter().for_each(|w| println!("  {w}"));
    println!();
    let shown: Vec<&Finding> = findings.iter().filter(|f| f.level > Level::Good).collect();
    let good: Vec<&Finding> = findings.iter().filter(|f| f.level == Level::Good).collect();
    for f in &shown {
        println!("{:<6} {}", mark(f.level), f.title);
        if !f.help.is_empty() {
            println!("       {}", f.help);
        }
    }
    for f in good.iter().take(if all { good.len() } else { 12 }) {
        println!("{:<6} {}", mark(f.level), f.title);
    }
    if look.meetings.is_empty() {
        println!("No plug, button, lamp or screen of this board needs an opening, as far as names and shapes tell.");
    }
    match heat {
        None => {}
        Some(Err(why)) => println!("\nHow warm it gets can't be told: {why}"),
        Some(Ok(h)) => warmth(h, fitted, setup, all),
    }
    println!("\n{ABOUT}");
}

fn warmth(h: &Heat, fitted: &Fitted, setup: &Setup, all: bool) {
    let (around, watts) = (&h.around, h.watts);
    let of = if h.is_told { "as you said" } else { "at most" };
    println!("\nWarmth with {} W, {of}", three(watts));
    let mut rows = vec![vec![String::new(), "in the open".to_owned(), "in the case".to_owned()]];
    for &(part, open, inside) in h.parts.iter().take(if all { h.parts.len() } else { 8 }) {
        let f = &fitted.board.footprints[part as usize];
        rows.push(vec![format!("{} ({})", f.reference(), f.value()), degrees(open), degrees(inside)]);
    }
    rows.push(vec!["the board, at its warmest place".to_owned(), degrees(h.board[0]), degrees(h.board[1])]);
    rows.push(vec!["the air inside".to_owned(), String::new(), degrees(around.air)]);
    rows.push(vec!["the outside of the case, at its warmest place".to_owned(), String::new(), degrees(around.touch)]);
    table(&rows);
    let by = |w: f64| format!("{} %", (100.0 * w / watts.max(1e-9)).round());
    let open = h.about.open_area();
    match around.flow > 0.001 {
        true => println!(
            "  {} litres of air a minute go through openings of {} cm², and take {} of the warmth. The walls take {}.",
            three(around.flow),
            three(open / 100.0),
            by(around.by_air),
            by(around.by_walls)
        ),
        false if open > 5.0 => println!("  Air hardly goes through its openings of {} cm², as they are all at one height. Some below and some above let it through.", three(open / 100.0)),
        false => println!("  All warmth goes through the walls, as there are no openings for air."),
    }
    for name in &setup.pads {
        let of = fitted.board.footprints.iter().position(|f| f.reference() == name);
        match of.and_then(|i| h.about.pad_thick(i)) {
            Some(thick) => println!("  The pad on {name} has to be {} thick.", ecad_enclosure::mm(thick)),
            None => println!("  A pad on {name} reaches nothing: there is no case within 12 mm over it."),
        }
    }
}

/// The same for other programs.
fn told(look: &Look, fitted: &Fitted, setup: &Setup, findings: &[Finding], heat: &Option<Result<Heat, String>>) -> Value {
    let name = |i: usize| fitted.board.footprints[i].reference();
    let short = |v: f64| (v * 1000.0).round() / 1000.0;
    let all = findings.iter().map(|f| {
        let about = match f.about {
            About::Place => "place",
            About::Opening => "opening",
            About::Clash => "clash",
            About::Finger => "finger",
            About::Radio => "radio",
            About::Heat => "warmth",
        };
        let level = match f.level {
            Level::Good => "good",
            Level::Note => "note",
            Level::Doubt => "doubt",
            Level::Wrong => "wrong",
        };
        let mut out = json!({ "about": about, "level": level, "title": f.title, "help": f.help, "at": f.at.map(short) });
        if let Some(i) = f.footprint {
            out["part"] = json!(name(i));
        }
        if let Some(m) = f.meeting.map(|i| &look.meetings[i]) {
            out["kind"] = json!(m.what);
            out["gaps"] = json!(m.gaps.map(|g| g.map(|v| if v.is_finite() { Some(short(v)) } else { None })));
            out["off"] = json!(m.off.map(|o| o.map(short)));
            out["behind"] = json!(m.behind.map(short));
        }
        out
    });
    let seat = look.found.seat;
    let mut out = json!({
        "case": setup.file,
        "board": { "at": seat.origin.map(short), "x": seat.axes[0], "z": seat.axes[2], "found": look.found.how.says(&look.case), "is_sure": look.found.is_sure },
        "move": look.shift.map(|s| s.map(short)),
        "findings": all.collect::<Vec<_>>(),
    });
    match heat {
        None => {}
        Some(Err(why)) => out["warmth"] = json!({ "unknown": why }),
        Some(Ok(h)) => {
            let around = &h.around;
            let parts = h.parts.iter().map(|&(p, a, b)| json!({ "part": name(p as usize), "open": short(a), "in_case": short(b) }));
            out["warmth"] = json!({
                "watts": short(h.watts),
                "air": short(around.air),
                "outside": short(around.touch),
                "litres_a_minute": short(around.flow),
                "board": h.board.map(short),
                "parts": parts.collect::<Vec<_>>(),
            });
        }
    }
    out
}
