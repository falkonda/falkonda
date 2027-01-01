//! Parts by kind in the window to choose one: the kinds as a tree at the left, and a table of what one of them has.

use crate::parts::Chooser;
use crate::shelf::{Hit, Place, Shelf};
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_library::kinds::{Column, Kind, order};
use ecad_say::say;
use std::sync::Arc;

pub(crate) const ROW: f32 = 26.0;
const HEAD: f32 = 28.0;
const TREE: f32 = 196.0;
const NAME: f32 = 150.0;
const WIDE: f32 = 96.0;

/// How one looked around last, which is where one goes on.
#[derive(Clone, Debug, Default)]
pub(crate) struct Looking {
    pub on: bool,
    /// The names of the kind that is shown, one in the other.
    pub at: Vec<String>,
}

/// The tree and the table while the window is open.
#[derive(Default)]
pub(crate) struct Kinds {
    pub look: Looking,
    /// What the tree was made of.
    of: Option<Arc<Shelf>>,
    tree: Kind,
    /// Kinds of which the finer ones are seen.
    open: Vec<Vec<String>>,
    columns: Vec<Column>,
    /// 0 is the name, then the columns. Downwards if it was clicked twice.
    by: Option<(usize, bool)>,
}

impl Kinds {
    pub fn new(look: Looking) -> Kinds {
        let open = (1..=look.at.len()).map(|n| look.at[..n].to_vec()).collect();
        Kinds { look, open, ..Kinds::default() }
    }

    /// What lies in the chosen kind and has these words, in the order of the table.
    pub fn find(&mut self, shelf: &Arc<Shelf>, query: &str) -> Vec<Hit> {
        if self.of.as_ref().is_none_or(|o| !Arc::ptr_eq(o, shelf)) {
            self.tree = shelf.tree();
            self.of = Some(shelf.clone());
        }
        if self.look.at.is_empty() && query.trim().is_empty() {
            self.columns.clear();
            return Vec::new();
        }
        let parts = self.tree.find(&self.look.at).map(Kind::parts).unwrap_or_default();
        let mut parts = shelf.with_words(parts, query);
        self.columns = Column::of(parts.iter().map(|&i| &shelf.all[i].info));
        // A column that is empty almost everywhere only takes room from the others.
        self.columns.retain(|c| c.count * 8 >= parts.len());
        let by = self.by.filter(|b| b.0 <= self.columns.len());
        if let Some((column, down)) = by {
            let says = |i: usize| match column {
                0 => shelf.all[i].info.name.clone(),
                c => self.columns[c - 1].of_part(&shelf.all[i].info),
            };
            let mut keyed: Vec<(String, usize)> = parts.iter().map(|&i| (says(i), i)).collect();
            keyed.sort_by(|a, b| match down && !a.0.is_empty() && !b.0.is_empty() {
                true => order(&b.0, &a.0),
                false => order(&a.0, &b.0),
            });
            parts = keyed.into_iter().map(|k| k.1).collect();
        }
        parts.into_iter().map(|i| Hit { at: Place::Shelf(i), value: None, passive: None }).collect()
    }

    /// Draws the tree, and says whether another kind was chosen.
    fn show_tree(&mut self, ui: &mut Ui, area: Area) -> bool {
        let mut rows = Vec::new();
        listed(&self.tree, &mut Vec::new(), &self.open, &mut rows);
        let mut chosen = None;
        ui.scrolled("kinds", area, |ui, at| {
            for (i, (path, count, has_finer)) in rows.iter().enumerate() {
                let row = Area::new(at.x + 6.0, at.y + i as f32 * ROW, at.w - 12.0, ROW);
                let r = ui.sense(id(("kind", path.join("/"))), row);
                let is_at = *path == self.look.at;
                if is_at || r.hovered {
                    let back = if is_at { theme::PRESSED } else { theme::PRESSED.fade(0.5) };
                    ui.fill(row, theme::SMALL_RADIUS, back);
                }
                let mut inner = row.inset(8.0, 0.0);
                inner.cut_left((path.len() - 1) as f32 * 12.0);
                let sign = match has_finer {
                    false => "",
                    true if self.open.contains(path) => "–",
                    true => "+",
                };
                ui.text(inner.cut_left(14.0), Side::Left, sign, text(theme::BODY, theme::QUIET));
                let faint = text(theme::SMALL, theme::FAINT);
                ui.text(inner.cut_right(44.0), Side::Right, &count.to_string(), faint);
                let name = path.last().map_or("", |n| n.as_str());
                ui.text(inner, Side::Left, name, text(theme::BODY, theme::TEXT));
                if r.clicked {
                    chosen = Some(path.clone());
                }
            }
            rows.len() as f32 * ROW
        });
        let Some(path) = chosen else { return false };
        // A click on what one is at closes it again.
        match self.open.iter().position(|o| *o == path) {
            Some(i) if self.look.at == path => drop(self.open.remove(i)),
            Some(_) => {}
            None => self.open.push(path.clone()),
        }
        let is_new = self.look.at != path;
        self.look.at = path;
        if is_new {
            self.by = None;
        }
        is_new
    }
}

/// The kinds that are seen: where they are, how many parts they have, and whether there are finer ones.
fn listed(kind: &Kind, at: &mut Vec<String>, open: &[Vec<String>], out: &mut Vec<(Vec<String>, usize, bool)>) {
    for k in &kind.finer {
        at.push(k.name.clone());
        out.push((at.clone(), k.count(), !k.finer.is_empty()));
        if open.contains(at) {
            listed(k, at, open, out);
        }
        at.pop();
    }
}

impl Chooser {
    /// Draws the tree and the table. Gives a part that was clicked, and whether there is another list now.
    pub(crate) fn show_kinds(&mut self, ui: &mut Ui, mut area: Area, moved: bool) -> (Option<Hit>, bool) {
        let Some(kinds) = &mut self.kinds else { return (None, false) };
        let mut is_new = kinds.show_tree(ui, area.cut_left(TREE));
        ui.fill(Area { w: 1.0, ..area }, 0.0, theme::PANEL_EDGE);
        area.cut_left(1.0);
        if self.found.is_empty() {
            let words = match kinds.look.at.is_empty() {
                true => say!("Choose a kind at the left"),
                false => say!("Nothing of this kind has these words"),
            };
            ui.text(Area { h: 46.0, ..area }, Side::Center, &words, text(theme::BODY, theme::QUIET));
            return (None, is_new);
        }
        // What doesn't fit is told at the right. The description takes what is left.
        let most = ((area.w - 24.0 - NAME - 120.0) / WIDE).max(0.0) as usize;
        let shown = kinds.columns.len().min(most);
        let places = |row: Area| {
            let mut row = row.inset(12.0, 0.0);
            let mut all = vec![row.cut_left(NAME)];
            all.extend((0..shown).map(|_| row.cut_left(WIDE)));
            (all, row)
        };
        let (heads, rest) = places(area.cut_top(HEAD));
        for (i, mut place) in heads.into_iter().enumerate() {
            let r = ui.sense(id(("kind column", i)), place);
            let color = if r.hovered { theme::TEXT } else { theme::QUIET };
            let style = text(theme::SMALL, color).medium();
            if let Some((_, down)) = kinds.by.filter(|b| b.0 == i) {
                ui.text(place.cut_right(18.0), Side::Left, if down { "↓" } else { "↑" }, style);
            }
            match i {
                0 => ui.text(place, Side::Left, &say!("Name"), style),
                i => ui.text(place, Side::Left, &kinds.columns[i - 1].name, style),
            };
            if r.clicked {
                kinds.by = Some((i, kinds.by == Some((i, false))));
                is_new = true;
            }
        }
        ui.text(rest, Side::Left, &say!("Description"), text(theme::SMALL, theme::QUIET).medium());
        ui.fill(Area { h: 1.0, ..area }, 0.0, theme::PANEL_EDGE);
        area.cut_top(1.0);
        let (mut go, mut chosen) = (None, self.chosen);
        ui.scrolled("parts", area, |ui, at| {
            for (i, hit) in self.found.iter().enumerate() {
                let row = Area::new(at.x + 6.0, at.y + i as f32 * ROW, at.w - 12.0, ROW);
                if row.bottom() < area.y || row.y > area.bottom() {
                    continue;
                }
                let r = ui.sense(id(("part", i)), row);
                if r.hovered && moved {
                    chosen = i;
                }
                if r.clicked {
                    go = Some(hit.clone());
                }
                if i == self.chosen {
                    ui.fill(row, theme::SMALL_RADIUS, theme::PRESSED);
                }
                let info = &self.shelf.known(&self.used, hit.at).info;
                let (cells, rest) = places(Area { x: at.x, w: at.w, ..row });
                let quiet = text(theme::SMALL, theme::QUIET);
                for (n, mut place) in cells.into_iter().enumerate() {
                    place.cut_right(8.0);
                    match n {
                        0 => ui.text(place, Side::Left, &info.name, text(theme::BODY, theme::TEXT)),
                        n => ui.text(place, Side::Left, &kinds.columns[n - 1].of_part(info), text(theme::SMALL, theme::TEXT)),
                    };
                }
                ui.text(rest, Side::Left, crate::usual::told(&info.description), quiet);
            }
            self.found.len() as f32 * ROW
        });
        self.chosen = chosen;
        (go, is_new)
    }
}
