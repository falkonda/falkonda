//! The sensor beside a running board whose program looks for others over Bluetooth. It fits the program by itself, and
//! everything on it can be changed.

use ecad_say::{Said, say};
use super::list::{head, note};
use super::run::Order;
use super::{Live, Typed};
use crate::document::Document;
use crate::line::Line;
use crate::theme;
use crate::ui::{Area, Side, Ui, text};
use ecad_bench::{Adjust, Beside, BlueKind};

/// What a sensor beside a chip shows.
#[derive(Clone, PartialEq, Debug)]
pub struct Sensor {
    pub part: u32,
    pub name: String,
    pub service: BlueKind,
    /// What its values are, what they say, and whether the board is told when they change.
    pub values: Vec<(BlueKind, Said, bool)>,
    pub is_joined: bool,
    pub is_near: bool,
}

/// What one types on it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Own {
    Name,
    Service,
    /// One more value.
    More,
    Now(usize),
}

impl Sensor {
    pub(super) fn of(beside: &Beside) -> Sensor {
        let s = &beside.gadget.sensor;
        Sensor {
            part: beside.part,
            name: s.name.clone(),
            service: s.service.clone(),
            values: s.offers.iter().map(|o| (o.kind.clone(), o.words(), o.is_told)).collect(),
            is_joined: s.is_joined,
            is_near: beside.is_near,
        }
    }
}

/// Numbers of services and values are taken only if they are whole.
fn is_understood(own: Own, words: &str) -> bool {
    !matches!(own, Own::Service | Own::More) || words.trim().is_empty() || BlueKind::read(words).is_some()
}

impl Live {
    pub(super) fn sensors(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32) {
        let sensors = self.shown.sensors.clone();
        if sensors.is_empty() {
            return;
        }
        head(ui, at, y, say!("Sensor nearby (Bluetooth)"));
        for sensor in &sensors {
            self.sensor(ui, doc, at, y, sensor);
        }
    }

    fn sensor(&mut self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32, sensor: &Sensor) {
        let part = sensor.part;
        let chip = doc.board.footprints[part as usize].reference();
        let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON;
        self.mark(ui, ecad_say::plain!("sensor {chip}"), Area { w: 16.0, ..row });
        let words = say!("Something that {chip} can find is near");
        if ui.check(&format!("sensor {part}"), row, &words, sensor.is_near) {
            self.send(Order::Adjust(part, Adjust::Near(!sensor.is_near)));
        }
        if !sensor.is_near {
            return;
        }
        let state = if sensor.is_joined {
            say!("{chip} has joined it.")
        } else {
            say!("{chip} hasn't joined it yet. If the program looks for a certain name or service, write it here.")
        };
        note(ui, at, y, &state);
        self.field(ui, at, y, Typed::Sensor(part, Own::Name), [say!("Name"), Said::default()], Some(&sensor.name));
        let service = sensor.service.called();
        self.field(ui, at, y, Typed::Sensor(part, Own::Service), [say!("Service"), Said::default()], Some(&service));
        self.wrong(ui, at, y, Typed::Sensor(part, Own::Service));
        for (k, (kind, words, is_told)) in sensor.values.iter().enumerate() {
            let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW;
            if *is_told {
                let used = ui.text(row, Side::Right, say!("told when it changes"), text(theme::SMALL, theme::QUIET));
                row.cut_right(used + 8.0);
            }
            ui.text(row, Side::Left, &kind.title(), text(theme::SMALL, theme::TEXT));
            let words = words.english();
            let own = words.strip_prefix('"').and_then(|w| w.strip_suffix('"')).unwrap_or(words);
            self.field(ui, at, y, Typed::Sensor(part, Own::Now(k)), [say!("says"), Said::default()], Some(own));
        }
        let hint = say!("its number, such as 2A6E");
        self.field(ui, at, y, Typed::Sensor(part, Own::More), [say!("One more"), hint], None);
        self.wrong(ui, at, y, Typed::Sensor(part, Own::More));
    }

    /// Says what is wrong with a number while it is typed.
    fn wrong(&self, ui: &mut Ui, at: Area, y: &mut f32, what: Typed) {
        if let Some((Typed::Sensor(_, own), line)) = self.typing.as_ref().filter(|t| t.0 == what)
            && !is_understood(*own, line.text())
        {
            note(ui, at, y, say!("Four digits such as 181A, a long number with dashes, or a known name such as Battery."));
        }
    }

    /// Takes what was typed on a sensor.
    pub(super) fn settle_sensor(&mut self, part: u32, own: Own, line: &Line) {
        let words = line.text().trim();
        let known = |k: usize| self.shown.sensors.iter().find(|s| s.part == part)?.values.get(k).map(|v| v.0.clone());
        let change = match own {
            Own::Name => Some(Adjust::Name(words.to_owned())),
            Own::Service => BlueKind::read(words).map(Adjust::Service),
            Own::More => BlueKind::read(words).map(Adjust::Add),
            Own::Now(k) => {
                let bytes = known(k).and_then(|kind| kind.of_words(words));
                Some(Adjust::Now(k, bytes.unwrap_or_else(|| ecad_bench::typed(words))))
            }
        };
        if let Some(change) = change {
            self.send(Order::Adjust(part, change));
        }
    }
}
