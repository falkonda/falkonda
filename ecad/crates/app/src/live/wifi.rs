//! The router around a running board: which chips have joined it, their web pages, and its name and
//! password for who wants others than those in the program.

use ecad_say::{Said, say};
use super::list::{GAP, head, note};
use super::run::Order;
use super::{Live, Typed};
use crate::document::Document;
use crate::line::Line;
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::{Joins, Own, Visit, Wifi, Wireless};

/// What is on the air around the board.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Radio {
    pub settings: Wifi,
    pub chips: Vec<Wireless>,
    pub networks: Vec<String>,
    /// The places in the internet that programs may not reach.
    pub wants: Vec<String>,
}

/// So many of the places that a program wants to reach are named.
const NAMED: usize = 3;
/// The width of the words before a field.
const WORDS: f32 = 76.0;

impl Live {
    pub(super) fn wifi(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32) {
        let Some(radio) = self.shown.radio.clone() else { return };
        head(ui, at, y, say!("Wi-Fi"));
        for chip in &radio.chips {
            self.chip_with_wifi(ui, doc, at, y, chip, &radio);
        }
        if !radio.wants.is_empty() && !self.wifi.has_internet {
            let mut all = Said::name(radio.wants[..radio.wants.len().min(NAMED)].join(", "));
            if radio.wants.len() > NAMED {
                all += say!(" and {} more", radio.wants.len() - NAMED);
            }
            note(ui, at, y, &say!("The program wants to reach {all}. That needs the internet."));
        }
        let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW + GAP;
        self.mark(ui, "internet", Area { w: 16.0, ..row });
        if ui.check("wifi internet", row, say!("Let programs use the internet"), self.wifi.has_internet) {
            self.wifi.has_internet ^= true;
            self.send(Order::Wifi(self.wifi.clone()));
        }
        let own = self.wifi.clone();
        self.field(ui, at, y, Typed::Name, [say!("Network"), say!("as the program wants it")], own.name.as_deref());
        self.field(ui, at, y, Typed::Password, [say!("Password"), say!("as the program has it")], own.password.as_deref());
    }

    fn chip_with_wifi(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        at: Area,
        y: &mut f32,
        chip: &Wireless,
        radio: &Radio,
    ) {
        let name = doc.board.footprints[chip.part as usize].reference().to_owned();
        let small = text(theme::SMALL, theme::QUIET);
        let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW;
        let (state, address) = match &chip.does {
            Joins::Joined { name, address, .. } => (say!("in {name}"), *address),
            Joins::Wrong(_) => (say!("wrong password"), None),
            Joins::Not(Some(wanted)) => (say!("looks for {wanted}"), None),
            Joins::Not(None) if chip.own.is_some() => (say!("looks for no other network"), None),
            Joins::Not(None) => (say!("in no network"), None),
        };
        if let Some(address) = address {
            ui.text(row.cut_right(110.0), Side::Right, &address.to_string(), small);
        }
        let used = ui.text(row, Side::Left, &name, text(theme::BODY, theme::TEXT));
        row.cut_left(used + 8.0);
        ui.text(row, Side::Left, &state, small);
        match &chip.does {
            Joins::Joined { page: Some(port), address: Some(_), .. } => {
                let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
                *y += theme::BUTTON + GAP;
                self.mark(ui, say!("page of {name}"), row);
                if ui.side_button(&format!("page of {name}"), row, say!("Open its web page")) {
                    self.opens = Some(format!("http://127.0.0.1:{port}"));
                }
            }
            Joins::Wrong(network) => {
                let words = say!(
                    "The program has another password for {network} than the one below. Empty the field \
                     to take that of the program."
                );
                note(ui, at, y, &words);
            }
            Joins::Not(Some(wanted)) if !radio.networks.contains(wanted) => {
                let words = say!(
                    "There is no network {wanted} here. Empty the field below, and the router takes the \
                     name that the program looks for."
                );
                note(ui, at, y, &words);
            }
            _ => {}
        }
        if let Some(own) = &chip.own {
            self.own_network(ui, at, y, chip.part, &name, own);
        }
    }

    /// A network that the program opens, and the way to its web page.
    fn own_network(
        &mut self,
        ui: &mut Ui,
        at: Area,
        y: &mut f32,
        part: u32,
        name: &str,
        own: &Own,
    ) {
        let words = match own.visit {
            Visit::Never => say!(
                "The program opens a network of its own, {}. It only lets in who can do WPA3, and that \
                 isn't simulated yet.",
                own.name
            ),
            Visit::Wrong => say!(
                "The program opens a network of its own, {}. Its password wasn't found in the program.",
                own.name
            ),
            Visit::Comes => say!("This computer joins {}, the network of {name}.", own.name),
            Visit::In { address, .. } => {
                say!("This computer has joined {}. {name} is {address} there.", own.name)
            }
            Visit::Not => say!("The program opens a network of its own, {}.", own.name),
        };
        note(ui, at, y, &words);
        if self.visits == Some(part)
            && let Visit::In { page: Some(port), .. } = own.visit
        {
            self.visits = None;
            self.opens = Some(format!("http://127.0.0.1:{port}"));
        }
        let label = match own.visit {
            Visit::Not => say!("Join it and open its web page"),
            Visit::In { page: Some(_), .. } => say!("Open its web page"),
            _ => return,
        };
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + GAP;
        self.mark(ui, say!("join {name}"), row);
        if ui.side_button(&format!("join {name}"), row, label) {
            self.visits = Some(part);
            if own.visit == Visit::Not {
                self.send(Order::Visit(part));
            }
        }
    }

    /// A line with a name before it, with what stands in it, or else what that means.
    pub(super) fn field(
        &mut self,
        ui: &mut Ui,
        at: Area,
        y: &mut f32,
        what: Typed,
        [words, empty]: [Said; 2],
        own: Option<&str>,
    ) {
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + GAP;
        let small = text(theme::SMALL, theme::QUIET);
        ui.text(row.cut_left(WORDS), Side::Left, &words, small);
        self.mark(ui, words.english().to_lowercase(), row);
        let r = ui.sense(id(("field", format!("{what:?}"))), row);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == what);
        let edge = if is_now { ui.light } else { theme::CONTROL };
        ui.frame(row, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = row.inset(8.0, 0.0);
        let body = text(theme::SMALL, theme::TEXT);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("field typed", format!("{what:?}"))), inner, line, 20.0, body);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle_line();
            }
            return;
        }
        match own {
            Some(own) => ui.text(inner, Side::Left, own, body),
            None => ui.text(inner, Side::Left, empty, small),
        };
        if r.clicked {
            self.typing = Some((what, Line::new(own.unwrap_or_default().to_owned())));
        }
    }

    /// Takes what was typed about the router or a sensor.
    pub(super) fn settle_line(&mut self) {
        let Some((what, line)) = self.typing.take() else { return };
        let new = Some(line.text().trim().to_owned()).filter(|t| !t.is_empty());
        let own = match what {
            Typed::Name => &mut self.wifi.name,
            Typed::Password => &mut self.wifi.password,
            Typed::Sensor(part, own) => return self.settle_sensor(part, own, &line),
            Typed::Stop => return if let Some(text) = new { self.wish(text, true) },
            Typed::Say(_) | Typed::Write(..) => return,
        };
        if *own != new {
            *own = new;
            self.send(Order::Wifi(self.wifi.clone()));
        }
    }
}
