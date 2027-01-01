//! A right click on a thing: what one may want to do with it. The lists stand in `tools::on`, and only what can
//! be done now is shown. Pulled with the right button, the design moves as before.

use crate::app::{App, Command};
use crate::camera::Point;
use crate::document::{Document, Target};
use crate::input::Key;
use crate::jobs::Does;
use crate::pages::Owner;
use crate::settings::Setting;
use crate::theme;
use crate::tools::on;
use crate::ui::{Area, Side, id, text};
use ecad_board::NetId;
use ecad_scene::Source;

const WIDE: f32 = 270.0;
/// Between two groups.
const GAP: f32 = 9.0;

pub(crate) struct Offers {
    /// In points.
    at: [f32; 2],
    commands: Vec<Command>,
    chosen: usize,
}

impl Document {
    /// What one may want to do with a thing of this kind.
    fn offers_for(&self, t: Target) -> &'static [Command] {
        match (&self.pages, t) {
            (_, Target::Net(_)) => on::NET,
            (Some(pages), Target::Part(p)) => match pages.owner(p) {
                Owner::Symbol(_) => on::SYMBOL,
                Owner::Sheet(_) => on::SHEET,
                Owner::Label(_) | Owner::Directive(_) => on::LABEL,
            },
            (Some(_), Target::Item(_)) if self.net_of(t) != NetId::NONE => on::WIRE,
            (None, Target::Part(_)) => on::PART,
            (None, Target::Item(i)) => match self.item(i).source {
                Source::Track(_) => on::TRACK,
                Source::Via(_) => on::VIA,
                Source::Zone(_) => on::AREA,
                Source::Pad { .. } => on::PAD,
                _ => on::DRAWN,
            },
            (Some(_), Target::Item(_)) => on::DRAWN,
        }
    }

    /// Whether the selection has what this command changes.
    fn has_what_it_changes(&self, command: Command) -> bool {
        let has = |f: &dyn Fn(&Setting) -> bool| self.selection.iter().all(|t| self.settings(*t).iter().any(|s| f(&s.1)));
        match command {
            Command::Value => has(&|s| *s == Setting::Value),
            Command::Width => has(&|s| *s == Setting::Width),
            Command::Edit => has(&|s| matches!(s, Setting::Reference | Setting::Words | Setting::SheetName)),
            Command::Footprint => has(&|s| *s == Setting::Value),
            // Only an inductor or a transformer can be one of tracks.
            Command::Coils => matches!(&self.selection[..], [t] if crate::coils::is_coil(self, t).is_some()),
            _ => true,
        }
    }
}

impl App {
    /// Opens the list for what is there. What is selected stays so if it is clicked.
    pub(crate) fn offer_at(&mut self, p: Point) {
        let found = self.pick(p);
        let Some(doc) = &self.doc else { return };
        let is_selected = |t: &Target| doc.selection.contains(t) || doc.selection.contains(&Target::Net(doc.net_of(*t)));
        if !found.iter().any(is_selected) {
            // On a small part one mostly hits a pad or a pin, and means the part.
            let part = found.iter().find(|t| matches!(t, Target::Part(_)));
            let on_own = |i: u32| matches!(doc.item(i).source, Source::Pad { .. } | Source::Pin { .. });
            let first = match found.first() {
                Some(Target::Item(i)) if on_own(*i) => part.or(found.first()),
                first => first,
            };
            self.select(first.copied().into_iter().collect());
        }
        let k = f64::from(self.ui.scale);
        let commands = self.offers_now();
        self.stop_asking();
        self.offers = Some(Offers { at: p.map(|v| (v / k) as f32), commands, chosen: usize::MAX });
    }

    /// What can be done with the selection now, or with the design if nothing is selected.
    fn offers_now(&self) -> Vec<Command> {
        let Some(doc) = &self.doc else { return Vec::new() };
        let list = match doc.selection.as_slice() {
            [] if doc.is_schematic() => on::PAGE,
            [] => on::BOARD,
            [one] => doc.offers_for(*one),
            _ => on::SEVERAL,
        };
        let can = |c: &Command| c.fits(Some(doc)) && self.what_lacks(Does::Run(*c)).is_none() && doc.has_what_it_changes(*c) && (*c != Command::Program || self.picked_brain().is_some());
        list.iter().copied().filter(can).collect()
    }

    /// What is missing before a command can do something, in one line.
    pub fn why_not(&self, command: Command) -> Option<&'static str> {
        self.what_lacks(Does::Run(command))
    }

    /// The commands of the open list, for tests.
    pub fn offered(&self) -> &[Command] {
        self.offers.as_ref().map_or(&[], |o| &o.commands)
    }

    /// Where a line of the open list is, in pixels.
    pub fn place_of_offer(&self, command: Command) -> Option<[f64; 2]> {
        self.offered().contains(&command).then_some(())?;
        let r = self.ui.place(id(("offer", command.name())))?;
        Some([r.x + r.w / 2.0, r.y + r.h / 2.0].map(|v| f64::from(v * self.ui.scale)))
    }

    /// The list that is open, over everything else.
    pub(crate) fn show_offers(&mut self, window: Area) {
        let Some(mut offers) = self.offers.take() else { return };
        self.ui.covered = true;
        let count = offers.commands.len();
        let (mut take, mut done) = (None, count == 0);
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Escape => done = true,
                Key::Enter => take = offers.commands.get(offers.chosen).copied(),
                Key::Down => offers.chosen = offers.chosen.wrapping_add(1).min(count.saturating_sub(1)),
                Key::Up => offers.chosen = offers.chosen.min(count).saturating_sub(1),
                _ => {}
            }
        }
        std::mem::take(&mut self.ui.input.text);
        let starts_group = |i: usize| i > 0 && offers.commands[i].group() != offers.commands[i - 1].group();
        let gaps = (0..count).filter(|i| starts_group(*i)).count();
        let h = (count as f32 * theme::ROW + gaps as f32 * GAP + 10.0).min(window.h - 12.0);
        let w = WIDE.min(window.w - 12.0);
        if w < 40.0 || h < 20.0 {
            return;
        }
        let [x, y] = offers.at;
        // Beside the pointer, so that a second click by accident does nothing.
        let x = if x + 2.0 + w > window.w - 6.0 { (x - 2.0 - w).max(6.0) } else { x + 2.0 };
        let area = Area::new(x, y.min(window.h - 6.0 - h).max(6.0), w, h);
        self.ui.panel(area);
        let lines: Vec<_> = {
            let doc = self.doc.as_ref();
            offers.commands.iter().map(|c| (*c, c.title(doc), self.keys_for(*c))).collect()
        };
        self.ui.scrolled("offers", area.inset(0.0, 5.0), |ui, at| {
            let mut y = at.y;
            for (i, (command, name, keys)) in lines.iter().enumerate() {
                if starts_group(i) {
                    ui.fill(Area::new(at.x + 12.0, y + (GAP - 1.0) / 2.0, at.w - 24.0, 1.0), 0.0, theme::PANEL_EDGE);
                    y += GAP;
                }
                let line = Area::new(at.x + 5.0, y, at.w - 10.0, theme::ROW);
                y += theme::ROW;
                let r = ui.sense(id(("offer", command.name())), line);
                if r.hovered || i == offers.chosen {
                    let back = if r.hovered { theme::PRESSED } else { theme::HOVER };
                    ui.fill(line, theme::SMALL_RADIUS, back);
                }
                if r.clicked {
                    take = Some(*command);
                }
                let mut inner = line.inset(7.0, 0.0);
                ui.icon(inner.cut_left(18.0), command.icon(), 15.0, theme::QUIET);
                inner.cut_left(8.0);
                let used = ui.text(inner, Side::Right, keys, text(theme::SMALL, theme::FAINT));
                inner.cut_right(used + 6.0);
                ui.text(inner, Side::Left, ecad_say::Word(name), text(theme::BODY, theme::TEXT));
            }
            y - at.y
        });
        if let Some(command) = take {
            return self.run(command);
        }
        if !done && (self.ui.input.pressed.is_none() || self.ui.hovers(area)) {
            self.offers = Some(offers);
        }
    }
}
