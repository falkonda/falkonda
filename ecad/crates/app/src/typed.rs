//! Fields of the small windows that show what will come, such as those for logos, arrays and coils.

use crate::app::App;
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_say::Said;
use std::hash::Hash;

/// A field to type in. Says whether somebody wants to type there. `hint` stands there while it is empty.
pub(crate) fn field<F: Copy + PartialEq + Hash>(ui: &mut Ui, area: Area, name: &str, typing: &mut Option<(F, Line)>, which: F, now: &str, hint: Said) -> bool {
    let r = ui.sense(id(name), area);
    let is_now = typing.as_ref().is_some_and(|t| t.0 == which);
    let edge = if is_now { ui.light } else { theme::CONTROL };
    ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, edge);
    let (inner, style) = (area.inset(10.0, 0.0), text(theme::BODY, theme::TEXT));
    if let Some((_, line)) = typing.as_mut().filter(|_| is_now) {
        ui.typed(id((name, "typed")), inner, line, 20.0, style);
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

/// The number at the beginning of what was typed, whatever unit follows it.
pub(crate) fn number(line: &Line) -> Option<f64> {
    let words = line.text().trim().replace(',', ".");
    let end = words.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(words.len());
    words[..end].parse().ok()
}

/// Where a slider stands for a value, if equal steps make it larger by equal parts.
pub(crate) fn by_parts(value: f64, [least, most]: [f64; 2]) -> f32 {
    ((value / least).ln() / (most / least).ln()) as f32
}

pub(crate) fn from_parts(at: f32, [least, most]: [f64; 2]) -> f64 {
    least * (f64::from(at) * (most / least).ln()).exp()
}

/// A small window with fields.
pub(crate) trait Typing {
    type Field;

    fn typing(&mut self) -> &mut Option<(Self::Field, Line)>;

    /// Takes over what is typed so far.
    fn hear(&mut self);

    fn settle(&mut self) {
        self.hear();
        *self.typing() = None;
    }
}

impl App {
    /// Darkens the window behind a small one, and gives that all keys. Says whether it was told to go ahead, and to close.
    pub(crate) fn hears_keys(&mut self, window: Area, page: &mut impl Typing) -> [bool; 2] {
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let typed = std::mem::take(&mut self.ui.input.text);
        if let Some((_, line)) = page.typing().as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
            page.hear();
        }
        let (mut goes, mut closes) = (false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match (key, page.typing().is_some()) {
                (Key::Escape | Key::Tab, true) => page.settle(),
                (Key::Escape, false) => closes = true,
                (Key::Enter, false) if self.ui.focus().is_some() => self.ui.press_focus(),
                (Key::Enter, _) => {
                    page.settle();
                    goes = true;
                }
                (Key::Tab, false) => self.ui.focus_next(mods.shift),
                (key, true) => {
                    if let Some((_, line)) = page.typing() {
                        line.key(key, mods);
                    }
                    page.hear();
                }
                _ => {}
            }
        }
        [goes, closes]
    }
}
