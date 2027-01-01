//! A logo, a label or a code for the board: one window where one sees how the factory will make it, before it goes
//! to its place. All the work is that of `ecad-art`.

use crate::app::{App, Command, Request};
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, id, text};
use ecad_art::{Art, As, Code, End, How, Label, Needs, Palette, Row, Shapes};
use ecad_barcode::{Correction, Kind};
use ecad_geom::{Nm, pt};
use ecad_say::{Said, say};
use ecad_sexpr::NodeId;
use ecad_space::Look;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const WIDE: f32 = 600.0;
const PICTURE: [usize; 2] = [552, 220];
const NAMES: f32 = 96.0;
const GAP: f32 = 8.0;
/// The smallest and the largest size, in mm.
const SIZES: [f64; 2] = [1.0, 300.0];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Of {
    File,
    Words,
    Code,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Words,
    Size,
}

/// Everything that decides what it looks like.
#[derive(Clone, PartialEq, Debug)]
struct Wish {
    of: Of,
    /// Counts the files that were opened.
    file: usize,
    how: How,
    /// Width of a picture or code, height of a label.
    size: [Nm; 3],
    label: Label,
    kind: Kind,
}

/// What came out of it.
struct Made {
    wish: Wish,
    shapes: Shapes,
    /// Its whole width and height.
    whole: [Nm; 2],
    rows: Vec<Row>,
    why: Option<Said>,
}

struct Page {
    wish: Wish,
    is_back: bool,
    art: Option<(String, Arc<Art>)>,
    made: Option<Made>,
    coming: Option<Receiver<Made>>,
    typing: Option<(Field, Line)>,
}

#[derive(Default)]
pub(crate) struct Motifs {
    page: Option<Page>,
    /// The next file is for this and not a design.
    asked: bool,
    files: usize,
    /// What was put on the board last, so that it can be changed while it is selected.
    last: Option<(PathBuf, NodeId, Page)>,
}

impl Motifs {
    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }

    pub fn is_typing(&self) -> bool {
        self.page.as_ref().is_some_and(|p| p.typing.is_some())
    }

    pub fn line(&mut self) -> Option<&mut Line> {
        self.page.as_mut()?.typing.as_mut().map(|t| &mut t.1)
    }
}

/// Whether it is a picture or a drawing that a board can show.
pub(crate) fn is_art(path: &Path) -> bool {
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ENDINGS.contains(&ending.as_str())
}

pub(crate) const ENDINGS: [&str; 7] = ["svg", "png", "jpg", "jpeg", "gif", "bmp", "webp"];

fn mm(v: Nm) -> f64 {
    f64::from(v) / 1e6
}

impl Wish {
    fn at(&self) -> usize {
        self.of as usize
    }

    fn make(self, art: Option<Arc<Art>>) -> Made {
        let size = self.size[self.at()];
        let empty = |wish: Wish, why: Option<Said>| Made { wish, shapes: Shapes::default(), whole: [0; 2], rows: Vec::new(), why };
        let (shapes, shape, mut why) = match self.of {
            Of::File => {
                let Some(art) = art else { return empty(self, None) };
                let shapes = art.shapes(&How { width: size, ..self.how });
                let first = art.left_out().first().map(|l| say!("Left out: {l}"));
                (shapes, art.shape(), first)
            }
            Of::Words => match self.label.art() {
                Err(_) => return empty(self, None),
                Ok(art) => {
                    let what = if self.how.what == As::Colors { As::Print } else { self.how.what };
                    let how = How { what, width: (f64::from(size) / art.shape()) as Nm, palette: self.how.palette, ..How::default() };
                    (art.shapes(&how), art.shape(), None)
                }
            },
            Of::Code => {
                if self.label.text.is_empty() {
                    return empty(self, None);
                }
                let code = self.code();
                let Some(shapes) = code.shapes() else {
                    return empty(self, Some(say!("This kind can't hold that text. A QR code holds the most")));
                };
                let (w, h) = shapes.print.bounds().size();
                let least = ecad_art::least_width(self.kind, &self.label.text).unwrap_or(0);
                let small = (size < least).then(|| say!("A phone may not read it so small. From {:.1} mm on it does", (mm(least) * 10.0).ceil() / 10.0));
                (shapes, h as f64 / w as f64, small)
            }
        };
        let whole = match self.of {
            Of::Words => [(f64::from(size) / shape) as Nm, size],
            _ => [size, (f64::from(size) * shape) as Nm],
        };
        if shapes.is_empty() {
            return empty(self, Some(say!("Nothing of it is dark enough. Move the darkness, or take the light places")));
        }
        let too_fine = shapes.too_fine();
        if too_fine > 0.05 && self.of != Of::Code {
            why = Some(say!("{:.0} % of it is thinner than 0.12 mm, which factories often lose. Make it larger, or simpler", too_fine * 100.0));
        }
        let [w, h] = PICTURE.map(|v| v as f64 - 24.0);
        let scale = (w / mm(whole[0])).min(h / mm(whole[1]));
        let rows = ecad_art::rows(&shapes, &self.how.palette, scale, PICTURE);
        Made { wish: self, shapes, whole, rows, why }
    }

    fn code(&self) -> Code {
        let width = self.size[Of::Code as usize];
        Code { kind: self.kind, text: self.label.text.clone(), width, on_dark: self.how.palette.prints_light() }
    }
}

impl Page {
    fn begin(&mut self, field: Field) {
        self.settle();
        let now = match field {
            Field::Words => self.wish.label.text.clone(),
            Field::Size => format!("{:.1}", mm(self.wish.size[self.wish.at()])),
        };
        self.typing = Some((field, Line::new(now)));
    }

    /// Takes over what is typed so far.
    fn hear(&mut self) {
        let at = self.wish.at();
        match &self.typing {
            Some((Field::Words, line)) => self.wish.label.text = line.text().trim().to_owned(),
            Some((Field::Size, line)) => {
                let said = line.text().trim().trim_end_matches("mm").trim().replace(',', ".").parse::<f64>();
                if let Ok(v) = said.map(|v| v.clamp(SIZES[0], SIZES[1])) {
                    self.wish.size[at] = (v * 1e6) as Nm;
                }
            }
            None => {}
        }
    }

    fn settle(&mut self) {
        self.hear();
        self.typing = None;
    }
}

impl App {
    /// Opens the window, with what was put on the board last if that is what is selected.
    pub(crate) fn design_motif(&mut self, of: Of) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let selected: Vec<NodeId> = doc.selection.iter().map(|t| doc.node(*t)).collect();
        let is_same = |last: &(PathBuf, NodeId, Page)| last.0 == doc.path && selected == [last.1] && last.2.wish.of == of;
        if self.motifs.last.as_ref().is_some_and(is_same)
            && let Some((path, node, page)) = self.motifs.last.take()
        {
            let again = Page { wish: page.wish.clone(), is_back: page.is_back, art: page.art.clone(), made: None, coming: None, typing: None };
            self.motifs.last = Some((path, node, page));
            self.motifs.page = Some(again);
            return;
        }
        self.motifs.last = None;
        if of == Of::File {
            let folder = doc.path.parent().map(Into::into);
            self.motifs.asked = true;
            return self.requests.push(Request::ChooseArt(folder));
        }
        self.open_motif(of, None);
        if let Some(page) = &mut self.motifs.page {
            page.begin(Field::Words);
        }
    }

    fn open_motif(&mut self, of: Of, art: Option<(String, Arc<Art>)>) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let is_back = self.camera.flipped();
        let palette = Palette::of(&Look::new(&doc.board), is_back);
        let edge = ecad_draft::board_edge(&doc.board);
        // A picture fills a third of the board at first, unless a drawing says how wide it is.
        let third = if edge.is_empty() { 20e6 } else { f64::from(edge.size().0.min(edge.size().1) as i32) / 3.0 };
        let own = art.as_ref().and_then(|(_, a)| a.own_width()).filter(|w| edge.is_empty() || *w < edge.size().0 as i32);
        let wide = own.unwrap_or(third as Nm).max(2_000_000);
        let label = Label::new("");
        let kind = Kind::Qr(Correction::Medium);
        let wish = Wish { of, file: self.motifs.files, how: How { palette, ..How::default() }, size: [wide, 3_000_000, 12_000_000], label, kind };
        self.palette = None;
        self.motifs.page = Some(Page { wish, is_back, art, made: None, coming: None, typing: None });
    }

    /// Takes a picture that was chosen or dropped on a board.
    pub(crate) fn takes_art(&mut self, path: &Path) -> bool {
        let asked = std::mem::take(&mut self.motifs.asked);
        if !is_art(path) || self.at_start || self.doc.as_ref().is_none_or(|d| d.is_schematic()) || !(asked || !self.in_window() || self.motifs.is_open()) {
            return false;
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let read = std::fs::read(path).map_err(|e| e.to_string());
        match read.and_then(|bytes| Art::read(&bytes).map_err(|e| e.to_string())) {
            Err(why) => self.tell(say!("{name}: {why}"), true),
            Ok(art) => {
                self.motifs.files += 1;
                let art = Some((name, Arc::new(art)));
                match &mut self.motifs.page {
                    Some(page) if page.wish.of == Of::File => (page.wish.file, page.art) = (self.motifs.files, art),
                    _ => self.open_motif(Of::File, art),
                }
            }
        }
        true
    }

    /// The size of what the window shows, in mm, once it is worked out.
    pub fn motif_size(&self) -> Option<[f64; 2]> {
        let page = self.motifs.page.as_ref()?;
        let made = page.made.as_ref().filter(|m| m.wish == page.wish && !m.shapes.is_empty())?;
        Some(made.whole.map(mm))
    }

    pub(crate) fn show_motif(&mut self, window: Area) {
        let Some(mut page) = self.motifs.page.take() else { return };
        if self.doc.as_ref().is_none_or(|d| d.is_schematic()) {
            return;
        }
        self.keep_motif_up(&mut page);
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let typed = std::mem::take(&mut self.ui.input.text);
        if let Some((_, line)) = page.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
            page.hear();
        }
        let (mut place, mut close, mut choose) = (false, false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match (key, page.typing.is_some()) {
                (Key::Escape, true) => page.settle(),
                (Key::Escape, false) => close = true,
                (Key::Enter, false) if self.ui.focus().is_some() => self.ui.press_focus(),
                (Key::Enter, _) => {
                    page.settle();
                    place = true;
                }
                (Key::Tab, true) => page.settle(),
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
        let of = page.wish.of;
        let rows = if of == Of::File { 5.0 } else { 4.0 };
        let h = 20.0 + 22.0 + 12.0 + PICTURE[1] as f32 + 6.0 + 20.0 + 12.0 + rows * (theme::BUTTON + GAP) + 8.0 + 34.0 + 20.0;
        let w = WIDE.min(window.w - 16.0);
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        let title = match of {
            Of::File => say!("Image or logo"),
            Of::Words => say!("Label"),
            Of::Code => say!("QR code or barcode"),
        };
        self.ui.text(rest.cut_top(22.0), Side::Left, title, text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(12.0);
        self.motif_picture(&page, rest.cut_top(PICTURE[1] as f32));
        rest.cut_top(6.0);
        let (words, style) = match page.made.as_ref().map(|m| (&m.why, m.whole)) {
            Some((Some(why), _)) => (why.clone(), text(theme::BODY, theme::WARNING)),
            Some((None, [w, h])) if w > 0 => (say!("{:.1} × {:.1} mm on the board", mm(w), mm(h)), quiet),
            _ if of == Of::File => (say!("Working it out"), quiet),
            _ => (say!("Type below what it says"), quiet),
        };
        self.ui.text(rest.cut_top(20.0), Side::Left, words, style);
        rest.cut_top(12.0);

        let mut row = |name: Said, ui: &mut crate::ui::Ui| {
            let mut line = rest.cut_top(theme::BUTTON);
            rest.cut_top(GAP);
            ui.text(line.cut_left(NAMES), Side::Left, name, body);
            line
        };
        let wish = &mut page.wish;
        let mut begin = None;
        match of {
            Of::File => {
                let mut line = row(say!("File"), &mut self.ui);
                choose = self.ui.side_button("choose art", line.cut_right(120.0), say!("Choose file…"));
                let name = page.art.as_ref().map_or("", |a| a.0.as_str());
                self.ui.text(line, Side::Left, name, body);
            }
            Of::Words | Of::Code => {
                let line = row(say!("It says"), &mut self.ui);
                let hint = if of == Of::Words { say!("Such as 5 V, or RESET") } else { say!("A link, a serial number, a name") };
                if motif_field(&mut self.ui, line, "motif words", &mut page.typing, Field::Words, &wish.label.text, hint) {
                    begin = Some(Field::Words);
                }
            }
        }
        match of {
            Of::Code => {
                let line = row(say!("Kind"), &mut self.ui);
                let kinds = [
                    (say!("QR code"), Kind::Qr(Correction::Medium)),
                    (say!("Small QR"), Kind::MicroQr(Correction::Low)),
                    (say!("Data Matrix"), Kind::DataMatrix),
                    (say!("Bars, 128"), Kind::Code128),
                    (say!("Bars, 39"), Kind::Code39),
                ];
                wish.kind = self.ui.one_of("code kind", line, &kinds, wish.kind).unwrap_or(wish.kind);
            }
            Of::Words | Of::File => {
                let line = row(say!("Becomes"), &mut self.ui);
                let all = [
                    (say!("Print"), As::Print),
                    (say!("Bare copper"), As::Bare),
                    (say!("Copper"), As::Copper),
                    (say!("No mask"), As::Open),
                    (say!("All colours"), As::Colors),
                ];
                let all = if of == Of::Words { &all[..4] } else { &all[..] };
                wish.how.what = self.ui.one_of("motif as", line, all, wish.how.what).unwrap_or(wish.how.what);
            }
        }
        if of == Of::Words {
            let line = row(say!("Ends"), &mut self.ui);
            let ends = [
                (say!("Round"), Some([End::Round; 2])),
                (say!("Square"), Some([End::Square; 2])),
                (say!("To the left"), Some([End::Pointed, End::Square])),
                (say!("To the right"), Some([End::Square, End::Pointed])),
                (say!("No box"), None),
            ];
            wish.label.ends = self.ui.one_of("label ends", line, &ends, wish.label.ends).unwrap_or(wish.label.ends);
        }
        let mut line = row(if of == Of::Words { say!("Height") } else { say!("Width") }, &mut self.ui);
        let at = wish.at();
        let typed = line.cut_right(70.0);
        let now = format!("{:.1} mm", mm(wish.size[at]));
        if motif_field(&mut self.ui, typed, "motif size", &mut page.typing, Field::Size, &now, Said::known("")) {
            begin = Some(Field::Size);
        }
        line.cut_right(GAP);
        // Equal steps of the slider make it larger by equal parts.
        let reach = (SIZES[1] / SIZES[0]).ln();
        let value = ((mm(wish.size[at]) / SIZES[0]).ln() / reach) as f32;
        if let Some(to) = self.ui.slider("motif size", line, value) {
            let to = SIZES[0] * (f64::from(to) * reach).exp();
            let step = if to < 20.0 { 0.1 } else { 0.5 };
            wish.size[at] = ((to / step).round() * step * 1e6) as Nm;
            page.typing = None;
        }
        if of == Of::File {
            let mut line = row(say!("Darkness"), &mut self.ui);
            if self.ui.check("motif dots", line.cut_right(96.0), say!("As dots"), wish.how.dots) {
                wish.how.dots = !wish.how.dots;
            }
            line.cut_right(GAP);
            if self.ui.check("motif light", line.cut_right(120.0), say!("Light places"), wish.how.inverted) {
                wish.how.inverted = !wish.how.inverted;
            }
            line.cut_right(GAP);
            // All colours have no limit between dark and light.
            if wish.how.what != As::Colors
                && let Some(to) = self.ui.slider("motif darkness", line, wish.how.dark.unwrap_or(0.5))
            {
                wish.how.dark = Some(to.clamp(0.02, 0.98));
            }
        }
        rest.cut_top(8.0);
        let mut row = rest.cut_top(34.0);
        let sides = [(say!("Front"), false), (say!("Back"), true)];
        let to = self.ui.one_of("motif side", row.cut_left(170.0), &sides, page.is_back);
        if let Some(is_back) = to.filter(|b| *b != page.is_back)
            && let Some(doc) = &self.doc
        {
            page.is_back = is_back;
            page.wish.how.palette = Palette::of(&Look::new(&doc.board), is_back);
        }
        let is_ready = page.made.as_ref().is_some_and(|m| m.wish == page.wish && !m.shapes.is_empty());
        let old = self.old_motif(of);
        if is_ready {
            let words = if old.is_some() { say!("Change it") } else { say!("Put it on the board") };
            place |= self.ui.main_button(words, row.cut_right(160.0));
            row.cut_right(GAP);
        }
        close |= self.ui.side_button("Cancel motif", row.cut_right(90.0), say!("Cancel"));
        if let Some(field) = begin {
            page.begin(field);
        }
        if choose {
            self.motifs.asked = true;
            let folder = self.doc.as_ref().and_then(|d| d.path.parent()).map(Into::into);
            self.requests.push(Request::ChooseArt(folder));
        }
        if place && is_ready {
            return self.put_motif(page, old);
        }
        if !close {
            self.motifs.page = Some(page);
        }
    }

    /// Works out the newest wish in the background, one at a time.
    fn keep_motif_up(&mut self, page: &mut Page) {
        match page.coming.as_ref().map(|c| c.try_recv()) {
            Some(Ok(made)) => (page.made, page.coming) = (Some(made), None),
            Some(Err(TryRecvError::Disconnected)) => page.coming = None,
            _ => {}
        }
        if page.coming.is_none() && page.made.as_ref().is_none_or(|m| m.wish != page.wish) {
            let (send, coming) = channel();
            let (wish, art, wake) = (page.wish.clone(), page.art.as_ref().map(|a| a.1.clone()), self.wake.clone());
            self.compute.pool.spawn(move || {
                if send.send(wish.make(art)).is_ok() {
                    wake();
                }
            });
            page.coming = Some(coming);
        }
    }

    /// As it will look: the solder mask, and on it what is printed and etched.
    fn motif_picture(&mut self, page: &Page, area: Area) {
        let color = |c: [f32; 3]| Color::of([c[0], c[1], c[2], 1.0]);
        let ground = page.wish.how.palette.color(ecad_art::Seen::Mask);
        self.ui.frame(area, theme::SMALL_RADIUS, color(ground), theme::PANEL_EDGE);
        let Some(made) = &page.made else { return };
        let left = area.x + (area.w - PICTURE[0] as f32) / 2.0;
        self.ui.clipped(area, |ui| {
            for r in &made.rows {
                ui.fill(Area::new(left + r.from, area.y + r.y as f32, r.to - r.from, 1.0), 0.0, color(r.color));
            }
        });
    }

    /// The one on the board that the window changes.
    fn old_motif(&self, of: Of) -> Option<NodeId> {
        let doc = self.doc.as_ref()?;
        let (path, node, page) = self.motifs.last.as_ref()?;
        let is_there = doc.selection.iter().any(|t| doc.node(*t) == *node);
        (is_there && *path == doc.path && page.wish.of == of).then_some(*node)
    }

    fn put_motif(&mut self, mut page: Page, old: Option<NodeId>) {
        let Some(doc) = &self.doc else { return };
        let Some(made) = page.made.take() else { return };
        let path = doc.path.clone();
        let mut is_crowded = false;
        let at = match old {
            // Where the one before was.
            Some(_) => {
                let r = doc.bounds_of(&doc.selection);
                pt(r.min.x / 2 + r.max.x / 2, r.min.y / 2 + r.max.y / 2)
            }
            None => {
                let [w, h] = self.camera.size();
                let [x, y] = self.camera.to_board([w / 2.0, h / 2.0]);
                let near = |v: f64| ((v / 1e5).round() * 1e5) as i32;
                let wish = pt(near(x), near(y));
                let (no_tracks, room) = (page.wish.of != Of::Code && page.wish.how.what != As::Print, if page.wish.of == Of::Code { 1_000_000 } else { 200_000 });
                let needs = Needs { size: made.whole, is_back: page.is_back, no_tracks, room };
                let free = ecad_art::free_place(&doc.board, &needs, wish);
                is_crowded = free.is_none();
                free.unwrap_or(wish)
            }
        };
        let (name, wish, is_back) = (page.art.as_ref().map_or("Logo", |a| a.0.as_str()).to_owned(), &page.wish, page.is_back);
        let label = match wish.of {
            Of::File => ecad_say::word!("Image or logo"),
            Of::Words => ecad_say::word!("Label on the board"),
            Of::Code => ecad_say::word!("QR code or barcode"),
        };
        let mut new = None;
        self.change(label, |e| {
            if let Some(old) = old {
                e.delete(&[old])?;
            }
            let node = match wish.of {
                Of::File => ecad_art::add(e, &made.shapes, &name, at, is_back)?,
                Of::Words => ecad_art::add(e, &made.shapes, &wish.label.text, at, is_back)?,
                Of::Code => wish.code().add(e, at, is_back)?,
            };
            new = Some(node);
            Ok(Some(vec![node]))
        });
        let Some(node) = new else { return };
        let command = match wish.of {
            Of::File => Command::Logo,
            Of::Words => Command::BoxedLabel,
            Of::Code => Command::Barcode,
        };
        let is_seen = self.camera.flipped() == is_back;
        self.motifs.last = Some((path, node, page));
        let keys = self.keys_for(Command::Move);
        let tool = command.name();
        let words = match is_seen {
            _ if is_crowded => say!("No place on this side is free and large enough, so it lies over other things. {keys} moves it"),
            true => say!("It is on the board. {keys} moves it, and {tool} opens it again while it is selected"),
            false => say!("It is on the other side of the board. {tool} opens it again while it is selected"),
        };
        self.tell(words, false);
    }
}

/// A field to type in. Says whether somebody wants to type there.
fn motif_field(ui: &mut crate::ui::Ui, area: Area, name: &str, typing: &mut Option<(Field, Line)>, field: Field, now: &str, hint: Said) -> bool {
    let r = ui.sense(id(name), area);
    let is_now = typing.as_ref().is_some_and(|t| t.0 == field);
    let edge = if is_now { ui.light } else { theme::CONTROL };
    ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, edge);
    let (inner, style) = (area.inset(10.0, 0.0), text(theme::BODY, theme::TEXT));
    if let Some((_, line)) = typing.as_mut().filter(|_| is_now) {
        ui.typed(id(("motif typed", field)), inner, line, 20.0, style);
        if ui.input.pressed.is_some() && !r.hovered {
            *typing = None;
        }
        return false;
    }
    match now {
        "" => ui.text(inner, Side::Left, hint, text(theme::BODY, theme::QUIET)),
        words => ui.text(inner, Side::Left, words, style),
    };
    r.clicked
}
