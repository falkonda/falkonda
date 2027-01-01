//! The panel in which a person lets AI programs in, watches what they do, stops them and takes steps
//! back.

use ecad_say::{Said, Say, say};
use super::{Leave, Stands};
use crate::app::{App, Request};
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_link::programs::by_hand;

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
const LIST: &str = "steps of the ai";
/// The most lines for the words of a step.
const LINES: usize = 3;

/// What was pressed.
enum Pressed {
    Close,
    LetIn(bool),
    Answer(bool),
    Stop(bool),
    Decide(bool),
    Follow,
    AskFirst,
    /// A program of the list is to know us.
    Connect(usize),
    LookAgain,
    CopySetup,
    /// A step is looked at.
    Go(u64),
    TakeBack(u64),
}

/// A step as it is shown.
struct Row {
    id: u64,
    says: String,
    note: Said,
    is_done: bool,
    /// How many changes go with it, and how many of them the person made.
    goes: (usize, usize),
}

/// What the AI programs do, in a few words, and whether that goes on.
struct State {
    words: Said,
    is_busy: bool,
}

/// A column that is filled from the top.
struct Column {
    at: Area,
    y: f32,
}

impl Column {
    fn row(&mut self, h: f32) -> Area {
        let row = Area { y: self.y, h, ..self.at };
        self.y += h;
        row
    }

    fn says(&mut self, ui: &mut Ui, words: impl Say, color: theme::Color) {
        let place = Area { y: self.y, h: 1e4, ..self.at };
        self.y += ui.paragraph(place, words, STEP, text(theme::SMALL, color)) + GAP;
    }

    fn head(&mut self, ui: &mut Ui, words: impl Say) {
        self.y += 4.0;
        let row = self.row(24.0);
        ui.text(row, Side::Left, words, text(theme::BODY, theme::TEXT).semibold());
    }
}

impl App {
    fn ai_state(&self) -> State {
        let aide = &self.aide;
        let name = |from: u64| aide.guests.iter().find(|g| g.from == from).map_or(say!("The AI"), |g| g.name.as_str().to_owned().into());
        if let Some(running) = &aide.running {
            let who = name(running.waiting.from);
            return State { words: say!("{who}: {}", running.last.says), is_busy: true };
        }
        let inside = aide.guests.iter().filter(|g| g.leave == Leave::Given);
        let mut names: Vec<&str> = inside.map(|g| g.name.as_str()).collect();
        names.dedup();
        let words = match (names.is_empty(), aide.stopped) {
            (true, true) => say!("Stopped. Nothing can be changed by an AI."),
            (true, false) if aide.steps.last().is_some_and(|s| s.from == 0) => say!("Another program works on the files. Each time it writes them, you see it here."),
            (true, false) if !aide.steps.is_empty() => say!("The AI program has left. It can come back at any time."),
            (true, false) => say!("No AI program is here yet."),
            (false, true) => say!("{} is stopped and changes nothing.", Said::names(&names, " and ")),
            (false, false) => say!("{} is here. Write to it what you want.", Said::names(&names, " and ")),
        };
        State { words, is_busy: false }
    }

    fn ai_rows(&self) -> Vec<Row> {
        let has_both = self.other.is_some();
        self.aide.steps.iter().map(|s| {
            let stands = self.stands(s);
            let half = if s.on_page { say!("schematic") } else { say!("board") };
            let mut note = Said::from(s.what.clone());
            if has_both {
                note = note.then(half, ", ");
            }
            if stands != Stands::Done {
                note = say!("taken back");
            }
            let is_done = stands == Stands::Done;
            Row { id: s.id, says: s.says.clone(), note, is_done, goes: self.goes_with(s.id) }
        }).collect()
    }

    pub(crate) fn show_aide(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_aide() {
            return;
        }
        self.dock(area);
        let mut rest = area;
        let top = rest.cut_top(theme::HEAD_ROW);
        let mut pressed = None;
        if self.ui.closable(top, say!("Work with an AI"), "", "close aide") {
            pressed = Some(Pressed::Close);
        }
        rest.cut_top(GAP);
        let now = if self.lets_ai_in() || !self.aide.steps.is_empty() { self.show_inside(rest) } else { self.show_closed(rest) };
        if let Some(p) = pressed.or(now) {
            self.do_in_aide(p);
        }
    }

    /// Nobody can come in. It says what this is about.
    fn show_closed(&mut self, area: Area) -> Option<Pressed> {
        let mut pressed = None;
        let ui = &mut self.ui;
        ui.scrolled("aide closed", area, |ui, at| {
            let mut c = Column { at: at.inset(14.0, 0.0), y: at.y };
            c.says(ui, say!("An AI program on this computer, such as Claude, works on this design while you watch. Meanwhile you can look around and make changes of your own."), theme::TEXT);
            c.says(ui, say!("It sees and changes only the design that is open here, and only after you allow it. You can stop it at any time and take back each step."), theme::QUIET);
            c.says(ui, say!("Falkonda itself sends nothing to the internet. What the AI program looks at, it may send to its maker."), theme::QUIET);
            c.y += 4.0;
            let row = c.row(theme::BUTTON);
            if ui.main_button(say!("Let an AI in"), row) {
                pressed = Some(Pressed::LetIn(true));
            }
            c.y - at.y + GAP
        });
        pressed
    }

    fn show_inside(&mut self, area: Area) -> Option<Pressed> {
        let (state, rows) = (self.ai_state(), self.ai_rows());
        let asks = self.aide.asks().map(str::to_owned);
        let undecided = self.aide.undecided.and_then(|u| rows.iter().find(|r| r.id == u));
        let (is_visited, now, lets_in) = (self.aide.is_visited(), self.now, self.lets_ai_in());
        let App { ui, aide, .. } = self;
        let mut pressed = None;
        let mut rest = area;

        // Nobody has to be followed or stopped before somebody came.
        let is_used = is_visited || aide.stopped || !rows.is_empty();
        // Who writes the files has no door here, so it can be followed but not stopped.
        let has_door = lets_in && (is_visited || aide.stopped || aide.steps.iter().any(|s| s.from != 0));
        let mut foot = GAP + if is_used { theme::BUTTON } else { 0.0 };
        if has_door {
            foot += 2.0 * (theme::BUTTON + GAP);
        }
        if lets_in {
            foot += theme::BUTTON + GAP;
        }
        let mut foot = rest.cut_bottom(foot + 2.0).inset(14.0, 0.0);
        let line = foot.cut_top(1.0);
        ui.fill(Area { x: area.x, w: area.w, ..line }, 0.0, theme::PANEL_EDGE);
        foot.cut_top(GAP);
        if is_used {
            if ui.check("follow the ai", foot.cut_top(theme::BUTTON), say!("Follow the AI"), aide.follows) {
                pressed = Some(Pressed::Follow);
            }
        }
        if has_door {
            let row = foot.cut_top(theme::BUTTON);
            if ui.check("ai asks first", row, say!("Wait for my OK after each step"), aide.asks_first) {
                pressed = Some(Pressed::AskFirst);
            }
            foot.cut_top(GAP);
            let row = foot.cut_top(theme::BUTTON);
            let is_pressed = if aide.stopped { ui.main_button(say!("Go on"), row) } else { ui.side_button("Stop", row, say!("Stop")) };
            if is_pressed {
                pressed = Some(Pressed::Stop(!aide.stopped));
            }
        }
        if lets_in && ui.button("no ai", foot.cut_top(theme::BUTTON), say!("Let no AI in"), false) {
            pressed = Some(Pressed::LetIn(false));
        }

        // What the person is asked for stands above all, where it does not scroll away.
        let mut c = Column { at: rest.inset(14.0, 0.0), y: rest.y };
        if let Some(why) = &aide.trouble {
            c.says(ui, &say!("No AI program can come in: {why}"), theme::ERROR);
        }
        let mut choice = |ui: &mut Ui, c: &mut Column, yes: Said, no: Said, press: fn(bool) -> Pressed| {
            let mut row = c.row(theme::BUTTON);
            let first = row.cut_left((row.w - GAP) / 2.0);
            row.cut_left(GAP);
            if ui.main_button(&yes, first) {
                pressed = Some(press(true));
            }
            if ui.side_button(&no, row, &no) {
                pressed = Some(press(false));
            }
            c.y += 2.0 * GAP;
        };
        if let Some(name) = &asks {
            c.head(ui, &say!("{name} wants to work on this design"));
            c.says(ui, say!("It will see the design and can change it. You can take back all that it does."), theme::QUIET);
            choice(ui, &mut c, say!("Allow"), say!("No"), Pressed::Answer);
        } else {
            let color = if state.is_busy { theme::TEXT } else { theme::QUIET };
            c.says(ui, &state.words, color);
            if state.is_busy {
                c.y -= GAP - 2.0;
                let line = c.row(3.0);
                ui.moving_line(line, now);
                c.y += GAP;
            }
        }
        if let Some(row) = undecided {
            c.head(ui, say!("Is this fine?"));
            c.says(ui, &say!("{} ({})", row.says, row.note), theme::TEXT);
            choice(ui, &mut c, say!("Keep"), say!("Take back"), Pressed::Decide);
        }
        rest.cut_top((c.y - rest.y).min(rest.h));

        let (picked, warned) = (aide.picked, aide.warned);
        let programs = &aide.programs;
        let mut tall = 0.0;
        ui.scrolled(LIST, rest, |ui, at| {
            let mut c = Column { at: at.inset(14.0, 0.0), y: at.y };
            if !is_visited && asks.is_none() && rows.is_empty() {
                c.head(ui, say!("1. Connect your AI program"));
                if programs.found.is_empty() && programs.looking.is_none() {
                    c.says(ui, say!("None that Falkonda knows was found on this computer. Any program that speaks MCP works: copy the setup and add it there."), theme::QUIET);
                }
                for (i, (p, knows)) in programs.found.iter().enumerate() {
                    let mut row = c.row(theme::BUTTON + 4.0).inset(0.0, 2.0);
                    let right = row.cut_right(96.0);
                    ui.text(row, Side::Left, p.name, text(theme::BODY, theme::TEXT));
                    if programs.busy == Some(p.name) {
                        ui.text(right, Side::Right, say!("Connecting"), text(theme::SMALL, theme::QUIET));
                    } else if *knows {
                        ui.text(right, Side::Right, say!("Connected"), text(theme::SMALL, theme::QUIET));
                    } else if programs.busy.is_none() && ui.side_button(&format!("connect {}", p.name), right, say!("Connect")) {
                        pressed = Some(Pressed::Connect(i));
                    }
                }
                match &programs.said {
                    Some(Ok(words)) => c.says(ui, words, theme::TEXT),
                    Some(Err(words)) => c.says(ui, words, theme::ERROR),
                    None => c.y += 4.0,
                }
                let mut row = c.row(theme::BUTTON);
                let first = row.cut_left((row.w - GAP) / 2.0);
                row.cut_left(GAP);
                if ui.side_button("copy ai setup", first, say!("Copy the setup")) {
                    pressed = Some(Pressed::CopySetup);
                }
                if ui.side_button("look for ai", row, say!("Look again")) {
                    pressed = Some(Pressed::LookAgain);
                }
                c.y += GAP;
                c.head(ui, say!("2. Write there what you want"));
                c.says(ui, say!("For example: \"Look at the design that is open in Falkonda and put the parts of the power supply closer together.\""), theme::QUIET);
                c.says(ui, say!("Then it asks here whether it may."), theme::QUIET);
            }
            if !rows.is_empty() {
                c.head(ui, say!("What was done"));
            }
            let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
            for r in &rows {
                let lines = ui.wrapped(&r.says, at.w - 28.0, LINES, body);
                let h = lines.len() as f32 * STEP + STEP + 10.0;
                let whole = Area { x: at.x, w: at.w, ..c.row(h) };
                let is_picked = picked == Some(r.id) && r.is_done;
                let sense = ui.sense(id((LIST, r.id)), whole);
                if is_picked {
                    ui.fill(whole, 0.0, theme::PRESSED);
                } else if sense.hovered && r.is_done {
                    ui.fill(whole, 0.0, theme::HOVER);
                }
                if sense.clicked && r.is_done {
                    pressed = Some(Pressed::Go(r.id));
                }
                let mut inner = whole.inset(14.0, 5.0);
                let color = if r.is_done { theme::TEXT } else { theme::FAINT };
                for l in &lines {
                    ui.text(inner.cut_top(STEP), Side::Left, l, text(theme::BODY, color));
                }
                ui.text(inner, Side::Left, &r.note, small);
                if !is_picked {
                    continue;
                }
                c.y += 6.0;
                let (all, others) = r.goes;
                let words = match (all, others) {
                    (0 | 1, _) => None,
                    (n, 0) => Some(say!("The {} step after it goes, too.|The {} steps after it go, too.", n - 1)),
                    (n, 1) => Some(say!("{} change after it goes, too. One of them is your own.|{} changes after it go, too. One of them is your own.", n - 1)),
                    (n, o) => Some(say!("{} changes after it go, too. {o} of them are your own.", n - 1)),
                };
                if let Some(words) = words {
                    c.says(ui, &words, if others > 0 { theme::WARNING } else { theme::QUIET });
                }
                let label = match (warned == Some(r.id), all) {
                    (true, _) => say!("Really take back my changes, too"),
                    (_, 0 | 1) => say!("Take this back"),
                    _ => say!("Take back from here on"),
                };
                let row = c.row(theme::BUTTON);
                if ui.side_button("take ai step back", row, label) {
                    pressed = Some(Pressed::TakeBack(r.id));
                }
                c.y += GAP;
            }
            tall = c.y - at.y + GAP;
            tall
        });
        // The newest is shown, but not under the hand of the person.
        if aide.is_longer && !ui.hovers(rest) {
            aide.is_longer = false;
            ui.reveal(LIST, rest.h, tall, tall);
        }
        pressed
    }

    fn do_in_aide(&mut self, pressed: Pressed) {
        match pressed {
            Pressed::Close => self.aide_or_not(),
            Pressed::LetIn(is_in) => self.let_ai_in(is_in),
            Pressed::Answer(is_in) => self.answer_ai(is_in),
            Pressed::Stop(is_stopped) => self.stop_ai(is_stopped),
            Pressed::Decide(keeps) => self.decide_ai_step(keeps),
            Pressed::Follow => {
                self.aide.follows = !self.aide.follows;
                let last = self.aide.steps.last().map(|s| s.id);
                if let Some(last) = last.filter(|_| self.aide.follows) {
                    self.light_up(last);
                    self.go_to_step(last);
                }
            }
            Pressed::AskFirst => {
                self.aide.asks_first = !self.aide.asks_first;
                // Who no longer wants to be asked is fine with this one, too.
                self.aide.undecided = self.aide.undecided.filter(|_| self.aide.asks_first);
            }
            Pressed::Connect(i) => {
                let program = self.aide.programs.found.get(i).map(|p| p.0.clone());
                self.look_for_programs(program);
            }
            Pressed::LookAgain => self.look_for_programs(None),
            Pressed::CopySetup => {
                self.requests.push(Request::Copy(by_hand(&self.aide.server)));
                self.tell(say!("The setup is on the clipboard. Add it to the MCP servers of your AI program"), false);
            }
            Pressed::Go(id) => {
                let is_same = self.aide.picked == Some(id);
                (self.aide.picked, self.aide.warned) = (Some(id).filter(|_| !is_same), None);
                self.light_up(id);
                self.go_to_step(id);
            }
            Pressed::TakeBack(id) => {
                let (_, others) = self.goes_with(id);
                if others > 0 && self.aide.warned != Some(id) {
                    self.aide.warned = Some(id);
                    return;
                }
                self.aide.picked = None;
                self.take_back_ai(id);
            }
        }
    }
}
