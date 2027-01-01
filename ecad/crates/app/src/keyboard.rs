//! The switches of a keyboard go where its layout says, seen before it is done. All the work is that of `ecad-switches`.

use crate::app::{App, Request};
use crate::input::Key;
use crate::motif;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, text};
use ecad_geom::Nm;
use ecad_say::say;
use ecad_switches::{How, Layout, Plan};
use std::path::Path;

const WIDE: f32 = 680.0;
const PICTURE: f32 = 250.0;
const NAMES: f32 = 110.0;
const GAP: f32 = 8.0;
/// From one key to the next: those of most keyboards, and those of flat switches.
const PITCHES: [[Nm; 2]; 3] = [[19_050_000; 2], [19_000_000; 2], [18_000_000, 17_000_000]];

pub(crate) const ENDINGS: [&str; 3] = ["json", "kle", "txt"];

struct Page {
    layout: Layout,
    how: How,
    plan: Plan,
}

#[derive(Default)]
pub(crate) struct Keyboards {
    page: Option<Page>,
    /// The next file is for this and not a design.
    asked: bool,
}

impl Keyboards {
    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }
}

impl App {
    pub(crate) fn choose_keyboard(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let folder = doc.path.parent().map(Into::into);
        self.keyboards.asked = true;
        self.requests.push(Request::ChooseKeyboard(folder));
    }

    /// Takes a layout that was chosen, or dropped on a board with switches.
    pub(crate) fn takes_keyboard(&mut self, path: &Path) -> bool {
        let asked = std::mem::take(&mut self.keyboards.asked);
        let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return false };
        if !ENDINGS.contains(&ending.as_str()) || self.at_start || !(asked || !self.in_window()) {
            return false;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let read = std::fs::read(path).map_err(|e| e.to_string());
        let layout = match read.and_then(|b| ecad_switches::read(&String::from_utf8_lossy(&b)).map_err(|e| e.to_string())) {
            Ok(layout) => layout,
            // Something else with this ending is perhaps known elsewhere.
            Err(_) if !asked => return false,
            Err(why) => {
                self.tell(say!("{name}: {why}"), true);
                return true;
            }
        };
        let how = How { pitch: ecad_switches::usual_pitch(&doc.board), diodes: true };
        match ecad_switches::plan(&doc.board, &layout, &how) {
            Ok(plan) if plan.switches == 0 && !asked => return false,
            Ok(plan) if plan.switches == 0 => self.tell(say!("There are no switches on this board. Bring them over from the schematic first"), true),
            Ok(plan) => {
                self.palette = None;
                self.keyboards.page = Some(Page { layout, how, plan });
            }
            Err(why) => self.tell(say!("{name}: {why}"), true),
        }
        true
    }

    pub(crate) fn show_keyboard(&mut self, window: Area) {
        let Some(mut page) = self.keyboards.page.take() else { return };
        let Some(board) = self.doc.as_ref().filter(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        self.ui.input.text.clear();
        let (mut place, mut close) = (false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Escape => close = true,
                Key::Enter if self.ui.focus().is_some() => self.ui.press_focus(),
                Key::Enter => place = true,
                Key::Tab => self.ui.focus_next(mods.shift),
                _ => {}
            }
        }
        let others = 20.0 + 22.0 + 12.0 + 8.0 + 40.0 + 12.0 + 2.0 * (theme::BUTTON + GAP) + 8.0 + 34.0 + 20.0;
        let (high, h) = motif::heights(window, PICTURE, others);
        let w = WIDE.min(window.w - 16.0);
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        self.ui.text(rest.cut_top(22.0), Side::Left, say!("Keyboard layout"), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(12.0);
        self.keyboard_picture(&page, rest.cut_top(high));
        rest.cut_top(8.0);
        let plan = &page.plan;
        let size = plan.size.map(|v| self.unit.length((f64::from(v) / 1e5).round() * 1e5));
        let first = say!("{} switches and {} diodes on {} × {}", plan.switches, plan.diodes, size[0], size[1]);
        self.ui.text(rest.cut_top(20.0), Side::Left, first, body);
        let few = |names: &[String]| {
            let some: Vec<&str> = names.iter().take(4).map(String::as_str).collect();
            if names.len() > 4 { format!("{}…", some.join(", ")) } else { some.join(", ") }
        };
        let warning = text(theme::BODY, theme::WARNING);
        let (words, style) = match (plan.open.as_slice(), plan.over.as_slice()) {
            ([], []) if plan.by_matrix => (say!("The matrix in the file says which switch is which key"), quiet),
            ([], []) => (say!("The switches go in the order of their numbers, row by row"), quiet),
            ([], over) => (say!("{} switches have no key and stay where they are: {}", over.len(), few(over)), warning),
            (open, _) => (say!("{} keys have no switch on the board: {}", open.len(), few(open)), warning),
        };
        self.ui.text(rest.cut_top(20.0), Side::Left, words, style);
        rest.cut_top(12.0);
        let mut line = rest.cut_top(theme::BUTTON);
        rest.cut_top(GAP);
        self.ui.text(line.cut_left(NAMES), Side::Left, say!("Key to key"), body);
        let pitches = [
            (say!("19.05 mm"), PITCHES[0]),
            (say!("19 mm"), PITCHES[1]),
            (say!("18 × 17 mm, flat switches"), PITCHES[2]),
        ];
        let old = page.how;
        page.how.pitch = self.ui.one_of("key pitch", line, &pitches, old.pitch).unwrap_or(old.pitch);
        let mut line = rest.cut_top(theme::BUTTON);
        rest.cut_top(GAP);
        line.cut_left(NAMES);
        if self.ui.check("key diodes", line, say!("Diodes go along. Where the first one lies, all do"), old.diodes) {
            page.how.diodes = !old.diodes;
        }
        if page.how != old
            && let Ok(plan) = ecad_switches::plan(&board, &page.layout, &page.how)
        {
            page.plan = plan;
        }
        rest.cut_top(8.0);
        let mut row = rest.cut_top(34.0);
        place |= self.ui.main_button(say!("Place them"), row.cut_right(130.0));
        row.cut_right(GAP);
        close |= self.ui.side_button("Cancel keyboard", row.cut_right(90.0), say!("Cancel"));
        if place {
            if page.plan.moves.is_empty() {
                return self.tell(say!("They stand there already"), false);
            }
            if !self.refuses() && !self.is_lining_up() {
                self.settle();
                return self.send_moves(page.plan.moves, "Keyboard layout");
            }
        }
        if !close {
            self.keyboards.page = Some(page);
        }
    }

    fn keyboard_picture(&mut self, page: &Page, area: Area) {
        self.ui.frame(area, theme::SMALL_RADIUS, theme::BOARD, theme::PANEL_EDGE);
        let corners = |k: &ecad_switches::Key| {
            // A little smaller than they are, so that there is a gap between them.
            let half = [k.size[0] / 2.0 - 0.04, k.size[1] / 2.0 - 0.04];
            let (sin, cos) = k.turn.to_radians().sin_cos();
            let at = k.place();
            [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]: [f64; 2]| {
                let d = [x * half[0], y * half[1]];
                [at[0] + d[0] * cos - d[1] * sin, at[1] + d[0] * sin + d[1] * cos]
            })
        };
        let keys: Vec<_> = page.layout.keys.iter().map(|k| (k, corners(k))).collect();
        let ends = keys.iter().flat_map(|k| k.1).fold([[f64::MAX; 2], [f64::MIN; 2]], |e, p| {
            [[e[0][0].min(p[0]), e[0][1].min(p[1])], [e[1][0].max(p[0]), e[1][1].max(p[1])]]
        });
        let ratio = f64::from(page.how.pitch[1]) / f64::from(page.how.pitch[0]);
        let size = [(ends[1][0] - ends[0][0]).max(0.1), (ends[1][1] - ends[0][1]).max(0.1) * ratio];
        let scale = (f64::from(area.w - 24.0) / size[0]).min(f64::from(area.h - 24.0) / size[1]).min(56.0);
        let middle = [0, 1].map(|i| (ends[0][i] + ends[1][i]) / 2.0);
        let at = |p: [f64; 2]| {
            [
                area.x + area.w / 2.0 + ((p[0] - middle[0]) * scale) as f32,
                area.y + area.h / 2.0 + ((p[1] - middle[1]) * scale * ratio) as f32,
            ]
        };
        for (key, corners) in &keys {
            let p = corners.map(at);
            for i in 0..4 {
                self.ui.line(p[i], p[(i + 1) % 4], 1.5, theme::QUIET);
            }
            let style = text(theme::SMALL, theme::TEXT);
            let [x, y] = at(key.place());
            let wide = (key.size[0] * scale) as f32 - 4.0;
            if scale > 18.0 && self.ui.width(key.label.as_str(), style) < wide {
                self.ui.text(Area::new(x - wide / 2.0, y - 8.0, wide, 16.0), Side::Center, key.label.as_str(), style);
            }
        }
    }
}
