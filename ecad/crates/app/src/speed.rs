//! How fast the window is on a board: uses the app as a person does, without a window, and takes the
//! time of each picture and of each answer from the background. `ecad speed` prints it.

use crate::app::{App, Command};
use crate::document::Target;
use crate::gpu::Stage;
use crate::input::{Button, Event, Key};
use crate::rescue::Rescue;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A picture that takes longer than this is felt as a wait, in milliseconds.
pub const FELT: f64 = 100.0;
/// The size of the window, in pixels.
const SIZE: [u32; 2] = [1920, 1080];
/// The time from one picture to the next on most screens.
const PICTURE: Duration = Duration::from_millis(16);
/// Nothing is waited for longer than this.
const LONGEST: Duration = Duration::from_secs(60);
/// Pictures in which the pointer goes from one place to another.
const WAY: usize = 40;

/// Groups of steps that are taken if nobody asks for some. The others take minutes.
const GROUPS: [&str; 5] = ["look", "small", "large", "fill", "space"];
/// So long a page has for its answer. What runs on and on, such as a board that is switched on, never has one.
const LONGEST_PAGE: Duration = Duration::from_secs(30);

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// How long one thing took, all in milliseconds.
#[derive(Clone, Debug)]
pub struct Step {
    /// One word, by which it is found again.
    pub key: &'static str,
    pub title: String,
    /// The longest time that the window stood still.
    pub held: f64,
    /// The time for a picture in the middle of it.
    pub usual: f64,
    /// Until the answer was there, if it comes from the background.
    pub done: Option<f64>,
}

/// What was measured, and on what.
#[derive(Clone, Debug)]
pub struct Report {
    pub parts: usize,
    pub tracks: usize,
    pub vias: usize,
    pub layers: usize,
    pub steps: Vec<Step>,
    /// What drew the pictures. Without it only their contents were laid out.
    pub card: Option<String>,
    /// The most memory that the program had at once, in megabytes.
    pub memory: Option<f64>,
}

impl Report {
    pub fn step(&self, key: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.key == key)
    }
}

struct Drawer {
    /// The card is a program, so what it takes to draw says nothing about others.
    is_program: bool,
    stage: Stage,
    texture: wgpu::Texture,
    name: String,
}

impl Drawer {
    fn new() -> Outcome<Drawer> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = pollster::block_on(ecad_render::open(&adapter))?;
        let [width, height] = SIZE;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let stage = Stage::new(device, queue, texture.format());
        let info = adapter.get_info();
        Ok(Drawer { is_program: info.device_type == wgpu::DeviceType::Cpu, stage, texture, name: info.name })
    }
}

struct Run {
    app: App,
    drawer: Option<Drawer>,
    begin: Instant,
    /// The pictures of the step that is being measured.
    pictures: Vec<f64>,
    from: Instant,
    /// What was done since the last picture.
    owed: Duration,
    steps: Vec<Step>,
}

/// Works on a copy of the board in memory: nothing is written beside it.
///
/// `only` names the groups of steps to take: `look`, `small`, `large`, `fill`, `space`, and two that are only taken when
/// they are asked for: `pages`, all that a command opens, and `save`. Empty is all but these two. The name of a command
/// takes that one alone.
pub fn measure(board: &Path, draws: bool, only: &[&str]) -> Outcome<Report> {
    let scratch = std::env::temp_dir().join(format!("ecad-speed-{}", std::process::id()));
    let mut app = App::new(SIZE, 1.0, Arc::new(|| {}));
    // Unsaved work is kept safe in the real window too, which takes time.
    app.rescue = Some(Rescue::new(&scratch)?);
    app.depth.folder = crate::space::models_folder();
    let drawer = if draws { Drawer::new().ok() } else { None };
    let now = Instant::now();
    let run = Run { app, drawer, begin: now, pictures: Vec::new(), from: now, owed: Duration::ZERO, steps: Vec::new() };
    let wants = |group: &str| if only.is_empty() { GROUPS.contains(&group) } else { only.contains(&group) };
    let result = run.all(board.to_owned(), &scratch, &wants);
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

impl Run {
    fn all(mut self, board: PathBuf, scratch: &Path, wants: &dyn Fn(&str) -> bool) -> Outcome<Report> {
        self.begin();
        self.app.open(board.clone());
        let read = self.until(|a| !a.is_loading());
        let Some(doc) = self.app.doc.as_ref().filter(|d| !d.is_schematic()) else {
            return Err(self.app.notice.as_ref().map_or("this is no board", |n| n.text.as_str()).into());
        };
        let b = &doc.board;
        let layers = b.layers.iter().filter(|l| l.layer.is_copper()).count();
        let (parts, tracks, vias) = (b.footprints.len(), b.tracks.len(), b.vias.len());
        self.frame(Vec::new());
        self.end("open", "Open the board".to_owned(), Some(read));

        self.begin();
        let found = self.until(App::is_at_rest);
        self.end("arrive", "Open connections, mistakes and next steps after that".to_owned(), Some(found));

        if wants("look") {
            self.look();
        }
        let [small, large] = self.parts_to_move();
        for (part, keys) in [(small, ["small", "small-put", "small-undo"]), (large, ["large", "large-put", "large-undo"])] {
            if let Some(part) = part.filter(|_| wants(keys[0])) {
                self.drag(part, keys);
            }
        }

        if wants("fill") {
            self.begin();
            self.run(Command::Fill);
            let filled = self.until(|a| !a.is_filling());
            self.end("fill", "Fill all copper areas".to_owned(), Some(filled));
            self.until(App::is_at_rest);
        }
        if wants("space") {
            self.in_space();
        }
        self.pages(wants);
        if wants("save") {
            self.save(&board, scratch)?;
        }
        let card = self.drawer.as_ref().map(|d| d.name.clone());
        Ok(Report { parts, tracks, vias, layers, steps: self.steps, card, memory: memory() })
    }

    fn begin(&mut self) {
        self.pictures.clear();
        self.owed = Duration::ZERO;
        self.from = Instant::now();
    }

    /// Does what a key would do. The next picture is late by the time that it takes.
    fn run(&mut self, command: Command) {
        let from = Instant::now();
        self.app.run(command);
        self.owed += from.elapsed();
    }

    fn end(&mut self, key: &'static str, title: String, answered: Option<bool>) {
        let took = self.from.elapsed().as_secs_f64() * 1e3;
        let done = answered.map(|a| if a { took } else { f64::INFINITY });
        self.pictures.sort_by(f64::total_cmp);
        let held = self.pictures.last().copied().unwrap_or(0.0);
        let usual = self.pictures.get(self.pictures.len() / 2).copied().unwrap_or(0.0);
        eprintln!("{title}: {}{}", done.map_or(String::new(), |d| format!("{}, ", time(d))), time(held));
        self.steps.push(Step { key, title, held, usual, done });
    }

    /// One turn of the window: what came in, what is laid out for it, and what is sent to the card.
    fn frame(&mut self, events: Vec<Event>) {
        let from = Instant::now();
        self.app.update(events, self.begin.elapsed().as_secs_f64());
        self.app.requests.clear();
        let mut others = Duration::ZERO;
        if let Some(d) = &mut self.drawer {
            let view = d.texture.create_view(&Default::default());
            let before = d.stage.time_given();
            self.app.draw(&mut d.stage, &view);
            if d.is_program {
                others = d.stage.time_given() - before;
            }
        } else {
            // Drawing takes note of what changed. Otherwise the same change would be worked out for each picture.
            self.app.changed = Default::default();
        }
        let took = from.elapsed().saturating_sub(others) + std::mem::take(&mut self.owed);
        self.pictures.push(took.as_secs_f64() * 1e3);
        if let Some(d) = &self.drawer {
            // The card has as long as it wants: this is about the program, not about the card.
            let _ = d.stage.device().poll(wgpu::PollType::wait_indefinitely());
        }
        std::thread::sleep(PICTURE.saturating_sub(from.elapsed()));
    }

    fn until(&mut self, is_done: impl Fn(&App) -> bool) -> bool {
        let end = Instant::now() + LONGEST;
        loop {
            self.frame(Vec::new());
            if is_done(&self.app) {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
        }
    }

    /// Zooms in and out, shifts the board, and goes over it with the pointer.
    fn look(&mut self) {
        let [w, h] = SIZE.map(f64::from);
        let middle = [w * 0.5, h * 0.5];
        self.frame(vec![Event::Pointer(middle)]);
        self.begin();
        for i in 0..WAY {
            let notch = if i < WAY / 2 { 0.5 } else { -0.5 };
            self.frame(vec![Event::Wheel(notch)]);
        }
        for i in 0..WAY {
            let by = if i < WAY / 2 { 20.0 } else { -20.0 };
            self.frame(vec![Event::Scroll([by, by * 0.5])]);
        }
        self.end("look", "Zoom and shift".to_owned(), None);

        self.begin();
        for i in 0..WAY {
            let t = i as f64 / WAY as f64;
            self.frame(vec![Event::Pointer([w * (0.3 + 0.35 * t), h * (0.3 + 0.4 * t)])]);
        }
        self.end("point", "Go over it with the pointer".to_owned(), None);
        self.until(App::is_at_rest);
    }

    /// A small part with two pads in the middle of the board, and the one with the most pads.
    fn parts_to_move(&self) -> [Option<u32>; 2] {
        let Some(doc) = &self.app.doc else { return [None; 2] };
        let middle = crate::change::middle(doc.outline());
        let free = || (0u32..).zip(&doc.board.footprints).filter(|(i, _)| !doc.is_locked(Target::Part(*i)));
        let near = |f: &ecad_board::Footprint| f.transform.translate.distance_sq(middle);
        let small = free().filter(|(_, f)| f.pads.len() == 2 && f.pads.iter().all(|p| p.net.0 != 0));
        let small = small.min_by_key(|(i, f)| (near(f), *i)).map(|p| p.0);
        let large = free().max_by_key(|(i, f)| (f.pads.len(), std::cmp::Reverse(*i))).map(|p| p.0);
        [small, large]
    }

    /// Takes a part, moves it, puts it down and takes that back.
    fn drag(&mut self, part: u32, keys: [&'static str; 3]) {
        let Some(doc) = &self.app.doc else { return };
        let f = &doc.board.footprints[part as usize];
        let name = match (f.reference(), f.pads.len()) {
            ("", n) => format!("a part with {n} pads"),
            (name, n) => format!("{name} ({n} pads)"),
        };
        self.app.select(vec![Target::Part(part)]);
        self.run(Command::ZoomToSelection);
        self.until(App::is_at_rest);
        let [w, h] = SIZE.map(f64::from);
        let from = [w * 0.5, h * 0.5];
        self.frame(vec![Event::Pointer(from)]);

        self.begin();
        self.run(Command::Move);
        for i in 1..=WAY {
            let t = i as f64 / WAY as f64;
            self.frame(vec![Event::Pointer([from[0] + 130.0 * t, from[1] + 70.0 * t])]);
        }
        let rest = Instant::now();
        let answered = self.until(|a| !a.is_looking_for_clashes());
        let answer = if answered { rest.elapsed().as_secs_f64() * 1e3 } else { f64::INFINITY };
        self.end(keys[0], format!("Move {name}, with live checks"), None);
        if let Some(step) = self.steps.last_mut() {
            step.done = Some(answer);
        }

        self.begin();
        self.frame(vec![Event::Press(Button::Left)]);
        self.frame(vec![Event::Release(Button::Left)]);
        let down = self.until(|a| !a.is_landing() && a.in_motion().is_none());
        self.end(keys[1], format!("Put {name} down"), Some(down));
        // As somebody does who goes on at once, while the background is still busy with the change.
        self.wait(0.3);

        self.begin();
        self.run(Command::Undo);
        let back = self.until(|a| !a.is_landing());
        self.end(keys[2], format!("Take the move of {name} back"), Some(back));
        self.until(App::is_at_rest);
    }

    /// Everything on a board that a command opens, with its largest part selected. Whatever lays or moves things is
    /// measured by `ecad-compare --times`, as the command alone does the same.
    fn pages(&mut self, wants: &dyn Fn(&str) -> bool) {
        use crate::tools::Group::{Change, Check, Connect, Draw, Look, Make, Reuse, Simulate};
        const LONG_WORK: [Command; 7] = [
            Command::Whole,
            Command::Arrange,
            Command::Compare,
            Command::Update,
            Command::Route,
            Command::Repair,
            Command::Switch,
        ];
        let part = self.parts_to_move()[1];
        let is_wanted = |c: &Command| {
            [Draw, Change, Reuse, Connect, Check, Simulate, Look, Make].contains(&c.group()) && !LONG_WORK.contains(c) && (wants("pages") || wants(c.name()))
        };
        for &command in Command::ALL.iter().filter(|c| is_wanted(c)) {
            if self.app.on_schematic() {
                self.app.run(Command::Switch);
                self.until(App::is_at_rest);
            }
            self.app.select(part.map(Target::Part).into_iter().collect());
            if !command.fits(self.app.doc.as_ref()) {
                continue;
            }
            self.idle(LONGEST_PAGE);
            self.begin();
            self.run(command);
            let answered = self.idle(LONGEST_PAGE);
            let quiet = QUIET.as_secs_f64() * 1e3;
            self.end(command.name(), command.name().to_owned(), answered);
            if let Some(done) = self.steps.last_mut().and_then(|s| s.done.as_mut()) {
                *done = (*done - quiet).max(0.0);
            }
            // Leaves whatever was opened, and takes back what was done.
            for _ in 0..3 {
                self.frame(vec![Event::Key(Key::Escape)]);
            }
            self.app.question = None;
            for _ in 0..5 {
                if !self.app.is_unsaved() {
                    break;
                }
                self.app.run(Command::Undo);
                self.until(|a| !a.is_landing());
            }
        }
    }

    /// Until the program has nothing more to do, as far as the system tells how busy it is.
    fn idle(&mut self, longest: Duration) -> Option<bool> {
        let end = Instant::now() + longest;
        let (mut since, mut before) = (Instant::now(), busy()?);
        loop {
            self.frame(Vec::new());
            if since.elapsed() >= QUIET {
                // The pictures alone take a part of one processor.
                let now = busy()?;
                let share = (now - before) / since.elapsed().as_secs_f64();
                if share < 0.5 {
                    return Some(true);
                }
                (since, before) = (Instant::now(), now);
            }
            if Instant::now() > end {
                return Some(false);
            }
        }
    }

    /// Changes a copy of the board and saves it.
    fn save(&mut self, board: &Path, scratch: &Path) -> Outcome<()> {
        let folder = scratch.join("copy");
        std::fs::create_dir_all(&folder)?;
        let copy = folder.join(board.file_name().unwrap_or_default());
        for ending in ["kicad_pcb", "kicad_pro", "kicad_dru"] {
            let file = board.with_extension(ending);
            if file.exists() {
                std::fs::copy(&file, copy.with_extension(ending))?;
            }
        }
        self.app.doc = None;
        self.app.open(copy);
        self.until(|a| !a.is_loading());
        self.until(App::is_at_rest);
        for (key, title) in [("save", "Save a change"), ("save-again", "Save another one")] {
            self.app.select(self.parts_to_move()[0].map(Target::Part).into_iter().collect());
            self.run(Command::Turn);
            self.until(|a| !a.is_landing());
            self.until(App::is_at_rest);
            self.begin();
            self.run(Command::Save);
            let saved = self.until(|a| !a.is_unsaved());
            self.end(key, title.to_owned(), Some(saved));
        }
        Ok(())
    }

    fn wait(&mut self, seconds: f64) {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            self.frame(Vec::new());
        }
    }

    fn in_space(&mut self) {
        self.app.select(Vec::new());
        self.begin();
        self.run(Command::Space);
        let shown = self.until(|a| a.in_space() && a.depth.has_board());
        self.end("space", "Show it in 3D".to_owned(), Some(shown));
        self.begin();
        let read = self.until(|a| a.depth.waiting() == 0);
        self.end("models", "The models of the parts after that".to_owned(), Some(read));
        let [w, h] = SIZE.map(f64::from);
        self.frame(vec![Event::Pointer([w * 0.5, h * 0.5])]);
        self.frame(vec![Event::Press(Button::Middle)]);
        self.begin();
        for i in 0..WAY {
            let t = i as f64 / WAY as f64;
            self.frame(vec![Event::Pointer([w * (0.5 + 0.1 * t), h * (0.5 + 0.05 * t)])]);
        }
        self.end("turn", "Turn it in 3D".to_owned(), None);
        self.frame(vec![Event::Release(Button::Middle)]);
    }
}

/// If the program does next to nothing for so long, it has nothing to do.
const QUIET: Duration = Duration::from_millis(150);

/// How long this program has kept the processor busy so far, in seconds. `None` where the system does not tell.
fn busy() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // The name of the program can have spaces.
    let (_, rest) = stat.rsplit_once(')')?;
    let ticks: Vec<f64> = rest.split_whitespace().skip(11).take(2).filter_map(|t| t.parse().ok()).collect();
    Some(ticks.iter().sum::<f64>() / 100.0)
}

/// The most memory that it had at once, in megabytes.
fn memory() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
    Some(line.trim().trim_end_matches(" kB").parse::<f64>().ok()? / 1024.0)
}

impl App {
    fn is_filling(&self) -> bool {
        self.doc.as_ref().is_some_and(|d| d.filling.is_busy())
    }

    /// Nothing is being worked out any more, and nothing glides.
    fn is_at_rest(&self) -> bool {
        let is_reading = self.is_loading() || self.is_loading_other() || self.is_looking_for_loose();
        let is_looking = self.is_filling() || self.is_behind() || self.guide.is_asking() || self.advice.is_working();
        let is_kept = self.rescue.as_ref().is_none_or(Rescue::is_done);
        !(is_reading || is_looking || self.is_landing() || self.camera.moving()) && is_kept
    }
}

/// `ecad speed BOARD`.
pub fn run(words: &[String]) -> Result<(), String> {
    let mut board = None;
    let (mut json, mut draws) = (false, true);
    let mut only = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--json" => json = true,
            "--no-card" => draws = false,
            "--only" => only = words.next().ok_or(USE)?.split(',').collect(),
            w if !w.starts_with('-') && board.is_none() => board = Some(w),
            w => return Err(format!("{w} is not known here. {USE}")),
        }
    }
    let board = board.ok_or(USE)?;
    let report = measure(Path::new(board), draws, &only).map_err(|e| format!("{board}: {e}"))?;
    if json {
        println!("{}", report.json());
    } else {
        print!("{report}");
    }
    Ok(())
}

const USE: &str = "ecad speed BOARD [--json] [--no-card] [--only look,small,large,fill,space,pages,save]";

/// Such as `7 ms` or `1.3 s`.
fn time(ms: f64) -> String {
    match ms {
        t if t.is_infinite() => "never".to_owned(),
        t if t >= 999.5 => format!("{:.1} s", t / 1e3),
        t if t >= 9.95 => format!("{t:.0} ms"),
        t => format!("{t:.1} ms"),
    }
}

impl Report {
    fn json(&self) -> serde_json::Value {
        let step = |s: &Step| serde_json::json!({"key": s.key, "title": s.title, "held": s.held, "usual": s.usual, "done": s.done});
        serde_json::json!({
            "parts": self.parts, "tracks": self.tracks, "vias": self.vias, "layers": self.layers,
            "card": self.card, "memory": self.memory, "steps": self.steps.iter().map(step).collect::<Vec<_>>(),
        })
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Report { parts, tracks, vias, layers, .. } = self;
        writeln!(f, "{parts} parts, {tracks} tracks, {vias} vias, {layers} copper layers")?;
        writeln!(f, "\n{:<52} {:>10} {:>10} {:>10}", "", "answer", "longest", "picture")?;
        for s in &self.steps {
            let done = s.done.map(time).unwrap_or_default();
            let mark = if s.held > FELT { "  a wait" } else { "" };
            writeln!(f, "{:<52} {done:>10} {:>10} {:>10}{mark}", s.title, time(s.held), time(s.usual))?;
        }
        writeln!(f, "\nanswer: until it was there. longest: how long the window stood still at most, above {FELT} ms one")?;
        writeln!(f, "feels it. picture: the usual time to make one; a screen shows one each 16 ms.")?;
        if let Some(memory) = self.memory {
            writeln!(f, "The program had {memory:.0} MB of memory at most.")?;
        }
        match &self.card {
            Some(card) => writeln!(f, "The time that the graphics card itself needs is not in it ({card})."),
            None => writeln!(f, "Without a graphics card, so sending the pictures is not in it."),
        }
    }
}

/// The command `ecad` with all that needs the window's own half, which the command alone doesn't have.
pub fn or_command() -> std::process::ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let Some((_, rest)) = words.split_first().filter(|w| w.0 == "speed") else { return ecad_cli::run() };
    match run(rest) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}