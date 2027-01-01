//! The running board stands still: at a voltage, before a line of a program, or because a debugger wants it. What runs
//! beside the window is in `Halts`, what one sees and presses in `impl Live`.

use super::list::{GAP, STEP, head, note};
use super::run::{Order, Worker};
use super::{Live, Typed};
use crate::document::Document;
use crate::icons::Icon;
use crate::line::Line;
use crate::text::Boldness;
use crate::theme;
use crate::ui::{Area, Side, TextStyle, Ui, id, text};
use ecad_bench::When;
use ecad_debug::{Debugger, FIRST, Port, Stops, Was, Why};
use ecad_say::{Said, say};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// So many lines are seen before and behind the one where a program stands.
const AROUND: u32 = 2;
/// No source that people wrote is longer, in bytes.
const LONGEST: u64 = 4 << 20;
/// How many folders above the program its source is looked for.
const ABOVE: usize = 8;
/// The letters of a program.
const LETTERS: TextStyle =
    TextStyle { size: theme::SMALL, boldness: Boldness::Code, color: theme::TEXT };
const ROW: f32 = 17.0;

/// Where a program is, with some lines of its source if that lies here.
#[derive(Clone, PartialEq, Debug)]
pub struct Stood {
    pub was: Was,
    /// Their numbers and what is in them.
    pub source: Vec<(u32, String)>,
}

/// A reason why the board stands still.
#[derive(Clone, PartialEq, Debug)]
pub struct Reason {
    /// What somebody asked for.
    pub wish: Option<String>,
    /// The program itself asks for a debugger.
    pub is_own: bool,
    pub stood: Vec<Stood>,
}

/// All of it that the window shows.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Halted {
    /// Why the board stands still. Empty while it runs.
    pub reasons: Vec<Reason>,
    /// At what it will, in words.
    pub wishes: Vec<String>,
    /// Why the last one that was typed is no good.
    pub trouble: Option<String>,
    /// Where debuggers can join. Empty if nobody has switched that on.
    pub ports: Vec<Port>,
    /// Why they can't.
    pub closed: Option<String>,
}

impl Halted {
    /// A debugger says when the board goes on.
    pub fn is_held(&self) -> bool {
        self.ports.iter().any(|p| p.stands)
    }
}

/// What belongs to it on the thread of the board.
#[derive(Default)]
pub(super) struct Halts {
    pub stops: Stops,
    debugger: Option<Debugger>,
    trouble: Option<String>,
    closed: Option<String>,
    /// Why it stands, found at this time of the board.
    reasons: Option<(f64, Vec<Reason>)>,
}

impl Halts {
    pub fn new(nets: Vec<String>) -> Halts {
        Halts { stops: Stops::new(nets), ..Halts::default() }
    }

    pub fn add(&mut self, live: &mut ecad_bench::Live, text: &str) {
        self.trouble = self.stops.add(live, text).err();
    }

    pub fn take_away(&mut self, live: &mut ecad_bench::Live, text: &str) {
        self.trouble = None;
        self.stops.take_away(live, text);
    }

    pub fn next_line(&mut self, live: &mut ecad_bench::Live) {
        self.trouble = self.stops.next_line(live).err();
    }

    /// Lets debuggers join, or no longer.
    pub fn open(&mut self, live: &mut ecad_bench::Live, is_open: bool) {
        self.closed = None;
        match (is_open, self.debugger.take()) {
            (true, None) => match Debugger::open(live, FIRST) {
                Ok(new) => self.debugger = Some(new),
                Err(why) => self.closed = Some(why),
            },
            (true, old) => self.debugger = old,
            (false, old) => {
                if let Some(old) = old {
                    old.close(live, &self.stops.eyes);
                }
            }
        }
    }

    /// Answers debuggers for so long at most. True if one of them is at work, and waits for more.
    pub fn serve(&mut self, live: &mut ecad_bench::Live, most: Duration) -> bool {
        let Some(debugger) = &mut self.debugger else { return false };
        let held = debugger.holds();
        debugger.serve(live, &mut self.stops.eyes, most);
        held || debugger.holds()
    }

    pub fn shown(&mut self, live: &mut ecad_bench::Live, folder: Option<&Path>) -> Halted {
        let now = live.time();
        if live.stands().is_empty() {
            self.reasons = None;
        } else if self.reasons.as_ref().is_none_or(|r| r.0 != now) {
            let whys = self.stops.why(live);
            let reasons = whys.into_iter().map(|why| self.reason(why, folder)).collect();
            self.reasons = Some((now, reasons));
        }
        Halted {
            reasons: self.reasons.as_ref().map_or(Vec::new(), |r| r.1.clone()),
            wishes: self.stops.wishes(),
            trouble: self.trouble.clone(),
            ports: self.debugger.iter().flat_map(|d| d.ports()).collect(),
            closed: self.closed.clone(),
        }
    }

    fn reason(&self, Why { wish, is_own, was }: Why, folder: Option<&Path>) -> Reason {
        let stood = was.into_iter().map(|was| {
            let place = was.places.first();
            let own = self.stops.path(was.part);
            let source = place.and_then(|p| lines(&find(&p.file, own, folder)?, p.line)).unwrap_or_default();
            Stood { was, source }
        });
        Reason { wish, is_own, stood: stood.collect() }
    }
}

/// The source of a program as the compiler called it, which may have been on another computer.
fn find(name: &str, program: Option<&Path>, folder: Option<&Path>) -> Option<PathBuf> {
    let is_there = |path: &PathBuf| std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() < LONGEST);
    let name = name.replace('\\', "/");
    let whole = PathBuf::from(&name);
    if whole.is_absolute() && is_there(&whole) {
        return Some(whole);
    }
    let above = program.and_then(Path::parent).into_iter().flat_map(|p| p.ancestors().take(ABOVE));
    let folders: Vec<&Path> = above.chain(folder).collect();
    // All of its name first, and then without the folders in front of it.
    let mut rest = name.trim_start_matches('/');
    loop {
        if let Some(found) = folders.iter().map(|f| f.join(rest)).find(is_there) {
            return Some(found);
        }
        rest = rest.split_once('/')?.1;
    }
}

/// Some lines around one.
fn lines(path: &Path, line: u32) -> Option<Vec<(u32, String)>> {
    let bytes = std::fs::read(path).ok()?;
    let all = String::from_utf8_lossy(&bytes);
    let from = line.saturating_sub(AROUND).max(1);
    let own = all.lines().enumerate().skip(from as usize - 1).take((line + AROUND + 1 - from) as usize);
    let out: Vec<(u32, String)> = own.map(|(k, text)| (k as u32 + 1, text.replace('\t', "    "))).collect();
    out.iter().any(|l| l.0 == line).then_some(out)
}

impl Live {
    /// Asks for something at which the board stands still, or for it no more.
    pub(super) fn wish(&self, text: String, is_wanted: bool) {
        self.send(if is_wanted { Order::Stop(text) } else { Order::Forget(text) });
    }

    /// Why the board stands still, and what one can do about it.
    pub(super) fn halted(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32) {
        let halted = self.shown.halted.clone();
        if halted.reasons.is_empty() {
            return;
        }
        head(ui, at, y, say!("The board stands still"));
        for reason in &halted.reasons {
            let words = match &reason.wish {
                Some(wish) => Said::name(wish.clone()),
                None if halted.is_held() => say!("The debugger holds it"),
                None if reason.is_own => say!("The program asks for a debugger"),
                None => say!("At the next line"),
            };
            let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW;
            ui.text(row, Side::Left, &words, text(theme::BODY, theme::TEXT).semibold());
            for stood in &reason.stood {
                self.stood(ui, doc, at, y, stood);
            }
        }
        if halted.is_held() {
            return note(ui, at, y, say!("It goes on when you say so in the debugger."));
        }
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + 2.0 * GAP;
        let can_step = self.shown.workers.iter().any(|w| w.can_stop && w.file.is_some());
        let on = if can_step { row.cut_left(row.w / 2.0 - 3.0) } else { row };
        self.mark(ui, "go on", on);
        if ui.side_button("live go on", on, say!("Go on")) {
            self.moves(Order::GoOn);
        }
        if can_step {
            row.cut_left(6.0);
            self.mark(ui, "next line", row);
            if ui.side_button("live next line", row, say!("Next line")) {
                self.moves(Order::NextLine);
            }
        }
    }

    /// The board goes on, also if its time had been stopped before.
    fn moves(&mut self, order: Order) {
        if self.pace == 0.0 {
            self.go(self.before);
        }
        self.send(order);
    }

    fn stood(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32, stood: &Stood) {
        let Was { part, core, is_next, place, places } = &stood.was;
        let name = doc.board.footprints.get(*part as usize).map_or("?", |f| f.reference());
        let name = core.map_or(Said::name(name.to_owned()), |c| say!("{name}, processor {c}"));
        let place = Said::name(place.clone());
        let words = if *is_next { say!("{name} is at {place}") } else { say!("{name} was at {place}") };
        let small = text(theme::SMALL, theme::QUIET);
        let wide = at.inset(14.0, 0.0);
        *y += ui.paragraph(Area { y: *y, h: 1e4, ..wide }, &words, STEP, small);
        for place in places.iter().skip(1) {
            let words = say!("called from {}", Said::name(place.to_string()));
            *y += ui.paragraph(Area { y: *y, h: 1e4, ..wide }, &words, STEP, small);
        }
        *y += GAP;
        if stood.source.is_empty() {
            return;
        }
        let here = places.first().map_or(0, |p| p.line);
        // What all of them have in front says nothing.
        let indent = |l: &str| l.len() - l.trim_start_matches(' ').len();
        let shift = stood.source.iter().filter(|l| !l.1.trim().is_empty()).map(|l| indent(&l.1)).min().unwrap_or(0);
        let frame = Area { y: *y, h: stood.source.len() as f32 * ROW + 2.0 * GAP, ..wide };
        *y += frame.h + GAP;
        ui.frame(frame, theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL);
        ui.clipped(frame, |ui| {
            for (k, (number, line)) in stood.source.iter().enumerate() {
                let row = Area { y: frame.y + GAP + k as f32 * ROW, h: ROW, ..frame };
                let is_here = *number == here;
                if is_here {
                    ui.fill(row.inset(1.0, 0.0), 0.0, theme::PRESSED);
                }
                let mut row = row.inset(8.0, 0.0);
                let quiet = TextStyle { color: if is_here { theme::TEXT } else { theme::FAINT }, ..LETTERS };
                ui.text(row.cut_left(30.0), Side::Left, &number.to_string(), quiet);
                let color = if is_here { theme::TEXT } else { theme::QUIET };
                let line = line.get(shift..).unwrap_or("");
                ui.text(row, Side::Left, line, TextStyle { color, ..LETTERS });
            }
        });
    }

    /// Below a probe: whether the board stands still when its voltage jumps.
    pub(super) fn jumps(&mut self, ui: &mut Ui, at: Area, y: &mut f32, net: &str) {
        let mut row = Area { y: *y, h: theme::BUTTON, ..at };
        *y += theme::BUTTON + GAP;
        let both = [(When::Falls, "falls", say!("Stop when it falls")), (When::Rises, "rises", say!("Stop when it rises"))];
        let w = row.w / 2.0 - 3.0;
        for (_, word, words) in both {
            let place = row.cut_left(w);
            row.cut_left(6.0);
            let wish = format!("{net} {word}");
            let is_on = self.shown.halted.wishes.contains(&wish);
            self.mark(ui, wish.clone(), place);
            ui.frame(place, theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL);
            if ui.button(format!("jump {wish}"), place.inset(2.0, 2.0), &words, is_on) {
                self.wish(wish, !is_on);
            }
        }
    }

    /// All at which the board stands still, and a field for more.
    pub(super) fn stops(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        head(ui, at, y, say!("Stand still when"));
        let halted = self.shown.halted.clone();
        for wish in &halted.wishes {
            let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW;
            let close = row.cut_right(24.0);
            self.mark(ui, format!("forget {wish}"), close);
            if ui.icon_button(format!("forget {wish}"), close.inset(0.0, 1.0), Icon::Close, false) {
                self.wish(wish.clone(), false);
            }
            ui.text(row, Side::Left, &crate::facts::connected(wish), text(theme::BODY, theme::TEXT));
        }
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + GAP;
        self.mark(ui, "stand still when", row);
        let r = ui.sense(id("live stop"), row);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == Typed::Stop);
        let edge = if is_now { ui.light } else { theme::CONTROL };
        ui.frame(row, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = row.inset(8.0, 0.0);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id("live stop typed"), inner, line, 20.0, text(theme::SMALL, theme::TEXT));
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle_line();
            }
        } else {
            let words = say!("LED falls, +3V3 < 3 V, main.c:42, loop");
            ui.text(inner, Side::Left, &words, text(theme::SMALL, theme::QUIET));
            if r.clicked {
                self.typing = Some((Typed::Stop, Line::new(String::new())));
            }
        }
        if let Some(trouble) = &halted.trouble {
            note(ui, at, y, &Said::from(trouble.clone()));
        }
    }

    /// Lets a debugger join the program of a processor, and says how.
    pub(super) fn debugger(&mut self, ui: &mut Ui, at: Area, y: &mut f32, w: &Worker, name: &str) {
        let halted = &self.shown.halted;
        let port = halted.ports.iter().find(|p| p.part == w.is.part).copied();
        if !w.can_stop {
            return note(ui, at, y, say!("Its program can't be stopped at a line yet, and no debugger can join."));
        }
        if let Some(why) = &halted.closed {
            note(ui, at, y, &Said::from(why.clone()));
        }
        if let Some(port) = port {
            let number = port.number.to_string();
            let words = if port.is_joined {
                say!("A debugger has joined {name}.")
            } else {
                say!("VS Code or gdb can join {name} at localhost:{number}. Only programs on this computer can.")
            };
            note(ui, at, y, &words);
        }
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + GAP;
        self.mark(ui, format!("debugger {name}"), row);
        let words = if port.is_some() { say!("Close it to debuggers") } else { say!("Let a debugger join") };
        if ui.side_button(format!("debugger {name}"), row, &words) {
            self.may_join = port.is_none();
            self.send(Order::Debugger(self.may_join));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_is_found_near_the_program() {
        let folder = std::env::temp_dir().join(format!("ecad-source-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::create_dir_all(folder.join("target/thumb/release")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "a\nb\n\tc\nd\ne\nf\n").unwrap();
        let program = folder.join("target/thumb/release/lamp");
        let own = find("src/main.rs", Some(&program), None).unwrap();
        // Built on another computer.
        assert_eq!(find("C:\\work\\lamp\\src\\main.rs", Some(&program), None), Some(own.clone()));
        assert_eq!(find("/home/else/src/main.rs", None, Some(&folder)), Some(own.clone()));
        assert_eq!(find("src/other.rs", Some(&program), Some(&folder)), None);
        let text = |all: Option<Vec<(u32, String)>>| all.map(|l| l.into_iter().map(|l| l.1).collect::<String>());
        assert_eq!(text(lines(&own, 3)).as_deref(), Some("ab    cde"));
        assert_eq!(text(lines(&own, 1)).as_deref(), Some("ab    c"));
        assert_eq!(text(lines(&own, 9)), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
