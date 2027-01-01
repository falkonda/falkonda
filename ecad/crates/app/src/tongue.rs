//! The languages of the window: which there are, which one is chosen, and how somebody tells a wrong word.

use ecad_say::{Language, Said, say};
use crate::app::{App, Request};
use crate::input::{Button, Key};
use crate::prefs::Prefs;
use crate::recent::own_file;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Written, id, text};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

/// What comes with the app. Each is a text file that anybody can mend.
pub(crate) const SHIPPED: [(&str, &str); 2] =
    [("de", include_str!("../../../languages/de.txt")), ("zh-Hans", include_str!("../../../languages/zh-Hans.txt"))];
const REPORTS: &str = "https://github.com/falkonda/falkonda/issues/new";
const ROW: f32 = 44.0;
/// A language with less than this is not offered at the start, in percent.
const WHOLE: usize = 95;

/// One that can be chosen.
#[derive(Clone)]
pub(crate) struct Tongue {
    language: Arc<Language>,
    /// In percent.
    done: usize,
    /// The file of somebody who works on it, and when it was written.
    own: Option<(PathBuf, SystemTime)>,
}

impl Tongue {
    fn read(id: &str, file: &str) -> Tongue {
        let language = Language::read(id, file).0;
        let (known, missing) = (language.size().0, file.lines().filter(|l| l.trim() == "?").count());
        Tongue { language: Arc::new(language), done: known * 100 / (known + missing).max(1), own: None }
    }

    /// What is said about it below its name.
    fn note(&self) -> Said {
        let made = if self.language.is_by_machine() { say!("Translated by a machine") } else { say!("Read by people who speak it") };
        let done = if self.done < 100 { say!("{} % done, the rest is English", self.done) } else { Said::default() };
        let own = if self.own.is_some() { say!("From your own file") } else { Said::default() };
        Said::join([own, made, done], ". ")
    }
}

fn shipped() -> &'static [Tongue] {
    static ALL: OnceLock<Vec<Tongue>> = OnceLock::new();
    ALL.get_or_init(|| SHIPPED.iter().map(|(id, file)| Tongue::read(id, file)).collect())
}

/// Where somebody puts a language of their own, or one they mend. It wins over the one that comes with the app.
fn own_folder() -> Option<PathBuf> {
    own_file("languages", "XDG_CONFIG_HOME", ".config")
}

fn own() -> Vec<Tongue> {
    let files = own_folder().and_then(|f| std::fs::read_dir(f).ok());
    let mut all: Vec<Tongue> = Vec::new();
    for path in files.into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")) {
        let id = path.file_stem().unwrap_or_default().to_string_lossy();
        let (Ok(file), Ok(when)) = (std::fs::read_to_string(&path), path.metadata().and_then(|m| m.modified())) else { continue };
        all.push(Tongue { own: Some((path.clone(), when)), ..Tongue::read(&id, &file) });
    }
    all.sort_by(|a, b| a.language.id.cmp(&b.language.id));
    all
}

/// All of them, without English.
fn all() -> Vec<Tongue> {
    let own = own();
    let is_new = |t: &&Tongue| !own.iter().any(|o| o.language.id == t.language.id);
    let mut all: Vec<Tongue> = shipped().iter().filter(is_new).cloned().collect();
    all.extend(own);
    all
}

/// The language that the computer speaks, such as `de` or `zh-Hans`.
fn of_system() -> Option<String> {
    #[cfg(windows)]
    let said = crate::windows::language();
    #[cfg(not(windows))]
    let said = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty());
    said.and_then(|s| id_of(&s))
}

/// `de_AT.UTF-8` is `de`. Chinese and Portuguese have two.
fn id_of(locale: &str) -> Option<String> {
    let bare = locale.split(['.', '@']).next()?.replace('_', "-").to_lowercase();
    let first = bare.split('-').next()?;
    let has = |parts: &[&str]| parts.iter().any(|p| bare.split('-').any(|b| b == *p));
    match first {
        "" | "c" | "posix" => None,
        "zh" if has(&["tw", "hk", "mo", "hant"]) => Some("zh-Hant".to_owned()),
        "zh" => Some("zh-Hans".to_owned()),
        "pt" if has(&["pt"]) && bare.ends_with("-pt") => Some("pt-PT".to_owned()),
        "pt" => Some("pt-BR".to_owned()),
        other => Some(other.to_owned()),
    }
}

/// The one of the preferences, for what is said without a window.
pub(crate) fn chosen() -> Arc<Language> {
    let id = crate::prefs::load().language.unwrap_or_default();
    let found = (!id.is_empty() && id != "en").then(all).into_iter().flatten().find(|t| t.language.id == id);
    found.map_or_else(|| Arc::new(Language::english()), |t| t.language)
}

#[derive(Default)]
pub(crate) struct Tongues {
    /// The page stands in place of the preferences.
    is_open: bool,
    all: Vec<Tongue>,
    /// The own file that is shown, and when it was looked at last.
    own: Option<(PathBuf, SystemTime)>,
    looked: f64,
    /// What the start screen offers.
    offer: Option<Tongue>,
    /// Alt and a click tell a wrong word.
    reports: bool,
    picks: bool,
}

/// The page where a wrong word is told, with the text on it filled in.
fn report(id: &str, english: &str, shown: &str) -> String {
    let plain = |text: &str| -> String {
        let one = |b: u8| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        };
        text.bytes().map(one).collect()
    };
    let title = ecad_say::plain!("Wrong word in {id}: {}", english.chars().take(60).collect::<String>());
    let body = ecad_say::plain!("English: {english}\nShown now: {shown}\nBetter: \n\nFalkonda {}, language {id}", crate::version());
    format!("{REPORTS}?title={}&body={}", plain(&title), plain(&body))
}

/// The text at a place. A line of a longer text gives all of it.
fn written_at(all: &[Written], [x, y]: [f32; 2]) -> Option<(&Written, Area)> {
    let is_there = |a: Area| x >= a.x && x < a.right() && y >= a.y && y < a.bottom();
    let i = all.iter().rposition(|w| w.area.is_some_and(is_there) && !w.shown.trim().is_empty())?;
    let area = all[i].area?;
    let bare = |s: &str| s.split_whitespace().collect::<String>();
    let line = bare(&all[i].shown);
    let whole = all[..i].iter().rev().take_while(|w| w.area.is_none() || w.shown != all[i].shown).find(|w| w.area.is_none() && bare(&w.shown).contains(&line));
    Some((whole.unwrap_or(&all[i]), area))
}

impl App {
    /// Shows the window in this language from now on. `en` is English.
    pub fn speak(&mut self, id: &str) {
        self.set_prefs(Prefs { language: Some(id.to_owned()), ..self.prefs.clone() });
        self.requests.push(Request::Prefs);
    }

    /// Takes the language of the preferences.
    pub(crate) fn take_language(&mut self) {
        let id = self.prefs.language.as_deref().unwrap_or("en");
        if self.ui.language.id == id || id == "en" && self.ui.language.is_english() {
            return;
        }
        let found = (id != "en").then(all).into_iter().flatten().find(|t| t.language.id == id);
        self.tongues.own = found.as_ref().and_then(|t| t.own.clone());
        self.ui.language = found.map_or_else(|| Arc::new(Language::english()), |t| t.language);
    }

    /// Reads the own file again when it was saved, so that one sees at once how a word looks.
    pub(crate) fn follow_language(&mut self) {
        let Some((path, when)) = self.tongues.own.clone().filter(|_| self.now - self.tongues.looked > 1.0) else { return };
        self.tongues.looked = self.now;
        if path.metadata().and_then(|m| m.modified()).is_ok_and(|now| now != when) {
            self.ui.language = Arc::new(Language::default());
            self.take_language();
        }
    }

    /// Looks whether there is one that the computer speaks, and that nobody has decided about.
    pub fn offer_language(&mut self) {
        if self.prefs.language.is_none()
            && let Some(id) = of_system()
        {
            self.tongues.offer = all().into_iter().find(|t| t.language.id == id && t.done >= WHOLE);
        }
    }

    /// What the start screen says about it: in that language, as one may not read English.
    pub(crate) fn language_line(&self) -> (Said, Said) {
        let offer = self.tongues.offer.as_ref().filter(|_| self.prefs.language.is_none());
        match offer {
            Some(t) => {
                let words = say!("Falkonda in this language?").shown(&t.language).into_owned();
                (Said::name(words), Said::name(say!("Translated by a machine").shown(&t.language).into_owned()))
            }
            None => (say!("Language"), Said::name(self.language_name())),
        }
    }

    pub(crate) fn click_language_line(&mut self) {
        match self.tongues.offer.take().filter(|_| self.prefs.language.is_none()) {
            Some(t) => self.speak(&t.language.id.clone()),
            None => self.open_languages(),
        }
    }

    pub(crate) fn language_name(&self) -> String {
        if self.ui.language.is_english() { "English".to_owned() } else { self.ui.language.name.clone() }
    }

    pub(crate) fn open_languages(&mut self) {
        self.open_prefs();
        self.tongues.is_open = true;
        self.tongues.all = all();
    }

    pub(crate) fn shows_languages(&self) -> bool {
        self.tongues.is_open
    }

    pub(crate) fn show_languages(&mut self, window: Area) {
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let mut close = std::mem::take(&mut self.ui.input.keys).into_iter().any(|k| matches!(k, Key::Escape | Key::Enter));
        let all = self.tongues.all.clone();
        let count = all.len() as f32 + 1.0;
        let is_english = self.ui.language.is_english();
        let (w, h) = (460.0f32.min(window.w - 24.0), (218.0 + count * ROW).min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        let around = self.ui.sense(id("around the languages"), window);
        close |= around.clicked && !self.ui.hovers(area);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        self.ui.text(rest.cut_top(24.0), Side::Left, say!("Language"), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(8.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(14.0);
        let hint = say!("A word is wrong, or could be better? Mend it in the file of the language on GitHub, or tell it with a click.");
        let place = rest.cut_bottom(40.0);
        self.ui.paragraph(place, hint, 18.0, text(theme::SMALL, theme::QUIET));
        rest.cut_bottom(8.0);
        let mut new = None;
        let now = if is_english { "en".to_owned() } else { self.ui.language.id.clone() };
        self.ui.scrolled("languages", rest, |ui, at| {
            let mut y = at.y;
            let english = [("en", "English", Said::default())];
            let others = all.iter().map(|t| (t.language.id.as_str(), t.language.name.as_str(), t.note()));
            for (own, name, note) in english.into_iter().chain(others) {
                let line = Area::new(at.x, y, at.w, ROW - 4.0);
                y += ROW;
                let r = ui.sense(id(("language", own)), line);
                let is_on = own == now;
                let back = match (is_on, r.hovered) {
                    (true, _) => theme::PRESSED,
                    (_, true) => theme::HOVER,
                    _ => theme::FIELD,
                };
                ui.fill(line, theme::SMALL_RADIUS, back);
                let mut inner = line.inset(12.0, 0.0);
                let used = ui.text(inner, Side::Left, ecad_say::Name(name), text(theme::BODY, theme::TEXT).medium());
                inner.cut_left(used + 12.0);
                ui.text(inner, Side::Right, note, text(theme::SMALL, theme::QUIET));
                if r.clicked && !is_on {
                    new = Some(own.to_owned());
                }
            }
            y - at.y
        });
        close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0));
        foot.cut_right(8.0);
        if !is_english && self.ui.side_button("report a word", foot.cut_left(200.0f32.min(foot.w)), say!("Report a wrong word")) {
            self.tongues.reports = true;
            close = true;
        }
        if let Some(new) = new {
            self.speak(&new);
        }
        self.tongues.is_open = !close;
        self.prefs_open = !close;
    }

    pub fn reports_words(&self) -> bool {
        self.tongues.reports
    }

    /// Whether this press is for a wrong word and for nothing else.
    pub(crate) fn picks_word(&mut self, button: Button) -> bool {
        let is_it = self.tongues.reports && button == Button::Left && self.ui.input.mods.alt;
        self.tongues.picks |= is_it;
        is_it
    }

    fn end_reporting(&mut self) {
        self.tongues.reports = false;
        self.ui.written = None;
    }

    /// Before anything is drawn.
    pub(crate) fn begin_reporting(&mut self) {
        if self.tongues.reports {
            self.ui.written = Some(Vec::new());
        }
    }

    /// Over everything else: what one can do, and a frame around the text that a click would tell.
    pub(crate) fn show_reporting(&mut self, window: Area) {
        if !self.tongues.reports {
            return;
        }
        let written = self.ui.written.clone().unwrap_or_default();
        let picks = std::mem::take(&mut self.tongues.picks);
        let at = self.ui.input.pointer.filter(|_| self.ui.input.mods.alt || picks);
        if let Some((found, area)) = at.and_then(|at| written_at(&written, at)) {
            self.ui.frame(area.inset(-4.0, -1.0), theme::SMALL_RADIUS, Color::CLEAR, theme::WARNING);
            if picks {
                let page = report(&self.ui.language.id, &found.english, &found.shown);
                self.requests.push(Request::Show(page.into()));
                self.end_reporting();
                return self.tell(say!("A page opens in the browser. Nothing is sent before you do it there"), false);
            }
        }
        let words = say!("Go to the wrong word, hold Alt and click it");
        let style = text(theme::BODY, theme::TEXT);
        let w = (self.ui.width(&words, style) + 132.0).min(window.w - 16.0);
        let bar = Area::new((window.w - w) / 2.0, 8.0, w, 40.0);
        self.ui.panel(bar);
        let mut inner = bar.inset(12.0, 5.0);
        if self.ui.side_button("stop reporting", inner.cut_right(90.0), say!("Cancel")) {
            self.end_reporting();
        }
        self.ui.text(inner, Side::Left, words, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_guide::{Block, Drawn, Figure, courses, lessons};

    #[test]
    fn the_system_says_its_language_in_many_ways() {
        let said = ["de_AT.UTF-8", "zh_CN", "zh-TW", "zh-Hans-CN", "pt_BR.UTF-8", "pt-PT", "fr", "C.UTF-8", "", "POSIX"];
        let ids = said.map(|s| id_of(s).unwrap_or_default());
        assert_eq!(ids, ["de", "zh-Hans", "zh-Hant", "zh-Hans", "pt-BR", "pt-PT", "fr", "", "", ""]);
    }

    /// A translation that says other values than the English text would be shown in English, and nobody would know why.
    #[test]
    fn what_comes_with_the_app_has_no_faults() {
        for (id, file) in SHIPPED {
            let (language, faults) = Language::read(id, file);
            assert!(faults.is_empty(), "{id}: {:?}", faults.first());
            assert!(!language.name.is_empty() && language.name != id);
        }
    }

    #[test]
    fn a_report_says_both_texts() {
        let page = report("de", "Route all", "Alles & jedes verlegen");
        assert!(page.starts_with(REPORTS) && page.contains("Route%20all") && page.contains("Alles%20%26%20jedes"));
        assert!(!page.contains(' ') && !page.contains('\n'));
    }


    fn words(figure: &'static Figure) -> impl Iterator<Item = &'static str> {
        figure.marks.iter().filter_map(|m| if let Drawn::Text { words, .. } = m { Some(words.as_str()) } else { None })
    }

    #[test]
    fn lessons_and_courses_are_translated_too() {
        let mut said: Vec<&str> = Vec::new();
        for lesson in lessons() {
            said.extend([lesson.title.as_str(), &lesson.short]);
            for block in &lesson.blocks {
                match block {
                    Block::Text(t) | Block::Rule(t) | Block::Try(t) => said.push(t),
                    Block::Figure(f) => said.extend(words(f)),
                }
            }
        }
        for course in courses() {
            said.extend([course.title.as_str(), &course.short]);
            said.extend(course.figure.iter().flat_map(words));
            said.extend(course.tasks.iter().flat_map(|t| [t.title.as_str(), &t.says]));
        }
        said.retain(|t| t.chars().any(char::is_alphabetic));
        assert!(said.len() > 250, "{}", said.len());
        for tongue in shipped() {
            for text in &said {
                let key = text.replace('{', "{{").replace('}', "}}").replace('|', "||");
                assert!(tongue.language.entry(&key, "").is_some(), "{} lacks “{text}”", tongue.language.id);
            }
        }
    }
}
