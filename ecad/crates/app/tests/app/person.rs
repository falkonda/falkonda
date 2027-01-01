//! Someone who points, clicks and types.

use ecad_app::app::{App, Command};
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Key, Mods};
use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, LazyLock, Mutex, Once};

pub struct Person {
    pub app: App,
    pub now: f64,
}

/// A mistake in background work ends the whole test program at once, and what it said is lost with
/// it. So it is written past the harness, too.
fn tells_what_ends_it() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |what| {
            if std::thread::current().name().is_some_and(|n| n.starts_with("work ")) {
                let _ = writeln!(std::io::stderr(), "\nin the background: {what}");
            }
            usual(what);
        }));
    });
}

/// `ECAD_TONGUE="de words.txt"` lets every test speak a language and writes down which words are cut off in it, by how many
/// points, and which were forgotten. All pages that any test looks at are gone through this way.
static TONGUE: LazyLock<Option<(String, String)>> = LazyLock::new(|| {
    let words = std::env::var("ECAD_TONGUE").ok()?;
    let (id, file) = words.split_once(' ')?;
    Some((id.to_owned(), file.to_owned()))
});

impl Person {
    pub fn at(doc: Document) -> Person {
        tells_what_ends_it();
        let mut app = App::new([1200, 800], 1.0, Arc::new(|| {}));
        if let Some((id, _)) = &*TONGUE {
            app.speak(id);
            app.requests.clear();
        }
        app.show(doc, false);
        let mut p = Person { app, now: 0.0 };
        p.wait(1.0);
        p
    }

    /// Looks at the whole page, as one with little on it opens close up.
    pub fn sees_the_page(&mut self) {
        self.app.run(Command::Fit);
        self.wait(1.0);
    }

    pub fn does(&mut self, e: Event) {
        self.now += 0.01;
        self.app.update([e], self.now);
        self.waits_until_it_is_down();
        self.looks_at_the_words();
    }

    pub fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0) as usize {
            self.now += 0.01;
            self.app.update([], self.now);
        }
        // It would only be a line of text otherwise.
        assert_eq!(self.app.faults, 0, "work in the background ended with a fault");
        self.waits_until_it_is_down();
        self.looks_at_the_words();
    }

    fn looks_at_the_words(&mut self) {
        static TOLD: Mutex<Option<HashSet<String>>> = Mutex::new(None);
        let Some((_, file)) = &*TONGUE else { return };
        // Small windows cut off in English too.
        let size = self.app.camera.size();
        if size[0] < 1200.0 || size[1] < 800.0 {
            return;
        }
        let kept = self.app.ui.written.replace(Vec::new());
        self.now += 0.01;
        self.app.update([], self.now);
        let seen = std::mem::replace(&mut self.app.ui.written, kept).unwrap_or_default();
        let mut told = TOLD.lock().unwrap();
        let told = told.get_or_insert_default();
        for w in seen.iter().filter(|w| w.over > 0.0 || w.is_plain) {
            if told.insert(w.english.clone()) {
                let what = if w.is_plain { "forgotten".to_owned() } else { format!("{:.0}", w.over) };
                let test = std::thread::current().name().unwrap_or_default().to_owned();
                let mut file = std::fs::OpenOptions::new().append(true).create(true).open(file).unwrap();
                writeln!(file, "{what}\t{}\t{}\t{test}", w.english.replace('\n', " "), w.shown.replace('\n', " ")).unwrap();
            }
        }
    }

    /// The router may need a moment for the tracks of a part that was put down.
    fn waits_until_it_is_down(&mut self) {
        while self.app.is_landing() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.now += 0.01;
            self.app.update([], self.now);
        }
    }

    /// Until the router has done all that was asked for.
    pub fn waits_for_the_router(&mut self) {
        while self.app.is_routing() {
            self.wait(0.01);
        }
    }

    /// Points at a place on the board, in millimetres.
    pub fn points(&mut self, x: f64, y: f64) {
        let at = self.app.camera.to_screen([x * 1e6, y * 1e6]);
        self.does(Event::Pointer(at));
    }

    pub fn clicks(&mut self, x: f64, y: f64) {
        self.points(x, y);
        self.does(Event::Press(Button::Left));
        self.does(Event::Release(Button::Left));
    }

    pub fn drags(&mut self, from: [f64; 2], to: [f64; 2]) {
        self.points(from[0], from[1]);
        self.does(Event::Press(Button::Left));
        self.points(to[0], to[1]);
        self.does(Event::Release(Button::Left));
    }

    pub fn types(&mut self, text: &str) {
        self.does(Event::Text(text.to_owned()));
    }

    pub fn presses(&mut self, key: Key) {
        self.does(Event::Key(key));
    }

    /// Clicks a button by its name.
    pub fn clicks_button(&mut self, name: &str) {
        self.wait(0.05);
        let at = self.app.place_of_button(name).unwrap_or_else(|| panic!("there is no {name}"));
        self.does(Event::Pointer(at));
        self.does(Event::Press(Button::Left));
        self.does(Event::Release(Button::Left));
    }

    /// Ctrl and a letter.
    pub fn command(&mut self, letter: char) {
        self.does(Event::Mods(Mods { command: true, ..Mods::default() }));
        self.presses(Key::Letter(letter));
        self.does(Event::Mods(Mods::default()));
    }

    pub fn doc(&self) -> &Document {
        self.app.doc.as_ref().expect("a board is open")
    }

    /// What is selected, in words.
    pub fn has(&self) -> Vec<String> {
        self.doc().selection.iter().map(|t| self.doc().brief(*t).english().to_owned()).collect()
    }
}
