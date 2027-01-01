//! Selected parts in a circle or a grid, shown before it is done. All the work is that of `ecad-even`.

use crate::app::App;
use crate::document::{Document, Target};
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_board::Footprint;
use ecad_even::array::{Pattern, moves, usual_circle, usual_grid};
use ecad_even::{Move, place_of};
use ecad_geom::{Nm, pt, round};
use ecad_say::{Said, say};
use ecad_sexpr::NodeId;

const WIDE: f32 = 560.0;
const PICTURE: f32 = 220.0;
const NAMES: f32 = 110.0;
const GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Radius,
    First,
    Whole,
    Columns,
    Across,
    Down,
}

impl Field {
    /// The smallest and the largest value.
    fn reach(self, count: usize) -> [f64; 2] {
        match self {
            Field::Radius => [0.5, 300.0],
            Field::First => [0.0, 360.0],
            Field::Whole => [0.0, 360.0],
            Field::Columns => [1.0, count.max(2) as f64],
            Field::Across | Field::Down => [0.1, 200.0],
        }
    }

    /// Equal steps of the slider make a distance larger by equal parts.
    fn is_by_parts(self) -> bool {
        matches!(self, Field::Radius | Field::Across | Field::Down)
    }
}

struct Page {
    /// In the order of their names.
    nodes: Vec<NodeId>,
    is_circle: bool,
    circle: Pattern,
    grid: Pattern,
    typing: Option<(Field, Line)>,
}

/// The window, if it is open.
#[derive(Default)]
pub(crate) struct Arrays(Option<Page>);

impl Arrays {
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    pub fn is_typing(&self) -> bool {
        self.0.as_ref().is_some_and(|p| p.typing.is_some())
    }

    pub fn line(&mut self) -> Option<&mut Line> {
        self.0.as_mut()?.typing.as_mut().map(|t| &mut t.1)
    }
}

fn found<'a>(doc: &'a Document, nodes: &[NodeId]) -> Vec<&'a Footprint> {
    nodes.iter().filter_map(|n| doc.board.footprints.iter().find(|f| f.node == *n)).collect()
}

impl Page {
    fn pattern(&self) -> &Pattern {
        if self.is_circle { &self.circle } else { &self.grid }
    }

    fn value(&self, field: Field) -> f64 {
        let mm = |v: Nm| f64::from(v) / 1e6;
        match (self.pattern(), field) {
            (Pattern::Circle { radius, .. }, Field::Radius) => mm(*radius),
            (Pattern::Circle { first, .. }, Field::First) => *first,
            (Pattern::Circle { whole, .. }, _) => *whole,
            (Pattern::Grid { columns, .. }, Field::Columns) => *columns as f64,
            (Pattern::Grid { step, .. }, Field::Across) => mm(step[0]),
            (Pattern::Grid { step, .. }, _) => mm(step[1]),
        }
    }

    fn set(&mut self, field: Field, to: f64) {
        let [least, most] = field.reach(self.nodes.len());
        let to = to.clamp(least, most);
        let nm = round(to * 1e6);
        match (if self.is_circle { &mut self.circle } else { &mut self.grid }, field) {
            (Pattern::Circle { radius, .. }, Field::Radius) => *radius = nm,
            (Pattern::Circle { first, .. }, Field::First) => *first = to,
            (Pattern::Circle { whole, .. }, _) => *whole = to,
            (Pattern::Grid { columns, .. }, Field::Columns) => *columns = to.round() as usize,
            (Pattern::Grid { step, .. }, Field::Across) => step[0] = nm,
            (Pattern::Grid { step, .. }, _) => step[1] = nm,
        }
    }

    /// Takes over what is typed so far.
    fn hear(&mut self) {
        let said = |line: &Line| {
            let words = line.text().trim().replace(',', ".");
            words.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.').parse::<f64>().ok()
        };
        if let Some((field, v)) = self.typing.as_ref().and_then(|(f, line)| Some((*f, said(line)?))) {
            self.set(field, v);
        }
    }

    fn settle(&mut self) {
        self.hear();
        self.typing = None;
    }

    /// The corners of each part as it will stand, in mm.
    fn boxes(&self, parts: &[&Footprint], moves: &[Move]) -> Vec<[[f64; 2]; 4]> {
        let one = |f: &&Footprint| {
            let thing = place_of(f);
            let (min, max) = (thing.room.min, thing.room.max);
            let m = moves.iter().find(|m| m.node == f.node).copied().unwrap_or(Move::to(f.node, pt(0, 0)));
            [min, pt(max.x, min.y), max, pt(min.x, max.y)].map(|p| {
                let to = thing.anchor + (p - thing.anchor).rotated(m.turn) + m.by;
                [f64::from(to.x) / 1e6, f64::from(to.y) / 1e6]
            })
        };
        parts.iter().map(one).collect()
    }
}

/// Whether two turned boxes lie on each other: no line between them keeps them apart.
fn touch(a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]) -> bool {
    let apart = |one: &[[f64; 2]; 4]| {
        (0..2).any(|i| {
            let way = [one[i + 1][0] - one[i][0], one[i + 1][1] - one[i][1]];
            let long = way[0].hypot(way[1]).max(1e-9);
            let span = |c: &[[f64; 2]; 4]| {
                let along = c.map(|p| (p[0] * way[0] + p[1] * way[1]) / long);
                [along.iter().copied().fold(f64::MAX, f64::min), along.iter().copied().fold(f64::MIN, f64::max)]
            };
            let (a, b) = (span(a), span(b));
            a[1] <= b[0] + 1e-4 || b[1] <= a[0] + 1e-4
        })
    };
    !apart(a) && !apart(b)
}

impl App {
    pub(crate) fn design_array(&mut self) {
        if self.refuses() || self.is_lining_up() {
            return;
        }
        self.settle();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let nodes: Vec<NodeId> = doc.selection.iter().filter(|t| matches!(t, Target::Part(_))).map(|t| doc.node(*t)).collect();
        let mut parts = found(doc, &nodes);
        if parts.len() < 2 {
            return self.tell(say!("Select the parts first, two or more"), false);
        }
        parts.sort_by(|a, b| ecad_schematic::natural_order(a.reference(), b.reference()));
        let nodes = parts.iter().map(|f| f.node).collect();
        let (circle, grid) = (usual_circle(&parts), usual_grid(&parts));
        self.palette = None;
        self.arrays.0 = Some(Page { nodes, is_circle: true, circle, grid, typing: None });
    }

    pub(crate) fn show_array(&mut self, window: Area) {
        let Some(mut page) = self.arrays.0.take() else { return };
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let board = doc.board.clone();
        let parts: Vec<&Footprint> = page.nodes.iter().filter_map(|n| board.footprints.iter().find(|f| f.node == *n)).collect();
        if parts.len() != page.nodes.len() {
            return;
        }
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let typed = std::mem::take(&mut self.ui.input.text);
        if let Some((_, line)) = page.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
            page.hear();
        }
        let (mut place, mut close) = (false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match (key, page.typing.is_some()) {
                (Key::Escape | Key::Tab, true) => page.settle(),
                (Key::Escape, false) => close = true,
                (Key::Enter, false) if self.ui.focus().is_some() => self.ui.press_focus(),
                (Key::Enter, _) => {
                    page.settle();
                    place = true;
                }
                (Key::Tab, false) => self.ui.focus_next(mods.shift),
                (key, true) => {
                    if let Some((_, line)) = &mut page.typing {
                        line.key(key, mods);
                    }
                    page.hear();
                }
                _ => {}
            }
        }
        let h = 20.0 + 22.0 + 12.0 + PICTURE + 6.0 + 20.0 + 12.0 + 5.0 * (theme::BUTTON + GAP) + 8.0 + 34.0 + 20.0;
        let w = WIDE.min(window.w - 16.0);
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        self.ui.text(rest.cut_top(22.0), Side::Left, say!("Parts in a circle or a grid"), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(12.0);
        let moves = moves(&parts, page.pattern());
        let boxes = page.boxes(&parts, &moves);
        let on_others: Vec<bool> = (0..boxes.len()).map(|i| (0..boxes.len()).any(|k| k != i && touch(&boxes[i], &boxes[k]))).collect();
        self.array_picture(rest.cut_top(PICTURE), &parts, &boxes, &on_others);
        rest.cut_top(6.0);
        let ends = boxes.iter().flatten().fold([[f64::MAX; 2], [f64::MIN; 2]], |e, p| {
            [[e[0][0].min(p[0]), e[0][1].min(p[1])], [e[1][0].max(p[0]), e[1][1].max(p[1])]]
        });
        let locked = parts.iter().filter(|f| f.locked).count();
        let (words, style) = match on_others.iter().filter(|o| **o).count() {
            0 if locked > 0 => (say!("{locked} of them are locked and stay where they are"), text(theme::BODY, theme::WARNING)),
            0 => {
                let size = [0, 1].map(|i| self.unit.length((ends[1][i] - ends[0][i]) * 1e6));
                (say!("{} parts on {} × {}, in the order of their names", parts.len(), size[0], size[1]), quiet)
            }
            _ if page.is_circle => (say!("They lie on each other. A larger radius helps"), text(theme::BODY, theme::WARNING)),
            _ => (say!("They lie on each other. Larger steps help"), text(theme::BODY, theme::WARNING)),
        };
        self.ui.text(rest.cut_top(20.0), Side::Left, words, style);
        rest.cut_top(12.0);

        let mut line = rest.cut_top(theme::BUTTON);
        rest.cut_top(GAP);
        self.ui.text(line.cut_left(NAMES), Side::Left, say!("They stand"), body);
        let shapes = [(say!("In a circle"), true), (say!("In a grid"), false)];
        if let Some(is_circle) = self.ui.one_of("array shape", line.cut_left(240.0), &shapes, page.is_circle) {
            page.settle();
            page.is_circle = is_circle;
        }
        let fields: [(Field, Said); 3] = if page.is_circle {
            [(Field::Radius, say!("Radius")), (Field::First, say!("First one at")), (Field::Whole, say!("All over"))]
        } else {
            [(Field::Columns, say!("In each row")), (Field::Across, say!("To the right")), (Field::Down, say!("Downwards"))]
        };
        for (field, name) in fields {
            let mut line = rest.cut_top(theme::BUTTON);
            rest.cut_top(GAP);
            self.ui.text(line.cut_left(NAMES), Side::Left, name, body);
            self.array_field(&mut page, field, line);
        }
        let mut line = rest.cut_top(theme::BUTTON);
        rest.cut_top(GAP);
        line.cut_left(NAMES);
        if let Pattern::Circle { turns, .. } = &mut page.circle
            && page.is_circle
            && self.ui.check("array turns", line, say!("Each one is turned along"), *turns)
        {
            *turns = !*turns;
        }
        rest.cut_top(8.0);
        let mut row = rest.cut_top(34.0);
        place |= self.ui.main_button(say!("Place them"), row.cut_right(130.0));
        row.cut_right(GAP);
        close |= self.ui.side_button("Cancel array", row.cut_right(90.0), say!("Cancel"));
        if place {
            page.settle();
            let moves = ecad_even::array::moves(&parts, page.pattern());
            if moves.is_empty() {
                return self.tell(say!("They stand there already"), false);
            }
            return self.send_moves(moves, "Array of parts");
        }
        if !close {
            self.arrays.0 = Some(page);
        }
    }

    fn array_field(&mut self, page: &mut Page, field: Field, mut line: Area) {
        let now = page.value(field);
        let shown = match field {
            Field::Columns => format!("{now}"),
            Field::First | Field::Whole => format!("{}°", (now * 10.0).round() / 10.0),
            _ => format!("{} mm", (now * 1000.0).round() / 1000.0),
        };
        let typed = line.cut_right(80.0);
        line.cut_right(GAP);
        if number_field(&mut self.ui, typed, &mut page.typing, field, &shown) {
            page.settle();
            let digits = shown.trim_end_matches(|c: char| !c.is_ascii_digit()).to_owned();
            page.typing = Some((field, Line::new(digits)));
        }
        let [least, most] = field.reach(page.nodes.len());
        let (part, to_value): (f64, Box<dyn Fn(f64) -> f64>) = if field.is_by_parts() {
            let reach = (most / least).ln();
            ((now / least).ln() / reach, Box::new(move |v| least * (v * reach).exp()))
        } else {
            ((now - least) / (most - least), Box::new(move |v| least + v * (most - least)))
        };
        if let Some(to) = self.ui.slider(&format!("array {field:?}"), line, part as f32) {
            let to = to_value(f64::from(to));
            let step = match field {
                Field::Columns => 1.0,
                Field::First | Field::Whole => 5.0,
                _ if to < 20.0 => 0.1,
                _ => 0.5,
            };
            page.typing = None;
            page.set(field, (to / step).round() * step);
        }
    }

    fn array_picture(&mut self, area: Area, parts: &[&Footprint], boxes: &[[[f64; 2]; 4]], on_others: &[bool]) {
        self.ui.frame(area, theme::SMALL_RADIUS, theme::BOARD, theme::PANEL_EDGE);
        let ends = boxes.iter().flatten().fold([[f64::MAX; 2], [f64::MIN; 2]], |e, p| {
            [[e[0][0].min(p[0]), e[0][1].min(p[1])], [e[1][0].max(p[0]), e[1][1].max(p[1])]]
        });
        let size = [0, 1].map(|i| (ends[1][i] - ends[0][i]).max(0.1));
        let scale = (f64::from(area.w - 32.0) / size[0]).min(f64::from(area.h - 32.0) / size[1]);
        let middle = [0, 1].map(|i| (ends[0][i] + ends[1][i]) / 2.0);
        // From the back the board is seen the other way round.
        let seen = if self.camera.flipped() { -1.0 } else { 1.0 };
        let at = |p: [f64; 2]| {
            [
                area.x + area.w / 2.0 + ((p[0] - middle[0]) * scale * seen) as f32,
                area.y + area.h / 2.0 + ((p[1] - middle[1]) * scale) as f32,
            ]
        };
        for ((f, corners), is_on) in parts.iter().zip(boxes).zip(on_others) {
            let color = if *is_on { theme::WARNING } else { theme::TEXT };
            let p = corners.map(at);
            for i in 0..4 {
                self.ui.line(p[i], p[(i + 1) % 4], 1.5, color);
            }
            let wide = (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]).min((p[2][0] - p[1][0]).hypot(p[2][1] - p[1][1]));
            let (x, y) = ((p[0][0] + p[2][0]) / 2.0, (p[0][1] + p[2][1]) / 2.0);
            let style = text(theme::SMALL, color);
            if wide > 14.0 && self.ui.width(f.reference(), style) < wide + 6.0 {
                self.ui.text(Area::new(x - 30.0, y - 8.0, 60.0, 16.0), Side::Center, f.reference(), style);
            }
        }
    }
}

/// A field for a number. Says whether somebody wants to type there.
fn number_field(ui: &mut Ui, area: Area, typing: &mut Option<(Field, Line)>, field: Field, now: &str) -> bool {
    let r = ui.sense(id(format!("array {field:?}").as_str()), area);
    let is_now = typing.as_ref().is_some_and(|t| t.0 == field);
    let edge = if is_now { ui.light } else { theme::CONTROL };
    ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, edge);
    let (inner, style) = (area.inset(10.0, 0.0), text(theme::BODY, theme::TEXT));
    if let Some((_, line)) = typing.as_mut().filter(|_| is_now) {
        ui.typed(id(("array typed", field)), inner, line, 20.0, style);
        if ui.input.pressed.is_some() && !r.hovered {
            *typing = None;
        }
        return false;
    }
    ui.text(inner, Side::Left, now.to_owned(), style);
    r.clicked
}
