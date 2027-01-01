//! The phone beside a running board with Bluetooth: it finds the board, joins it, and shows what it offers.

use ecad_say::{Said, say};
use super::list::{GAP, head, note};
use super::run::Order;
use super::{Live, Typed};
use crate::document::Document;
use crate::line::Line;
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::{Address, Service, Stage, Tap, Value};

/// The services that every board has: what it is called, which never changes, and one that says nothing about what
/// the board does.
const ABOUT: &str = "1800";
const CHANGES: &str = "1801";
/// So many letters of a value find room beside its name. More stand below it.
const BESIDE: usize = 18;

/// What a phone beside a chip shows.
#[derive(Clone, PartialEq, Debug)]
pub struct Phone {
    pub part: u32,
    /// The chip as it shows itself: its name, and its address if one can join it.
    pub near: Option<(Option<String>, Option<Address>)>,
    pub stage: Option<Stage>,
    pub services: Vec<Service>,
    pub gone: Option<&'static str>,
    pub wants_pairing: bool,
    /// Another chip of the board has joined it.
    pub by: Option<u32>,
}

impl Phone {
    pub(super) fn of(phone: &ecad_bench::Phone, by: Option<u32>) -> Phone {
        let hand = &phone.hand;
        Phone {
            part: phone.part,
            near: hand.near.first().map(|n| (n.name.clone(), n.is_open.then_some(n.who))),
            stage: hand.stage(),
            services: hand.services.clone(),
            gone: hand.gone,
            wants_pairing: hand.wants_pairing,
            by,
        }
    }

    fn is_ready(&self) -> bool {
        matches!(self.stage, Some(Stage::Ready(_)))
    }
}

impl Live {
    pub(super) fn phones(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32) {
        let phones = self.shown.phones.clone();
        if phones.is_empty() {
            return;
        }
        head(ui, at, y, say!("Phone (Bluetooth)"));
        for phone in &phones {
            self.phone(ui, doc, at, y, phone);
        }
    }

    fn phone(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32, phone: &Phone) {
        let part = phone.part;
        let name = doc.board.footprints[part as usize].reference().to_owned();
        let small = text(theme::SMALL, theme::QUIET);
        let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW;
        let by = phone.by.map(|p| say!("joined by {}", doc.board.footprints[p as usize].reference()));
        let state = match (&phone.stage, &phone.near) {
            _ if by.is_some() => by.clone().unwrap_or_default(),
            (Some(Stage::Ready(_)), _) => say!("joined"),
            (Some(_), _) => say!("is being joined"),
            (None, Some((_, Some(_)))) => say!("can be joined"),
            (None, Some(_)) => say!("lets nobody join it"),
            (None, None) => say!("doesn't show itself now"),
        };
        ui.text(row.cut_right(130.0), Side::Right, state, small);
        let used = ui.text(row, Side::Left, &name, text(theme::BODY, theme::TEXT));
        row.cut_left(used + 8.0);
        if let Some((Some(own), _)) = &phone.near {
            ui.text(row, Side::Left, own, small);
        }
        if let Some(why) = phone.gone {
            note(ui, at, y, &say!("The phone isn't joined any more. {}", Said::known(why)));
        }
        if phone.wants_pairing {
            note(ui, at, y, say!("The program wants a pairing, which isn't simulated yet. What needs it doesn't work."));
        }
        let (words, tap) = match (&phone.stage, &phone.near) {
            _ if by.is_some() => return,
            (Some(_), _) => (say!("Leave it"), Tap::Leave),
            (None, Some((_, Some(who)))) => (say!("Join it and see what it offers"), Tap::Join(*who)),
            _ => return,
        };
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + GAP;
        self.mark(ui, ecad_say::plain!("phone {name}"), row);
        if ui.side_button(&format!("phone {name}"), row, words) {
            self.send(Order::Tap(part, tap));
        }
        if !phone.is_ready() {
            return;
        }
        for (s, service) in phone.services.iter().enumerate() {
            if service.kind.to_string() == CHANGES {
                continue;
            }
            let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW;
            ui.text(row, Side::Left, &service.kind.title(), small);
            for (v, value) in service.values.iter().enumerate() {
                self.value(ui, at, y, (part, s, v), value, service.kind.to_string() == ABOUT);
            }
        }
    }

    fn value(
        &mut self,
        ui: &mut Ui,
        at: Area,
        y: &mut f32,
        place: (u32, usize, usize),
        value: &Value,
        is_fixed: bool,
    ) {
        let (part, s, v) = place;
        let name = value.name();
        let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW;
        let words = value.words().unwrap_or_default();
        let is_short = words.english().chars().count() <= BESIDE;
        if is_short {
            let used = ui.text(row, Side::Right, &words, text(theme::BODY, theme::TEXT));
            row.cut_right(used + 8.0);
        }
        ui.text(row, Side::Left, &value.title(), text(theme::BODY, theme::TEXT));
        if !is_short {
            note(ui, at, y, &words);
        }
        if let Some(trouble) = value.trouble {
            note(ui, at, y, &Said::known(trouble));
        }
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        if value.can_tell {
            *y += theme::BUTTON;
            self.mark(ui, ecad_say::plain!("listen {name}"), Area { w: 16.0, ..row });
            if ui.check(&format!("listen {place:?}"), row, say!("Tell when it changes"), value.is_told) {
                self.send(Order::Tap(part, Tap::Listen(s, v, !value.is_told)));
            }
        } else if value.can_read && !value.can_write && !is_fixed {
            *y += theme::BUTTON + GAP;
            self.mark(ui, ecad_say::plain!("read {name}"), row);
            if ui.side_button(&format!("read {place:?}"), row, say!("Read it again")) {
                self.send(Order::Tap(part, Tap::Read(s, v)));
            }
        }
        if value.can_write {
            self.write(ui, at, y, Typed::Write(part, s, v), &name);
        }
    }

    /// Where one types what a value is to be.
    fn write(&mut self, ui: &mut Ui, at: Area, y: &mut f32, what: Typed, name: &str) {
        let field = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + GAP;
        self.mark(ui, ecad_say::plain!("write {name}"), field);
        let r = ui.sense(id(("write", format!("{what:?}"))), field);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == what);
        let edge = if is_now { ui.light } else { theme::CONTROL };
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = field.inset(8.0, 0.0);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("write typed", format!("{what:?}"))), inner, line, 20.0, text(theme::SMALL, theme::TEXT));
            if ui.input.pressed.is_some() && !r.hovered {
                self.typing = None;
            }
            return;
        }
        let hint = say!("Write text, or a byte such as \\x01");
        ui.text(inner, Side::Left, hint, text(theme::SMALL, theme::QUIET));
        if r.clicked {
            self.typing = Some((what, Line::new(String::new())));
        }
    }
}
