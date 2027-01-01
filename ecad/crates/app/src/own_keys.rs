//! Keys that somebody chose: for any command and for scripts of their own, also several one after the other, and
//! the further buttons of a mouse. They come on top of those of the app or of the program that one knows.
//!
//! What a key did before, it no longer does where both could be meant. Nothing else changes.

use ecad_say::{Said, say, word};
use crate::app::{App, Command, Request};
use crate::input::Key;
use crate::line::Line;
use crate::origin::{Origin, Stroke, Word, strokes, written};
use crate::theme::{self, Color};
use crate::tools::{Group, Scope};
use crate::ui::{Area, Side, id, text};
use std::path::{Path, PathBuf};

const TITLE: &str = word!("Keyboard shortcuts");
const ROW: f32 = 30.0;
/// More of them nobody remembers.
const MOST: usize = 3;

/// What a key does.
#[derive(Clone, PartialEq, Debug)]
pub enum Press {
    Run(Command),
    Script(PathBuf),
}

#[derive(Clone, PartialEq, Debug)]
pub struct OwnKey {
    /// As they are written for people: `Ctrl Shift R`, or `P W` for one after the other.
    pub keys: &'static str,
    pub does: Press,
}

impl OwnKey {
    pub fn new(keys: &str, does: Press) -> OwnKey {
        // Keys are shown all over the app as words that last. There are only a handful of own ones.
        OwnKey { keys: Box::leak(keys.to_owned().into_boxed_str()), does }
    }

    /// `R = Route`, or `F4 = script /home/me/names.kern`.
    pub(crate) fn read(line: &str) -> Option<OwnKey> {
        let (keys, does) = line.split_once(" = ")?;
        // What nobody can press is of no use.
        let keys = written(&strokes(keys));
        if keys.is_empty() {
            return None;
        }
        let does = match does.strip_prefix("script ") {
            Some(file) => Press::Script(PathBuf::from(file)),
            None => Press::Run(*Command::ALL.iter().find(|c| format!("{c:?}") == does)?),
        };
        Some(OwnKey::new(&keys, does))
    }

    pub(crate) fn write(&self) -> String {
        match &self.does {
            Press::Run(c) => format!("key {} = {c:?}\n", self.keys),
            Press::Script(file) => format!("key {} = script {}\n", self.keys, file.display()),
        }
    }
}

impl Press {
    pub(crate) fn name(&self) -> String {
        match self {
            Press::Run(c) => c.name().to_owned(),
            Press::Script(file) => stem(file),
        }
    }

    fn scope(&self) -> Scope {
        match self {
            Press::Run(c) => c.scope(),
            Press::Script(_) => Scope::Any,
        }
    }

    /// Whether there is a place where both work.
    pub(crate) fn meets(&self, scope: Scope) -> bool {
        self.scope() == scope || self.scope() == Scope::Any || scope == Scope::Any
    }
}

fn stem(file: &Path) -> String {
    file.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// The page is open.
#[derive(Default)]
pub(crate) struct Keying {
    query: Line,
    /// New keys for this, and those pressed so far.
    new: Option<(Press, Vec<Stroke>)>,
    /// A file was asked for, and its script gets the next keys.
    awaits_script: bool,
}

impl Keying {
    pub(crate) fn line(&mut self) -> Option<&mut Line> {
        self.new.is_none().then_some(&mut self.query)
    }
}

impl App {
    pub(crate) fn open_keys(&mut self) {
        (self.palette, self.prefs_open) = (None, false);
        self.keying = Some(Keying::default());
    }

    /// Whether the next press is one that somebody chooses.
    pub(crate) fn chooses_key(&self) -> bool {
        self.keying.as_ref().is_some_and(|k| k.new.is_some())
    }

    /// A key or a button of the mouse, pressed to be chosen.
    pub(crate) fn choose_key(&mut self, key: Key) {
        let stroke = Stroke::new(key, self.ui.input.mods);
        let Some((_, all)) = self.keying.as_mut().and_then(|k| k.new.as_mut()) else { return };
        let is_plain = !self.ui.input.mods.command && !self.ui.input.mods.alt;
        match key {
            Key::Escape => self.keying.as_mut().unwrap().new = None,
            Key::Enter if is_plain && !all.is_empty() => self.take_keys(),
            // They lead through every page, and nobody could close one any more.
            Key::Enter | Key::Tab | Key::F6 if is_plain => {}
            _ if all.len() < MOST => all.push(stroke),
            _ => *all = vec![stroke],
        }
    }

    fn take_keys(&mut self) {
        let Some((does, all)) = self.keying.as_mut().and_then(|k| k.new.take()) else { return };
        self.set_key(&written(&all), does);
    }

    /// These keys do this from now on. It has only one set of own keys.
    pub fn set_key(&mut self, keys: &str, does: Press) {
        let new = strokes(keys);
        let clashes = |o: &OwnKey| {
            let old = strokes(o.keys);
            (old.starts_with(&new) || new.starts_with(&old)) && o.does.meets(does.scope())
        };
        self.prefs.keys.retain(|o| o.does != does && !clashes(o));
        if !new.is_empty() {
            self.prefs.keys.push(OwnKey::new(&written(&new), does));
        }
        self.requests.push(Request::Prefs);
    }

    /// What stops working if these keys are for something else now.
    fn loses(&self, new: &[Stroke], does: &Press) -> Vec<String> {
        let clash = |keys: &str| {
            let old = strokes(keys);
            !old.is_empty() && (old.starts_with(new) || new.starts_with(&old))
        };
        let own = self.prefs.keys.iter().filter(|o| o.does != *does && clash(o.keys) && o.does.meets(does.scope()));
        let mut all: Vec<String> = own.map(|o| o.does.name()).collect();
        for &c in Command::ALL {
            let here = self.listed_keys(c);
            if Press::Run(c) != *does && clash(here) && does.meets(c.scope()) {
                all.push(c.name().to_owned());
            }
        }
        all.dedup();
        all
    }

    /// A script that was asked for on the page. False if none was.
    pub(crate) fn takes_script_for_key(&mut self, file: &Path) -> bool {
        let Some(page) = self.keying.as_mut().filter(|k| k.awaits_script) else { return false };
        page.awaits_script = false;
        if file.as_os_str().is_empty() {
            return true;
        }
        let file = std::path::absolute(file).unwrap_or_else(|_| file.to_owned());
        page.new = Some((Press::Script(file), Vec::new()));
        true
    }

    /// Runs a script by its key.
    pub(crate) fn press_script(&mut self, file: &Path) {
        if !file.is_file() {
            return self.tell(say!("The script {} is no longer there", file.display()), true);
        }
        self.open_script(file);
        self.run_script();
    }

    pub(crate) fn show_keys(&mut self, window: Area) {
        let Some(mut page) = self.keying.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut close, mut origin) = (false, None);
        let typed = std::mem::take(&mut self.ui.input.text);
        let pressed = std::mem::take(&mut self.ui.input.keys);
        if page.new.is_none() {
            page.query.insert(&typed);
            for key in pressed {
                match key {
                    Key::Escape if !page.query.text().is_empty() => page.query = Line::default(),
                    Key::Escape => close = true,
                    key => _ = page.query.key(key, self.ui.input.mods),
                }
            }
        }
        let (w, h) = (620.0f32.min(window.w - 24.0), 640.0f32.min(window.h - 24.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        self.ui.text(rest.cut_top(26.0), Side::Left, Said::known(TITLE), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(8.0);
        let names = Origin::ALL.map(|o| (o.name().to_owned(), o));
        if let Some(o) = self.one_of("shortcuts as in", rest.cut_top(32.0), &names, self.origin()) {
            origin = Some(o);
        }
        rest.cut_top(8.0);
        let field = rest.cut_top(32.0);
        self.ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, self.ui.light);
        let inner = field.inset(10.0, 0.0);
        if page.query.text().is_empty() {
            self.ui.text(inner, Side::Left, say!("Find a tool by its name"), text(theme::BODY, theme::FAINT));
        }
        self.ui.typed(id("shortcut query"), inner, &mut page.query, 20.0, body);
        rest.cut_top(10.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(10.0);
        let says = rest.cut_bottom(40.0);
        rest.cut_bottom(8.0);

        // The words of the foot: what one chooses at the moment, or how it goes.
        let (mut take, mut cancel) = (false, false);
        if let Some((does, all)) = &page.new {
            let words = match (all.is_empty(), self.loses(all, does)) {
                (true, _) => say!("Press the keys for {}, up to three one after the other, or a side button of the mouse. Esc leaves it as it is.", does.name()),
                (_, lost) if lost.is_empty() => say!("{} is free. Press more keys, or Enter to take it.", written(all)),
                (_, lost) => say!("{} will no longer do this: {}. Enter takes it anyway.", written(all), lost.join(", ")),
            };
            self.ui.paragraph(says, &words, 18.0, body);
            if !all.is_empty() {
                take = self.ui.main_button(say!("Use these keys"), foot.cut_right(130.0));
                foot.cut_right(8.0);
            }
            cancel = self.ui.side_button("cancel keys", foot.cut_right(90.0), say!("Cancel"));
        } else {
            let words = say!("Click on the keys of a tool to choose others. Those of a tool that you change work beside the usual ones, as long as nothing else needs them.");
            self.ui.paragraph(says, words, 18.0, quiet);
            close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0));
            if self.ui.side_button("key for a script", foot.cut_left(150.0), say!("Key for a script…")) {
                page.awaits_script = true;
                let folder = self.script_folder();
                self.requests.push(Request::ChooseScript(folder));
            }
        }

        let query = page.query.text().to_lowercase();
        let fits = |c: Command| {
            let has = |w: &str| w.to_lowercase().contains(&query);
            query.is_empty() || has(c.name()) || Word::all().any(|w| w.command == c && has(w.word))
        };
        let own = self.prefs.keys.clone();
        let of = |does: &Press| own.iter().find(|o| o.does == *does).map(|o| o.keys);
        // A head, or a line: what it is, its keys, and whether somebody chose them.
        let mut rows: Vec<(Said, Option<(Press, &'static str, bool)>)> = Vec::new();
        let scripts: Vec<&OwnKey> = own.iter().filter(|o| matches!(o.does, Press::Script(_)) && o.does.name().to_lowercase().contains(&query)).collect();
        if !scripts.is_empty() {
            rows.push((say!("Your scripts"), None));
            rows.extend(scripts.iter().map(|o| (o.does.name().into(), Some((o.does.clone(), o.keys, true)))));
        }
        for group in Group::OF_TOOLS.into_iter().chain(Group::OF_FILES) {
            let all: Vec<Command> = group.commands().filter(|c| fits(*c)).collect();
            if !all.is_empty() {
                rows.push((Said::known(group.name()), None));
            }
            for c in all {
                let does = Press::Run(c);
                let keys = of(&does);
                let name = match c.scope() {
                    Scope::Any => Said::known(c.name()),
                    Scope::Page => say!("{}  (schematic)", Said::known(c.name())),
                    Scope::Board => say!("{}  (board)", Said::known(c.name())),
                };
                rows.push((name, Some((does, keys.unwrap_or_else(|| self.listed_keys(c)), keys.is_some()))));
            }
        }
        let (mut begin, mut forget) = (None, None);
        let now = page.new.as_ref();
        self.ui.scrolled("shortcuts", rest, |ui, at| {
            if rows.is_empty() {
                ui.text(Area { h: ROW, ..at }, Side::Left, say!("No tool has this name"), quiet);
            }
            for (i, (name, line)) in rows.iter().enumerate() {
                let mut row = Area::new(at.x, at.y + i as f32 * ROW, at.w - 12.0, ROW);
                // There are many more than can be seen.
                if row.bottom() < rest.y || row.y > rest.bottom() {
                    continue;
                }
                let Some((does, keys, is_own)) = line else {
                    ui.text(row, Side::Left, name, text(theme::SMALL, theme::QUIET).semibold());
                    continue;
                };
                let place = row.cut_right(30.0);
                if *is_own && ui.icon_button(&format!("forget keys of {}", does.name()), place.inset(3.0, 3.0), crate::icons::Icon::Close, false) {
                    forget = Some(does.clone());
                }
                let chip = row.cut_right(150.0).inset(0.0, 2.0);
                let is_now = now.filter(|(d, _)| d == does);
                let label = match is_now {
                    Some((_, all)) if all.is_empty() => say!("Press keys…"),
                    Some((_, all)) => written(all).into(),
                    None if keys.is_empty() => say!("Add"),
                    None => (*keys).to_owned().into(),
                };
                let edge = if is_now.is_some() || *is_own { ui.light } else { theme::CONTROL };
                ui.frame(chip, theme::SMALL_RADIUS, theme::FIELD, edge);
                if ui.button(&format!("keys of {}", does.name()), chip, &label, is_now.is_some()) {
                    begin = Some(does.clone());
                }
                if let Press::Run(c) = does {
                    ui.icon(row.cut_left(26.0), c.icon(), 15.0, theme::QUIET);
                }
                ui.text(row, Side::Left, name, body);
            }
            rows.len() as f32 * ROW
        });
        if cancel {
            page.new = None;
        }
        if let Some(does) = begin {
            page.new = Some((does, Vec::new()));
        }
        self.keying = Some(page);
        if take {
            self.take_keys();
        }
        if let Some(does) = forget {
            self.prefs.keys.retain(|o| o.does != does);
            self.requests.push(Request::Prefs);
        }
        if let Some(o) = origin {
            self.prefs.origin = Some(o);
            self.requests.push(Request::Prefs);
        }
        if close {
            self.keying = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_kept_as_they_are_written() {
        let all = [
            OwnKey::new("Ctrl Shift R", Press::Run(Command::Route)),
            OwnKey::new("P W", Press::Run(Command::Track)),
            OwnKey::new("Alt Page Down", Press::Run(Command::OnBack)),
            OwnKey::new("Mouse 4", Press::Run(Command::SheetAbove)),
            OwnKey::new("F4", Press::Script(PathBuf::from("/home/me/my names = good.kern"))),
        ];
        for one in all {
            let line = one.write();
            assert_eq!(OwnKey::read(line.trim_end().strip_prefix("key ").unwrap()), Some(one));
        }
        assert_eq!(OwnKey::read("Ctrl = Route"), None);
        assert_eq!(OwnKey::read("W = Nothing"), None);
    }
}
