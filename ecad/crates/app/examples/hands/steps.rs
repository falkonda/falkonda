//! What the hands do. Each step comes from the seed and its number alone, so any of them can be left out.

use crate::Failure;
use crate::look::{differs, Watch, Wrong, halves, texts};
use ecad_app::app::{App, Command, Request};
use ecad_app::document::{Document, Target};
use ecad_app::input::{Button, Event, Key, Mods};
use ecad_sexpr::Style;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What nobody expects to be typed.
const WORDS: [&str; 24] = [
    "r1", "10k", "0", "1", "-1", "0.25", "1e99", "-1e-99", "99999999999999999999", "NaN", "inf", "ä€😀𝕏", "\"", "\\",
    "(", ")))", "${VALUE}", "a\nb", "  ", "/", "../../x", "~{RESET}", "{SDA SCL}", "0,5 mm",
];
/// Words that the coil designer understands, for when it is tried.
const COILS: [&str; 8] = [
    "10 uH, 1 A, at most 20 mm wide", "2 uH round 1 layer", "1 mH 3 A", "nfc tag along the edge", "nfc tag 30 x 20 mm", "charging 5 W over 5 mm", "metal sensor 12 mm",
    "transformer 24 V to 5 V 3 A 300 kHz",
];

#[derive(Clone, Debug)]
pub enum What {
    /// On something of the design: which part of all things it is, and where on it.
    Thing(f64, [f64; 2], Click),
    /// On something that can be pressed.
    Place(f64, Click),
    Anywhere([f64; 2], Click),
    /// From a thing, by this many points.
    Drag(f64, [f64; 2]),
    Box([f64; 2], [f64; 2]),
    Key(Key, Mods),
    Type(String),
    Paste(String),
    PasteCopied,
    Run(Command),
    Wheel(f64),
    Scroll([f64; 2]),
    Resize([u32; 2]),
    Scale(f64),
    Wait(f64),
    Undo(usize),
    Redo(usize),
    Leave,
    Pinch(f64),
    /// A file is dropped on the window: this one of some that are no good.
    Drop(usize),
    /// Another program writes a line into the file that is open.
    Outside,
}

#[derive(Clone, Copy, Debug)]
pub enum Click {
    Once,
    Twice,
    Right,
    Middle,
    Shift,
    Ctrl,
    Rest,
}

pub struct Step {
    pub what: What,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.what {
            What::Run(c) => write!(f, "Run {c:?}"),
            What::Type(t) if t.len() > 40 => write!(f, "Type {} letters", t.len()),
            What::Paste(t) if t.len() > 40 => write!(f, "Paste {} letters", t.len()),
            What::Key(k, m) => {
                let names = [(m.command, "Ctrl "), (m.shift, "Shift "), (m.alt, "Alt ")];
                let mods: String = names.iter().filter(|n| n.0).map(|n| n.1).collect();
                write!(f, "Key {mods}{k:?}")
            }
            w => write!(f, "{}", format!("{w:?}").replace('\n', " ")),
        }
    }
}

/// Numbers that depend on the seed and the step only.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn both(&mut self) -> [f64; 2] {
        [self.part(), self.part()]
    }

    fn click(&mut self) -> Click {
        match self.below(20) {
            0 | 1 => Click::Twice,
            2 | 3 => Click::Right,
            4 => Click::Middle,
            5 | 6 => Click::Shift,
            7 => Click::Ctrl,
            8 => Click::Rest,
            _ => Click::Once,
        }
    }

    fn words(&mut self) -> String {
        if often().contains(&Command::Coils) && self.below(2) == 0 {
            return COILS[self.below(COILS.len())].to_owned();
        }
        match self.below(30) {
            0 => "x".repeat(5000),
            n => WORDS[(n - 1) % WORDS.len()].to_owned(),
        }
    }

    fn key(&mut self) -> Key {
        const KEYS: [Key; 16] = [
            Key::Escape, Key::Enter, Key::Tab, Key::Space, Key::Backspace, Key::Delete, Key::Up, Key::Down, Key::Left,
            Key::Right, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::Enter, Key::Delete,
        ];
        match self.below(10) {
            0..4 => KEYS[self.below(KEYS.len())],
            4 => Key::F(1 + self.below(12) as u8),
            5 => Key::Letter(['1', '2', '3', '4', '+', '-', '?', ',', '.', '/'][self.below(10)]),
            _ => Key::Letter((b'a' + self.below(26) as u8) as char),
        }
    }
}

/// What is new and should be tried much: `ECAD_HANDS_OFTEN=Pattern,SelectAll`. Every other row begins with one of these
/// each fifteen steps.
fn often() -> Vec<Command> {
    let names = std::env::var("ECAD_HANDS_OFTEN").unwrap_or_default();
    Command::ALL.iter().copied().filter(|c| names.split(',').any(|n| n == format!("{c:?}"))).collect()
}

/// Commands that only leave the design, open another or need the net.
fn leaves_out(c: Command) -> bool {
    use Command::*;
    matches!(c, New | Open | Window | Start | Reload | Aide | Earlier)
}

pub struct Hand {
    pub app: App,
    now: f64,
    seed: u64,
    folder: PathBuf,
    copied: String,
    sizes: [u32; 2],
    /// How long the slowest picture of this step took.
    pub slowest: Duration,
    /// Another program wrote the open file.
    is_outside: bool,
}

/// What is new and should be tried much: `ECAD_HANDS_OFTEN=Pattern,SelectAll`. Every other row begins with one of these
/// each fifteen steps. `Outside` is another program that writes the open file.
fn often() -> Vec<What> {
    let names = std::env::var("ECAD_HANDS_OFTEN").unwrap_or_default();
    let wants = |name: &str| names.split(',').any(|n| n == name);
    let commands = Command::ALL.iter().copied().filter(|c| wants(&format!("{c:?}"))).map(What::Run);
    commands.chain(wants("Outside").then_some(What::Outside)).collect()
}

impl Hand {
    pub fn new(board: &Path, seed: u64) -> Result<Hand, Failure> {
        let folder = board.parent().ok_or("no folder")?.to_owned();
        let mut app = App::new([1400, 900], 1.0, Arc::new(|| {}));
        app.own_parts = Some(folder.join("own-parts"));
        app.downloads = Some(folder.join("downloads"));
        app.home = Some(folder.join("home"));
        app.store = Some(ecad_earlier::Store::at(folder.join("earlier")));
        app.open(board.to_owned());
        let mut hand = Hand { app, now: 0.0, seed, folder, copied: String::new(), sizes: [1400, 900], slowest: Duration::ZERO, is_outside: false };
        let from = Instant::now();
        while hand.app.is_loading() || hand.app.is_loading_other() {
            std::thread::sleep(Duration::from_millis(1));
            hand.goes_on(1);
            if from.elapsed() > Duration::from_secs(50) {
                return Err("it does not open".into());
            }
        }
        let Some(doc) = &hand.app.doc else { return Err("it cannot be opened".into()) };
        let is_schematic = doc.is_schematic();
        hand.waits(0.5);
        // Every other row begins in the other half.
        if is_schematic == (seed / 2).is_multiple_of(2) {
            hand.app.run(Command::Switch);
        }
        hand.waits(0.3);
        Ok(hand)
    }

    pub fn step(&self, i: usize) -> Step {
        let mut d = Dice(self.seed.wrapping_mul(1_000_003).wrapping_add(i as u64));
        d.next();
        let far = |d: &mut Dice| (d.part() - 0.5) * [20.0, 100.0, 1000.0][d.below(3)];
        // Every other row opens one thing after another and stays in each for a while.
        let within = if self.seed % 2 == 1 { i % 15 } else { 99 };
        let often = often();
        let roll = match within {
            0 if !often.is_empty() => return Step { what: often[d.below(often.len())].clone() },
            0 => 80,
            1..15 => [5, 25, 25, 25, 25, 25, 25, 30, 30, 48, 58, 67, 93, 95, 90][d.below(15)],
            _ => d.below(100),
        };
        let what = match roll {
            0..22 => What::Thing(d.part(), d.both(), d.click()),
            22..42 => What::Place(d.part(), d.click()),
            42..47 => What::Anywhere(d.both(), d.click()),
            47..53 => What::Drag(d.part(), [far(&mut d), far(&mut d)]),
            53..55 => What::Box(d.both(), d.both()),
            55..66 => {
                let mods = match d.below(8) {
                    0 | 1 => Mods { command: true, ..Mods::default() },
                    2 | 3 => Mods { shift: true, ..Mods::default() },
                    4 => Mods { alt: true, ..Mods::default() },
                    _ => Mods::default(),
                };
                What::Key(d.key(), mods)
            }
            66..71 => What::Type(d.words()),
            71 => What::Paste(d.words()),
            72..74 => What::PasteCopied,
            74..88 => loop {
                let c = Command::ALL[d.below(Command::ALL.len())];
                if !leaves_out(c) {
                    break What::Run(c);
                }
            },
            88 => What::Wheel(d.part() * 10.0 - 5.0),
            89 => What::Scroll([far(&mut d), far(&mut d)]),
            90 => What::Resize([[1400, 900], [720, 480], [2560, 1440], [800, 1200], [1, 1]][d.below(5)]),
            91 => What::Scale([1.0, 1.25, 2.0][d.below(3)]),
            92..95 => What::Wait(0.1 + d.part()),
            95 | 96 => What::Undo(1 + d.below(5)),
            97 => What::Redo(1 + d.below(5)),
            98 => match d.below(4) {
                0 => What::Leave,
                1 => What::Pinch(0.2 + d.part() * 3.0),
                2 => What::Drop(d.below(4)),
                _ => What::Outside,
            },
            _ => What::Key(Key::Escape, Mods::default()),
        };
        Step { what }
    }

    fn send(&mut self, events: impl IntoIterator<Item = Event>) {
        self.now += 0.01;
        let from = Instant::now();
        self.app.update(events, self.now);
        self.slowest = self.slowest.max(from.elapsed());
        self.answers();
    }

    fn goes_on(&mut self, pictures: usize) {
        for _ in 0..pictures {
            self.send([]);
        }
    }

    /// Lets work in the background go on, too.
    fn waits(&mut self, seconds: f64) {
        for _ in 0..(seconds * 50.0) as usize {
            std::thread::sleep(Duration::from_millis(4));
            self.now += 0.01;
            self.send([]);
        }
    }

    /// Does what the window would do.
    fn answers(&mut self) {
        for r in std::mem::take(&mut self.app.requests) {
            let file = |name: &str| self.folder.join("written").join(name);
            let _ = std::fs::create_dir_all(self.folder.join("written"));
            let event = match r {
                Request::Copy(t) => {
                    self.copied = t;
                    continue;
                }
                Request::Paste => Event::Paste(self.copied.clone()),
                Request::NameScript(..) => Event::SaveScript(file("a.kern")),
                Request::NamePack(_) => Event::SavePack(file("a.pack")),
                Request::NameOrder(_) => Event::SaveOrder(file("order.csv")),
                Request::NameTable(_) => Event::SaveTable(file("table.csv")),
                Request::NameFaults(_) => Event::SaveFaults(file("faults.csv")),
                Request::NameAges(_) => Event::SaveAges(file("ages.csv")),
                _ => continue,
            };
            self.now += 0.01;
            self.app.update([event], self.now);
        }
    }

    fn clicks(&mut self, at: [f64; 2], how: Click) {
        let button = match how {
            Click::Right => Button::Right,
            Click::Middle => Button::Middle,
            _ => Button::Left,
        };
        let mods = Mods { command: matches!(how, Click::Ctrl), shift: matches!(how, Click::Shift), alt: false };
        self.send([Event::Mods(mods), Event::Pointer(at)]);
        match how {
            Click::Rest => return self.waits(0.5),
            // Both may come between two pictures.
            Click::Twice => {
                self.send([Event::Press(button), Event::Release(button), Event::Press(button), Event::Release(button)]);
            }
            _ => {
                self.send([Event::Press(button)]);
                self.send([Event::Release(button)]);
            }
        }
        self.send([Event::Mods(Mods::default())]);
    }

    /// A place on a thing of the design that is in view, if there is one.
    fn on_thing(&self, which: f64, where_on: [f64; 2]) -> Option<[f64; 2]> {
        let doc = self.app.doc.as_ref()?;
        let n = doc.scene.items.len();
        if n == 0 {
            return None;
        }
        let first = (which * n as f64) as usize;
        let [w, h] = self.sizes.map(f64::from);
        // The next one that is in view.
        (0..n.min(400)).find_map(|k| {
            let b = doc.bounds_of(&[Target::Item(((first + k) % n) as u32)]);
            let (bw, bh) = (f64::from(b.max.x) - f64::from(b.min.x), f64::from(b.max.y) - f64::from(b.min.y));
            let on = [f64::from(b.min.x) + bw * where_on[0], f64::from(b.min.y) + bh * where_on[1]];
            let at = self.app.camera.to_screen(on);
            (at[0] > 0.0 && at[1] > 0.0 && at[0] < w && at[1] < h).then_some(at)
        })
    }

    pub fn does(&mut self, step: &Step) {
        self.slowest = Duration::ZERO;
        let [w, h] = self.sizes.map(f64::from);
        match &step.what {
            What::Thing(which, on, how) => {
                if let Some(at) = self.on_thing(*which, *on) {
                    self.clicks(at, *how);
                }
            }
            What::Place(which, how) => {
                let places: Vec<_> = self.app.ui.places().collect();
                if let Some((id, a)) = places.get((which * places.len() as f64) as usize) {
                    println!("used\t{id}");
                    let k = self.app.ui.scale;
                    self.clicks([(a.x + a.w / 2.0) * k, (a.y + a.h / 2.0) * k].map(f64::from), *how);
                }
            }
            What::Anywhere(at, how) => self.clicks([at[0] * w, at[1] * h], *how),
            What::Drag(which, by) => {
                if let Some(at) = self.on_thing(*which, [0.5, 0.5]) {
                    self.drags(at, [at[0] + by[0], at[1] + by[1]]);
                }
            }
            What::Box(a, b) => self.drags([a[0] * w, a[1] * h], [b[0] * w, b[1] * h]),
            What::Key(key, mods) => {
                self.send([Event::Mods(*mods)]);
                self.send([Event::Key(*key)]);
                if let (Key::Letter(c), false) = (key, mods.command || mods.alt) {
                    self.send([Event::Text(c.to_string())]);
                }
                self.send([Event::KeyUp(*key), Event::Mods(Mods::default())]);
            }
            What::Type(t) => self.send([Event::Text(t.clone())]),
            What::Paste(t) => self.send([Event::Paste(t.clone())]),
            What::PasteCopied => {
                self.app.run(Command::Paste);
                self.goes_on(1);
            }
            // Windows inside the window keep commands away.
            What::Run(_) if self.app.in_window() => {}
            What::Run(c) => {
                println!("used\t{c:?}");
                self.runs(*c);
            }
            What::Wheel(n) => self.send([Event::Wheel(*n)]),
            What::Scroll(by) => self.send([Event::Scroll(*by)]),
            What::Resize(size) => {
                self.sizes = *size;
                self.send([Event::Resize(*size)]);
            }
            What::Scale(s) => self.send([Event::Scale(*s)]),
            What::Wait(s) => self.waits(*s),
            What::Undo(n) => (0..*n).for_each(|_| self.runs(Command::Undo)),
            What::Redo(n) => (0..*n).for_each(|_| self.runs(Command::Redo)),
            What::Leave => self.send([Event::LostFocus, Event::PointerLeft]),
            What::Pinch(by) => self.send([Event::Pinch(*by)]),
            What::Drop(which) => {
                let (name, text) = [("a.kicad_mod", "(footprint"), ("b.txt", "words"), ("c.dxf", "0\nSECTION\n"), ("d.step", "")][*which];
                let file = self.folder.join(name);
                let _ = std::fs::write(&file, text);
                self.send([Event::FileOver(true)]);
                self.send([Event::File(file)]);
                self.waits(0.2);
            }
            What::Outside => self.writes_outside(),
        }
        self.goes_on(2);
    }

    fn writes_outside(&mut self) {
        self.is_outside = true;
        let Some(path) = self.app.doc.as_ref().map(|d| d.path.clone()) else { return };
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Some(end) = text.rfind(')') else { return };
        let line = match text.starts_with("(kicad_pcb") {
            true => "(gr_line (start 1 1) (end 2 2) (stroke (width 0.1) (type solid)) (layer \"Dwgs.User\"))",
            false => "(text \"outside\" (at 20 20 0) (effects (font (size 1.27 1.27))))",
        };
        let _ = std::fs::write(&path, format!("{}{line}\n){}", &text[..end], &text[end + 1..]));
        // The files are looked at every quarter of a second, and twice.
        std::thread::sleep(Duration::from_millis(700));
        self.waits(1.0);
    }

    fn runs(&mut self, c: Command) {
        if !self.app.in_window() {
            let from = Instant::now();
            self.app.run(c);
            self.slowest = self.slowest.max(from.elapsed());
        }
        self.goes_on(1);
    }

    fn drags(&mut self, from: [f64; 2], to: [f64; 2]) {
        self.send([Event::Pointer(from)]);
        self.send([Event::Press(Button::Left)]);
        for part in [0.1, 0.5, 1.0] {
            let at = [0, 1].map(|i| from[i] + (to[i] - from[i]) * part);
            self.send([Event::Pointer(at)]);
        }
        self.send([Event::Release(Button::Left)]);
    }

    /// Puts everything away, takes all back in the window, and saves.
    pub fn ends(&mut self, watch: &mut Watch) -> Option<Wrong> {
        self.send([Event::Resize([1400, 900]), Event::Scale(1.0), Event::Mods(Mods::default())]);
        for _ in 0..12 {
            self.send([Event::Key(Key::Escape)]);
        }
        // What another program wrote had to wait until nothing was in its way, and may ask something.
        if self.is_outside {
            std::thread::sleep(Duration::from_millis(700));
            self.waits(1.0);
            (0..12).for_each(|_| self.send([Event::Key(Key::Escape)]));
        }
        if let Some(wrong) = watch.look(&self.app, true) {
            return Some(wrong);
        }
        // What was drawn there and is not saved goes only with its own button.
        // Drawn and not saved, it has to be pressed twice.
        for name in ["close footprint", "close symbol", "close footprint", "close symbol"] {
            for _ in 0..2 {
                let Some(at) = self.app.place_of_button(name) else { break };
                self.clicks(at, Click::Once);
                self.waits(0.6);
            }
            // Something else can have lain behind it.
            (0..12).for_each(|_| self.send([Event::Key(Key::Escape)]));
        }
        if self.app.in_window() {
            return Some(("a window stays open although Esc was pressed 12 times".to_owned(), format!("{:?} {}", self.app.open_windows(), self.says())));
        }
        let paths: Vec<PathBuf> = halves(&self.app).map(|d| d.path.clone()).collect();
        let were: Vec<bool> = halves(&self.app).map(|d| d.path.exists() || d.is_unsaved()).collect();
        self.app.run(Command::Save);
        self.goes_on(1);
        // It can wait for copper, or for work that is going on, and ask only then.
        let from = Instant::now();
        while (self.app.is_unsaved() || self.app.is_saving() || self.app.is_read_later()) && from.elapsed() < Duration::from_secs(60) {
            // Another program wrote the file, and ours is wanted.
            if let Some(at) = self.app.place_of_button("Save anyway") {
                self.clicks(at, Click::Once);
            } else if let Some(at) = self.app.place_of_button("Keep mine") {
                self.clicks(at, Click::Once);
                self.app.run(Command::Save);
            }
            self.waits(0.1);
        }
        if self.app.is_unsaved() || self.app.is_saving() {
            return Some(("it is not saved after Ctrl S".to_owned(), format!("{:?} {:?} {}", self.app.work_note(), self.app.open_windows(), self.says())));
        }
        // Copper that was filled for it may be new.
        let own: Vec<String> = halves(&self.app).map(in_words).collect();
        for ((path, own), was) in paths.iter().zip(&own).zip(were) {
            if !path.exists() && !was {
                // Read from a file of KiCad 5, and nothing was changed.
                continue;
            }
            if !path.exists() {
                return Some(("there is no file after Ctrl S".to_owned(), path.display().to_string()));
            }
            match Document::open(path) {
                Err(e) => return Some(("what was saved cannot be opened".to_owned(), e)),
                Ok(d) if in_words(&d) != *own => {
                    let words = differs(own, &in_words(&d));
                    return Some(("the saved file is not what was open".to_owned(), format!("{}\n{words}", path.display())));
                }
                Ok(_) => {}
            }
        }
        for c in [Command::Undo, Command::Redo] {
            for _ in 0..1000 {
                let more = self.app.doc.as_ref().is_some_and(|d| if c == Command::Undo { d.can_undo() } else { d.can_redo() });
                if !more {
                    break;
                }
                self.runs(c);
            }
            if let Some(wrong) = watch.look(&self.app, false) {
                return Some(wrong);
            }
        }
        None
    }

    fn says(&self) -> String {
        self.app.notice.as_ref().map_or(String::new(), |n| n.text.clone())
    }
}

fn in_words(d: &Document) -> String {
    match &d.pages {
        Some(p) => texts(&p.design),
        None => d.board.doc.write(Style::Normal),
    }
}
