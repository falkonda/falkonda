use crate::bench::{Options, known, table};
use ecad_bench::{Settings, degrees, three};
use ecad_board::Board;
use ecad_compute::{Choice, Compute};
use ecad_enclosure::{About, Case, Finding, Fitted, Level, Look, Matter, P, Seat, Setup, Solids, Warm, turned};
use ecad_roles::Roles;
use ecad_space::Finder;
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

pub(crate) const ABOUT: &str = "\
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

fn solids(file: &str, board: &Board) -> Solids {
    let folder = Path::new(file).parent().unwrap_or(Path::new("."));
    Solids::new(board, &mut Finder::new(ecad_library::Places::of_user(folder)), None, Compute::new(Choice::default()))
}

/// What was said about the case of a board before, or a new one for a STEP file.
pub(crate) fn setup(file: &str, case: Option<&str>) -> Result<Setup, String> {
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

/// Puts the board into its case, for `ecad simulate BOARD --case [CASE.step]`.
pub fn into(settings: &mut Settings, file: &str, case: Option<&str>, board: &Board, roles: &Roles) -> Result<(), String> {
    let setup = setup(file, case)?;
    let solids = solids(file, board);
    let fitted = solids.fitted(board, roles);
    let look = Look::new(Case::open(&setup.case_path(Path::new(file)))?, &fitted, &setup).map_err(String::from)?;
    println!("In the case {}. Place of the board: {}", setup.file, look.found.how.says(&look.case).english());
    setup.heats(board, settings);
    settings.case = Some(Arc::new(look.inside(&fitted, &setup)?));
    Ok(())
}

/// What a person says on the command line about a case and how a board, or several, stand in it.
#[derive(Default)]
pub(crate) struct Said<'a> {
    /// Which board of a product the next ones are about.
    pub board: Option<&'a str>,
    pub at: Option<P>,
    pub by: P,
    pub turn: f64,
    pub flip: bool,
    pub place: Option<usize>,
    pub find: bool,
    /// Boards of a product that are not in the case, and those that are in it again.
    pub outside: Vec<&'a str>,
    pub inside: Vec<&'a str>,
    pub keep: bool,
    pub as_json: bool,
    pub all: bool,
    pub cold: bool,
    /// All else is for the simulation.
    pub rest: Vec<&'a str>,
}

impl<'a> Said<'a> {
    /// What is about the case itself goes right into `setup`.
    pub fn read(options: Vec<&'a str>, setup: &mut Setup) -> Result<Said<'a>, String> {
        let mut options = options.into_iter().peekable();
        let mut out = Said::default();
        while let Some(o) = options.next() {
            match o {
                "--board" => out.board = Some(options.next().ok_or("--board wants the name of a board of the product")?),
                "--outside" => out.outside.push(options.next().ok_or("--outside wants the name of a board that is not in this case")?),
                "--inside" => out.inside.push(options.next().ok_or("--inside wants the name of a board that is in this case after all")?),
                "--at" => out.at = Some(point(options.next(), "--at")?),
                "--move" => out.by = point(options.next(), "--move")?,
                "--turn" => {
                    out.turn = options.next().and_then(|t| t.parse().ok()).filter(|t: &f64| t.is_finite()).ok_or("--turn wants degrees to the left, such as 90")?;
                }
                "--flip" => out.flip = true,
                "--place" => out.place = Some(options.next().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0).ok_or("--place wants the number of a place, such as 2")?),
                "--find" => out.find = true,
                "--made-of" => {
                    let text = options.next().ok_or_else(|| format!("--made-of wants a material: {}", Matter::names().english()))?;
                    let (piece, matter) = text.split_once('=').unwrap_or(("", text));
                    if Matter::named(matter).is_none() {
                        return Err(format!("\"{matter}\" is no material that is known here. There are: {}", Matter::names().english()));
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
                        return Err("--pad wants the names of parts that a pad joins to the case, such as U1".to_owned());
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
                "--no-warmth" => out.cold = true,
                "--keep" => out.keep = true,
                "--json" => out.as_json = true,
                "--all" => out.all = true,
                _ => {
                    out.rest.push(o);
                    out.rest.extend(options.next_if(|n| !n.starts_with('-')));
                }
            }
        }
        Ok(out)
    }

    /// Whether a board goes somewhere else than where it was found.
    pub fn is_moved(&self) -> bool {
        self.place.is_some() || self.flip || self.turn != 0.0 || self.by != [0.0; 3]
    }
}

/// `ecad case BOARD [CASE.step] [options]`
pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    if ecad_product::is_product(Path::new(file)) {
        return crate::packed::run(file, options);
    }
    let (variant, mut options) = crate::variants::taken(options)?;
    let case = options.first().copied().filter(|o| !o.starts_with('-'));
    if case.is_some() {
        options.remove(0);
    }
    let mut setup = setup(file, case)?;
    let said = Said::read(options, &mut setup)?;
    if said.board.is_some() || !said.outside.is_empty() || !said.inside.is_empty() {
        return Err(format!("{file} is one board alone. --board, --outside and --inside are for a product with several").into());
    }
    if let Some(origin) = said.at {
        let axes = setup.seat.map_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], |s| s.axes);
        setup.seat = Some(Seat { axes, origin });
    }
    if said.find || said.place.is_some() {
        setup.seat = None;
    }
    let simulated = Options::read(&said.rest)?;
    let mut board = crate::variants::board(Path::new(file), variant)?;
    if !said.cold {
        board = ecad_bench::filled(board).map_err(String::from)?;
    }
    let (roles, intent) = known(file, &board);
    let solids = solids(file, &board);
    let fitted = solids.fitted(&board, &roles);
    let case = Case::open(&setup.case_path(Path::new(file)))?;
    let mut look = Look::new(case.clone(), &fitted, &setup).map_err(String::from)?;
    if said.is_moved() {
        let seat = match said.place {
            Some(1) | None => look.found.seat,
            Some(n) => look.others.get(n - 2).ok_or_else(|| format!("there are only {} places", look.others.len() + 1))?.seat,
        };
        let middle = ecad_enclosure::middle(fitted.plate);
        setup.seat = Some(turned(&seat, middle, said.turn, said.flip).moved(said.by));
        look = Look::new(case, &fitted, &setup).map_err(String::from)?;
    }
    let mut findings = look.findings.clone();
    let heat = (!said.cold).then(|| Ok(Warm::of(&look, &fitted, &setup, &intent, simulated.settings(fitted.board, fitted.roles)?)?));
    if let Some(Ok(heat)) = &heat {
        findings.extend(heat.findings());
    }
    findings.sort_by(|a, b| b.level.cmp(&a.level));
    let is_wrong = findings.iter().any(|f| f.level == Level::Wrong);
    if said.as_json {
        println!("{}", serde_json::to_string_pretty(&told(&look, &fitted, &setup, &findings, &heat))?);
    } else {
        print(file, &look, &fitted, &setup, &findings, &heat, said.all);
    }
    if said.keep {
        setup.save(Path::new(file)).map_err(String::from)?;
        if !said.as_json {
            println!("\nKept in {}. From now on `ecad case {file}` is enough.", Setup::path(Path::new(file)).display());
        }
    }
    Ok(if is_wrong { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

pub(crate) fn mark(level: Level) -> &'static str {
    match level {
        Level::Good => "fits",
        Level::Note => "note",
        Level::Doubt => "LOOK",
        Level::Wrong => "WRONG",
    }
}

fn print(file: &str, look: &Look, fitted: &Fitted, setup: &Setup, findings: &[Finding], heat: &Option<Result<Warm, String>>, all: bool) {
    let of_case: Vec<usize> = (0..look.case.pieces.len()).filter(|i| !look.found.own.contains(i)).collect();
    let wide = ecad_enclosure::size(look.case.room).map(|v| three(v));
    println!("{file} in {}: {} pieces, {} mm", setup.file, of_case.len(), wide.join(" × "));
    println!("Place of the board: {}.", look.found.how.says(&look.case).english());
    if !look.others.is_empty() && (all || !look.found.is_sure) {
        println!("Other places:");
        for (i, o) in look.others.iter().enumerate().take(if all { 8 } else { 3 }) {
            println!("  --place {}  {}", i + 2, o.how.says(&look.case).english());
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
        println!("{:<6} {}", mark(f.level), f.title.english());
        if !f.help.is_empty() {
            println!("       {}", f.help.english());
        }
    }
    for f in good.iter().take(if all { good.len() } else { 12 }) {
        println!("{:<6} {}", mark(f.level), f.title.english());
    }
    if look.meetings.is_empty() {
        println!("No plug, button, lamp or screen of this board needs an opening, as far as names and shapes tell.");
    }
    match heat {
        None => {}
        Some(Err(why)) => println!("\nHow warm it gets can't be told: {why}. Say what gets warm, such as --load U1=2W"),
        Some(Ok(h)) => warmth(h, fitted, &setup.pads, all),
    }
    println!("\n{ABOUT}");
}

pub(crate) fn warmth(h: &Warm, fitted: &Fitted, pads: &[String], all: bool) {
    println!("\nWarmth with {} W, {}", three(h.watts), of(h));
    let around = &h.around;
    let more = vec![
        vec!["the air inside".to_owned(), String::new(), degrees(around.air).english().to_owned()],
        vec!["the outside of the case, at its warmest place".to_owned(), String::new(), degrees(around.touch).english().to_owned()],
    ];
    parts(h, fitted, more, all);
    println!("  {}", h.says().english());
    padded(h, fitted, pads);
}

pub(crate) fn of(h: &Warm) -> &'static str {
    if h.is_told { "as you said" } else { "at most" }
}

/// How warm the parts of a board get, and what is told below them.
pub(crate) fn parts(h: &Warm, fitted: &Fitted, more: Vec<Vec<String>>, all: bool) {
    let mut rows = vec![vec![String::new(), "in the open".to_owned(), "in the case".to_owned()]];
    for &(part, open, inside) in h.parts.iter().take(if all { h.parts.len() } else { 8 }) {
        let f = &fitted.board.footprints[part as usize];
        rows.push(vec![format!("{} ({})", f.reference(), f.value()), degrees(open).english().to_owned(), degrees(inside).english().to_owned()]);
    }
    rows.push(vec!["the board, at its warmest place".to_owned(), degrees(h.board[0]).english().to_owned(), degrees(h.board[1]).english().to_owned()]);
    rows.extend(more);
    table(&rows);
}

pub(crate) fn padded(h: &Warm, fitted: &Fitted, pads: &[String]) {
    for name in pads {
        let of = fitted.board.footprints.iter().position(|f| f.reference() == name);
        match of.and_then(|i| h.about.pad_thick(i)) {
            Some(thick) => println!("  The pad on {name} has to be {} thick.", ecad_enclosure::mm(thick).english()),
            None => println!("  A pad on {name} reaches nothing: there is no case within 12 mm over it."),
        }
    }
}

/// A finding for other programs.
pub(crate) fn as_json<'a>(f: &Finding, meeting: Option<&ecad_enclosure::Meeting>, name: impl Fn(usize) -> &'a str) -> Value {
    let short = |v: f64| (v * 1000.0).round() / 1000.0;
    let about = match f.about {
        About::Place => "place",
        About::Opening => "opening",
        About::Clash => "clash",
        About::Finger => "finger",
        About::Radio => "radio",
        About::Heat => "warmth",
        About::Boards => "boards",
        About::Cable => "cable",
    };
    let level = match f.level {
        Level::Good => "good",
        Level::Note => "note",
        Level::Doubt => "doubt",
        Level::Wrong => "wrong",
    };
    let mut out = json!({ "about": about, "level": level, "title": f.title.english(), "help": f.help.english(), "at": f.at.map(short) });
    if let Some(i) = f.footprint {
        out["part"] = json!(name(i));
    }
    if let Some(m) = meeting {
        out["kind"] = json!(m.what.english());
        out["gaps"] = json!(m.gaps.map(|g| g.map(|v| if v.is_finite() { Some(short(v)) } else { None })));
        out["off"] = json!(m.off.map(|o| o.map(short)));
        out["behind"] = json!(m.behind.map(short));
    }
    out
}

pub(crate) fn warm_json<'a>(h: &Warm, name: impl Fn(usize) -> &'a str) -> Value {
    let short = |v: f64| (v * 1000.0).round() / 1000.0;
    let around = &h.around;
    let parts = h.parts.iter().map(|&(p, a, b)| json!({ "part": name(p as usize), "open": short(a), "in_case": short(b) }));
    json!({
        "watts": short(h.watts),
        "air": short(around.air),
        "outside": short(around.touch),
        "litres_a_minute": short(around.flow),
        "board": h.board.map(short),
        "parts": parts.collect::<Vec<_>>(),
    })
}

/// The same for other programs.
fn told(look: &Look, fitted: &Fitted, setup: &Setup, findings: &[Finding], heat: &Option<Result<Warm, String>>) -> Value {
    let name = |i: usize| fitted.board.footprints[i].reference();
    let short = |v: f64| (v * 1000.0).round() / 1000.0;
    let all = findings.iter().map(|f| as_json(f, f.meeting.map(|i| &look.meetings[i]), name));
    let seat = look.found.seat;
    let mut out = json!({
        "case": setup.file,
        "board": { "at": seat.origin.map(short), "x": seat.axes[0], "z": seat.axes[2], "found": look.found.how.says(&look.case).english(), "is_sure": look.found.is_sure },
        "move": look.shift.map(|s| s.map(short)),
        "findings": all.collect::<Vec<_>>(),
    });
    match heat {
        None => {}
        Some(Err(why)) => out["warmth"] = json!({ "unknown": why }),
        Some(Ok(h)) => out["warmth"] = warm_json(h, name),
    }
    out
}
