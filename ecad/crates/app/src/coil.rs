//! A coil of tracks: say what it should have, and see it before it is on the board. All the work is that of `ecad-winding`.

use crate::app::App;
use crate::document::Target;
use crate::line::Line;
use crate::motif;
use crate::theme;
use crate::typed::{self, Typing};
use crate::ui::{Area, Side, text};
use ecad_art::{Needs, free_place};
use ecad_board::{Layer, NetId};
use ecad_geom::{Nm, Pt, pt, round};
use ecad_say::{Said, say};
use ecad_sexpr::NodeId;
use ecad_winding::{Form, Values, Wanted, Winding};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const WIDE: f32 = 560.0;
const PICTURE: f32 = 230.0;
const NAMES: f32 = 110.0;
const GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Henries,
    Turns,
    Size,
    Width,
    Gap,
}

impl Field {
    /// Microhenries, turns or millimetres.
    fn reach(self) -> [f64; 2] {
        match self {
            Field::Henries => [0.05, 200.0],
            Field::Turns => [1.0, 100.0],
            Field::Size => [3.0, 200.0],
            Field::Width | Field::Gap => [0.08, 5.0],
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Wish {
    coil: Winding,
    /// Microhenries, or else the turns of the coil count.
    micro: Option<f64>,
}

enum Found {
    Coil(Winding, Values),
    /// What is in the way, and the most that fits.
    No(Said),
}

struct Page {
    wish: Wish,
    /// The value that is meant while turns are chosen.
    micro: f64,
    made: Option<(Wish, Found)>,
    coming: Option<Receiver<(Wish, Found)>>,
    typing: Option<(Field, Line)>,
    /// It takes the place of this part.
    part: Option<(NodeId, String)>,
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
pub(crate) struct Coils(Option<Page>);

impl Coils {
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

/// Three digits, with the unit that leaves few zeros.
fn henries(v: f64) -> String {
    let (number, unit) = if v >= 1e-3 { (v * 1e3, "mH") } else if v >= 1e-6 { (v * 1e6, "µH") } else { (v * 1e9, "nH") };
    let digits = if number >= 100.0 { 0 } else if number >= 10.0 { 1 } else { 2 };
    format!("{number:.digits$} {unit}")
}

impl Wish {
    fn find(&self) -> Found {
        // That of most circuits with coils on boards: converters, charging and sensors.
        let hertz = 100e3;
        match self.micro {
            None if self.coil.fits() => Found::Coil(self.coil, self.coil.values(hertz)),
            None => Found::No(say!("{} turns are the most in this size", self.coil.most_turns())),
            Some(micro) => match self.coil.for_inductance(&Wanted { henries: micro * 1e-6, hertz }) {
                Ok((coil, v)) => Found::Coil(coil, v),
                Err(Some(v)) => Found::No(say!("In this size {} is the most. Larger, both sides or finer tracks give more", henries(v.henries))),
                Err(None) => Found::No(say!("There is no room for one turn")),
            },
        }
    }
}

impl Page {
    fn value(&self, field: Field) -> f64 {
        let (c, mm) = (&self.wish.coil, |v: Nm| f64::from(v) / 1e6);
        match field {
            Field::Henries => self.wish.micro.unwrap_or(self.micro),
            Field::Turns => c.turns,
            Field::Size => mm(c.outer),
            Field::Width => mm(c.width),
            Field::Gap => mm(c.gap),
        }
    }

    fn set(&mut self, field: Field, to: f64) {
        let [least, most] = field.reach();
        let to = to.clamp(least, most);
        let c = &mut self.wish.coil;
        match field {
            Field::Henries => (self.micro, self.wish.micro) = (to, Some(to)),
            Field::Turns => c.turns = (to * 2.0).round() / 2.0,
            Field::Size => c.outer = round(to * 1e6),
            Field::Width => c.width = round(to * 1e6),
            Field::Gap => c.gap = round(to * 1e6),
        }
    }

}

impl App {
    /// Opens the window. A selected part with two pads becomes the coil.
    pub(crate) fn design_coil(&mut self) {
        if self.refuses() {
            return;
        }
        self.settle();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let chosen: Vec<u32> = doc.selection.iter().filter_map(|t| if let Target::Part(p) = t { Some(*p) } else { None }).collect();
        let mut wanted = None;
        let part = match chosen[..] {
            [p] => {
                let f = &doc.board.footprints[p as usize];
                let is_coil = f.pads.iter().all(|p| matches!(p.number.as_str(), "1" | "2" | "3" | "")) && f.pads.iter().any(|p| p.net != NetId::NONE);
                let is_named = f.reference().to_uppercase().starts_with(['L', 'A']);
                (is_coil && is_named && !f.locked).then(|| {
                    wanted = ecad_roles::value::of(ecad_roles::Kind::Inductor, f.value()).map(|v| (v * 1e9).round() / 1e3);
                    (f.node, f.reference().to_owned())
                })
            }
            _ => None,
        };
        let edge = ecad_draft::board_edge(&doc.board);
        let third = if edge.is_empty() { 20.0 } else { edge.size().0.min(edge.size().1) as f64 / 3e6 };
        let outer = round(third.clamp(8.0, 30.0).round() * 1e6);
        let mut coil = Winding { outer, ..Winding::default() }.on(&doc.board);
        let most = |c: &Winding| Winding { turns: c.most_turns(), ..*c }.about() * 1e6;
        let [least, largest] = Field::Henries.reach();
        let micro = match wanted.filter(|v| (least..=largest).contains(v)) {
            // The value of the part, in the smallest of some sizes that hold it: one side, two sides, more of the board.
            Some(wanted) => {
                let sizes = [1.0, 1.5, 2.0, 2.5].map(|k| round((third * k).max(8.0).round() * 1e6));
                let ways = sizes.into_iter().flat_map(|outer| [false, true].map(|both| Winding { outer, both, ..coil }));
                coil = ways.clone().find(|c| most(c) > wanted * 1.1).or(ways.last()).unwrap_or(coil);
                wanted
            }
            // About half of what fits, so that one sees a coil and not a warning first.
            None => (most(&coil) * 5.0).round().max(1.0) / 10.0,
        };
        self.palette = None;
        self.coils.0 = Some(Page { wish: Wish { coil, micro: Some(micro) }, micro, made: None, coming: None, typing: None, part });
    }

    /// Whether the window has worked out what it shows.
    pub fn coil_is_ready(&self) -> bool {
        self.coils.0.as_ref().is_some_and(|p| p.made.as_ref().is_some_and(|m| m.0 == p.wish && matches!(m.1, Found::Coil(..))))
    }

    fn keep_coil_up(&mut self, page: &mut Page) {
        match page.coming.as_ref().map(|c| c.try_recv()) {
            Some(Ok(made)) => (page.made, page.coming) = (Some(made), None),
            Some(Err(TryRecvError::Disconnected)) => page.coming = None,
            _ => {}
        }
        if page.coming.is_none() && page.made.as_ref().is_none_or(|m| m.0 != page.wish) {
            let (send, coming) = channel();
            let (wish, wake) = (page.wish.clone(), self.wake.clone());
            self.compute.pool.spawn(move || {
                let found = wish.find();
                if send.send((wish, found)).is_ok() {
                    wake();
                }
            });
            page.coming = Some(coming);
        }
    }

    pub(crate) fn show_coil(&mut self, window: Area) {
        let Some(mut page) = self.coils.0.take() else { return };
        if self.doc.as_ref().is_none_or(|d| d.is_schematic()) {
            return;
        }
        self.keep_coil_up(&mut page);
        let [mut place, mut close] = self.hears_keys(window, &mut page);
        let others = 20.0 + 22.0 + 12.0 + 6.0 + 40.0 + 12.0 + 6.0 * (theme::BUTTON + GAP) + 8.0 + 34.0 + 20.0;
        let (high, h) = motif::heights(window, PICTURE, others);
        let w = WIDE.min(window.w - 16.0);
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        self.ui.text(rest.cut_top(22.0), Side::Left, say!("Coil of tracks"), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(12.0);
        self.coil_picture(&page, rest.cut_top(high));
        rest.cut_top(6.0);
        let unit = |v: Nm| self.unit.length(f64::from(v));
        let (strong, is_old) = (body, page.made.as_ref().is_some_and(|m| m.0 != page.wish));
        // What is no longer true steps back until the new one is there.
        let strong = if is_old { quiet } else { strong };
        let lines = match &page.made {
            Some((_, Found::Coil(c, v))) => {
                let sides = if c.both { say!(" on each side") } else { Said::default() };
                [
                    (say!("{} and {:.2} Ω with {} turns{sides}", henries(v.henries), v.ohms, c.turns), strong),
                    (say!("{} across, {} free inside. Ground below it would take much of that away", unit(c.outer), unit(c.inner() / 10_000 * 10_000)), quiet),
                ]
            }
            Some((_, Found::No(why))) => [(why.clone(), text(theme::BODY, theme::WARNING)), (Said::default(), quiet)],
            None => [(say!("Working it out"), quiet), (Said::default(), quiet)],
        };
        for (words, style) in lines {
            self.ui.text(rest.cut_top(20.0), Side::Left, words, style);
        }
        rest.cut_top(12.0);

        let mut line = rest.cut_top(theme::BUTTON);
        rest.cut_top(GAP);
        self.ui.text(line.cut_left(NAMES), Side::Left, say!("You say"), body);
        let now = page.wish.micro.is_some();
        let ways = [(say!("The inductance"), true), (say!("The turns"), false)];
        if let Some(to) = self.ui.one_of("coil by", line.cut_left(240.0), &ways, now) {
            page.settle();
            // The turns go on from what was found.
            if let (false, Some((_, Found::Coil(c, _)))) = (to, &page.made) {
                page.wish.coil = *c;
            }
            page.wish.micro = to.then_some(page.micro);
        }
        let first = if page.wish.micro.is_some() { (Field::Henries, say!("Inductance")) } else { (Field::Turns, say!("Turns")) };
        let size = if page.wish.micro.is_some() { say!("Not larger than") } else { say!("Size") };
        for (field, name) in [first, (Field::Size, size), (Field::Width, say!("Track")), (Field::Gap, say!("Gap"))] {
            let mut line = rest.cut_top(theme::BUTTON);
            rest.cut_top(GAP);
            self.ui.text(line.cut_left(NAMES), Side::Left, name, body);
            self.coil_field(&mut page, field, line);
        }
        let mut line = rest.cut_top(theme::BUTTON);
        rest.cut_top(GAP);
        line.cut_left(NAMES);
        let forms = [(say!("Round"), Form::Round), (say!("Square"), Form::Square)];
        let c = &mut page.wish.coil;
        c.form = self.ui.one_of("coil form", line.cut_left(160.0), &forms, c.form).unwrap_or(c.form);
        line.cut_left(16.0);
        if self.ui.check("coil both", line, say!("On both sides, four times as much"), c.both) {
            c.both = !c.both;
        }
        rest.cut_top(8.0);
        let mut row = rest.cut_top(34.0);
        let ready = match &page.made {
            Some((wish, Found::Coil(c, v))) if *wish == page.wish => Some((*c, *v)),
            _ => None,
        };
        if ready.is_some() {
            let words = match &page.part {
                Some((_, name)) => say!("Make {name} of it"),
                None => say!("Put it on the board"),
            };
            place |= self.ui.main_button(words, row.cut_right(160.0));
            row.cut_right(GAP);
        }
        close |= self.ui.side_button("Cancel coil", row.cut_right(90.0), say!("Cancel"));
        if let (true, Some((coil, v))) = (place, ready) {
            return self.put_coil(&coil, &v, page.part);
        }
        if !close {
            self.coils.0 = Some(page);
        }
    }

    fn coil_field(&mut self, page: &mut Page, field: Field, mut line: Area) {
        let now = page.value(field);
        let number = (now * 1000.0).round() / 1000.0;
        let shown = match field {
            Field::Henries => format!("{number} µH"),
            Field::Turns => format!("{number}"),
            _ => format!("{number} mm"),
        };
        let room = line.cut_right(90.0);
        line.cut_right(GAP);
        let name = format!("coil {field:?}");
        if typed::field(&mut self.ui, room, &name, &mut page.typing, field, &shown, Said::default()) {
            page.settle();
            page.typing = Some((field, Line::new(number.to_string())));
        }
        if let Some(to) = self.ui.slider(&name, line, typed::by_parts(now, field.reach())) {
            let to = typed::from_parts(to, field.reach());
            let step = match field {
                Field::Turns => 0.5,
                Field::Size => 0.5,
                Field::Henries if to > 20.0 => 1.0,
                Field::Henries if to > 2.0 => 0.1,
                _ => 0.01,
            };
            page.typing = None;
            page.set(field, (to / step).round() * step);
        }
    }

    fn coil_picture(&mut self, page: &Page, area: Area) {
        self.ui.frame(area, theme::SMALL_RADIUS, theme::BOARD, theme::PANEL_EDGE);
        let Some((_, Found::Coil(c, _))) = &page.made else { return };
        let across = f64::from(c.outer) / 1e6 + 4.0;
        let scale = f64::from(area.w - 24.0).min(f64::from(area.h - 24.0)) / across;
        let at = |p: [f64; 2]| [area.x + area.w / 2.0 + (p[0] * scale) as f32, area.y + area.h / 2.0 + (p[1] * scale) as f32];
        let width = ((f64::from(c.width) / 1e6 * scale) as f32).max(0.6);
        let colors = [Layer::F_CU, Layer::B_CU].map(crate::film::layer);
        for (lines, color) in c.lines().into_iter().zip(colors).rev() {
            for [a, b] in lines {
                self.ui.line(at(a), at(b), width, color);
            }
        }
        for (i, (p, size)) in c.pads().into_iter().enumerate() {
            let side = (size * scale) as f32;
            let [x, y] = at(p);
            let color = if c.both && i == 1 { colors[1] } else { colors[0] };
            self.ui.fill(Area::new(x - side / 2.0, y - side / 2.0, side, side), side / 4.0, color);
        }
    }

    fn put_coil(&mut self, coil: &Winding, v: &Values, part: Option<(NodeId, String)>) {
        let Some(doc) = &self.doc else { return };
        let old = part.as_ref().map(|p| p.0);
        let mut is_crowded = false;
        let at = if old.is_some() {
            Pt::default()
        } else {
            let [w, h] = self.camera.size();
            let [x, y] = self.camera.to_board([w / 2.0, h / 2.0]);
            let near = |v: f64| ((v / 1e5).round() * 1e5) as i32;
            let wish = pt(near(x), near(y));
            let side = coil.outer + 2 * coil.width + 2_000_000;
            let free = free_place(&doc.board, &Needs { size: [side; 2], is_back: false, no_tracks: true, room: 200_000 }, wish);
            is_crowded = free.is_none();
            free.unwrap_or(wish)
        };
        let value = henries(v.henries).replace(' ', "").replace('µ', "u");
        self.change(ecad_say::word!("Coil of tracks"), |e| {
            let node = ecad_winding::add(e, coil, &value, at, old)?;
            Ok(Some(vec![node]))
        });
        let name = part.map(|p| p.1);
        let words = match name {
            _ if is_crowded => say!("No place is free and large enough, so it lies over other things"),
            Some(name) => say!("{name} is a coil of tracks now and keeps its nets. Ctrl Z takes it back"),
            None => say!("It is on the board. Its two ends wait for their tracks"),
        };
        self.tell(words, is_crowded);
    }
}
