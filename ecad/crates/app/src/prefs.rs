//! Preferences: how the app looks and how much of the computer it may use. They are kept in a
//! small text file.

use ecad_say::{Say, Said, Word, say};
use crate::app::{App, Request};
use crate::catch::Catch;
use crate::colors::Paints;
use crate::facts::Unit;
use crate::film::Films;
use crate::input::Key;
use crate::origin::Origin;
use crate::own_keys::OwnKey;
use crate::recent::own_file;
use crate::theme::{self, Color, Shade};
use crate::ui::{Area, Side, id, text};
use ecad_compute::Choice;
use ecad_geom::{format_mm, parse_mm};
use ecad_route::Curves;
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Sizes of the interface to choose from, in percent.
const SIZES: [u32; 7] = [80, 90, 100, 110, 125, 150, 200];

#[derive(Clone, PartialEq, Debug)]
pub struct Prefs {
    /// The tool that one knows: its keys work here. Nobody was asked yet if there is none.
    pub origin: Option<Origin>,
    /// Those that somebody chose themselves.
    pub keys: Vec<OwnKey>,
    pub unit: Unit,
    /// Of the whole interface, in percent of what the system wants.
    pub size: u32,
    /// What work in the background may use.
    pub compute: Choice,
    /// How the pictures at the tools are shown. As the system wants it if there is none.
    pub films: Option<Films>,
    /// The colours of the window, and of the design in it.
    pub shade: Shade,
    /// Dark or light as the system is, and `shade` only if it doesn't say.
    pub as_system: bool,
    pub paints: Paints,
    /// What the pointer goes to.
    pub catch: Catch,
    /// The parts that a project uses are copied into its folder when it is saved.
    pub keep_parts: bool,
    /// Whether new parts of the collection on GitHub are looked for.
    pub new_parts: bool,
    /// How loud a running board is played, in percent.
    pub volume: u8,
    /// After so many minutes the autorouter stops, with the best that it has. `None` if it may take as long as it
    /// likes.
    pub route_minutes: Option<u32>,
    /// New tracks get round corners.
    pub curves: Option<Curves>,
    /// New versions of the app are looked for and fetched by itself.
    pub renew: bool,
    /// AI programs on this computer may ask to work on a design that is open.
    pub lets_ai_in: bool,
    /// Under which name one writes remarks. That of git if there is none.
    pub name: Option<String>,
    /// The language of the window, such as `de`. Nobody was asked yet if there is none.
    pub language: Option<String>,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            origin: None,
            keys: Vec::new(),
            unit: Unit::default(),
            size: 100,
            compute: Choice::default(),
            films: None,
            shade: Shade::default(),
            as_system: false,
            paints: Paints::default(),
            catch: Catch::default(),
            keep_parts: true,
            new_parts: true,
            volume: 80,
            route_minutes: None,
            curves: None,
            renew: true,
            lets_ai_in: false,
            name: None,
            language: None,
        }
    }
}

/// A graphics card.
#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub name: String,
    /// The processor does its work.
    pub software: bool,
    /// It draws this window.
    pub draws: bool,
}

impl Prefs {
    /// One setting on each line. What cannot be understood stays as it is by default.
    pub fn read(text: &str) -> Prefs {
        let mut p = Prefs::default();
        for (name, value) in text.lines().filter_map(|l| l.trim().split_once(' ')) {
            match name {
                "unit" => {
                    let unit = Unit::ALL.into_iter().find(|u| u.name() == value);
                    p.unit = unit.unwrap_or(p.unit);
                }
                "key" => p.keys.extend(OwnKey::read(value)),
                "keys" => p.origin = Origin::ALL.into_iter().find(|o| o.code() == value),
                "size" => p.size = value.parse().ok().filter(|s| SIZES.contains(s)).unwrap_or(100),
                "cores" => p.compute.cores = value.parse().ok(),
                "route_minutes" => p.route_minutes = value.parse().ok().filter(|m| *m > 0),
                "corners" => p.curves = Some(Curves { radius: parse_mm(value).filter(|&r| r > 0) }),
                "pictures" => p.films = Films::ALL.into_iter().find(|f| f.name() == value),
                "colors" => {
                    let shade = Shade::ALL.into_iter().find(|s| s.code() == value);
                    p.shade = shade.unwrap_or_default();
                }
                "colors_of" => p.as_system = value == "system",
                "catch" => p.catch = Catch::read(value),
                "design" => p.paints = Paints::read(value),
                "volume" => p.volume = value.parse().ok().filter(|v| *v <= 100).unwrap_or(p.volume),
                "parts" => p.keep_parts = value != "elsewhere",
                "ai" => p.lets_ai_in = value == "may ask",
                "name" => p.name = Some(value.trim().to_owned()).filter(|n| !n.is_empty()),
                "language" => p.language = Some(value.trim().to_owned()).filter(|n| !n.is_empty()),
                "collection" => p.new_parts = value != "off",
                "versions" => p.renew = value != "by hand",
                _ => {}
            }
        }
        p
    }

    pub fn write(&self) -> String {
        let cores = self.compute.cores.map_or("automatic".to_owned(), |n| n.to_string());
        let own: String = self.keys.iter().map(OwnKey::write).collect();
        let keys = own + &self.origin.map_or(String::new(), |o| format!("keys {}\n", o.code()));
        let films = self.films.map_or(String::new(), |f| format!("pictures {}\n", f.name().english()));
        let of = if self.as_system { "colors_of system\n" } else { "" };
        let catch = self.catch.write();
        let colors = format!("colors {}\n{of}{catch}{}", self.shade.code(), self.paints.write());
        let (unit, size) = (self.unit.name(), self.size);
        let parts = if self.keep_parts { "" } else { "parts elsewhere\n" };
        let collection = if self.new_parts { "" } else { "collection off\n" };
        let volume = self.volume;
        let renew = if self.renew { "" } else { "versions by hand\n" };
        let ai = if self.lets_ai_in { "ai may ask\n" } else { "" };
        let name = self.name.as_ref().map_or(String::new(), |n| format!("name {n}\n"));
        let language = self.language.as_ref().map_or(String::new(), |l| format!("language {l}\n"));
        let minutes = self.route_minutes.map_or(String::new(), |m| format!("route_minutes {m}\n"));
        let corners = self.curves.map_or(String::new(), |c| {
            format!("corners {}\n", c.radius.map_or("round".to_owned(), format_mm))
        });
        format!("{keys}unit {unit}\nsize {size}\ncores {cores}\nvolume {volume}\n{minutes}{corners}{films}{parts}{collection}{renew}{ai}{name}{language}{colors}")
    }
}

fn file() -> Option<PathBuf> {
    own_file("preferences", "XDG_CONFIG_HOME", ".config")
}

pub fn load() -> Prefs {
    let text = file().and_then(|f| std::fs::read_to_string(f).ok());
    text.map_or(Prefs::default(), |t| Prefs::read(&t))
}

/// Without a file they last until the app is closed.
pub fn save(prefs: &Prefs) {
    let Some(file) = file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = ecad_save::write(file, prefs.write());
}

impl App {
    pub(crate) fn open_prefs(&mut self) {
        self.palette = None;
        self.prefs_open = true;
        if self.cards.is_none() {
            self.requests.push(Request::FindCards);
        }
    }

    pub(crate) fn show_prefs(&mut self, window: Area) {
        if !self.prefs_open {
            return;
        }
        if self.shows_languages() {
            return self.show_languages(window);
        }
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let mut close = std::mem::take(&mut self.ui.input.keys)
            .into_iter()
            .any(|k| matches!(k, Key::Escape | Key::Enter));
        let mut new = self.prefs.clone();
        let cards = self.cards.clone();
        let rows = cards.as_ref().map_or(1, |c| c.len().max(1)) as f32;
        // In a low window what is between the title and the button scrolls.
        const AROUND: f32 = 126.0;
        let renews = self.renewal.is_some();
        let inside = 518.0 + rows * 24.0 + if renews { 64.0 } else { 0.0 };
        let (w, h) = (520.0f32.min(window.w - 24.0), (AROUND + inside).min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        // A click next to the page closes it too.
        let around = self.ui.sense(id("around the preferences"), window);
        close |= around.clicked && !self.ui.hovers(area);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let title = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(24.0), Side::Left, say!("Preferences"), title);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(20.0);
        let view = Area { w: rest.w + 14.0, ..rest };
        self.ui.scrolled("preferences", view, |_, at| {
            rest = Area { y: at.y, h: inside, ..rest };
            inside
        });
        let shown = Area { x: view.x - 14.0, w: view.w + 14.0, ..view };
        self.ui.begin_list("preferences", shown, rest.y);
        let head = text(theme::SMALL, theme::QUIET).medium();
        let body = text(theme::BODY, theme::TEXT);
        let small = text(theme::SMALL, theme::QUIET);

        let mut row = rest.cut_top(32.0);
        let label = Said::name(format!("{}…", self.language_name()));
        let languages = self.ui.side_button("choose a language", row.cut_right(168.0), label);
        self.ui.text(row, Side::Left, say!("Language"), body);
        rest.cut_top(8.0);
        let mut row = rest.cut_top(32.0);
        let names = Unit::ALL.map(|u| (Word(u.name()), u));
        if let Some(unit) = self.one_of("units", row.cut_right(168.0), &names, new.unit) {
            new.unit = unit;
        }
        self.ui.text(row, Side::Left, say!("Units"), body);
        rest.cut_top(8.0);
        let mut row = rest.cut_top(32.0);
        let at = SIZES.iter().position(|s| *s == new.size).unwrap_or(2);
        let label = format!("{} %", new.size);
        if let Some(i) = self.stepper("size", row.cut_right(168.0), &label, at, 0..SIZES.len()) {
            new.size = SIZES[i];
        }
        self.ui.text(row, Side::Left, say!("Size of the interface"), body);
        rest.cut_top(8.0);
        let mut row = rest.cut_top(32.0);
        let names = Films::ALL.map(|f| (f.name().to_owned(), f));
        if let Some(films) = self.one_of("pictures", row.cut_right(200.0), &names, self.films()) {
            new.films = Some(films);
        }
        self.ui.text(row, Side::Left, say!("Pictures at the tools"), body);
        rest.cut_top(8.0);
        let mut row = rest.cut_top(32.0);
        let label = Said::known(self.shade().name()).then(Said::same("…"), "");
        let colors = self.ui.side_button("choose colours", row.cut_right(168.0), &label);
        self.ui.text(row, Side::Left, say!("Colours"), body);

        rest.cut_top(16.0);
        let mut row = rest.cut_top(20.0);
        let own = self.ui.button("own keys", row.cut_right(130.0), say!("Choose your own…"), false);
        self.ui.text(row, Side::Left, say!("Keys as in"), head);
        rest.cut_top(6.0);
        let names = Origin::ALL.map(|o| (o.name().to_owned(), o));
        let now = new.origin.unwrap_or(Origin::Here);
        if let Some(origin) = self.one_of("keys as in", rest.cut_top(32.0), &names, now) {
            new.origin = Some(origin);
        }

        rest.cut_top(16.0);
        self.ui.text(rest.cut_top(20.0), Side::Left, say!("Projects"), head);
        rest.cut_top(4.0);
        let label = say!("Keep the parts in the project, so that it opens on any computer");
        if self.ui.check("keep parts", rest.cut_top(28.0), label, new.keep_parts) {
            new.keep_parts = !new.keep_parts;
        }
        let label = say!("Find new parts in the public collection by itself");
        if self.ui.check("new parts", rest.cut_top(28.0), label, new.new_parts) {
            new.new_parts = !new.new_parts;
        }

        rest.cut_top(20.0);
        self.ui.text(rest.cut_top(20.0), Side::Left, say!("Work in the background"), head);
        rest.cut_top(6.0);
        let all = ecad_compute::cores();
        let mut row = rest.cut_top(32.0);
        let used = new.compute.cores_here();
        let label = say!("{used} of {all}");
        if let Some(n) = self.stepper("cores", row.cut_right(168.0), &label, used, 1..all + 1) {
            new.compute.cores = NonZeroUsize::new(n);
        }
        self.ui.text(row, Side::Left, say!("Processor cores"), body);
        rest.cut_top(4.0);
        let automatic = new.compute.cores.is_none();
        let label = say!("Automatic: all but one, so that the window stays quick");
        if self.ui.check("automatic cores", rest.cut_top(28.0), label, automatic) {
            new.compute.cores = if automatic { NonZeroUsize::new(used) } else { None };
        }

        rest.cut_top(16.0);
        self.ui.text(rest.cut_top(20.0), Side::Left, say!("Graphics cards"), head);
        rest.cut_top(4.0);
        match cards.as_deref() {
            None => drop(self.ui.text(rest.cut_top(24.0), Side::Left, say!("Looking for them…"), small)),
            Some([]) => drop(self.ui.text(rest.cut_top(24.0), Side::Left, say!("None found"), small)),
            Some(cards) => {
                for card in cards {
                    let mut row = rest.cut_top(24.0);
                    let note = match (card.draws, card.software) {
                        (true, true) => say!("draws the window, without a real card"),
                        (true, false) => say!("draws the window"),
                        (false, true) => say!("not a real card"),
                        (false, false) => Said::default(),
                    };
                    let room = self.ui.width(&note, small) + 12.0;
                    self.ui.text(row.cut_right(room), Side::Right, note, small);
                    self.ui.text(row, Side::Left, &card.name, body);
                }
            }
        }

        if renews {
            rest.cut_top(16.0);
            self.ui.text(rest.cut_top(20.0), Side::Left, say!("New versions"), head);
            let label = say!("Get them automatically. You decide when to restart");
            if self.ui.check("renew", rest.cut_top(28.0), label, new.renew) {
                new.renew = !new.renew;
            }
        }

        self.ui.end_list();
        close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0));
        if new != self.prefs {
            self.set_prefs(new);
            self.requests.push(Request::Prefs);
        }
        self.prefs_open = !close;
        if colors {
            self.open_colors();
        }
        if languages {
            self.open_languages();
        }
        if own {
            self.open_keys();
        }
    }

    /// Words next to each other, one of which is chosen.
    pub(crate) fn one_of<T: Copy + PartialEq>(
        &mut self,
        name: &str,
        area: Area,
        choices: &[(impl Say, T)],
        now: T,
    ) -> Option<T> {
        self.ui.one_of(name, area, choices, now)
    }

    /// A number with a button on each side. Gives the new place in `range`.
    fn stepper(
        &mut self,
        name: &str,
        area: Area,
        label: impl Say,
        at: usize,
        range: std::ops::Range<usize>,
    ) -> Option<usize> {
        self.ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, theme::PANEL_EDGE);
        let mut row = area.inset(3.0, 3.0);
        let less = self.ui.button(&format!("{name} less"), row.cut_left(32.0), "−", false);
        let more = self.ui.button(&format!("{name} more"), row.cut_right(32.0), "+", false);
        self.ui.text(row, Side::Center, label, text(theme::BODY, theme::TEXT));
        let new = if less { at.checked_sub(1)? } else { at + more as usize };
        (new != at && range.contains(&new)).then_some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_can_be_read() {
        let compute = Choice { cores: NonZeroUsize::new(3) };
        for p in [
            Prefs::default(),
            Prefs {
                origin: Some(Origin::EasyEda),
                keys: vec![crate::own_keys::OwnKey::new("G B", crate::own_keys::Press::Run(crate::app::Command::Flip))],
                unit: Unit::Inch,
                size: 125,
                compute,
                films: Some(Films::Still),
                shade: Shade::Light,
                as_system: true,
                catch: Catch { step: Some(250_000), to_things: false, ..Catch::default() },
                paints: Paints::File("/a b/c d.json".into()),
                keep_parts: true,
                new_parts: true,
                volume: 0,
                route_minutes: Some(5),
                curves: Some(Curves { radius: Some(1_250_000) }),
                renew: false,
                lets_ai_in: true,
                name: Some("Ann Example".into()),
                language: Some("zh-Hans".into()),
            },
            Prefs {
                shade: Shade::Strong,
                as_system: true,
                catch: Catch { step: Some(250_000), to_things: false, ..Catch::default() },
                paints: Paints::KiCad,
                keep_parts: false,
                new_parts: false,
                curves: Some(Curves::default()),
                ..Prefs::default()
            },
        ] {
            assert_eq!(Prefs::read(&p.write()), p);
        }
        // From another version of the app, or changed by hand.
        let odd = Prefs::read("unit furlong\nsize 7\nkeys quill\ncores 0\nnonsense\ntheme light\n");
        assert_eq!(odd, Prefs::default());
    }
}
