//! Files for a small milling machine: how wide the bit cuts, and what of the copper then stays. All the work is that of
//! `ecad-mill`.

use crate::app::{App, Request};
use crate::line::Line;
use crate::theme::{self, Color};
use crate::typed::{self, Typing};
use crate::ui::{Area, Side, text};
use ecad_art::{Palette, Row, Shapes};
use ecad_board::Board;
use ecad_geom::{Nm, pt, round};
use ecad_mill::{How, Job};
use ecad_say::{Said, say};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const WIDE: f32 = 640.0;
const PICTURE: [usize; 2] = [592, 260];
const NAMES: f32 = 130.0;
const GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Cut,
    Clear,
    Edge,
    Step,
    Tabs,
}

const FIELDS: [Field; 5] = [Field::Cut, Field::Clear, Field::Edge, Field::Step, Field::Tabs];

impl Field {
    fn reach(self) -> [f64; 2] {
        match self {
            Field::Cut => [0.05, 1.0],
            Field::Clear => [0.05, 20.0],
            Field::Edge => [0.5, 6.0],
            Field::Step => [0.1, 3.0],
            Field::Tabs => [0.0, 12.0],
        }
    }

    fn name(self) -> Said {
        match self {
            Field::Cut => say!("The bit cuts"),
            Field::Clear => say!("Free around tracks"),
            Field::Edge => say!("Cutter for the outline"),
            Field::Step => say!("Deeper each round"),
            Field::Tabs => say!("Bridges that hold it"),
        }
    }
}

struct Made {
    how: How,
    job: Option<Job>,
    /// Of the front and the back.
    rows: [Vec<Row>; 2],
}

struct Page {
    how: How,
    board: Arc<Board>,
    made: Option<Made>,
    coming: Option<Receiver<Made>>,
    typing: Option<(Field, Line)>,
    is_back: bool,
}

impl Typing for Page {
    type Field = Field;

    fn typing(&mut self) -> &mut Option<(Field, Line)> {
        &mut self.typing
    }

    fn hear(&mut self) {
        if let Some((field, v)) = self.typing.as_ref().and_then(|(f, line)| Some((*f, typed::number(line)?))) {
            self.set(field, v);
        }
    }
}

#[derive(Default)]
pub(crate) struct Mills(Option<Page>);

impl Mills {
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

impl Page {
    fn value(&self, field: Field) -> f64 {
        let (h, mm) = (&self.how, |v: Nm| f64::from(v) / 1e6);
        match field {
            Field::Cut => mm(h.cut),
            Field::Clear => mm(h.clear),
            Field::Edge => mm(h.edge),
            Field::Step => mm(h.step),
            Field::Tabs => h.tabs as f64,
        }
    }

    fn set(&mut self, field: Field, to: f64) {
        let [least, most] = field.reach();
        let to = to.clamp(least, most);
        let (h, nm) = (&mut self.how, round(to * 1e6));
        match field {
            Field::Cut => h.cut = nm,
            Field::Clear => h.clear = nm,
            Field::Edge => h.edge = nm,
            Field::Step => h.step = nm,
            Field::Tabs => h.tabs = to.round() as usize,
        }
    }
}

fn make(board: &Board, how: How) -> Made {
    let Some(job) = ecad_mill::job(board, &how) else { return Made { how, job: None, rows: Default::default() } };
    let edge = ecad_draft::board_edge(board);
    let (w, h) = edge.size();
    let scale = ((PICTURE[0] - 16) as f64 / w as f64).min((PICTURE[1] - 16) as f64 / h as f64) * 1e6;
    let middle = pt(edge.min.x / 2 + edge.max.x / 2, edge.min.y / 2 + edge.max.y / 2);
    let corners = [edge.min, pt(edge.max.x, edge.min.y), edge.max, pt(edge.min.x, edge.max.y)];
    let rows = [ecad_mill::Side::Front, ecad_mill::Side::Back].map(|side| {
        let is_back = side == ecad_mill::Side::Back;
        // As it lies in the machine: the back is seen turned over.
        let seen = |p: ecad_geom::Pt| {
            let d = p - middle;
            if is_back { pt(-d.x, d.y) } else { d }
        };
        let (mut copper, mut open) = (ecad_mill::left(board, side, &how), corners.to_vec().into());
        ecad_poly::PolySet::map(&mut copper, seen);
        ecad_poly::PolySet::map(&mut open, seen);
        ecad_art::rows(&Shapes { copper, open, ..Shapes::default() }, &PALETTE, scale, PICTURE)
    });
    Made { how, job: Some(job), rows }
}

/// Copper on bare board, without mask and print.
const PALETTE: Palette = Palette([[1.0; 3], [0.80, 0.50, 0.30], [0.80, 0.50, 0.30], [0.62, 0.58, 0.40], [0.62, 0.58, 0.40]]);

impl App {
    pub(crate) fn mill_at_home(&mut self) {
        self.settle();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        self.palette = None;
        self.mills.0 = Some(Page { how: How::default(), board: doc.board.clone(), made: None, coming: None, typing: None, is_back: false });
    }

    /// Whether the window has worked out what it shows.
    pub fn mill_is_ready(&self) -> bool {
        self.mills.0.as_ref().is_some_and(|p| p.made.as_ref().is_some_and(|m| m.how == p.how && m.job.is_some()))
    }

    fn keep_mill_up(&mut self, page: &mut Page) {
        match page.coming.as_ref().map(|c| c.try_recv()) {
            Some(Ok(made)) => (page.made, page.coming) = (Some(made), None),
            Some(Err(TryRecvError::Disconnected)) => page.coming = None,
            _ => {}
        }
        if page.coming.is_none() && page.made.as_ref().is_none_or(|m| m.how != page.how) {
            let (send, coming) = channel();
            let (board, how, wake) = (page.board.clone(), page.how, self.wake.clone());
            self.compute.pool.spawn(move || {
                let made = make(&board, how);
                drop(board);
                if send.send(made).is_ok() {
                    wake();
                }
            });
            page.coming = Some(coming);
        }
    }

    pub(crate) fn show_mill(&mut self, window: Area) {
        let Some(mut page) = self.mills.0.take() else { return };
        self.keep_mill_up(&mut page);
        let [mut goes, mut closes] = self.hears_keys(window, &mut page);
        let h = 20.0 + 22.0 + 12.0 + PICTURE[1] as f32 + 6.0 + 60.0 + 12.0 + FIELDS.len() as f32 * (theme::BUTTON + GAP) + 8.0 + 34.0 + 20.0;
        let w = WIDE.min(window.w - 16.0);
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        let mut head = rest.cut_top(22.0);
        self.ui.text(head, Side::Left, say!("Mill it at home"), text(theme::TITLE, theme::TEXT).semibold());
        let job = page.made.as_ref().and_then(|m| m.job.as_ref());
        if job.is_some_and(|j| j.both) {
            let sides = [(say!("Front"), false), (say!("Back"), true)];
            page.is_back = self.ui.one_of("mill side", head.cut_right(170.0), &sides, page.is_back).unwrap_or(page.is_back);
        }
        rest.cut_top(12.0);
        let has_only_back = job.is_some_and(|j| !j.both && j.runs.iter().any(|r| r.name == "back"));
        self.mill_picture(&page, page.is_back || has_only_back, rest.cut_top(PICTURE[1] as f32));
        rest.cut_top(6.0);
        let warning = text(theme::BODY, theme::WARNING);
        let mut lines = Vec::new();
        match page.made.as_ref().map(|m| &m.job) {
            None => lines.push((say!("Working it out"), quiet)),
            Some(None) => lines.push((say!("The board has no closed outline, so nobody knows where it ends"), warning)),
            Some(Some(job)) => {
                match job.joined.as_slice() {
                    [] => lines.push((say!("All nets come apart. {} files, one for each tool", job.files.len()), body)),
                    [j, more @ ..] => {
                        let gap = self.unit.length(f64::from(j.gap / 1000 * 1000));
                        let others = if more.is_empty() { Said::default() } else { say!(", and {} more such places", more.len()) };
                        lines.push((say!("{} and {} are only {gap} apart, so the bit does not get between them{others}", j.nets[0], j.nets[1]), warning));
                    }
                }
                if job.both {
                    lines.push((say!("Two holes beside the board take pins, so that it lies right when it is turned over"), quiet));
                }
                if job.wires > 0 {
                    lines.push((say!("Nothing plates the holes: {} vias need a wire, soldered on both sides", job.wires), quiet));
                }
                if job.inner > 0 {
                    lines.push((say!("Inner layers can't be milled, so what they join stays open"), warning));
                }
            }
        }
        let mut room = rest.cut_top(60.0);
        for (words, style) in lines.into_iter().take(3) {
            self.ui.text(room.cut_top(20.0), Side::Left, words, style);
        }
        rest.cut_top(12.0);
        for field in FIELDS {
            let mut line = rest.cut_top(theme::BUTTON);
            rest.cut_top(GAP);
            self.ui.text(line.cut_left(NAMES), Side::Left, field.name(), body);
            self.mill_field(&mut page, field, line);
        }
        rest.cut_top(8.0);
        let mut row = rest.cut_top(34.0);
        let is_ready = page.made.as_ref().is_some_and(|m| m.how == page.how && m.job.is_some());
        if is_ready {
            goes |= self.ui.main_button(say!("Write the files"), row.cut_right(150.0));
            row.cut_right(GAP);
        }
        closes |= self.ui.side_button("Cancel milling", row.cut_right(90.0), say!("Cancel"));
        if goes && is_ready {
            if let Some(job) = page.made.take().and_then(|m| m.job) {
                self.write_mill(&job);
            }
            return;
        }
        if !closes {
            self.mills.0 = Some(page);
        }
    }

    fn mill_field(&mut self, page: &mut Page, field: Field, mut line: Area) {
        let now = page.value(field);
        let number = (now * 1000.0).round() / 1000.0;
        let shown = if field == Field::Tabs { format!("{number}") } else { format!("{number} mm") };
        let room = line.cut_right(80.0);
        line.cut_right(GAP);
        let name = format!("mill {field:?}");
        if typed::field(&mut self.ui, room, &name, &mut page.typing, field, &shown, Said::default()) {
            page.settle();
            page.typing = Some((field, Line::new(number.to_string())));
        }
        let [least, most] = field.reach();
        let is_even = field == Field::Tabs;
        let at = if is_even { ((now - least) / (most - least)) as f32 } else { typed::by_parts(now, [least, most]) };
        if let Some(to) = self.ui.slider(&name, line, at) {
            let to = if is_even { least + f64::from(to) * (most - least) } else { typed::from_parts(to, [least, most]) };
            let step = match field {
                Field::Tabs => 1.0,
                Field::Cut => 0.01,
                _ => 0.05,
            };
            page.typing = None;
            page.set(field, (to / step).round() * step);
        }
    }

    fn mill_picture(&mut self, page: &Page, is_back: bool, area: Area) {
        self.ui.frame(area, theme::SMALL_RADIUS, theme::BOARD, theme::PANEL_EDGE);
        let Some(made) = &page.made else { return };
        let left = area.x + (area.w - PICTURE[0] as f32) / 2.0;
        self.ui.clipped(area, |ui| {
            for r in &made.rows[usize::from(is_back)] {
                let [red, green, blue] = r.color;
                ui.fill(Area::new(left + r.from, area.y + r.y as f32, r.to - r.from, 1.0), 0.0, Color::of([red, green, blue, 1.0]));
            }
        });
    }

    fn write_mill(&mut self, job: &Job) {
        let Some(path) = self.doc.as_ref().map(|d| d.path.clone()) else { return };
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let folder = path.with_file_name(format!("{name} milling"));
        let write = || {
            std::fs::create_dir_all(&folder)?;
            job.files.iter().try_for_each(|f| ecad_save::write(&folder.join(format!("{name}-{}.nc", f.name)), &f.text))
        };
        match write() {
            Ok(()) => {
                let first = job.runs.first().map_or("", |r| r.name.as_str()).to_owned();
                self.tell(say!("{} files are in “{name} milling” next to the board. Begin with {first}, and take the outline last", job.files.len()), false);
                self.requests.push(Request::Show(folder));
            }
            Err(e) => {
                let why = crate::unread::unwritten(&e);
                self.tell(say!("This could not be written: {why}"), true);
            }
        }
    }
}
