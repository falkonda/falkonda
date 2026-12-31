//! The drawings of a board, and what a person changes on them: `ecad drawing`.

use crate::Outcome;
use ecad_board::Board;
use ecad_drawing::{Anchor, Changes, Drawing, Facts, How, P2, Piece, Scale, Shows, Sort, Thing, View, edit, measured};
use ecad_geom::Pt;
use std::path::Path;
use std::process::ExitCode;

/// `ecad drawing BOARD OUT.pdf|OUT.svg`, or `ecad drawing BOARD [what] ...`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let board = crate::variants::board(file.as_ref(), variant)?;
    let name = Path::new(file).file_stem().unwrap_or_default().to_string_lossy();
    let time = ecad_fab::Stamp::now().time;
    let day = time.split('T').next().unwrap_or("");
    match words[..] {
        [out] if [".pdf", ".svg"].iter().any(|e| out.to_lowercase().ends_with(e)) => write(&board, &name, day, out),
        _ => change(&Facts::new(&board, &name, day), &words),
    }
}

fn write(board: &Board, name: &str, day: &str, out: &str) -> Outcome {
    let all = ecad_drawing::drawings(board, name, day);
    let path = Path::new(out);
    if out.to_lowercase().ends_with(".pdf") {
        std::fs::write(path, ecad_drawing::as_pdf(&all))?;
    } else {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        for (i, d) in all.iter().enumerate() {
            std::fs::write(path.with_file_name(format!("{stem}-{}.svg", i + 1)), d.svg())?;
        }
    }
    println!("wrote {out}");
    for d in &all {
        println!("  {}, {} × {} mm", d.title, d.size[0], d.size[1]);
        doubts(d);
    }
    Ok(ExitCode::SUCCESS)
}

fn doubts(d: &Drawing) {
    for why in &d.doubts {
        println!("    ! {why}");
    }
}

/// What stands behind the first words.
#[derive(Default)]
struct Options<'a> {
    sheet: Option<&'a str>,
    on: Option<&'a str>,
    how: Option<How>,
    off: Option<f64>,
    words: Option<&'a str>,
    tolerance: Option<[f64; 2]>,
    to: Option<&'a str>,
    letters: Option<f64>,
    scale: Option<Scale>,
    area: Option<[f64; 4]>,
    around: Option<&'a str>,
    by: Option<P2>,
    paper: Option<&'a str>,
}

fn number(word: &str) -> Result<f64, String> {
    word.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("{word} is no number"))
}

fn pair(word: &str) -> Result<P2, String> {
    let (x, y) = word.split_once(',').ok_or(format!("{word} is no place: write it as 100,50"))?;
    Ok([number(x)?, number(y)?])
}

fn read<'a>(words: &[&'a str]) -> Result<(Vec<&'a str>, Options<'a>), String> {
    let (mut rest, mut o) = (Vec::new(), Options::default());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "--sheet" => o.sheet = Some(value()?),
            "--on" => o.on = Some(value()?),
            "--level" => o.how = Some(How::Level),
            "--upright" => o.how = Some(How::Upright),
            "--off" => o.off = Some(number(value()?)?),
            "--words" | "--title" => o.words = Some(value()?),
            "--tolerance" => {
                let given = value()?;
                o.tolerance = Some(match given.contains(',') {
                    true => pair(given)?,
                    false => [number(given)?; 2],
                });
            }
            "--to" => o.to = Some(value()?),
            "--letters" => o.letters = Some(number(value()?)?).filter(|h| (0.5..=50.0).contains(h)),
            "--scale" => {
                let given = value()?;
                o.scale = Some(Scale::parse(given).ok_or(format!("{given} is no scale: write 2:1 or 1:5"))?);
            }
            "--area" => {
                let first = value()?;
                if let Ok([a, b]) = pair(first) {
                    let [c, d] = pair(value()?)?;
                    o.area = Some([a.min(c), b.min(d), a.max(c), b.max(d)]);
                } else {
                    o.around = Some(first);
                }
            }
            "--by" => o.by = Some(pair(value()?)?),
            "--paper" => o.paper = Some(value()?),
            other if other.starts_with("--") => return Err(format!("ecad drawing does not know {other}")),
            other => rest.push(other),
        }
    }
    Ok((rest, o))
}

/// The sheet that is meant: by its name, its title or its number, or the first one.
fn sheet<'a>(all: &'a [Drawing], name: Option<&str>) -> Result<&'a Drawing, String> {
    let Some(name) = name else { return all.first().ok_or("there is no sheet left. ecad drawing BOARD back sheet board brings one back".to_owned()) };
    let by_number = name.parse::<usize>().ok().and_then(|n| all.get(n.checked_sub(1)?));
    let by_name = || all.iter().find(|d| d.key.eq_ignore_ascii_case(name) || d.title.eq_ignore_ascii_case(name));
    by_number.or_else(by_name).ok_or(format!("there is no sheet {name}"))
}

fn paper(name: &str) -> Result<&'static str, String> {
    let names = || ecad_drawing::PAPERS.map(|p| p.0).join(", ");
    ecad_drawing::paper_of(name).map(|p| p.0).ok_or_else(|| format!("{name} is no paper: say one of {}", names()))
}

fn change(facts: &Facts, words: &[&str]) -> Outcome {
    let (words, o) = read(words)?;
    let mut changes = Changes::beside(&facts.board.path)?;
    let all = ecad_drawing::drawings_with(facts, &changes);
    if words.is_empty() {
        show(facts, &all);
        return Ok(ExitCode::SUCCESS);
    }
    // Sheets can come back when none is left.
    let mut key = None;
    match words[..] {
        ["add", "sheet", ref title @ ..] => {
            let new = edit::new_sheet(&mut changes, &title.join(" "));
            if let Some(p) = o.paper {
                let made = ecad_drawing::again(facts, &changes, &new, [1, 1]);
                edit::set_paper(&mut changes, &made, paper(p)?);
            }
            key = Some(new);
        }
        ["back", "sheet", name] => {
            let known = ecad_drawing::usual_sheets(facts.board).into_iter().find(|s| s.0 == name || s.1.eq_ignore_ascii_case(name));
            let known = known.ok_or(format!("no sheet {name} is made by itself for this board"))?;
            edit::bring_sheet_back(&mut changes, known.0);
            key = Some(known.0.to_owned());
        }
        _ => {}
    }
    if key.is_none() {
        let on = sheet(&all, o.sheet)?;
        key = Some(on.key.clone());
        one(facts, &mut changes, on, &words, &o)?;
    }
    changes.save(&facts.board.path)?;
    let all = ecad_drawing::drawings_with(facts, &changes);
    let shown: Vec<Drawing> = all.into_iter().filter(|d| Some(&d.key) == key.as_ref()).collect();
    show(facts, &shown);
    Ok(ExitCode::SUCCESS)
}

fn one(facts: &Facts, changes: &mut Changes, on: &Drawing, words: &[&str], o: &Options) -> Result<(), String> {
    let known = |name: &str| -> Result<&Piece, String> {
        let by_name = || on.pieces.iter().find(|p| p.name.eq_ignore_ascii_case(name));
        on.piece(name).or_else(by_name).ok_or(format!("there is no {name} on this sheet. ecad drawing BOARD lists what there is"))
    };
    match words {
        ["add", kind @ ("size" | "diameter" | "radius" | "angle"), places @ ..] => {
            let how = match *kind {
                "diameter" => How::Diameter,
                "radius" => How::Radius,
                "angle" => How::Angle,
                _ => o.how.unwrap_or(How::Straight),
            };
            let of: Vec<String> = places.iter().map(|p| Anchor::parse(p).map(|a| a.to_string())).collect::<Result<_, _>>()?;
            measured(facts, how, &of)?;
            let view = view_for(on, o.on)?;
            let off = o.off.unwrap_or(10.0);
            let at = if matches!(how, How::Diameter | How::Radius) { [off, -off] } else { [off, 0.0] };
            let words = o.words.map(str::to_owned);
            edit::add(changes, on, Thing::Size { how, of, view: view.id.clone(), words, tolerance: o.tolerance }, at);
        }
        ["add", "note", text, at @ ..] => {
            let to = o.to.map(Anchor::parse).transpose()?;
            let view = to.as_ref().map(|_| view_for(on, o.on)).transpose()?;
            let place = to.as_ref().map(|t| t.place(facts).ok_or(format!("{t} is not on the board"))).transpose()?;
            let at = match (at, view.and_then(|p| p.view).zip(place)) {
                ([at], _) => pair(at)?,
                ([], Some((v, p))) => beside(&v, p),
                _ => edit::free_place(on, [40.0, 5.0]),
            };
            let thing = Thing::Note { words: text.replace("\\n", "\n"), to: to.map(|t| t.to_string()), view: view.map(|v| v.id.clone()), height: o.letters };
            edit::add(changes, on, thing, at);
        }
        ["add", "view", of, at @ ..] => {
            let shows = Shows::parse(facts.board, of).ok_or(format!("a view can show board, front, back, side, \"right side\" or a layer, not {of}"))?;
            let of_part = |name| ecad_drawing::around_part(facts, name).ok_or(format!("there is no part {name} on the board"));
            let area = o.area.or(o.around.map(of_part).transpose()?).filter(|_| shows.is_flat());
            let scale = o.scale.unwrap_or_else(|| ecad_drawing::usual_scale(facts, shows, area, on.size));
            let size = match area {
                Some([a, b, c, d]) => [c - a, d - b],
                None => {
                    let (w, h) = shows.extent(facts).size();
                    [w as f64 / 1e6, h as f64 / 1e6]
                }
            };
            let at = match at {
                [at] => pair(at)?,
                _ => edit::free_place(on, [size[0] * scale.factor(), size[1] * scale.factor() + 12.0]),
            };
            let marked = area.and_then(|_| view_for(on, o.on).ok()).map(|p| p.id.clone());
            edit::add(changes, on, Thing::View { of: (*of).to_owned(), scale: Some(scale), title: o.words.map(str::to_owned), area, marked }, at);
        }
        ["add", "table", of @ ..] if !of.is_empty() => {
            let (of, at) = match of {
                [rest @ .., at] if !rest.is_empty() && pair(at).is_ok() => (rest.join(" "), Some(pair(at)?)),
                all => (all.join(" "), None),
            };
            let size = ecad_drawing::table_size(facts, &of)?;
            let at = at.unwrap_or_else(|| {
                let m = edit::free_place(on, size);
                [m[0] - size[0] / 2.0, m[1] - size[1] / 2.0]
            });
            edit::add(changes, on, Thing::Table { of, title: o.words.map(str::to_owned) }, at);
        }
        ["move", name @ .., at] if !name.is_empty() && o.by.is_none() => {
            let piece = known(&name.join(" "))?;
            let to = pair(at)?;
            match piece.sort {
                Sort::Size => return Err("sizes stay at what they measure. Say how far away with change NAME --off".to_owned()),
                _ => edit::put(changes, on, &piece.id, to),
            }
        }
        ["move", name @ ..] if !name.is_empty() => {
            let by = o.by.ok_or("say where to, as in 100,50, or how far, as in --by 10,0")?;
            edit::shift(changes, on, &known(&name.join(" "))?.id, by);
        }
        ["change", name @ ..] if !name.is_empty() => {
            let piece = known(&name.join(" "))?;
            if let Some(scale) = o.scale {
                if piece.sort != Sort::View {
                    return Err(format!("{} has no scale", piece.name));
                }
                edit::set_scale(changes, on, &piece.id, scale);
            }
            if let Some(words) = o.words {
                edit::set_words(changes, on, &piece.id, Some(&words.replace("\\n", "\n")));
            }
            if o.tolerance.is_some() {
                edit::set_tolerance(changes, on, &piece.id, o.tolerance);
            }
            if let Some(off) = o.off.filter(|_| piece.sort == Sort::Size) {
                edit::put(changes, on, &piece.id, [off, piece.at[1]]);
            }
        }
        ["remove", "sheet"] => edit::drop_sheet(changes, &on.key),
        ["remove", name @ ..] if !name.is_empty() => edit::take_off(changes, on, &known(&name.join(" "))?.id),
        ["back", name @ ..] if !name.is_empty() => {
            let name = name.join(" ");
            let found = on.hidden.iter().find(|(id, said)| id.eq_ignore_ascii_case(&name) || said.eq_ignore_ascii_case(&name));
            edit::bring_back(changes, on, &found.ok_or(format!("{name} was not taken off this sheet"))?.0);
        }
        ["paper", name] => edit::set_paper(changes, on, paper(name)?),
        ["title", title @ ..] => edit::set_title(changes, on, &title.join(" ")),
        ["again"] => edit::as_usual(changes, &on.key),
        _ => return Err(format!("ecad drawing can't do: {}. See ecad help", words.join(" "))),
    }
    Ok(())
}

/// Up and to the right of what an arrow points at.
fn beside(v: &View, p: Pt) -> P2 {
    let [x, y] = v.at(p.vec());
    [x + 15.0, y - 15.0]
}

/// The view that a size or a note belongs to.
fn view_for<'a>(on: &'a Drawing, name: Option<&str>) -> Result<&'a Piece, String> {
    let mut views = on.pieces.iter().filter(|p| p.view.is_some());
    match name {
        Some(name) => views.find(|p| p.id.eq_ignore_ascii_case(name) || p.name.eq_ignore_ascii_case(name)).ok_or(format!("there is no view {name} on this sheet")),
        None => views.next().ok_or("this sheet has no view yet: add one with ecad drawing BOARD add view board".to_owned()),
    }
}

/// All sheets with what lies on them.
fn show(facts: &Facts, all: &[Drawing]) {
    let short = |v: f64| (v * 10.0).round() / 10.0;
    for d in all {
        println!("{}: {}, {} at {}", d.key, d.title, d.paper, d.scale.text());
        for p in &d.pieces {
            let [w, h] = p.area.size();
            let place = match p.sort {
                Sort::Size => format!("{} away", short(p.at[0])),
                _ => format!("at {},{}, {} × {} mm", short(p.at[0]), short(p.at[1]), short(w), short(h)),
            };
            println!("  {:<12} {}, {place}", p.id, p.name);
        }
        for (id, name) in &d.hidden {
            println!("  {id:<12} {name}, taken off");
        }
        doubts(d);
    }
    let there: Vec<&str> = all.iter().map(|d| &*d.key).collect();
    if there.len() > 1 {
        for (key, name) in ecad_drawing::usual_sheets(facts.board).into_iter().filter(|s| !there.contains(&s.0)) {
            println!("{key}: {name}, left out");
        }
    }
}
