//! A circuit board in a tab: the board app, given the hands, the keys and the time of the CAD window.
use app::files::Old;
use app::guest::{Dress, Guest, Input, Maker, Portrait, Press, View, Wish};
use app::manual::Page;
use app_draw::{Gpu, Size};
use app_ui::el::Cursor;
use app_ui::scene::PIC;
use app_ui::ui::Key;
use ecad_app::app::Command;
use app_doc::case::Look;
use ecad_app::fit_case::{Order, Place, Plug, Spot};
use ecad_app::desk::{self, Around, Call, Desk, Mail};
use ecad_app::gpu::Stage;
use ecad_app::input::{self, Button, Event, Side};
use ecad_app::looking::Looking;
use ecad_app::question::Next;
use ecad_app::theme::Shade;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::sync::mpsc::{Receiver, channel};
use std::time::UNIX_EPOCH;

/// Files of KiCad. Those of other programs are taken too, and become a project of KiCad first.
const OURS: [&str; 5] = ["kicad_pro", "kicad_pcb", "kicad_sch", "pro", "sch"];

#[derive(Default)]
pub struct Boards {
    around: Around,
    /// Nothing can be changed, only looked at.
    look: bool,
}
impl Boards { pub fn new(look: bool) -> Self { Self { look, ..Self::default() } } }

impl Maker for Boards {
    fn what(&self) -> &'static str { "circuit board" }
    fn takes(&self, p: &Path) -> bool {
        // a whole folder of another program
        if p.is_dir() { return true; }
        let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        self.ends().iter().any(|e| e.to_lowercase() == end)
    }
    fn ends(&self) -> Vec<String> { OURS.iter().chain(ecad_formats::ENDINGS).map(|e| (*e).to_string()).collect() }
    fn make(&mut self, p: Option<&Path>, new: bool, ring: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> {
        Box::new(Board::new(self.around.clone(), p, new, self.look, ring))
    }
    fn shown(&mut self) { ecad_app::start::shown(); }
    fn starts(&self) -> Vec<(&'static str, &'static str)> { vec![("play", "Build your first board"), ("import", "Bring over a folder")] }
    fn start(&mut self, i: usize, ring: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> {
        // without a file it shows what one can learn with, and all other ways to begin
        let mut b = Board::new(self.around.clone(), None, false, self.look, ring);
        if i == 1 { b.desk.app.run(Command::Bring); }
        Box::new(b)
    }
    fn recent(&self) -> Box<dyn FnOnce() -> Vec<Old> + Send> {
        Box::new(|| ecad_app::recent::load().into_iter().map(|p| Old { name: stem(&p), when: changed(&p), path: p, guest: true }).collect())
    }
    fn forget(&mut self, p: &Path) { ecad_app::recent::forget(p); }
    fn portrait(&self) -> Option<Portrait> {
        Some(Arc::new(|p, dark| {
            let t = if dark { &app::theme::DARK } else { &app::theme::LIGHT };
            let ground = [0, 1, 2].map(|i| (t.shelf.0[i] * 255.0).round() as u8);
            desk::picture(p, PIC.into(), if dark { Shade::Dark } else { Shade::Light }, ground)
        }))
    }
    fn window(&mut self, w: &Arc<winit::window::Window>, i: &wgpu::Instance) {
        self.around = Around { window: Some(w.clone()), instance: Some(i.clone()), card: None };
    }
    fn renewal(&mut self, alone: bool, ring: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn app::renew::Renewal>> { Some(Box::new(crate::renew::Renews::begin(alone, ring)?)) }
    fn told(&mut self) -> Option<app::set::Uses> {
        let home = crate::renew::installed()?.home;
        let told = crate::chosen::read(&home);
        // only right after a setup: later on a folder like this is a version on its way
        if cfg!(windows) && told == Some(app::set::Uses::Boards) { crate::chosen::tidy(&home); }
        told
    }
    fn lost(&self) -> bool { desk::has_lost_work() }
    fn guides(&self) -> Vec<Page> { guides() }
}

/// The guides of both at once, and those of the board app. The CAD app adds its own.
pub fn guides() -> Vec<Page> { ALL.clone() }
static ALL: LazyLock<Vec<Page>> = LazyLock::new(|| {
    let own = |id, group, text| Page { id, group, text };
    let mut l = vec![
        own("README.md", "Start", include_str!("../../../docs/guide/README.md")),
        own("install.md", "Start", include_str!("../../../docs/guide/install.md")),
        own("board-and-case.md", "Start", include_str!("../../../docs/guide/board-and-case.md")),
    ];
    l.extend(ecad_app::manual::PAGES.iter().map(|&(name, text)| Page {
        id: String::leak(format!("boards/{name}")),
        group: if name == "keys.md" { "Look up" } else { "Circuit boards" },
        text,
    }));
    l
});

fn stem(p: &Path) -> String { p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()) }
/// When the board or its schematic was changed last, in seconds since 1970.
fn changed(p: &Path) -> u64 {
    let of = |e: &str| std::fs::metadata(p.with_extension(e)).and_then(|m| m.modified()).ok()?.duration_since(UNIX_EPOCH).ok();
    of("kicad_pcb").max(of("kicad_sch")).map_or(0, |d| d.as_secs())
}

pub struct Board {
    desk: Desk,
    calls: Receiver<Call>,
    /// Something came that the app has not worked on.
    due: bool,
    /// When the app changes something by itself, in milliseconds.
    next: Option<f64>,
    now: f64,
    wishes: Vec<Wish>,
}

impl Board {
    pub fn new(around: Around, p: Option<&Path>, new: bool, look: bool, ring: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (send, calls) = channel();
        let mail: Mail = Arc::new(move |c| if send.send(c).is_ok() { ring() });
        let mut desk = Desk::new([1200, 800], 1.0, around, mail);
        desk.app.inside = true;
        // so that `ecad show FILE` knows when it is there
        desk.open_house();
        if look { desk.app.looking = Looking::Chosen; }
        match p {
            Some(p) if p.is_dir() => desk.push(Event::File(p.to_path_buf())),
            Some(p) if new => desk.app.open_new(p.to_path_buf()),
            Some(p) => desk.app.open(p.to_path_buf()),
            None if new => desk.app.run(Command::New),
            None => {}
        }
        Self { desk, calls, due: true, next: None, now: 0.0, wishes: vec![] }
    }
    pub fn desk(&mut self) -> &mut Desk { &mut self.desk }

    fn turn(&mut self) {
        self.due = false;
        for w in self.desk.turn(self.now / 1e3) {
            match w {
                desk::Wish::Title(_) => {}
                desk::Wish::Close => self.wishes.push(Wish::Close),
                desk::Wish::Home => self.wishes.push(Wish::Home),
                desk::Wish::Shade(s) => self.wishes.push(Wish::Dress(Dress { dark: s != Shade::Light, clear: s == Shade::Strong })),
                desk::Wish::Problem => self.wishes.push(Wish::Problem),
                desk::Wish::Fault => self.wishes.push(Wish::Fault),
                desk::Wish::Newer => self.wishes.push(Wish::Newer),
                desk::Wish::Beside(b) => self.wishes.push(Wish::Beside(b.path, b.is_new)),
            }
        }
        self.next = self.desk.app.next_change().map(|s| self.now + s * 1e3);
    }
    fn push(&mut self, e: Event) { self.desk.push(e); self.due = true; }
}
impl Drop for Board { fn drop(&mut self) { self.desk.end(); } }

/// What the case wants, in the words of the board app: edges of the board, and places from its left and upper end.
fn order(o: &app_case::Order) -> Order {
    let edge = |l: Look| match l { Look::Right => 0, Look::Back | Look::Up => 1, Look::Left => 2, Look::Front => 3 };
    Order { size: o.size, tall: [o.tall, None], plugs: o.plugs.iter().map(|m| Plug { part: m.id.clone(), by: m.by, to: Place { spot: Some(Spot::Edge(edge(m.to), m.along)), ..Place::default() } }).collect() }
}

fn key(p: Press) -> input::Key {
    use input::Key as K;
    match p {
        Press::F(n) => K::F(n),
        Press::Key(k) => match k {
            Key::Enter => K::Enter, Key::Escape => K::Escape, Key::Tab => K::Tab, Key::Left => K::Left, Key::Right => K::Right, Key::Up => K::Up, Key::Down => K::Down,
            Key::Home => K::Home, Key::End => K::End, Key::PageUp => K::PageUp, Key::PageDown => K::PageDown, Key::Backspace => K::Backspace, Key::Delete => K::Delete, Key::Space => K::Space,
            Key::Char(c) => K::Letter(c),
        },
    }
}
fn button(b: u8) -> Button { match b { 1 => Button::Middle, 2 => Button::Right, 3 => Button::Back, 4 => Button::Forward, _ => Button::Left } }

impl Guest for Board {
    fn name(&self) -> String { self.desk.app.doc.as_ref().map_or_else(|| "Circuit boards".into(), |d| d.name()) }
    fn unsaved(&self) -> bool { self.desk.app.is_unsaved() }
    fn path(&self) -> Option<PathBuf> { self.desk.app.doc.as_ref().map(|d| d.path.clone()) }
    // the board, its schematic and the project belong together
    fn shows(&self, p: &Path) -> bool { self.path().is_some_and(|own| own.with_extension("") == p.with_extension("")) }
    fn board(&self) -> Option<PathBuf> { self.path().map(|p| p.with_extension(app_board::END)).filter(|p| p.is_file()) }
    fn fit(&mut self, o: &app_case::Order) { self.desk.app.fit_case(order(o)); self.due = true; }
    fn room(&mut self, s: Size, scale: f64) { self.push(Event::Scale(scale)); self.push(Event::Resize([s.w, s.h])); }
    fn dress(&mut self, d: Dress) { self.desk.app.wear_as(if d.clear && d.dark { Shade::Strong } else if d.dark { Shade::Dark } else { Shade::Light }); self.due = true; }
    fn input(&mut self, i: Input) {
        self.push(match i {
            Input::At(x, y) => Event::Pointer([x, y]), Input::Left => Event::PointerLeft, Input::Down(b) => Event::Press(button(b)), Input::Up(b) => Event::Release(button(b)),
            Input::Wheel(n) => Event::Wheel(n), Input::Scroll(x, y) => Event::Scroll([x, y]), Input::Pinch(k) => Event::Pinch(k),
            Input::Fly { at, turn, go, zoom, free } => Event::Fly(input::Fly { at: at.map(|(x, y)| [x, y]), turn, go: [go.0, go.1], zoom, is_free: free }),
            Input::Look(v) => Event::Look(match v { View::All => Side::All, View::Top => Side::Top, View::Front => Side::Front, View::Left => Side::Left, View::Right => Side::Right, View::Corner => Side::Corner }),
            Input::Key(k) => Event::Key(key(k)), Input::KeyUp(k) => Event::KeyUp(key(k)), Input::Text(t) => Event::Text(t),
            Input::Mods(m) => Event::Mods(input::Mods { command: m.ctrl, shift: m.shift, alt: m.alt }),
            Input::Over(o) => Event::FileOver(o), Input::File(p) => Event::File(p), Input::Away => Event::LostFocus,
        });
    }
    fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        while let Ok(c) = self.calls.try_recv() { self.desk.hear(c); self.due = true; }
        if !self.due && self.next.is_none_or(|t| t > now) { return false; }
        self.turn();
        true
    }
    fn wake(&self) -> Option<f64> { if self.due { Some(self.now) } else { self.next } }
    fn busy(&self) -> bool { let a = &self.desk.app; self.due || a.is_loading() || a.is_to_follow() || a.works_on().is_some() }
    fn at_work(&self) -> Option<String> { self.desk.app.at_work().map(String::from) }
    fn wishes(&mut self) -> Vec<Wish> { std::mem::take(&mut self.wishes) }
    fn draw(&mut self, g: &Gpu, to: &wgpu::TextureView) {
        self.desk.stage.get_or_insert_with(|| Stage::new(g.device.clone(), g.queue.clone(), wgpu::TextureFormat::Rgba8Unorm));
        // what came from other threads is only in the picture after this one
        self.due |= self.desk.draw(to);
    }
    fn fresh_card(&mut self) { self.desk.stage = None; self.due = true; }
    fn cursor(&self) -> Cursor {
        match self.desk.app.ui.cursor { input::Cursor::Arrow => Cursor::Arrow, input::Cursor::Hand => Cursor::Hand, input::Cursor::Grabbing => Cursor::Grabbing, input::Cursor::Cross => Cursor::Cross, input::Cursor::Text => Cursor::Text }
    }
    // it takes its letters from the keys, also those put together from several
    fn typing(&self) -> bool { false }
    fn lists(&self) -> bool { self.desk.app.over_ui() }
    fn find(&mut self) { self.desk.app.run(Command::Search); self.due = true; }
    fn leave(&mut self) { self.desk.app.leave(Next::Close); self.turn(); }
    fn asks(&self) -> bool { self.desk.app.question.is_some() }
}
