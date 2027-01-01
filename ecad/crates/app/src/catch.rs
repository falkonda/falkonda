//! What the pointer catches: the points of the grid, how far apart they are, and pads, ends and middles near it.
//! Alt leaves all of that off for a moment. Here it is said on the screen, and can be switched for good.

use ecad_say::{Said, say};
use crate::app::App;
use crate::facts::Unit;
use crate::input::Key;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, text};
use ecad_geom::{Nm, format_mm, parse_mm};

/// Steps to choose from, in millimetres and in thousandths of an inch.
const STEPS_MM: [Nm; 6] = [50_000, 100_000, 250_000, 500_000, 1_000_000, 2_540_000];
const STEPS_IN: [Nm; 6] = [25_400, 127_000, 254_000, 635_000, 1_270_000, 2_540_000];
/// How many times the grid is drawn wider until its dots don't run together.
const WIDER: [f64; 3] = [2.0, 5.0, 10.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Catch {
    /// How far apart the points of the grid are on a board. As the view needs it if there is none.
    pub step: Option<Nm>,
    pub to_grid: bool,
    pub to_things: bool,
    /// Parts make way for one that is put down.
    pub pushes: bool,
    /// Nothing is put down on a sheet where it would join two nets.
    pub apart: bool,
}

impl Default for Catch {
    fn default() -> Catch {
        Catch { step: None, to_grid: true, to_things: true, pushes: false, apart: false }
    }
}

impl Catch {
    /// As a line of the preferences.
    pub(crate) fn write(&self) -> String {
        if *self == Catch::default() {
            return String::new();
        }
        let step = self.step.map_or("automatic".to_owned(), format_mm);
        let word = |on: bool| if on { "on" } else { "off" };
        let pushes = if self.pushes { " push" } else { "" };
        let apart = if self.apart { " apart" } else { "" };
        format!("catch {step} {} {}{pushes}{apart}\n", word(self.to_grid), word(self.to_things))
    }

    pub(crate) fn read(line: &str) -> Catch {
        let mut words = line.split(' ');
        let step = words.next().and_then(parse_mm).filter(|s| *s >= 1_000);
        let mut on = || words.next() != Some("off");
        let (to_grid, to_things) = (on(), on());
        let more: Vec<&str> = words.collect();
        Catch { step, to_grid, to_things, pushes: more.contains(&"push"), apart: more.contains(&"apart") }
    }
}

/// How far apart the points are drawn, at least `least` nanometres.
pub(crate) fn drawn(step: Nm, least: f64) -> f64 {
    let mut out = f64::from(step.max(1));
    let first = out;
    let mut ten = 1.0;
    while out < least {
        let next = WIDER.iter().map(|w| first * ten * w).find(|s| *s >= least);
        ten *= 10.0;
        out = next.unwrap_or(first * ten);
    }
    out
}

impl App {
    /// Whether the pointer goes to the grid now.
    pub(crate) fn catches_grid(&self) -> bool {
        self.prefs.catch.to_grid && !self.ui.input.mods.alt
    }

    /// Whether it goes to pads, ends and middles now.
    pub(crate) fn catches_things(&self) -> bool {
        self.prefs.catch.to_things && !self.ui.input.mods.alt
    }

    /// Whether one chooses it at the moment.
    pub fn is_catching(&self) -> bool {
        self.catching
    }

    pub(crate) fn choose_catch(&mut self) {
        self.palette = None;
        self.catching = !self.catching;
    }

    /// Above the words at the foot of the window that say how wide the grid is.
    pub(crate) fn show_catch(&mut self, window: Area) {
        if !self.catching {
            return;
        }
        let is_page = self.on_schematic();
        let (w, h) = (336.0f32.min(window.w - 16.0), if is_page { 186.0 } else { 240.0 });
        let area = Area::new((window.w - w - 8.0).max(8.0), (window.h - 34.0 - h).max(8.0), w, h);
        let around = self.ui.sense(crate::ui::id("around the grid"), window);
        let mut close = around.clicked && !self.ui.hovers(area);
        self.ui.input.keys.retain(|k| {
            let is_escape = matches!(k, Key::Escape);
            close |= is_escape;
            !is_escape
        });
        self.ui.panel(area);
        let mut new = self.prefs.catch;
        let mut rest = area.inset(16.0, 14.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        self.ui.text(rest.cut_top(20.0), Side::Left, say!("Snap and grid"), body.semibold());
        rest.cut_top(8.0);
        if is_page {
            let words = say!("Symbols and wires stay on a grid of 1.27 mm, as they meet nowhere else.");
            self.ui.paragraph(rest.cut_top(34.0), words, 17.0, quiet);
        } else {
            if self.ui.check("catch the grid", rest.cut_top(26.0), say!("Points of the grid"), new.to_grid) {
                new.to_grid = !new.to_grid;
            }
            rest.cut_top(6.0);
            let is_mm = self.prefs.unit == Unit::Millimetre;
            let steps = if is_mm { STEPS_MM } else { STEPS_IN };
            let name = |s: Nm| if is_mm { format_mm(s) } else { format!("{:.0}", f64::from(s) / 25_400.0) };
            let mut choices = vec![(say!("Auto"), None)];
            choices.extend(steps.map(|s| (Said::measure(name(s)), Some(s))));
            if let Some(step) = self.one_of("grid step", rest.cut_top(30.0), &choices, new.step) {
                new.step = step;
            }
            let words = if is_mm { say!("How far apart, in mm. Auto goes with the zoom.") } else { say!("How far apart, in thousandths of an inch. Auto goes with the zoom.") };
            self.ui.text(rest.cut_top(24.0), Side::Left, &words, quiet);
            rest.cut_top(4.0);
        }
        let label = if is_page { say!("Pins, and ends of wires") } else { say!("Pads, and ends and middles of lines") };
        if self.ui.check("catch things", rest.cut_top(26.0), label, new.to_things) {
            new.to_things = !new.to_things;
        }
        rest.cut_top(6.0);
        let words = say!("Hold Alt to leave both off for a moment.");
        self.ui.text(rest.cut_top(20.0), Side::Left, words, text(theme::SMALL, Color::from(theme::QUIET)));
        rest.cut_top(10.0);
        if is_page {
            if self.ui.check("keep nets apart", rest.cut_top(26.0), say!("Moving never joins two nets"), new.apart) {
                new.apart = !new.apart;
            }
        } else {
            if self.ui.check("push parts", rest.cut_top(26.0), say!("Parts make way for one that is put down"), new.pushes) {
                new.pushes = !new.pushes;
            }
        }
        if new != self.prefs.catch {
            self.set_catch(new);
        }
        self.catching = !close;
    }

    pub(crate) fn set_catch(&mut self, new: Catch) {
        self.prefs.catch = new;
        self.requests.push(crate::app::Request::Prefs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_it_writes() {
        for catch in [
            Catch::default(),
            Catch { step: Some(250_000), ..Catch::default() },
            Catch { to_grid: false, ..Catch::default() },
            Catch { pushes: true, ..Catch::default() },
            Catch { apart: true, ..Catch::default() },
            Catch { pushes: true, apart: true, ..Catch::default() },
            Catch { step: Some(1_270_000), to_things: false, ..Catch::default() },
        ] {
            let line = catch.write();
            let read = line.trim().strip_prefix("catch ").map_or(Catch::default(), Catch::read);
            assert_eq!(read, catch, "{line}");
        }
    }

    #[test]
    fn the_dots_stand_on_the_points_and_far_enough_apart() {
        for least in [1.0, 40_000.0, 260_000.0, 3e6, 7e7] {
            let step = drawn(250_000, least);
            assert!(step >= least && step % 250_000.0 == 0.0, "{step}");
            assert!(step == 250_000.0 || step <= least * 2.5, "{step} for {least}");
        }
    }
}
