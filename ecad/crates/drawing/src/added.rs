//! Draws what a person put on a sheet.

use ecad_say::{Said, say, word};
use crate::Drawing;
use crate::anchor::Anchor;
use crate::changes::{Added, How, Thing};
use crate::facts::{self, of};
use crate::parts::Side;
use crate::plate::{self, Facts, View};
use crate::sheet::{Area, HAIR, LARGE, LETTER, P2, Piece, Scale, Sheet, Sort, room};
use crate::size::{self, Measured, Says};
use crate::table::{LINE, wrapped, Table, words};
use crate::views::{self, Shows};
use ecad_geom::{Rect, pt};
use ecad_scene::Stand;

/// The views come first, as the sizes lie on them.
pub fn draw(s: &mut Sheet, facts: &Facts) {
    let all = s.change.added.clone();
    let mut views = 0;
    for a in &all {
        if let Thing::View { .. } = a.what {
            view(s, facts, a, &mut views);
        }
    }
    for a in &all {
        let result = match &a.what {
            Thing::View { .. } => Ok(()),
            Thing::Table { of, title } => table(s, facts, a, of, title.as_deref()),
            Thing::Size { how, of, view, words, tolerance } => {
                let says = Says { words: words.as_deref(), tolerance: *tolerance };
                size(s, facts, a, *how, of, view, &says)
            }
            Thing::Note { words, to, view, height } => note(s, facts, a, words, to.as_deref().zip(view.as_deref()), height.unwrap_or(LETTER)),
        };
        if let Err(why) = result {
            // It stays on the list, so that a person can take it off or put it right.
            s.doubts.push(say!("{}: {why}", capital(&a.id)));
        }
    }
}

pub fn capital(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or_else(String::new, |c| c.to_uppercase().chain(all).collect())
}

fn piece(a: &Added, name: String, sort: Sort, view: Option<View>) -> Piece {
    Piece { id: a.id.clone(), name, sort, is_added: true, area: Area::default(), at: a.at, way: None, view }
}

/// The part of the board that a view shows, in nanometres.
fn shown(facts: &Facts, shows: Shows, area: Option<[f64; 4]>) -> Rect {
    let whole = shows.extent(facts);
    let Some(a) = area.filter(|_| shows.is_flat()) else { return whole };
    let nm = |v: f64| (v * 1e6).round() as i32;
    Rect::of([pt(nm(a[0]), nm(a[1])), pt(nm(a[2]), nm(a[3]))])
}

/// The scale at which a view fits on a sheet, if nobody chose one.
pub fn usual_scale(facts: &Facts, shows: Shows, area: Option<[f64; 4]>, paper: P2) -> Scale {
    let [w, h] = room(paper).size();
    let part = if area.is_some() { 0.3 } else { 0.55 };
    Scale::fitting(plate::size(shown(facts, shows, area)), [w * part, h * part], if area.is_some() { 20.0 } else { 5.0 })
}

/// The part of the board for a detail of a part, with a little room around it: left, top, right, bottom.
pub fn around_part(facts: &Facts, name: &str) -> Option<[f64; 4]> {
    use ecad_board::Layer;
    let all = &facts.board.footprints;
    let body = [Layer::F_CU, Layer::B_CU].into_iter().find_map(|side| {
        let on = Side::new(facts, side);
        on.bodies().find(|(i, _)| all[*i].reference().eq_ignore_ascii_case(name)).map(|b| b.1)
    })?;
    let r = body.grown(2_000_000);
    Some([r.min.x, r.min.y, r.max.x, r.max.y].map(|v| f64::from(v) / 1e6))
}

fn view(s: &mut Sheet, facts: &Facts, a: &Added, views: &mut u8) {
    let Thing::View { of, scale, title, area, marked } = &a.what else { return };
    let Some(shows) = Shows::parse(facts.board, of) else {
        return s.doubts.push(say!("{}: this board has no {of}", capital(&a.id)));
    };
    let bounds = shown(facts, shows, *area);
    let scale = scale.unwrap_or_else(|| usual_scale(facts, shows, *area, s.size));
    let v = View::new(bounds, scale, a.at, shows == Shows::Parts(ecad_board::Layer::B_CU));
    let letter = area.map(|_| {
        *views += 1;
        char::from(b'A' + (*views - 1) % 26)
    });
    let usual = || match letter {
        Some(l) => format!("Detail {l}"),
        None => shows.title(facts.board),
    };
    let name = title.clone().unwrap_or_else(usual);
    let window = Area::around(a.at, plate::size(bounds).map(|v| v * scale.factor()));
    s.put(piece(a, name.clone(), Sort::View, shows.is_flat().then_some(v)), |s| {
        s.canvas.window = area.map(|_| window);
        let says = shows.draw(s, facts, &v);
        s.canvas.window = None;
        if area.is_some() {
            views::frame(s, window);
        }
        let foot = s.canvas.used.map_or(window.max[1], |u| u.max[1].max(window.max[1]));
        s.canvas.text(&format!("{name} ({})", scale.text()), [a.at[0], foot + 5.0], Stand::middle(LARGE));
        if !shows.is_flat() {
            let width = window.size()[0].max(80.0);
            for (i, line) in says.iter().flat_map(|t| wrapped(t, width)).enumerate() {
                s.canvas.text(&line, [a.at[0], foot + 10.0 + LINE * i as f64], Stand::middle(LETTER));
            }
        }
        None
    });
    if let (Some(area), Some(l), Some(on)) = (area, letter, marked.as_deref().and_then(|m| s.view(m))) {
        views::mark(s, &on, *area, &title.clone().unwrap_or_else(|| l.to_string()));
    }
}

fn table(s: &mut Sheet, facts: &Facts, a: &Added, of: &str, title: Option<&str>) -> Result<(), Said> {
    let mut tables = tables(facts, of)?;
    if let Some(title) = title {
        tables[0].title = title.to_owned();
    }
    // A long one goes on beside itself.
    let bottom = room(s.size).max[1];
    let high = bottom - a.at[1];
    s.put(piece(a, tables[0].title.clone(), Sort::Table, None), |s| {
        let mut at = a.at;
        for t in &tables {
            for part in t.parts(high) {
                part.draw(s, at);
                at[0] += part.size()[0] + 4.0;
            }
        }
        None
    });
    Ok(())
}

/// What a table with this name says.
pub fn tables(facts: &Facts, of: &str) -> Result<Vec<Table>, Said> {
    let board = facts.board;
    let out = match of {
        "layers" => vec![facts::layers(board).0],
        "holes" => facts::holes(board),
        "screws" => plate::screw_table(facts).into_iter().collect(),
        "parts" => parts(facts).into_iter().collect(),
        other => {
            let name = other.strip_prefix("pins ").ok_or_else(|| say!("there is no table {other}: say layers, holes, screws, parts or pins J1"))?;
            let f = board.footprints.iter().find(|f| f.reference().eq_ignore_ascii_case(name)).ok_or_else(|| say!("there is no part {name} on the board"))?;
            let doc = &board.doc;
            let does = |p: &ecad_board::Pad| {
                let node = doc.find(p.node, "pinfunction")?;
                doc.arg(node, 0).map(|a| ecad_fab::unescape(&doc.text(a))).filter(|t| !t.is_empty())
            };
            let is_named = f.pads.iter().any(|p| does(p).is_some());
            let mut rows: Vec<Vec<String>> = Vec::new();
            for p in f.pads.iter().filter(|p| !p.number.is_empty()) {
                let net = board.nets.get(p.net.0 as usize).map_or("", String::as_str);
                let mut row = vec![p.number.clone(), if net.is_empty() { "not joined".to_owned() } else { ecad_fab::unescape(net) }];
                if is_named {
                    row.insert(1, does(p).unwrap_or_default());
                }
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
            rows.sort_by(|a, b| ecad_fab::by_number(&a[0], &b[0]));
            vec![Table { title: format!("Pins of {}", f.reference()), head: words(if is_named { &["Pin", "Name", "Net"] } else { &["Pin", "Net"] }), rows }]
        }
    };
    if out.is_empty() { Err(say!("this board has nothing for a table of {of}")) } else { Ok(out) }
}

fn parts(facts: &Facts) -> Option<Table> {
    let (_, lines) = ecad_fab::parts_lines(facts.board);
    let row = |l: &ecad_fab::PartsLine| {
        let wrapped = broken(&l.references);
        let first = vec![l.references.len().to_string(), wrapped[0].clone(), l.value.clone(), l.package.to_owned()];
        let more = wrapped[1..].iter().map(|w| vec![String::new(), w.clone(), String::new(), String::new()]);
        std::iter::once(first).chain(more).collect::<Vec<_>>()
    };
    let rows: Vec<Vec<String>> = lines.iter().flat_map(row).collect();
    (!rows.is_empty()).then(|| Table { title: word!("Parts").to_owned(), head: words(&["Count", "Names", "Value", "Package"]), rows })
}

/// Names in lines that are not too long.
fn broken(names: &[String]) -> Vec<String> {
    const LONG: usize = 34;
    let mut out = vec![String::new()];
    for n in names {
        let last = out.last_mut().expect("there is one");
        if last.is_empty() {
            *last = n.clone();
        } else if last.len() + n.len() + 2 <= LONG {
            *last += &format!(", {n}");
        } else {
            last.push(',');
            out.push(n.clone());
        }
    }
    out
}

/// What a size measures now.
pub fn measured(facts: &Facts, how: How, of: &[String]) -> Result<Measured, Said> {
    if of.len() != how.places() {
        return Err(say!("a size of the kind {} needs {} places", how.name(), how.places()));
    }
    let anchors = of.iter().map(|t| Anchor::parse(t)).collect::<Result<Vec<_>, _>>()?;
    let gone = |t: &str| say!("{t} is not on the board any more");
    let places = || anchors.iter().zip(of).map(|(a, t)| a.place(facts).ok_or_else(|| gone(t))).collect::<Result<Vec<_>, _>>();
    match how {
        How::Diameter | How::Radius => {
            places()?;
            let (at, r) = anchors[0].round(facts).ok_or_else(|| say!("there is no round hole or edge at {}", of[0]))?;
            Ok(Measured::Round(at, r))
        }
        How::Angle => {
            let p = places()?;
            Ok(Measured::Corner([p[0], p[1], p[2]]))
        }
        _ => {
            let p = places()?;
            Ok(Measured::Between([p[0], p[1]]))
        }
    }
}

fn size(s: &mut Sheet, facts: &Facts, a: &Added, how: How, of: &[String], view: &str, says: &Says) -> Result<(), Said> {
    let v = s.view(view).ok_or_else(|| say!("the view it was on is gone"))?;
    let what = measured(facts, how, of)?;
    let name = says.text(&size::value(how, &what).unwrap_or_default());
    s.put(piece(a, name, Sort::Size, None), |s| size::draw(s, &v, how, &what, a.at, says));
    Ok(())
}

fn note(s: &mut Sheet, facts: &Facts, a: &Added, text: &str, to: Option<(&str, &str)>, height: f64) -> Result<(), Said> {
    let target = to.map(|(to, view)| {
        let v = s.view(view).ok_or_else(|| say!("the view it points at is gone"))?;
        let p = Anchor::parse(to)?.place(facts).ok_or_else(|| say!("{to} is not on the board any more"))?;
        Ok::<P2, Said>(v.at(p.vec()))
    });
    let (target, why) = match target {
        Some(Ok(t)) => (Some(t), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let first = text.lines().next().unwrap_or("").to_owned();
    s.put(piece(a, first, Sort::Note, None), |s| {
        let step = height * 1.7;
        let mut wide = 0.0f64;
        for (i, line) in text.lines().enumerate() {
            wide = wide.max(crate::pen::Pen::width(line, height));
            s.canvas.text(line, [a.at[0], a.at[1] + step * i as f64], Stand::left(height));
        }
        if let Some(t) = target {
            // From the side of the text that is nearer.
            let from = if t[0] < a.at[0] + wide / 2.0 { [a.at[0] - 1.2, a.at[1]] } else { [a.at[0] + wide + 1.2, a.at[1]] };
            let d = [t[0] - from[0], t[1] - from[1]];
            let long = d[0].hypot(d[1]);
            if long > 1.0 {
                s.canvas.line(&[from, t], HAIR);
                s.arrow(t, d.map(|c| c / long));
            }
        }
        None
    });
    why.map_or(Ok(()), Err)
}

/// Where the lower left corner of the board is, to say places as the drawing does.
pub fn from_corner(facts: &Facts, at: ecad_geom::Pt) -> P2 {
    [of(at.x) - of(facts.bounds.min.x), of(facts.bounds.max.y) - of(at.y)]
}

/// A view with the scale that suits it, and where on the sheet there is room for it. A part of the board, which `area`
/// is, is marked on the first view, or on `marked`.
pub fn new_view(facts: &Facts, on: &Drawing, of: &str, area: Option<[f64; 4]>, scale: Option<Scale>, marked: Option<&str>) -> Result<(Thing, P2), Said> {
    let shows = Shows::parse(facts.board, of).ok_or_else(|| say!("a view can show board, front, back, side, \"right side\" or a layer, not {of}"))?;
    let area = area.filter(|_| shows.is_flat());
    let scale = scale.unwrap_or_else(|| usual_scale(facts, shows, area, on.size));
    let [w, h] = plate::size(shown(facts, shows, area)).map(|v| v * scale.factor());
    let first = || on.pieces.iter().find(|p| p.view.is_some()).map(|p| &*p.id);
    let marked = area.and(marked.or_else(first)).map(str::to_owned);
    let at = crate::edit::free_place(on, [w, h + 12.0]);
    Ok((Thing::View { of: of.to_owned(), scale: Some(scale), title: None, area, marked }, at))
}

/// A table, and where on the sheet there is room for it.
pub fn new_table(facts: &Facts, on: &Drawing, of: &str) -> Result<(Thing, P2), Said> {
    let size = table_size(facts, of)?;
    let [x, y] = crate::edit::free_place(on, size);
    Ok((Thing::Table { of: of.to_owned(), title: None }, [x - size[0] / 2.0, y - size[1] / 2.0]))
}

/// The room that a table takes.
fn table_size(facts: &Facts, of: &str) -> Result<P2, Said> {
    let all = tables(facts, of)?;
    let sizes = || all.iter().map(Table::size);
    Ok([sizes().map(|s| s[0] + 4.0).sum::<f64>() - 4.0, sizes().map(|s| s[1]).fold(0.0, f64::max)])
}
