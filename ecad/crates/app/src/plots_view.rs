//! The panel with the plots of a circuit: what is asked at the left, the plots at the right.

use crate::app::App;
use crate::chart::{self, Scale, Trace, Up};
use crate::input::Key;
use crate::line::Line;
use crate::maker::Wants;
use crate::plots::{Beside, Plots, Spot, Which, rounded};
use crate::power::row;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_simulate::{Also, Curve, Found, OnBoard, Range, Record, Samples, Unit, View};

/// What is asked for beside the plots.
const ASKED: f32 = 272.0;
const FIELD: f32 = 118.0;
const STEP: f32 = 17.0;
const GAP: f32 = 8.0;
/// The least height of a plot.
const LOW: f32 = 92.0;
/// Where the panel is taken to make it higher.
const EDGE: f32 = 7.0;
/// From this width on, the circuit and the circuit on its board have a plot each.
const PAIR: f32 = 560.0;
/// Cases that have their words at the end of their line.
const NAMED: usize = 8;
/// From this width on, all about a scale stands in one row.
const SCALE: f32 = 540.0;

const VIEWS: [(&str, View); 4] =
    [("At rest", View::Rest), ("Over time", View::Time), ("Frequencies", View::Frequencies), ("Sweep", View::Sweep)];

/// What a click asks for that is not about the panel alone.
enum Goal {
    Select(String),
    Drive(String),
    /// Only the sheet that is shown, or all of them.
    Alone(bool),
    Measured,
    Model(Wants),
}

/// The colour of a signal, by its place in the list. One that is only looked at has none.
fn color_of(shown: &[String], signal: &str) -> Color {
    shown.iter().position(|s| s == signal).map_or(theme::TEXT, |i| theme::TRACES[i % theme::TRACES.len()].on(theme::GROUND))
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: &str, color: Color) {
    let place = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
    *y += ui.paragraph(place, words, STEP, text(theme::SMALL, color)) + GAP;
}

fn lines(ui: &mut Ui, at: Area, y: &mut f32, all: &[String], color: Color) {
    for words in all {
        says(ui, at, y, words, color);
        *y -= GAP - 2.0;
    }
    *y += GAP;
}

/// Parts of which the same is said, on one line: `D1, D2: a common silicon diode`.
fn by_reason(all: &[String]) -> Vec<String> {
    const SEEN: usize = 12;
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for words in all {
        let (part, why) = words.split_once(": ").unwrap_or(("", words));
        match groups.iter_mut().find(|g| g.0 == why) {
            Some(group) => group.1.push(part),
            None => groups.push((why, vec![part])),
        }
    }
    let line = |(why, mut parts): (&str, Vec<&str>)| {
        parts.sort_by_key(|p| {
            let letters = p.trim_end_matches(|c: char| c.is_ascii_digit());
            (letters.to_owned(), p[letters.len()..].parse::<u64>().unwrap_or(0))
        });
        let why = why.strip_prefix("it has ").unwrap_or(why);
        let more = parts.len().saturating_sub(SEEN);
        parts.truncate(SEEN);
        match (parts[..] == [""], more) {
            (true, _) => why.to_owned(),
            (_, 0) => format!("{}: {why}", parts.join(", ")),
            _ => format!("{} and {more} more: {why}", parts.join(", ")),
        }
    };
    groups.into_iter().map(line).collect()
}

fn head(ui: &mut Ui, at: Area, y: &mut f32, words: &str) {
    let area = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
    ui.text(area, Side::Left, words, text(theme::SMALL, theme::QUIET).medium());
    *y += theme::ROW;
}

impl App {
    pub(crate) fn show_plots(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_plots() {
            return;
        }
        self.dock(area);
        // Its upper edge makes it higher or lower.
        let edge = Area::new(area.x, area.y - 3.0, area.w, EDGE);
        let r = self.ui.feel(id("plots edge"), edge);
        if let Some([_, y]) = self.ui.input.pointer.filter(|_| r.held) {
            self.plots.height = Some((area.bottom() - y).max(1.0));
        }
        if r.held || r.hovered {
            self.ui.fill(Area::new(area.x, area.y - 1.0, area.w, 2.0), 0.0, theme::QUIET);
        }
        self.ui.covered |= r.held;
        let mut plots = std::mem::take(&mut self.plots);
        let goal = plots.show(&mut self.ui, area);
        self.plots = plots;
        match goal {
            Some(Goal::Select(signal)) => self.select_signal(&signal),
            Some(Goal::Drive(net)) => self.drive_net(&net),
            Some(Goal::Alone(on)) => self.only_this_sheet(on),
            Some(Goal::Measured) => return self.run(crate::app::Command::Measured),
            Some(Goal::Model(wants)) => self.want_model(wants),
            None => {}
        }
        if !self.plots.open {
            // Closed by its button: the same as by its command.
            self.plots.open = true;
            self.plots_or_not();
        }
    }
}

impl Plots {
    fn show(&mut self, ui: &mut Ui, area: Area) -> Option<Goal> {
        let mut rest = area;
        let mut top = rest.cut_top(theme::HEAD_ROW + 4.0);
        let note = self.note();
        if ui.closable(top, "", &note, "close plots") {
            self.open = false;
        }
        self.hear(ui);
        top.cut_left(8.0);
        let tabs = top.cut_left(380.0_f32.min(top.w - 40.0)).inset(0.0, 2.0);
        let views = VIEWS.map(|(words, view)| (words.to_owned(), view));
        if let Some(view) = ui.one_of("plots view", tabs, &views, self.view()) {
            self.ask.view = Some(view);
            // Each of them has signals that fit it.
            self.here = None;
        }
        if let Some(part) = self.done() {
            ui.done_line(Area::new(area.x, rest.y, area.w, 2.0), part);
        }
        rest.cut_top(1.0);
        let left = rest.cut_left(ASKED.min(rest.w * 0.45));
        ui.fill(rest.cut_left(1.0), 0.0, theme::PANEL_EDGE);
        let mut goal = None;
        ui.scrolled("plots asked", left, |ui, at| {
            let mut y = at.y + 6.0;
            if let Some(maker) = &mut self.maker {
                match maker.show(ui, at, &mut y) {
                    Some(true) => goal = Some(Goal::Model(Wants::Use)),
                    Some(false) => self.maker = None,
                    None => {}
                }
                return y - at.y;
            }
            self.asked_for(ui, at, &mut y, &mut goal);
            y - at.y
        });
        let right = rest.inset(12.0, 8.0);
        if right.w > 40.0 && right.h > 40.0 {
            ui.clipped(rest, |ui| self.answer(ui, right, &mut goal));
        }
        goal
    }

    fn note(&self) -> String {
        if self.waits_for_board() {
            return "The copper of the board…".to_owned();
        }
        if let Some(part) = self.done() {
            return if part >= 0.01 { format!("{:.0} %", 100.0 * part) } else { "Working…".to_owned() };
        }
        match &self.found {
            Some(f) if f.runs.failed > 0 => format!("{} cases without a result", f.runs.failed),
            Some(f) if !f.runs.cases.is_empty() => format!("{} cases", f.runs.cases.len()),
            _ => String::new(),
        }
    }

    fn hear(&mut self, ui: &mut Ui) {
        if let Some(maker) = &mut self.maker {
            maker.hear(ui);
        }
        if self.typing.is_none() || ui.blocked {
            return;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => self.typing = None,
                (Key::Enter | Key::Tab, _) => self.settle(),
                (key, Some((_, line))) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
    }

    /// A value that can be typed over.
    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, words: &str, spot: Spot) {
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + 4.0;
        let field = row.cut_right(FIELD.min(row.w * 0.6));
        let body = text(theme::BODY, theme::TEXT);
        ui.text(row, Side::Left, words, body);
        let r = ui.sense(id(format!("plots field {spot:?}")), field);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == spot);
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, if is_now { ui.light } else { theme::CONTROL });
        let inner = field.inset(8.0, 0.0);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("plots typed", spot)), inner, line, 20.0, body);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle();
            }
            return;
        }
        let now = self.written(spot);
        ui.text(inner, Side::Right, &now, body);
        if r.clicked {
            self.settle();
            self.typing = Some((spot, Line::new(now)));
        }
    }

    /// Whether one sheet is simulated alone, and which nets lead away from it then.
    fn sheets(&mut self, ui: &mut Ui, at: Area, y: &mut f32, goal: &mut Option<Goal>) {
        let Some((shown, alone)) = self.sheets.clone() else { return };
        let mut button = |ui: &mut Ui, name: &str, words: &str| {
            let place = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            *y += theme::BUTTON + 4.0;
            ui.side_button(name, place, words)
        };
        if alone.is_some() && button(ui, "simulate all sheets", "Simulate all sheets again") {
            *goal = Some(Goal::Alone(false));
        }
        if let Some(name) = shown && button(ui, "simulate this sheet", &format!("Simulate only the sheet {name}")) {
            *goal = Some(Goal::Alone(true));
        }
        let Some(name) = alone else { return };
        says(ui, at, y, &format!("Only the sheet {name}, with those in it."), theme::QUIET);
        let open = self.found.as_ref().map(|f| f.open.iter().map(|n| crate::facts::connected(n)).collect::<Vec<_>>());
        if let Some(open) = open.filter(|o| !o.is_empty()) {
            let words = format!("Leads to other sheets: {}. Click such a wire to feed it or to load it.", open.join(", "));
            says(ui, at, y, &words, theme::WARNING);
        }
    }

    fn asked_for(&mut self, ui: &mut Ui, at: Area, y: &mut f32, goal: &mut Option<Goal>) {
        self.sheets(ui, at, y, goal);
        let view = self.view();
        match view {
            View::Rest => says(ui, at, y, "Once all has settled. Click a line in the lists to find it on the page.", theme::QUIET),
            View::Time => self.field(ui, at, y, "How long", Spot::Long),
            View::Frequencies => {
                self.field(ui, at, y, "From", Spot::LowHertz);
                self.field(ui, at, y, "To", Spot::HighHertz);
                if self.ask.drive.is_none() {
                    self.field(ui, at, y, "Goes in at", Spot::Input);
                }
            }
            View::Sweep => {
                self.field(ui, at, y, "What changes", Spot::Sweep);
                if let Some(name) = self.picked_part.clone().filter(|n| self.varies(n) && self.written(Spot::Sweep) != **n) {
                    let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
                    if ui.side_button("sweep picked", button, &format!("Use {name}, which is selected")) {
                        (self.ask.sweep, self.ask.ends) = (Some(name), None);
                    }
                    *y += theme::BUTTON + 4.0;
                }
                self.field(ui, at, y, "From", Spot::From);
                self.field(ui, at, y, "To", Spot::To);
            }
        }
        if let Some(along) = self.along.filter(|_| view != View::Rest) {
            let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW + 4.0;
            if ui.check("axis by tens", row, "Powers of ten along the axis", along.is_tens) {
                self.go_by_tens(!along.is_tens);
            }
        }
        if let Some(drive) = self.ask.drive.clone().filter(|_| matches!(view, View::Time | View::Frequencies)) {
            let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            let button = row.cut_right(22.0);
            let words = format!("Signal into {}", crate::facts::connected(&drive.net));
            ui.text(row, Side::Left, &words, text(theme::SMALL, theme::QUIET).medium());
            *y += theme::ROW;
            if ui.icon_button("no drive", button, crate::icons::Icon::Close, false) {
                self.ask.drive = None;
                self.ask.long = None;
            }
            if view == View::Time {
                self.field(ui, at, y, "Up to", Spot::DriveVolts);
                self.field(ui, at, y, "How often", Spot::DriveHertz);
            }
        } else if let Some(net) = self.picked_net.clone().filter(|_| matches!(view, View::Time | View::Frequencies)) {
            let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            let words = format!("Put a signal in at {}", crate::facts::connected(&net));
            if ui.side_button("drive picked", button, &words) {
                *goal = Some(Goal::Drive(net));
            }
            *y += theme::BUTTON + 4.0;
        }
        self.supplies(ui, at, y);
        self.also(ui, at, y);
        self.board_or_not(ui, at, y);
        if let Some(wants) = self.model_or_not(ui, at, y) {
            *goal = Some(Goal::Model(wants));
        }
        self.signals(ui, at, y, goal);
        let button = Area::new(at.x, *y + 4.0, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + 2.0 * GAP;
        if ui.side_button("compare with a measurement", button, "Compare with a measurement") {
            *goal = Some(Goal::Measured);
        }
        let Some(f) = &self.found else { return };
        let odd = on_board(f).map(|b| b.problems.iter().chain(&b.record.problems).cloned().collect::<Vec<_>>()).unwrap_or_default();
        if !odd.is_empty() && self.sees_board() {
            head(ui, at, y, "On the board");
            lines(ui, at, y, &odd, theme::WARNING);
        }
        if !f.fed.is_empty() {
            head(ui, at, y, "Supplies, by their names");
            let one = |(net, v): &(String, f64)| format!("{} {}", crate::facts::connected(net), Unit::VOLT.write(*v));
            let all: Vec<String> = f.fed.iter().map(one).collect();
            says(ui, at, y, &all.join(", "), theme::QUIET);
        }
        if f.is_loose {
            says(ui, at, y, "Some nets have no path to ground, so each gets one of 1 TΩ.", theme::QUIET);
        }
        if !f.left_out.is_empty() {
            head(ui, at, y, "Not simulated");
            lines(ui, at, y, &by_reason(&f.left_out), theme::WARNING);
        }
        if !f.usual.is_empty() {
            head(ui, at, y, "Usual models, as these have none");
            lines(ui, at, y, &by_reason(&f.usual), theme::QUIET);
        }
    }

    /// Nets that get a voltage from outside, as through a plug.
    fn supplies(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        let is_dead = self.found.as_ref().is_some_and(Found::is_dead);
        let picked = self.picked_net.clone().filter(|n| self.ask.supplies.iter().all(|s| s.0 != *n));
        if is_dead && picked.is_none() {
            says(ui, at, y, "Nothing feeds this circuit. Click a wire on the page to give it a voltage.", theme::WARNING);
        }
        let mut gone = None;
        for (i, (net, _)) in self.ask.supplies.clone().into_iter().enumerate() {
            let button = Area::new(at.x + 8.0, *y, 22.0, theme::BUTTON);
            let words = format!("Feeds {}", crate::facts::connected(&net));
            self.field(ui, Area { x: at.x + 20.0, w: at.w - 20.0, ..at }, y, &words, Spot::Supply(i));
            if ui.icon_button(&format!("no supply {i}"), button, crate::icons::Icon::Close, false) {
                gone = Some(i);
            }
        }
        if let Some(i) = gone {
            self.typing = None;
            self.ask.supplies.remove(i);
        }
        if let Some(net) = picked {
            let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            let words = format!("Feed {} with a voltage", crate::facts::connected(&net));
            if ui.side_button("feed picked", button, &words) {
                self.ask.supplies.push((net, 5.0));
            }
            *y += theme::BUTTON + 4.0;
        }
        self.loads(ui, at, y);
    }

    /// Nets that something outside takes a current from.
    fn loads(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        let mut gone = None;
        for (i, (net, _)) in self.ask.loads.clone().into_iter().enumerate() {
            let button = Area::new(at.x + 8.0, *y, 22.0, theme::BUTTON);
            let words = format!("Loads {}", crate::facts::connected(&net));
            self.field(ui, Area { x: at.x + 20.0, w: at.w - 20.0, ..at }, y, &words, Spot::Load(i));
            if ui.icon_button(&format!("no load {i}"), button, crate::icons::Icon::Close, false) {
                gone = Some(i);
            }
        }
        if let Some(i) = gone {
            self.typing = None;
            self.ask.loads.remove(i);
        }
        let all = (&self.ask.supplies, &self.ask.loads);
        let is_free = |n: &String| all.0.iter().chain(all.1).all(|s| s.0 != *n);
        if let Some(net) = self.picked_net.clone().filter(is_free) {
            let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            let words = format!("Load {} with a resistor", crate::facts::connected(&net));
            if ui.side_button("load picked", button, &words) {
                self.ask.loads.push((net, 10_000.0));
            }
            *y += theme::BUTTON + 4.0;
        }
    }

    fn varies(&self, name: &str) -> bool {
        self.found.as_ref().is_some_and(|f| f.parts.iter().any(|p| p.name == name))
    }

    /// What else is tried: other values of a part, or all parts within their tolerance.
    fn also(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        *y += 2.0;
        let row = Area::new(at.x, *y, at.w, theme::BUTTON + 4.0).inset(14.0, 0.0);
        *y += row.h + 6.0;
        let now = match self.ask.also {
            Also::Nothing => 0,
            Also::Values(..) => 1,
            Also::Spread => 2,
        };
        let all = [("As drawn", 0), ("Values", 1), ("Tolerances", 2)].map(|(words, i)| (words.to_owned(), i));
        match ui.one_of("plots also", row, &all, now) {
            Some(0) => self.ask.also = Also::Nothing,
            Some(1) if now != 1 => {
                let first = self.found.as_ref().and_then(|f| {
                    let picked = f.parts.iter().find(|p| Some(&p.name) == self.picked_part.as_ref());
                    picked.or_else(|| f.parts.iter().find(|p| p.tolerance > 0.0)).or(f.parts.first())
                });
                match first.cloned() {
                    _ if !self.part.is_empty() => self.try_values(),
                    Some(part) => self.try_part(&part),
                    None => self.trouble = Some("no part here has a value that can be changed".to_owned()),
                }
            }
            Some(2) => self.ask.also = Also::Spread,
            _ => {}
        }
        if self.tries_values() {
            self.field(ui, at, y, "Part", Spot::Part);
            let picked = self.picked_part.clone().filter(|n| *n != self.part);
            let picked = picked.and_then(|n| self.found.as_ref()?.parts.iter().find(|p| p.name == n).cloned());
            if let Some(part) = picked {
                let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
                if ui.side_button("step picked", button, &format!("Use {}, which is selected", part.name)) {
                    self.try_part(&part);
                }
                *y += theme::BUTTON + 4.0;
            }
            self.field(ui, at, y, "Its values", Spot::Values);
        }
        if self.ask.also == Also::Spread {
            says(ui, at, y, "Each part somewhere within its tolerance: resistors 1 %, capacitors 10 %, coils 20 %, or what its value or field Tolerance says.", theme::QUIET);
        }
    }

    /// Whether the copper of the board counts as well.
    fn board_or_not(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        let why = match (self.beside, &self.ask.also) {
            (Beside::None, _) => "Beside the board, once there is one",
            (Beside::Bare, _) => "Beside the board, once it has tracks",
            (_, Also::Nothing) => "",
            _ => "Beside the board, for values as drawn",
        };
        *y += theme::BUTTON + 6.0;
        if !why.is_empty() {
            ui.text(row, Side::Left, why, text(theme::BODY, theme::FAINT));
            return;
        }
        let is_on = self.sees_board();
        if ui.check("plots board", row, "Beside the same on its board", is_on) {
            self.with_board = Some(!is_on);
            if let Some(f) = self.found.as_mut().filter(|_| is_on) {
                f.on_board = None;
            }
        }
    }

    /// What the board changes about a signal: its value there, how far it is and what the copper is.
    fn changed(&self, ui: &mut Ui, at: Area, y: &mut f32, signal: &str, found: &Found) {
        let Some(b) = on_board(found).filter(|_| self.sees_board()) else { return };
        let (Some(apart), Some(curve)) = (b.apart(signal), b.record.curve(signal)) else { return };
        let is_nothing = apart.is_nothing(found.curve(signal).map_or(0.0, |c| c.top()));
        let row = Area::new(at.x + 30.0, *y, at.w - 52.0, 18.0);
        *y += 18.0;
        let small = text(theme::SMALL, theme::QUIET);
        ui.text(row, Side::Left, "On the board", small);
        let value = match is_nothing && self.here.is_none() {
            true => "the same".to_owned(),
            false => self.value_in(&b.record, curve),
        };
        ui.text(row, Side::Right, &value, text(theme::SMALL, theme::TEXT));
        if !is_nothing {
            let axis = (b.record.axis.len() > 1).then_some(b.record.unit);
            let why = apart.why().map(|w| format!(". Copper: {w}")).unwrap_or_default();
            let words = format!("{}{why}", apart.says(axis)).replace(" u", " µ");
            let place = Area::new(at.x + 30.0, *y, at.w - 44.0, 1e4);
            *y += ui.paragraph(place, &words, 15.0, small) + 3.0;
        }
        *y += 2.0;
    }

    /// The signals that are shown, with their values, and those of what is selected.
    fn signals(&mut self, ui: &mut Ui, at: Area, y: &mut f32, goal: &mut Option<Goal>) {
        let Some(found) = self.found.take() else { return };
        let shown = self.shown_of(&found);
        let looked: Vec<String> = self.looked_at().cloned().collect();
        if found.view != View::Rest || found.ranges.iter().any(|r| !r.is_empty()) {
            if !shown.is_empty() {
                head(ui, at, y, "Shown");
            }
            for signal in &shown {
                let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("shown signal", signal));
                let gone = Area { x: inner.right() - 16.0, w: 20.0, y: inner.y + 2.0, h: 20.0 };
                inner.cut_right(22.0);
                if ui.icon_button(&format!("hide {signal}"), gone, crate::icons::Icon::Close, false) {
                    self.keep(signal, false);
                } else if clicked && goal.is_none() {
                    *goal = Some(Goal::Select(signal.clone()));
                }
                self.line_of(ui, inner, signal, color_of(&shown, signal), &found);
                self.changed(ui, at, y, signal, &found);
                let i = found.signals.iter().position(|s| s == signal);
                for r in i.and_then(|i| found.ranges.get(i)).into_iter().flatten().filter(|r| !r.matters.is_empty()) {
                    from_what(ui, at, y, r);
                }
            }
        }
        let others: Vec<String> = self.picked.iter().filter(|s| !shown.contains(s)).cloned().collect();
        if !others.is_empty() && found.view != View::Rest {
            head(ui, at, y, "Selected on the page");
            for signal in &others {
                let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("picked signal", signal));
                let plus = Area { x: inner.right() - 16.0, w: 20.0, y: inner.y + 2.0, h: 20.0 };
                inner.cut_right(22.0);
                ui.text(plus, Side::Center, "+", text(theme::LARGE, theme::QUIET));
                if clicked {
                    self.keep(signal, true);
                }
                let color = if looked.contains(signal) { theme::TEXT } else { theme::PANEL };
                self.line_of(ui, inner, signal, color, &found);
                if looked.contains(signal) {
                    self.changed(ui, at, y, signal, &found);
                }
            }
        } else if found.view != View::Rest {
            says(ui, at, y, "Click a wire or a part on the page to see it here.", theme::QUIET);
        }
        self.found = Some(found);
    }

    fn shown_of(&self, found: &Found) -> Vec<String> {
        self.ask.signals.clone().unwrap_or_else(|| found.signals.clone())
    }

    /// A signal with its colour, name, and value under the pointer or in all.
    fn line_of(&self, ui: &mut Ui, mut inner: Area, signal: &str, color: Color, found: &Found) {
        let dot = Area::new(inner.x, inner.y + inner.h / 2.0 - 4.0, 8.0, 8.0);
        ui.fill(dot, 4.0, color);
        inner.cut_left(16.0);
        if let Some(curve) = found.curve(signal) {
            let value = self.value_of(found, signal, curve);
            let used = ui.text(inner, Side::Right, &value, text(theme::SMALL, theme::TEXT));
            inner.cut_right(used + 8.0);
        }
        ui.text(inner, Side::Left, &self.plainly(signal), text(theme::BODY, theme::TEXT));
    }

    fn value_of(&self, found: &Found, signal: &str, curve: &Curve) -> String {
        let record = &found.runs.base;
        let is_gain = matches!(curve.samples, Samples::Complex(_));
        let unit = if is_gain { Unit::Decibel } else { curve.unit };
        if let Some(x) = self.here.filter(|_| record.outer.len() < 2) {
            let i = found.signals.iter().position(|s| s == signal);
            let band = i.and_then(|i| found.bands.get(i)).filter(|b| b.len() == record.axis.len());
            if let Some(band) = band {
                let get = |k: usize| {
                    let y: Vec<f64> = band.iter().map(|b| if k == 0 { b.0 } else { b.1 }).collect();
                    chart::at(&record.axis, &y, x, is_gain).unwrap_or(0.0)
                };
                return format!("{} to {}", rounded(get(0), unit), rounded(get(1), unit));
            }
        }
        self.value_in(record, curve)
    }

    /// The value under the pointer, or from the least to the most.
    fn value_in(&self, record: &Record, curve: &Curve) -> String {
        let is_gain = matches!(curve.samples, Samples::Complex(_));
        let unit = if is_gain { Unit::Decibel } else { curve.unit };
        if record.axis.len() < 2 {
            return curve.at(&record.axis, 0.0).map_or(String::new(), |v| rounded(v, unit));
        }
        if let Some(x) = self.here.filter(|_| record.outer.len() < 2) {
            return curve.at(&record.axis, x).map_or(String::new(), |v| rounded(v, unit));
        }
        let numbers = ecad_simulate::numbers(record, curve);
        let get = |words: &str| numbers.iter().find(|n| n.words == words).map(|n| rounded(n.value, n.unit));
        match is_gain {
            true => match (get("from"), get("up to")) {
                (Some(a), Some(b)) => format!("{a} to {b}"),
                (Some(a), None) => format!("from {a}"),
                (None, Some(b)) => format!("up to {b}"),
                (None, None) => get("highest").unwrap_or_default(),
            },
            false => match (get("least"), get("most")) {
                (Some(a), Some(b)) if a != b => format!("{a} to {b}"),
                (a, _) => a.unwrap_or_default(),
            },
        }
    }

    fn answer(&mut self, ui: &mut Ui, area: Area, goal: &mut Option<Goal>) {
        let say = |ui: &mut Ui, words: &str, color: Color| {
            let place = Area { y: area.y + 8.0, w: area.w.min(520.0), ..area };
            ui.paragraph(place, words, 19.0, text(theme::BODY, color));
        };
        let trouble = self.trouble().map(str::to_owned);
        let is_whole = self.found.as_ref().is_some_and(|f| f.view == self.view() && !f.runs.base.curves.is_empty());
        if let Some(why) = trouble.filter(|_| self.done().is_none()) {
            let mut letters = why.trim_end_matches('.').chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            let words = format!("{}{}.", first.collect::<String>(), letters.as_str());
            return say(ui, &words, theme::WARNING);
        }
        if !is_whole {
            let words = match self.is_busy() || self.found.is_none() {
                true => "Simulating. This follows each change of the schematic.",
                false => "Click a wire on the page to see its voltage, or a part to see its current.",
            };
            return say(ui, words, theme::QUIET);
        }
        let Some(found) = self.found.take() else { return };
        match found.view {
            View::Rest => self.tables(ui, area, &found, goal),
            _ => self.charts(ui, area, &found),
        }
        self.found = Some(found);
    }

    /// One plot for each unit, below each other, with one axis for all.
    fn charts(&mut self, ui: &mut Ui, area: Area, found: &Found) {
        let shown = self.shown_of(found);
        let looked: Vec<String> = self.looked_at().cloned().collect();
        let all: Vec<&Curve> = shown.iter().chain(&looked).filter_map(|s| found.curve(s)).collect();
        if all.is_empty() {
            let words = "Click a wire on the page to see its voltage, or a part to see its current.";
            ui.paragraph(Area { y: area.y + 8.0, ..area }, words, 19.0, text(theme::BODY, theme::QUIET));
            self.here = None;
            return;
        }
        let Some(mut along) = self.along.filter(|a| a.unit == found.runs.base.unit) else { return };
        // The unit, whether it is the phase, and what is drawn.
        let mut plots: Vec<(Unit, bool, Vec<&Curve>)> = Vec::new();
        for curve in all {
            let is_gain = matches!(curve.samples, Samples::Complex(_));
            let units: &[(Unit, bool)] = if is_gain { &[(Unit::Decibel, false), (Unit::Degree, true)] } else { &[(curve.unit, false)] };
            for (unit, is_phase) in units {
                match plots.iter_mut().find(|p| (p.0, p.1) == (*unit, *is_phase)) {
                    Some(p) => p.2.push(curve),
                    None => plots.push((*unit, *is_phase, vec![curve])),
                }
            }
        }
        let fits = ((area.h + GAP) / (LOW + GAP)).floor().max(1.0) as usize;
        let count = plots.len();
        let h = ((area.h + GAP) / count.min(fits) as f32 - GAP).max(60.0);
        let before = self.here;
        let mut here = None;
        let was_seen = along.seen;
        let sees_board = self.sees_board();
        let is_waiting = self.is_busy();
        let board = found.on_board.as_ref().filter(|_| sees_board);
        let is_pair = sees_board && area.w >= PAIR && (board.is_some() || is_waiting);
        let is_closer = along.seen != along.whole;
        let view = Area { h: area.h + 4.0, ..area };
        // More of them than there is room for can be scrolled to, by the wheel beside the plots.
        ui.scrolled("plots", view, |ui, at| {
            for (i, (unit, is_phase, curves)) in plots.iter().enumerate() {
                let mut place = Area::new(at.x, at.y + i as f32 * (h + GAP), at.w - if count > fits { 12.0 } else { 0.0 }, h);
                let which = (*unit, *is_phase);
                if self.scaling.is_some_and(|s| s.0 == which) {
                    let rows = if place.w < SCALE { 2.0 } else { 1.0 };
                    self.scale_row(ui, place.cut_top(rows * (theme::BUTTON + 6.0)), which);
                }
                let scale = self.scales.get(&which).copied().unwrap_or_default();
                let mut all = traces(found, &shown, curves, *is_phase);
                let laid = board.and_then(|b| b.as_ref().ok()).map(|b| on_board_too(found, b, &shown, curves, *is_phase));
                let words = match (*unit, is_phase) {
                    (Unit::Decibel, _) => "Gain",
                    (_, true) => "Phase",
                    (Unit::VOLT, _) => "Voltage",
                    (Unit::AMPERE, _) => "Current",
                    (Unit::WATT, _) => "Power",
                    _ => "Value",
                };
                if !is_pair {
                    // The board is what counts in the end, so it is what one sees best.
                    let words = if laid.is_some() { format!("{words}, on the board. Faint: without its copper") } else { words.to_owned() };
                    let all = laid.unwrap_or(all);
                    let up = chart::heights(*unit, &along, &all, scale);
                    self.keep_heights(which, up);
                    here = here.or(chart::chart(ui, place, &words, *unit, &mut along, &all, before, up));
                } else {
                    let w = (place.w - GAP) / 2.0;
                    let [left, mut right] = [place.x, place.x + w + GAP].map(|x| Area { x, w, ..place });
                    let of = |t: &Vec<Trace>| chart::heights(*unit, &along, t, scale);
                    let heights = laid.as_ref().map_or(of(&all), |l| of(&all).with(of(l)));
                    self.keep_heights(which, heights);
                    let read = chart::chart(ui, left, &format!("{words}, in the circuit"), *unit, &mut along, &all, before, heights);
                    here = here.or(read);
                    all.clear();
                    match &laid {
                        Some(l) => here = here.or(chart::chart(ui, right, &format!("{words}, on the board"), *unit, &mut along, l, before, heights)),
                        None if i == 0 => {
                            right.cut_top(18.0);
                            let (words, color) = match board {
                                Some(Err(why)) => (format!("On the board: {why}"), theme::WARNING),
                                _ => ("Working out the copper of the board. This takes a moment, once for each board.".to_owned(), theme::QUIET),
                            };
                            ui.paragraph(right.inset(14.0, 0.0), &words, 19.0, text(theme::BODY, color));
                        }
                        None => {}
                    }
                }
                let mut top = Area { h: 18.0, ..place };
                if ui.button(&format!("scale {}", if *is_phase { "Phase" } else { words }), top.cut_right(46.0), "Scale", scale != Scale::default()) {
                    self.settle();
                    let is_open = self.scaling.is_some_and(|s| s.0 == which);
                    self.scaling = (!is_open).then_some((which, Up { is_tens: false, places: [0.0, 1.0] }));
                }
                top.cut_right(6.0);
                if i == 0 {
                    if is_closer && ui.button("plots whole", top.cut_right(74.0), "Show all", false) {
                        along.seen = along.whole;
                    }
                    if let Some(x) = here.or(before) {
                        let axis = match (found.view, &found.sweep) {
                            (View::Sweep, Some(name)) => format!("{name} at {}", rounded(x, along.unit)),
                            _ => rounded(x, along.unit),
                        };
                        ui.text(top, Side::Right, &axis, text(theme::SMALL, theme::TEXT));
                    }
                }
            }
            count as f32 * (h + GAP) - GAP
        });
        if here != before || along.seen != was_seen {
            // The values beside it and on the page are drawn again.
            ui.moving = true;
        }
        self.here = here;
        self.along = Some(along);
    }

    fn keep_heights(&mut self, which: Which, up: Up) {
        if let Some(s) = self.scaling.as_mut().filter(|s| s.0 == which) {
            s.1 = up;
        }
    }

    /// Above a plot: from where to where it goes, and by what steps.
    fn scale_row(&mut self, ui: &mut Ui, row: Area, which: Which) {
        let is_low = row.w < SCALE;
        let whole = Area { h: theme::BUTTON, ..row };
        let mut row = whole;
        for (words, spot, w) in [("From", Spot::Lowest, 158.0), ("To", Spot::Highest, 140.0)] {
            let field = row.cut_left(w);
            self.field(ui, Area { x: field.x - 14.0, w: w + 14.0, ..field }, &mut { row.y }, words, spot);
        }
        if is_low {
            row = Area { y: whole.y + theme::BUTTON + 6.0, ..whole };
        } else {
            row.cut_left(10.0);
        }
        let scale = self.scales.entry(which).or_default();
        // Gains in dB are powers of ten already.
        if !matches!(which.0, Unit::Decibel | Unit::Degree) && ui.check("scale by tens", row.cut_left(120.0), "Powers of ten", scale.is_tens) {
            scale.is_tens ^= true;
        }
        if *scale != Scale::default() && ui.side_button("scale fits", row.cut_left(90.0), "As it fits") {
            *scale = Scale::default();
            self.typing = None;
        }
    }

    /// The voltages of all nets, and the currents and powers of all parts.
    fn tables(&mut self, ui: &mut Ui, area: Area, found: &Found, goal: &mut Option<Goal>) {
        self.here = None;
        let get = |record: &Record, signal: &str| match &record.curve(signal)?.samples {
            Samples::Real(v) => v.first().copied(),
            Samples::Complex(_) => None,
        };
        let mut nets: Vec<(&str, f64)> = Vec::new();
        let mut parts: Vec<(String, Option<f64>, Option<f64>, String)> = Vec::new();
        for c in &found.runs.base.curves {
            let Some(v) = get(&found.runs.base, &c.name) else { continue };
            if c.name.starts_with("V(") {
                nets.push((&c.name, v));
                continue;
            }
            let name = self.plainly(&c.name).replace("Current in ", "").replace("Power of ", "");
            let owner = name.split(',').next().unwrap_or_default().to_owned();
            if c.name.starts_with("I(") {
                parts.push((name, Some(v), None, c.name.clone()));
            } else if let Some(p) = parts.iter_mut().find(|p| p.0 == owner) {
                p.2 = Some(v);
            } else {
                parts.push((owner, None, Some(v), c.name.clone()));
            }
        }
        // What gets warm comes first.
        parts.sort_by(|a, b| b.2.unwrap_or(0.0).abs().total_cmp(&a.2.unwrap_or(0.0).abs()));
        let small = text(theme::SMALL, theme::QUIET).medium();
        let body = text(theme::BODY, theme::TEXT);
        // Side by side, or below each other where that is too narrow.
        let is_narrow = area.w < 400.0;
        let has_power = is_narrow || area.w > 540.0;
        let mut rest = area;
        let half = ((rest.w - 24.0) / 2.0).min(380.0);
        let (left, _, right) = (rest.cut_left(half), rest.cut_left(24.0), rest.cut_left(half));
        let laid = on_board(found).filter(|_| self.sees_board());
        let title = |ui: &mut Ui, area: Area, words: [&str; 3]| {
            let mut top = Area { h: theme::ROW, ..area };
            let last = top.cut_right(84.0);
            ui.text(last, Side::Right, words[2], small);
            ui.text(top.cut_right(84.0), Side::Right, words[1], small);
            ui.text(top, Side::Left, words[0], small);
            Area { y: area.y + theme::ROW, h: area.h - theme::ROW, ..area }
        };
        let spread = |signal: &str| {
            let values = found.runs.cases.iter().filter_map(|(_, r)| get(r, signal));
            let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            let unit = found.curve(signal)?.unit;
            (low <= high).then(|| {
                let [a, b] = [rounded(low, unit), rounded(high, unit)];
                if a == b { a } else { format!("{a} to {b}") }
            })
        };
        let has_cases = !found.runs.cases.is_empty();
        let write_nets = |ui: &mut Ui, at: Area, goal: &mut Option<Goal>| {
            let mut y = at.y;
            for (signal, v) in &nets {
                let (mut inner, clicked) = row(ui, Area { x: at.x - 8.0, w: at.w + 2.0, ..at }, &mut y, theme::ROW, ("net at rest", signal));
                inner = Area { x: at.x, w: at.w - 8.0, ..inner };
                let words = match spread(signal).filter(|_| has_cases) {
                    Some(range) => format!("{}    {range}", rounded(*v, Unit::VOLT)),
                    None => rounded(*v, Unit::VOLT),
                };
                if let Some(b) = laid {
                    let place = inner.cut_right(84.0);
                    if let (Some(there), Some(apart)) = (get(&b.record, signal), b.apart(signal)) {
                        let is_same = apart.is_nothing(*v);
                        let words = if is_same { "the same".to_owned() } else { finely(there, *v, Unit::VOLT) };
                        ui.text(place, Side::Right, &words, text(theme::BODY, if is_same { theme::FAINT } else { theme::TEXT }));
                    }
                }
                let used = ui.text(inner, Side::Right, &words, body);
                inner.cut_right(used + 8.0);
                ui.text(inner, Side::Left, &self.plainly(signal), body);
                if clicked {
                    *goal = Some(Goal::Select((*signal).to_owned()));
                }
            }
            y - at.y
        };
        let write_parts = |ui: &mut Ui, at: Area, goal: &mut Option<Goal>| {
            let mut y = at.y;
            for (name, current, power, signal) in &parts {
                let (mut inner, clicked) = row(ui, Area { x: at.x - 8.0, w: at.w + 2.0, ..at }, &mut y, theme::ROW, ("part at rest", signal));
                inner = Area { x: at.x, w: at.w - 8.0, ..inner };
                let write = |v: &Option<f64>, unit| v.map(|v| rounded(v, unit)).unwrap_or_default();
                if has_power {
                    ui.text(inner.cut_right(84.0), Side::Right, &write(power, Unit::WATT), body);
                }
                ui.text(inner.cut_right(84.0), Side::Right, &write(current, Unit::AMPERE), body);
                ui.text(inner, Side::Left, name, body);
                if clicked {
                    *goal = Some(Goal::Select(signal.clone()));
                }
            }
            y - at.y
        };
        let nets_head = if laid.is_some() { ["Net", "Circuit", "On the board"] } else { ["Net", "", "Voltage"] };
        let heads = if has_power { ["Part", "Current", "Power"] } else { ["Part", "", "Current"] };
        if is_narrow {
            ui.scrolled("all at rest", area, |ui, at| {
                let list = title(ui, at, nets_head);
                let first = write_nets(ui, list, goal) + theme::ROW + GAP;
                let list = title(ui, Area { y: at.y + first, ..at }, heads);
                first + theme::ROW + write_parts(ui, list, goal)
            });
            return;
        }
        let list = title(ui, left, nets_head);
        ui.scrolled("nets at rest", list, |ui, at| write_nets(ui, at, goal));
        let list = title(ui, right, heads);
        ui.scrolled("parts at rest", list, |ui, at| write_parts(ui, at, goal));
    }
}

/// `up to: 1.4 to 1.8 kHz`, and the parts it comes from.
fn from_what(ui: &mut Ui, at: Area, y: &mut f32, r: &Range) {
    let place = Area::new(at.x + 30.0, *y, at.w - 44.0, 1e4);
    let [a, b] = [r.least, r.most].map(|v| rounded(v, r.unit));
    let from: Vec<String> = r.matters.iter().take(3).map(|m| format!("{} {:.0} %", m.name, 100.0 * m.share)).collect();
    let words = format!("{}: {a} to {b}, from {}", r.words, from.join(", "));
    *y += ui.paragraph(place, &words, 15.0, text(theme::SMALL, theme::QUIET)) + 3.0;
}

fn on_board(found: &Found) -> Option<&OnBoard> {
    found.on_board.as_ref()?.as_ref().ok()
}

/// A value with so many digits that one sees how it differs from another one.
fn finely(v: f64, other: f64, unit: Unit) -> String {
    let digits = 1.0 + (v.abs() / (v - other).abs().max(1e-300)).log10().ceil().clamp(1.0, 6.0);
    let k = 10f64.powi(digits as i32 - 1 - v.abs().max(1e-300).log10().floor() as i32);
    unit.write((v * k).round() / k).replace(" u", " µ")
}

/// The lines of a plot of the board: faint what it would be without the copper, and what it is with it.
fn on_board_too<'a>(found: &'a Found, board: &'a OnBoard, shown: &[String], curves: &[&'a Curve], is_phase: bool) -> Vec<Trace<'a>> {
    let mut out = Vec::new();
    let mut add = |record: &'a Record, curve: &Curve, color: Color, width: f32| {
        let y = values(curve, is_phase);
        let run = (record.axis.len() / record.outer.len().max(1)).max(1);
        for (x, y) in record.axis.chunks(run).zip(y.chunks(run)) {
            out.push(Trace { color, width, x, y: y.to_vec(), band: &[], end: None });
        }
    };
    for curve in curves {
        add(&found.runs.base, curve, theme::GROUND.mix(color_of(shown, &curve.name), 0.45), 1.25);
    }
    for curve in curves.iter().filter_map(|c| board.record.curve(&c.name)) {
        add(&board.record, curve, color_of(shown, &curve.name), 1.75);
    }
    out
}

/// The lines of one plot: first the other cases, then the one as drawn.
fn traces<'a>(found: &'a Found, shown: &[String], curves: &[&'a Curve], is_phase: bool) -> Vec<Trace<'a>> {
    let mut out = Vec::new();
    let base = &found.runs.base;
    let is_spread = !found.bands.is_empty();
    let is_named = curves.len() == 1 && found.runs.cases.len() <= NAMED;
    if !is_spread {
        for (i, (case, record)) in found.runs.cases.iter().enumerate() {
            for curve in curves {
                let Some(c) = record.curve(&curve.name) else { continue };
                // One signal has room for a colour of each case.
                let color = match is_named {
                    true => theme::TRACES[(i + 1) % theme::TRACES.len()].on(theme::GROUND),
                    // Mixed and not seen through: where two pieces of a line meet it would be brighter.
                    false => theme::GROUND.mix(color_of(shown, &c.name), 0.5),
                };
                let end = is_named.then(|| case.words.clone());
                out.push(Trace { color, width: 1.25, x: &record.axis, y: values(c, is_phase), band: &[], end });
            }
        }
    }
    for curve in curves {
        let color = color_of(shown, &curve.name);
        let band = found.signals.iter().position(|s| *s == curve.name).and_then(|i| found.bands.get(i));
        let band = band.filter(|b| !is_phase && b.len() == base.axis.len()).map_or(&[][..], |b| b);
        let y = values(curve, is_phase);
        let run = base.axis.len() / base.outer.len().max(1);
        if base.outer.len() < 2 {
            out.push(Trace { color, width: 1.75, x: &base.axis, y, band, end: None });
            continue;
        }
        // A sweep within a sweep is a line for each value of the outer one.
        for (i, outer) in base.outer.iter().enumerate() {
            let part = i * run..(i + 1) * run;
            let end = (base.outer.len() <= 2 * NAMED).then(|| ecad_simulate::short(*outer));
            out.push(Trace { color, width: 1.5, x: &base.axis[part.clone()], y: y[part].to_vec(), band: &[], end });
        }
    }
    out
}

fn values(curve: &Curve, is_phase: bool) -> Vec<f64> {
    match &curve.samples {
        Samples::Real(v) => v.clone(),
        Samples::Complex(v) if !is_phase => (0..v.len()).map(|i| ecad_simulate::level(&curve.samples, i)).collect(),
        Samples::Complex(v) => {
            // Goes on past half a turn instead of jumping to the other side.
            let mut last: Option<f64> = None;
            let of = |v: &ecad_simulate::Complex| {
                let mut now = v.phase();
                if let Some(last) = last {
                    now += 360.0 * ((last - now) / 360.0).round();
                }
                last = Some(now);
                now
            };
            v.iter().map(of).collect()
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_with_the_same_reason_are_on_one_line() {
        let all = ["J10: it has no simulation model", "D1: a light", "J2: it has no simulation model", "odd"];
        let lines = by_reason(&all.map(str::to_owned));
        assert_eq!(lines, ["J2, J10: no simulation model", "D1: a light", "odd"]);
    }
}
