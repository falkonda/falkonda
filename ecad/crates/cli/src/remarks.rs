use ecad_board::Board;
use ecad_geom::{Pt, pt};
use ecad_remarks::{Event, Half, How, Place, Point, Remark, Remarks, Seen, What, Where, author, on_board, on_page, path_for, stands};
use ecad_schematic::Design;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

type Error = Box<dyn std::error::Error>;

/// The halves of a project, as far as they are there.
struct Project {
    file: PathBuf,
    board: Option<Board>,
    design: Option<Design>,
}

impl Project {
    fn open(file: &str) -> Result<Project, Error> {
        let file = PathBuf::from(file);
        let is_design = |e: &str| matches!(e, "kicad_pro" | "kicad_sch" | "kicad_pcb" | "remarks");
        if !file.extension().and_then(|e| e.to_str()).is_some_and(is_design) {
            return Err("it needs the project, the board or the schematic".into());
        }
        let there = |ending: &str| Some(file.with_extension(ending)).filter(|p| p.exists());
        let board = there("kicad_pcb").as_deref().map(Board::open).transpose()?;
        let design = there("kicad_sch").map(|p| Design::load(&p)).transpose()?;
        if board.is_none() && design.is_none() {
            return Err(format!("there is no board and no schematic called {}", file.with_extension("").display()).into());
        }
        Ok(Project { file, board, design })
    }

    fn add(&self, by: Option<&str>, what: What) -> Result<Remarks, Error> {
        let mut all = Remarks::load(&self.file)?;
        let is_first = !path_for(&self.file).exists();
        let folder = self.file.parent().unwrap_or(Path::new("."));
        let by = by.map_or_else(|| author(folder), str::to_owned);
        all.add(&self.file, Event::new(&by, what))?;
        if is_first {
            println!("wrote {}. Commit it with the project, git puts together what several people write", path_for(&self.file).display());
        }
        Ok(all)
    }

    /// Where a remark is, in words.
    fn place(&self, place: &Place) -> String {
        let on = |w: &Where| match w {
            Where::Front => "on the front".to_owned(),
            Where::Back => "on the back".to_owned(),
            Where::Page(file) => format!("on {file}"),
        };
        let mm = |v: i32| (f64::from(v) / 1e4).round() / 100.0;
        let spot = |at: Pt| format!("{} {}", mm(at.x), mm(at.y));
        let Some(now) = stands(place, self.board.as_ref(), self.design.as_ref()) else {
            return format!("{} at {}, which is not there any more", on(&place.on), spot(place.at));
        };
        match (&now.part, &place.with) {
            (Some(part), _) => format!("at {part} {}", on(&now.on)),
            (None, Some(was)) if now.is_gone => format!("at {}, which is not there any more", was.name),
            _ => format!("{} at {}", on(&now.on), spot(now.at)),
        }
    }
}

/// `2026-12-31 10:30`
fn when(time: &str) -> String {
    time.get(..16).unwrap_or(time).replace('T', " ")
}

fn indented(text: &str, by: &str) -> String {
    text.replace('\n', &format!("\n{by}"))
}

fn list(project: &Project, all: &[Remark], only_open: bool) {
    let shown = |is_done: bool| all.iter().filter(move |r| r.done.is_some() == is_done);
    let open = shown(false).count();
    if all.is_empty() {
        return println!("There are no remarks");
    }
    println!("{open} open, {} done", all.len() - open);
    for r in shown(false).chain(shown(true).filter(|_| !only_open)) {
        let place = r.place.as_ref().map_or("about everything".to_owned(), |p| project.place(p));
        println!("\n{:>3}  {}", r.number, indented(&r.text, "     "));
        println!("     {place}, {} {}", r.by, when(&r.time));
        for a in &r.answers {
            println!("     > {}  ({} {})", indented(&a.text, "       "), a.by, when(&a.time));
        }
        if let Some((by, time)) = &r.done {
            println!("     done, {by} {}", when(time));
        }
    }
}

/// Takes a word with a value out of the options.
fn taken<'a>(words: &mut Vec<&'a str>, name: &str) -> Result<Option<&'a str>, Error> {
    let Some(at) = words.iter().position(|w| *w == name) else { return Ok(None) };
    if at + 1 >= words.len() {
        return Err(format!("{name} needs something behind it").into());
    }
    words.remove(at);
    Ok(Some(words.remove(at)))
}

fn flag(words: &mut Vec<&str>, name: &str) -> bool {
    let before = words.len();
    words.retain(|w| *w != name);
    words.len() < before
}

/// The part or the place that a new remark is for.
fn place(project: &Project, at: Option<&str>, page: Option<&str>, is_back: bool) -> Result<Option<Place>, Error> {
    let Some(at) = at else {
        return if page.is_some() || is_back { Err("--page and --back need a place with --at".into()) } else { Ok(None) };
    };
    let numbers: Option<Vec<f64>> = at.split([',', ' ']).filter(|w| !w.is_empty()).map(|w| w.parse().ok()).collect();
    let numbers = numbers.filter(|n| n.len() == 2 && n.iter().all(|v: &f64| v.abs() < 2147.0));
    let spot = numbers.map(|n| pt((n[0] * 1e6).round() as i32, (n[1] * 1e6).round() as i32));
    if let Some(page) = page {
        let design = project.design.as_ref().ok_or("there is no schematic")?;
        let own = design.sheets.iter().find(|s| {
            let file = &design.pages[s.page].0;
            s.own_name.eq_ignore_ascii_case(page) || file.file_name().is_some_and(|n| n == page) || file.file_stem().is_some_and(|n| n == page)
        });
        let own = own.ok_or_else(|| format!("there is no page {page}"))?.page;
        if let Some(spot) = spot {
            return Ok(Some(on_page(design, own, spot, None)));
        }
        let part = design.parts.iter().find(|p| design.sheets[p.sheet].page == own && p.reference.eq_ignore_ascii_case(at));
        let symbol = design.symbol(part.ok_or_else(|| format!("there is no {at} on this page"))?);
        return Ok(Some(on_page(design, own, symbol.at, Some(symbol))));
    }
    if let Some(board) = &project.board {
        if let Some(spot) = spot {
            return Ok(Some(on_board(board, spot, is_back, None)));
        }
        if let Some(f) = board.footprint(at) {
            return Ok(Some(on_board(board, f.transform.translate, false, Some(f))));
        }
    }
    let design = project.design.as_ref();
    let part = design.and_then(|d| Some((d, d.parts.iter().find(|p| p.reference.eq_ignore_ascii_case(at))?)));
    let (design, part) = part.ok_or_else(|| match spot {
        Some(_) => "there is no board. For a place in the schematic, name the page with --page".to_owned(),
        None => format!("there is no part {at}"),
    })?;
    let symbol = design.symbol(part);
    Ok(Some(on_page(design, design.sheets[part.sheet].page, symbol.at, Some(symbol))))
}

fn find<'a>(all: &'a [Remark], number: &str) -> Result<&'a Remark, Error> {
    let own = all.iter().find(|r| r.number.to_string() == number.trim_start_matches('#'));
    own.ok_or_else(|| format!("there is no remark {number}").into())
}

/// `ecad remarks PROJECT [add TEXT | answer N TEXT | done N | open N | remove N]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let project = Project::open(file)?;
    let mut words = words.to_vec();
    let by = taken(&mut words, "--by")?;
    let all = || Ok::<_, Error>(Remarks::load(&project.file)?.all());
    match words.as_slice() {
        [] => list(&project, &all()?, false),
        ["--open"] => {
            let all = all()?;
            list(&project, &all, true);
            // So that a script can wait for them.
            return Ok(if all.iter().any(|r| r.done.is_none()) { ExitCode::FAILURE } else { ExitCode::SUCCESS });
        }
        ["add", ..] => {
            let mut own = words[1..].to_vec();
            let (at, page, is_back) = (taken(&mut own, "--at")?, taken(&mut own, "--page")?, flag(&mut own, "--back"));
            let [text] = own[..] else { return Err("say the remark as one text, in quotes".into()) };
            if text.trim().is_empty() {
                return Err("the remark says nothing".into());
            }
            let place = place(&project, at, page, is_back)?;
            let all = project.add(by, What::Remark { place, text: text.trim().to_owned() })?.all();
            let own = all.iter().max_by_key(|r| r.number).ok_or("it was not kept")?;
            println!("remark {} is kept", own.number);
        }
        ["answer", number, text] => {
            let to = find(&all()?, number)?.id.clone();
            project.add(by, What::Answer { to, text: text.trim().to_owned() })?;
            println!("remark {number} has your answer");
        }
        [word @ ("done" | "open" | "remove"), number] => {
            let to = find(&all()?, number)?.id.clone();
            let what = match *word {
                "remove" => What::Away { to, is_away: true },
                word => What::Done { to, is_done: word == "done" },
            };
            project.add(by, what)?;
            println!("remark {number} is {}", match *word { "remove" => "taken away", word => word });
        }
        _ => return Err("it can add, answer, done, open or remove. See ecad help".into()),
    }
    Ok(ExitCode::SUCCESS)
}

fn show(points: &[Point]) {
    let settled = points.iter().filter(|p| p.is_settled()).count();
    println!("{settled} of {} looked at and right", points.len());
    let mut half = None;
    for (i, p) in points.iter().enumerate() {
        if half != Some(p.half) {
            println!("\n{}", if p.half == Half::Schematic { "Schematic" } else { "Board" });
            half = Some(p.half);
        }
        let sign = match &p.tick {
            None => "[ ]",
            Some(t) if t.how == How::Wrong => "[!]",
            Some(t) if t.is_old => "[?]",
            Some(t) if t.how == How::Skip => "[-]",
            Some(_) => "[x]",
        };
        println!("{:>3} {sign} {}", i + 1, p.text);
        if let Some(t) = &p.tick {
            let what = match t.how {
                How::Good => "right",
                How::Wrong => "wrong",
                How::Skip | How::Open => "doesn't apply",
            };
            let since = if t.is_old { ". The design has changed since, look again" } else { "" };
            let why = if t.text.is_empty() { String::new() } else { format!(": {}", t.text) };
            println!("        {what}{why}  ({} {}){since}", t.by, when(&t.time));
        }
    }
}

/// `ecad review PROJECT [ok N | wrong N WHY | skip N | clear N | add TEXT | remove N]`
pub fn review(file: &str, words: &[&str]) -> crate::Outcome {
    let project = Project::open(file)?;
    let mut words = words.to_vec();
    let by = taken(&mut words, "--by")?;
    let seen = Seen::of(project.board.as_ref(), project.design.as_ref());
    let points = Remarks::load(&project.file)?.review(&seen).points;
    let find = |number: &str| {
        let own = number.parse::<usize>().ok().and_then(|n| points.get(n.checked_sub(1)?));
        own.ok_or_else(|| Error::from(format!("there is no point {number}")))
    };
    let tick = |number: &str, how: How, text: &str| {
        let p = find(number)?;
        let seen = seen.on(p.half, p.only_places);
        let seen = seen.or((how != How::Good).then(String::new)).ok_or("that half of the design is not there yet")?;
        project.add(by, What::Tick { to: p.id.clone(), how, seen, text: text.trim().to_owned() })
    };
    match words.as_slice() {
        [] => {
            show(&points);
            let is_done = points.iter().all(Point::is_settled);
            return Ok(if is_done { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        ["ok", numbers @ ..] if !numbers.is_empty() => {
            for n in numbers {
                tick(n, How::Good, "")?;
            }
        }
        ["skip", numbers @ ..] if !numbers.is_empty() => {
            for n in numbers {
                tick(n, How::Skip, "")?;
            }
        }
        ["clear", number] => _ = tick(number, How::Open, "")?,
        ["wrong", number, why] => _ = tick(number, How::Wrong, why)?,
        ["add", ..] => {
            let mut own = words[1..].to_vec();
            let half = if flag(&mut own, "--schematic") { Half::Schematic } else { Half::Board };
            let [text] = own[..] else { return Err("say the point as one text, in quotes".into()) };
            project.add(by, What::Point { half, text: text.trim().to_owned() })?;
        }
        ["remove", number] => {
            let p = find(number)?;
            project.add(by, What::Away { to: p.id.clone(), is_away: true })?;
        }
        _ => return Err("it can say ok, wrong, skip, clear, add or remove. See ecad help".into()),
    }
    show(&Remarks::load(&project.file)?.review(&seen).points);
    Ok(ExitCode::SUCCESS)
}
