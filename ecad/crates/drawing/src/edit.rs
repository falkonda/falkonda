//! Everything that can be changed on the drawings. The window and the command both do it with these.

use crate::changes::{Added, Changes, How, Own, SheetChange, Thing};
use crate::sheet::{Area, P2, Scale, Sort, paper_of, room};
use crate::{Drawing, Piece};

/// From now on the sheet keeps its paper and the scale of its view, as places on it only make sense so.
fn hold<'a>(changes: &'a mut Changes, on: &Drawing) -> &'a mut SheetChange {
    let sheet = changes.sheet_mut(&on.key);
    if sheet.paper.is_none() {
        sheet.paper = Some(on.paper.to_owned());
        if !sheet.is_own() {
            sheet.items.entry("view".to_owned()).or_default().scale.get_or_insert(on.scale);
        }
    }
    sheet
}

fn added<'a>(sheet: &'a mut SheetChange, id: &str) -> Option<&'a mut Added> {
    sheet.added.iter_mut().find(|a| a.id == id)
}

fn own<'a>(sheet: &'a mut SheetChange, id: &str) -> &'a mut Own {
    sheet.items.entry(id.to_owned()).or_default()
}

fn round(p: P2) -> P2 {
    p.map(|v| (v * 100.0).round() / 100.0)
}

/// Puts something where its place is `at`, see [`Added::at`].
pub fn put(changes: &mut Changes, on: &Drawing, id: &str, at: P2) {
    let sheet = hold(changes, on);
    match added(sheet, id) {
        Some(a) => a.at = round(at),
        None => own(sheet, id).at = Some(round(at)),
    }
}

/// Where a thing would be if it were pulled so far over the paper.
pub fn pulled(piece: &Piece, by: P2) -> P2 {
    match piece.way {
        Some(way) => [piece.at[0] + by[0] * way[0] + by[1] * way[1], piece.at[1]],
        None => [piece.at[0] + by[0], piece.at[1] + by[1]],
    }
}

/// Moves something over the paper. Sizes only go nearer to what they measure, or further away.
pub fn shift(changes: &mut Changes, on: &Drawing, id: &str, by: P2) {
    if let Some(piece) = on.piece(id) {
        put(changes, on, id, pulled(piece, by));
    }
}

/// Takes something off the sheet, and what lies on it as well.
pub fn take_off(changes: &mut Changes, on: &Drawing, id: &str) {
    let sheet = hold(changes, on);
    let before = sheet.added.len();
    sheet.added.retain(|a| a.id != id);
    if sheet.added.len() == before {
        // It is there by itself, if it is there at all.
        if on.piece(id).is_some() {
            own(sheet, id).hidden = true;
        }
    }
    sheet.added.retain(|a| !matches!(&a.what, Thing::Size { view, .. } if view == id));
    for a in &mut sheet.added {
        if let Thing::Note { to, view, .. } = &mut a.what
            && view.as_deref() == Some(id)
        {
            (*to, *view) = (None, None);
        }
    }
}

/// What was taken off comes back to its place.
pub fn bring_back(changes: &mut Changes, on: &Drawing, id: &str) {
    own(hold(changes, on), id).hidden = false;
}

/// Puts something new on the sheet and gives its name.
pub fn add(changes: &mut Changes, on: &Drawing, what: Thing, at: P2) -> String {
    let kind = match &what {
        Thing::View { .. } => "view",
        Thing::Table { .. } => "table",
        Thing::Size { .. } => "size",
        Thing::Note { .. } => "note",
    };
    let sheet = hold(changes, on);
    let is_free = |id: &String| !sheet.added.iter().any(|a| a.id == *id);
    let id = (1..).map(|n| format!("{kind} {n}")).find(is_free).unwrap_or_default();
    sheet.added.push(Added { id: id.clone(), at: round(at), what });
    id
}

/// How large a view is.
pub fn set_scale(changes: &mut Changes, on: &Drawing, id: &str, to: Scale) {
    let sheet = hold(changes, on);
    match added(sheet, id) {
        Some(Added { what: Thing::View { scale, .. }, .. }) => *scale = Some(to),
        Some(_) => {}
        None => own(sheet, id).scale = Some(to),
    }
}

/// What a note says, what stands above a table or below a view, or a size with `<>` for what was measured. `None` is
/// as it would be by itself.
pub fn set_words(changes: &mut Changes, on: &Drawing, id: &str, new: Option<&str>) {
    let sheet = hold(changes, on);
    let new = new.filter(|t| !t.trim().is_empty()).map(str::to_owned);
    match added(sheet, id).map(|a| &mut a.what) {
        Some(Thing::Note { words, .. }) => *words = new.unwrap_or_else(|| words.clone()),
        Some(Thing::View { title: words, .. } | Thing::Table { title: words, .. } | Thing::Size { words, .. }) => *words = new,
        None => own(sheet, id).words = new,
    }
}

/// How far a size may be off: more, less.
pub fn set_tolerance(changes: &mut Changes, on: &Drawing, id: &str, to: Option<[f64; 2]>) {
    let sheet = hold(changes, on);
    let to = to.filter(|t| *t != [0.0, 0.0]);
    match added(sheet, id).map(|a| &mut a.what) {
        Some(Thing::Size { tolerance, .. }) => *tolerance = to,
        Some(_) => {}
        None => own(sheet, id).tolerance = to,
    }
}

/// Another paper. What was put somewhere goes along, and the view gets the scale that fits.
pub fn set_paper(changes: &mut Changes, on: &Drawing, name: &str) {
    let Some((name, to)) = paper_of(name) else { return };
    let from = on.size;
    let sheet = hold(changes, on);
    sheet.paper = Some(name.to_owned());
    let along = |p: P2| round([p[0] * to[0] / from[0], p[1] * to[1] / from[1]]);
    let is_place = |id: &str| on.piece(id).is_none_or(|p| p.sort != Sort::Size);
    for (id, own) in &mut sheet.items {
        own.at = own.at.map(|p| if is_place(id) { along(p) } else { p });
    }
    if let Some(view) = sheet.items.get_mut("view") {
        view.scale = None;
    }
    for a in sheet.added.iter_mut().filter(|a| !matches!(a.what, Thing::Size { .. })) {
        a.at = along(a.at);
    }
}

pub fn set_title(changes: &mut Changes, on: &Drawing, title: &str) {
    changes.sheet_mut(&on.key).title = Some(title.trim().to_owned()).filter(|t| !t.is_empty());
}

/// An empty sheet of one's own after all others. Gives its name.
pub fn new_sheet(changes: &mut Changes, title: &str) -> String {
    let key = (1..).map(|n| format!("own {n}")).find(|k| changes.sheet(k).is_none()).unwrap_or_default();
    changes.sheet_mut(&key).title = Some(title.trim().to_owned()).filter(|t| !t.is_empty());
    key
}

/// Takes a whole sheet away. One that is there by itself can come back with [`bring_sheet_back`].
pub fn drop_sheet(changes: &mut Changes, key: &str) {
    if changes.sheet(key).is_some_and(SheetChange::is_own) {
        changes.sheets.retain(|s| s.key != key);
    } else {
        changes.sheet_mut(key).left_out = true;
    }
}

pub fn bring_sheet_back(changes: &mut Changes, key: &str) {
    changes.sheet_mut(key).left_out = false;
    tidy(changes);
}

/// Something that is there by itself is again as it would be.
pub fn usual_again(changes: &mut Changes, on: &Drawing, id: &str) {
    if let Some(sheet) = changes.sheets.iter_mut().find(|s| s.key == on.key) {
        sheet.items.remove(id);
    }
    tidy(changes);
}

/// How a size between two places is measured.
pub fn set_how(changes: &mut Changes, on: &Drawing, id: &str, to: How) {
    if let Some(Added { what: Thing::Size { how, .. }, .. }) = added(hold(changes, on), id)
        && how.places() == to.places()
    {
        *how = to;
    }
}

/// The sheet is as if nobody had touched it.
pub fn as_usual(changes: &mut Changes, key: &str) {
    changes.sheets.retain(|s| s.key != key || s.is_own());
}

/// Forgets what says nothing.
fn tidy(changes: &mut Changes) {
    changes.sheets.retain(|s| s.is_own() || !s.is_empty());
}

/// Where something of this size covers the least, its middle.
pub fn free_place(on: &Drawing, size: P2) -> P2 {
    let place = room(on.size);
    let [w, h] = place.size();
    let covered = |a: &Area| {
        let of = |p: &Piece| {
            let side = |i: usize| (a.max[i].min(p.area.max[i]) - a.min[i].max(p.area.min[i])).max(0.0);
            side(0) * side(1)
        };
        // A little room around each thing is better than none.
        let out = (0..2).map(|i| (place.min[i] - a.min[i]).max(0.0) + (a.max[i] - place.max[i]).max(0.0)).sum::<f64>();
        on.pieces.iter().map(of).sum::<f64>() + out * 50.0
    };
    const STEPS: i32 = 40;
    let at = |i: i32, long: f64, from: f64| from + long * f64::from(i) / f64::from(STEPS);
    let all = (0..=STEPS).flat_map(|j| (0..=STEPS).map(move |i| (i, j)));
    let spots = all.map(|(i, j)| [at(i, w, place.min[0]), at(j, h, place.min[1])]);
    let best = spots.map(|p| (covered(&Area::around(p, size).grown(3.0)), p)).min_by(|a, b| a.0.total_cmp(&b.0));
    best.map_or(place.middle(), |b| b.1)
}
