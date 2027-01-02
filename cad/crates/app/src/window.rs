//! The real window. It passes on what the mouse and the keyboard do, shows what `Front` draws, and sleeps when nothing happens.
use ecad_say::{Said, say};
use crate::who;
use ecad_access::window::{Heard, Voice};
use crate::app::Want;
use crate::desktop::Asks;
use crate::fault::guard;
use crate::front::{Front, LEAST, png};
use crate::fingers::Tip;
use crate::guest::{Input, Press};
use crate::set::{Card, Homes, Settings};
use app_draw::{Draw, Gpu, Power, Size};
use app_ui::el::{Cursor, Mods};
use app_ui::geom::pt;
use app_ui::ui::{Clipboard, Key};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinKey, KeyCode, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
#[cfg(target_os = "linux")]
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

/// What other threads tell the window.
pub enum News {
    /** Something was built or read. */ Ready, /** From a screen reader. */ Access(Heard), Asks(Asks),
    /** A file was opened with this program. */ #[cfg(target_os = "macos")] Open(std::path::PathBuf),
    /** A key as the menus write it, from the menu of a Mac. */ #[cfg(target_os = "macos")] Press(String),
    /** The program is to end. */ #[cfg(target_os = "macos")] Quit,
}

impl From<Heard> for News { fn from(h: Heard) -> Self { News::Access(h) } }

/// How near to the edge the window can be pulled larger.
const EDGE: f64 = 6.0;
/// A picture that was asked for and does not come within so many milliseconds is not waited for.
const LATE: f64 = 60.0;
/// Milliseconds without a hand on the mouse before small pictures are made.
const REST: f64 = 2500.0;
/// The same before the card is made ready for more than what is shown. Each piece can take a tenth of a second.
const CALM: f64 = 150.0;

/// What Linux has to bring for the keyboard. Without it winit would only panic, with the name of a file that says nothing to most people.
#[cfg(target_os = "linux")]
fn keyboard() -> Result<(), Said> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) || std::env::var_os("WAYLAND_SOCKET").is_some_and(|v| !v.is_empty());
    let lacks = |lib: &str, debian: &str| Err(say!("A part of Linux for the keyboard is missing: {lib}.\nOn Ubuntu or Debian: sudo apt install {debian}\nOn Fedora: sudo dnf install {lib}\nThen start it again."));
    if xkbcommon_dl::xkbcommon_option().is_none() { return lacks("libxkbcommon", "libxkbcommon0"); }
    if !wayland && xkbcommon_dl::x11::xkbcommon_x11_option().is_none() { return lacks("libxkbcommon-x11", "libxkbcommon-x11-0"); }
    Ok(())
}

pub fn open(set: Settings, homes: Homes, power: Power, ready: Box<Ready>) -> Result<(), Said> {
    #[cfg(target_os = "linux")]
    keyboard()?;
    let mut l = EventLoop::<News>::with_user_event();
    // it has one of its own
    #[cfg(target_os = "macos")] winit::platform::macos::EventLoopBuilderExtMacOS::with_default_menu(&mut l, false);
    // Windows says only there that two fingers were spread, and every other message goes on its usual way
    #[cfg(windows)] #[allow(unsafe_code)] winit::platform::windows::EventLoopBuilderExtWindows::with_msg_hook(&mut l, |m| unsafe { app_pad::windows::heed(m) });
    let l = l.build().map_err(|e| say!("no screen to open a window on: {e}"))?;
    let mail = l.create_proxy();
    #[cfg(target_os = "macos")] crate::mac::attend(mail.clone());
    let q = mail.clone();
    crate::desktop::listen(move |d| { let _ = q.send_event(News::Asks(d)); });
    let mut p = Program { begin: Some(Begin { set, homes, power, ready }), mail, win: None, failed: None, asks: None, files: vec![] };
    l.run_app(&mut p).map_err(|e| e.to_string())?;
    p.failed.map_or(Ok(()), Err)
}

/// What is opened first. The window and the graphics are for guests that open windows of their own.
pub type Ready = dyn FnOnce(Front, Option<(&Arc<Window>, &wgpu::Instance)>) -> Front;
struct Begin { set: Settings, homes: Homes, power: Power, ready: Box<Ready> }
struct Program { begin: Option<Begin>, mail: EventLoopProxy<News>, win: Option<Win>, failed: Option<Said>, asks: Option<Asks>, /** Opened before there is a window. */ files: Vec<std::path::PathBuf> }

struct Win {
    /// Goes before the window does.
    voice: Voice,
    window: Arc<Window>, instance: wgpu::Instance, surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration, draw: Draw, power: Power, /** What the settings said when the card was chosen last. */ picked: Card,
    front: Front,
    /// The corners can show what lies behind the window.
    clear: bool,
    at: PhysicalPosition<f64>, edge: Option<ResizeDirection>,
    icon: CursorIcon, title: String, ime: bool, spot: Option<app_ui::geom::Rect>,
    /// When a hand was on the mouse or the keyboard last.
    touched: f64,
    /// When something went wrong in the last seconds.
    falls: Vec<Instant>,
    /// A picture has been asked for at this time and not been made yet. Until then nothing has to be worked out again:
    /// a fast mouse moves many times for one picture.
    asked: Option<f64>,
    /// Something still moved when the last picture was made.
    busy: bool,
    seen: bool,
    /// The first picture has been shown.
    shown: bool,
    /// The card has everything ready for 3D pictures.
    warm: bool,
    /// On a Mac a click with Control held is one with the right button, until it is let go.
    control: bool, right: bool,
    /// Tells fingers from a wheel, and hears when they are spread.
    pad: app_pad::Pad,
}

/// Copying and pasting: on Wayland through the window's own connection, elsewhere the usual way.
enum Clip { #[cfg(target_os = "linux")] Wayland(smithay_clipboard::Clipboard), Other(arboard::Clipboard), None }
impl Clip {
    #[allow(unsafe_code)]
    fn new(l: &ActiveEventLoop) -> Self {
        #[cfg(target_os = "linux")]
        if let Ok(h) = l.display_handle() && let RawDisplayHandle::Wayland(w) = h.as_raw() {
            // the display lives as long as the event loop, and the clipboard is dropped with the window before it
            return Clip::Wayland(unsafe { smithay_clipboard::Clipboard::new(w.display.as_ptr()) });
        }
        let _ = l;
        arboard::Clipboard::new().map_or(Clip::None, Clip::Other)
    }
}
impl Clipboard for Clip {
    fn get(&mut self) -> Option<String> { match self { #[cfg(target_os = "linux")] Clip::Wayland(c) => c.load().ok(), Clip::Other(c) => c.get_text().ok(), Clip::None => None } }
    fn set(&mut self, t: String) { match self { #[cfg(target_os = "linux")] Clip::Wayland(c) => c.store(t), Clip::Other(c) => { c.set_text(t).ok(); } Clip::None => {} } }
}

impl ApplicationHandler<News> for Program {
    fn resumed(&mut self, l: &ActiveEventLoop) {
        let Some(b) = self.begin.take() else { return };
        match Win::new(l, b, self.mail.clone(), self.asks) { Ok(w) => self.win = Some(w), Err(e) => { self.failed = Some(e); l.exit(); } }
        for p in std::mem::take(&mut self.files) { self.safe(l, |w| { w.front.dropped(p); w.after(l); }); }
    }
    fn user_event(&mut self, l: &ActiveEventLoop, n: News) {
        if let News::Asks(d) = n { self.asks = Some(d); }
        #[cfg(target_os = "macos")] if self.win.is_none() && let News::Open(p) = n { self.files.push(p); return; }
        self.safe(l, |w| {
            match n {
                News::Ready => {}
                News::Access(h) => w.heard(&h),
                News::Asks(d) => w.front.app.desktop_asks(d),
                #[cfg(target_os = "macos")] News::Open(p) => w.front.dropped(p),
                #[cfg(target_os = "macos")] News::Press(k) => w.front.press(&k),
                #[cfg(target_os = "macos")] News::Quit => w.front.app.close(),
            }
            w.after(l);
        });
    }
    fn window_event(&mut self, l: &ActiveEventLoop, _: WindowId, e: WindowEvent) { self.safe(l, |w| w.event(l, e)); }
    fn about_to_wait(&mut self, l: &ActiveEventLoop) { self.safe(l, |w| w.after(l)); }
    // the clipboard and the picture have to go before the connection to the screen does
    fn exiting(&mut self, _: &ActiveEventLoop) { self.win = None; }
}

impl Program {
    /// A mistake in the program does not take the window with it.
    fn safe(&mut self, l: &ActiveEventLoop, f: impl FnOnce(&mut Win)) {
        let Some(w) = &mut self.win else { return };
        let Err(p) = guard(say!("in the window"), || f(w)) else { return };
        let now = Instant::now();
        w.falls.retain(|t| now.duration_since(*t) < Duration::from_secs(5));
        w.falls.push(now);
        // again and again: it does not get out of it by itself
        if w.falls.len() > 3 {
            let _ = guard(say!("while saving at the end"), || w.front.app.save_all());
            crate::fault::ends();
            self.failed = Some(say!("something went wrong inside the program"));
            l.exit();
            return;
        }
        w.front.app.stumbled(p);
        w.window.request_redraw();
    }
}

/// What tells of the trackpad, for this kind of screen.
#[allow(unsafe_code, unused_variables)]
fn pad_of(l: &ActiveEventLoop, w: &Window, ring: Arc<dyn Fn() + Send + Sync>) -> app_pad::Pad {
    #[cfg(target_os = "linux")]
    {
        // the display lives as long as the event loop, and the window goes before it
        if let Ok(h) = l.display_handle() && let RawDisplayHandle::Wayland(d) = h.as_raw() { return unsafe { app_pad::Pad::wayland(d.display.as_ptr()) }; }
        let id = match w.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Xlib(h)) => h.window as u32, Ok(RawWindowHandle::Xcb(h)) => h.window.get(), _ => return app_pad::Pad::default() };
        return app_pad::Pad::x11(id, move || ring());
    }
    #[allow(unreachable_code)]
    app_pad::Pad::default()
}
fn on_wayland(w: &impl HasDisplayHandle) -> bool { w.display_handle().is_ok_and(|h| matches!(h.as_raw(), RawDisplayHandle::Wayland(_))) }
fn icon_of(c: Cursor) -> CursorIcon {
    match c { Cursor::Same | Cursor::Arrow => CursorIcon::Default, Cursor::Hand => CursorIcon::Pointer, Cursor::Text => CursorIcon::Text, Cursor::Slide => CursorIcon::EwResize, Cursor::SlideUp => CursorIcon::NsResize, Cursor::Grab => CursorIcon::Grab, Cursor::Grabbing => CursorIcon::Grabbing, Cursor::Move => CursorIcon::Move, Cursor::Cross => CursorIcon::Crosshair, Cursor::No => CursorIcon::NotAllowed }
}
fn edge_icon(d: ResizeDirection) -> CursorIcon {
    use ResizeDirection::*;
    match d { East | West => CursorIcon::EwResize, North | South => CursorIcon::NsResize, NorthEast | SouthWest => CursorIcon::NeswResize, NorthWest | SouthEast => CursorIcon::NwseResize }
}
/// A key for a guest: as it is written on the keyboard in use, without what Shift makes of it.
fn press_of(e: &KeyEvent) -> Option<Press> {
    use NamedKey as N;
    Some(match e.logical_key.clone() {
        WinKey::Named(n) => match n {
            N::Enter => Press::Key(Key::Enter), N::Escape => Press::Key(Key::Escape), N::Tab => Press::Key(Key::Tab), N::Space => Press::Key(Key::Space), N::Backspace => Press::Key(Key::Backspace), N::Delete => Press::Key(Key::Delete),
            N::ArrowLeft => Press::Key(Key::Left), N::ArrowRight => Press::Key(Key::Right), N::ArrowUp => Press::Key(Key::Up), N::ArrowDown => Press::Key(Key::Down), N::Home => Press::Key(Key::Home), N::End => Press::Key(Key::End), N::PageUp => Press::Key(Key::PageUp), N::PageDown => Press::Key(Key::PageDown),
            N::F1 => Press::F(1), N::F2 => Press::F(2), N::F3 => Press::F(3), N::F4 => Press::F(4), N::F5 => Press::F(5), N::F6 => Press::F(6), N::F7 => Press::F(7), N::F8 => Press::F(8), N::F9 => Press::F(9), N::F10 => Press::F(10), N::F11 => Press::F(11), N::F12 => Press::F(12),
            _ => return None,
        },
        WinKey::Character(s) => { let c = s.chars().next()?.to_lowercase().next()?; Press::Key(Key::Char(if c.is_ascii() { c } else { letter(e.physical_key).unwrap_or(c) })) }
        _ => return None,
    })
}
/// The letter a key has on an English keyboard, so that shortcuts work with every alphabet.
fn letter(k: PhysicalKey) -> Option<char> {
    let PhysicalKey::Code(c) = k else { return None };
    const L: [(KeyCode, char); 26] = [(KeyCode::KeyA, 'a'), (KeyCode::KeyB, 'b'), (KeyCode::KeyC, 'c'), (KeyCode::KeyD, 'd'), (KeyCode::KeyE, 'e'), (KeyCode::KeyF, 'f'), (KeyCode::KeyG, 'g'), (KeyCode::KeyH, 'h'), (KeyCode::KeyI, 'i'), (KeyCode::KeyJ, 'j'), (KeyCode::KeyK, 'k'), (KeyCode::KeyL, 'l'), (KeyCode::KeyM, 'm'), (KeyCode::KeyN, 'n'), (KeyCode::KeyO, 'o'), (KeyCode::KeyP, 'p'), (KeyCode::KeyQ, 'q'), (KeyCode::KeyR, 'r'), (KeyCode::KeyS, 's'), (KeyCode::KeyT, 't'), (KeyCode::KeyU, 'u'), (KeyCode::KeyV, 'v'), (KeyCode::KeyW, 'w'), (KeyCode::KeyX, 'x'), (KeyCode::KeyY, 'y'), (KeyCode::KeyZ, 'z')];
    L.iter().find(|x| x.0 == c).map(|x| x.1)
}
fn best(l: &[wgpu::TextureFormat]) -> wgpu::TextureFormat { use wgpu::TextureFormat::*; [Bgra8Unorm, Rgba8Unorm].into_iter().find(|f| l.contains(f)).or(l.first().copied()).unwrap_or(Bgra8Unorm) }

impl Win {
    fn new(l: &ActiveEventLoop, b: Begin, mail: EventLoopProxy<News>, asks: Option<Asks>) -> Result<Self, Said> {
        let screen = l.primary_monitor().or_else(|| l.available_monitors().next()).map(|m| m.size().to_logical::<f64>(m.scale_factor()));
        let most = screen.map_or((1600.0, 940.0), |s| ((s.width * 0.94).max(800.0), (s.height * 0.88).max(560.0)));
        let mut a = Window::default_attributes().with_title(who().name).with_decorations(false).with_transparent(true).with_visible(false).with_inner_size(LogicalSize::new(1600f64.min(most.0), 940f64.min(most.1))).with_min_inner_size(LogicalSize::new(LEAST.0, LEAST.1));
        #[cfg(target_os = "linux")]
        { a = winit::platform::wayland::WindowAttributesExtWayland::with_name(a, who().id, ""); a = winit::platform::x11::WindowAttributesExtX11::with_name(a, who().id, who().id); }
        // a Mac draws the frame and its three buttons itself, over the bar of the program
        #[cfg(target_os = "macos")]
        { use winit::platform::macos::WindowAttributesExtMacOS; a = a.with_decorations(true).with_transparent(false).with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true); }
        if b.set.full { a = a.with_maximized(true); }
        let window = Arc::new(l.create_window(a).map_err(|e| say!("no window: {e}"))?);
        let voice = Voice::new(l, &window, mail.clone());
        window.set_visible(true);
        crate::done("window");
        #[cfg(target_os = "macos")] crate::mac::menu();
        let (power, picked, size, paced) = (b.power, b.set.card, window.inner_size(), on_wayland(&*window));
        let way = Gpu::way(&window);
        // the graphics card and the letters are made ready at the same time
        let (drawn, front) = std::thread::scope(|s| {
            let card = s.spawn(|| -> Result<_, Said> {
                let (instance, surface, gpu) = Gpu::for_window(way, &window, power)?;
                crate::done(&format!("graphics card found: {}", gpu.card.name));
                let (config, clear) = configure(&gpu, &surface, size, paced);
                let d = Draw::new(gpu, config.format);
                crate::done("graphics card ready");
                Ok((instance, surface, d, config, clear))
            });
            let mut f = Front::new(b.set, b.homes, Box::new(Clip::new(l)));
            crate::done("letters ready");
            if let Ok(f) = &mut f { if let Some(d) = asks { f.app.desktop_asks(d); } let ring = mail.clone(); f.app.guests_ring(Arc::new(move || { let _ = ring.send_event(News::Ready); })); f.app.worker.on_ready(move || { let _ = mail.send_event(News::Ready); }); }
            (card.join().map_err(|_| say!("the graphics card gave up")).and_then(|r| r), f)
        });
        let ((instance, surface, draw, config, clear), mut front) = (drawn?, front?);
        (front.app.card, front.app.card_sleeps) = (card_name(&draw), crate::sleeper::sleeps());
        front.app.pace = Some(Default::default());
        let ring = front.app.ring_of_guests();
        front.app.puck.from = Some(app_puck::listen(move || ring()));
        let pad = pad_of(l, &window, front.app.ring_of_guests());
        let front = (b.ready)(front, Some((&window, &instance)));
        let mut w = Self { voice, window, instance, surface, config, draw, power, picked, front, clear, at: PhysicalPosition::new(-1.0, -1.0), edge: None, icon: CursorIcon::Default, title: String::new(), ime: false, spot: None, touched: 0.0, falls: vec![], asked: None, busy: false, seen: true, shown: false, warm: false, control: false, right: false, pad };
        w.sized(size);
        w.after(l);
        Ok(w)
    }

    fn sized(&mut self, s: PhysicalSize<u32>) {
        if s.width == 0 || s.height == 0 { return; }
        if (self.config.width, self.config.height) != (s.width, s.height) || !self.seen { (self.config.width, self.config.height) = (s.width, s.height); self.surface.configure(&self.draw.gpu.device, &self.config); }
        let full = self.window.is_maximized() || self.window.fullscreen().is_some();
        (self.front.app.full, self.front.app.framed, self.front.app.set.full) = (full, !full && self.clear, full);
        self.front.resize(Size { w: s.width, h: s.height }, self.window.scale_factor());
        #[cfg(target_os = "macos")]
        { self.front.app.lights = self.window.fullscreen().is_none(); self.lights(); }
        self.front.app.dirty = true;
        self.ask();
    }
    /// The three buttons of a Mac stand in the middle of the bar, which is higher than the one of other programs.
    #[cfg(target_os = "macos")]
    fn lights(&self) { if self.front.app.lights { crate::mac::lights(&self.window, f64::from(crate::app::BAR) * f64::from(self.front.ui.scale) / self.window.scale_factor()); } }
    fn ask(&mut self) { if self.asked.is_none() { self.asked = Some(self.front.now()); } self.window.request_redraw(); }

    /// Something came from a screen reader, or it is the first time that one asks.
    fn heard(&mut self, h: &Heard) {
        let ask = self.voice.heard(h);
        if self.voice.listens() != self.front.app.listens { self.front.app.listens = self.voice.listens(); self.front.app.dirty = true; }
        if let Some(a) = ask { self.touch(); self.front.asked(&a); }
    }
    fn event(&mut self, l: &ActiveEventLoop, e: WindowEvent) {
        self.voice.event(&self.window, &e);
        let k = self.front.ui.scale as f64;
        match e {
            WindowEvent::CloseRequested => self.front.app.close(),
            WindowEvent::Resized(s) => self.sized(s),
            WindowEvent::ScaleFactorChanged { .. } => { let s = self.window.inner_size(); self.sized(s); }
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Occluded(o) => { self.seen = !o; if self.seen { self.ask(); } }
            WindowEvent::Focused(f) => { self.front.app.active = f; if !f { self.front.away(); } #[cfg(target_os = "macos")] { self.lights(); self.front.app.desktop_asks(crate::mac::asks()); } }
            #[cfg(target_os = "macos")] WindowEvent::ThemeChanged(_) => { self.lights(); self.front.app.desktop_asks(crate::mac::asks()); }
            WindowEvent::ModifiersChanged(m) => { let m = m.state(); self.control = m.control_key(); self.front.mods(Mods { shift: m.shift_key(), ctrl: m.control_key() || m.super_key() && cfg!(target_os = "macos"), alt: m.alt_key() }); if !self.front.ui.pressed() && self.at.x >= 0.0 { self.front.moved(pt((self.at.x / k) as f32, (self.at.y / k) as f32)); } }
            WindowEvent::CursorMoved { position, .. } => { self.touch(); self.at = position; self.edge = self.edge_at(); if self.edge.is_none() || self.front.ui.pressed() { self.front.moved(pt((position.x / k) as f32, (position.y / k) as f32)); } }
            WindowEvent::CursorLeft { .. } => { self.at = PhysicalPosition::new(-1.0, -1.0); self.edge = None; self.front.left(); }
            WindowEvent::MouseInput { state, button, .. } => {
                self.touch();
                let b = match button {
                    MouseButton::Left if cfg!(target_os = "macos") && if state == ElementState::Pressed { self.right = self.control && self.edge.is_none(); self.right } else { std::mem::take(&mut self.right) } => 2,
                    MouseButton::Left => 0, MouseButton::Middle => 1, MouseButton::Right => 2, _ => return };
                if state == ElementState::Pressed { if b == 0 && let Some(d) = self.edge { let _ = self.window.drag_resize_window(d); return; } self.front.down(b); } else { self.front.release(b); }
            }
            WindowEvent::MouseWheel { delta, .. } => { self.touch(); self.scrolled(delta); }
            WindowEvent::PinchGesture { delta, .. } => { self.touch(); self.front.spread(1.0 + delta); }
            WindowEvent::Touch(t) => {
                use winit::event::TouchPhase as P;
                self.touch();
                let p = pt((t.location.x / k) as f32, (t.location.y / k) as f32);
                self.front.touch(t.id, match t.phase { P::Started => Tip::Down, P::Moved => Tip::Move, P::Ended => Tip::Up, P::Cancelled => Tip::Lost }, p);
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Released => { if let Some(k) = press_of(&event) { self.front.guest(Input::KeyUp(k)); } }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => { self.touch(); self.key(&event); }
            WindowEvent::Ime(Ime::Commit(t)) => self.front.key(None, Some(&t)),
            WindowEvent::HoveredFile(_) => self.front.guest(Input::Over(true)),
            WindowEvent::HoveredFileCancelled => self.front.guest(Input::Over(false)),
            WindowEvent::DroppedFile(p) => self.front.dropped(p),
            _ => return,
        }
        self.after(l);
    }
    /// A wheel, or two fingers on a trackpad. The system calls both the same.
    fn scrolled(&mut self, d: MouseScrollDelta) {
        let k = f64::from(self.front.ui.scale);
        let (x, y, notches) = match d { MouseScrollDelta::LineDelta(x, y) => (f64::from(x), f64::from(y), true), MouseScrollDelta::PixelDelta(p) => (p.x, p.y, false) };
        if x == 0.0 && y == 0.0 { return; }
        let now = self.front.now();
        if self.pad.is_fingers(x, y, notches, now) {
            // X11 makes a notch of 15 pixels of the screen, and Windows one of about 100
            let one = if !notches { 1.0 / k } else { self.window.scale_factor() / k * if cfg!(windows) { 100.0 } else { 15.0 } };
            self.front.fingers(x * one, y * one);
            return;
        }
        // a fine wheel on Wayland counts in pixels between its clicks, 15 to one
        let y = if notches { y } else { y / self.window.scale_factor() / 15.0 };
        if y == 0.0 || self.front.guest_wheel(Input::Wheel(y)) { return; }
        self.front.wheel((-y * 100.0) as f32);
    }
    fn touch(&mut self) { self.touched = self.front.now(); }

    fn edge_at(&self) -> Option<ResizeDirection> {
        if cfg!(target_os = "macos") || !self.front.app.framed && (self.front.app.full || self.clear) { return None; }
        let (e, w, h) = (EDGE * self.window.scale_factor(), self.config.width as f64, self.config.height as f64);
        let (x, y) = (self.at.x, self.at.y);
        // the corners reach a little further
        let c = e * 2.5;
        let (l, r, t, b) = (x < e, x >= w - e, y < e, y >= h - e);
        let (cl, cr, ct, cb) = (x < c, x >= w - c, y < c, y >= h - c);
        use ResizeDirection::*;
        if (l && ct) || (t && cl) { Some(NorthWest) } else if (r && ct) || (t && cr) { Some(NorthEast) } else if (l && cb) || (b && cl) { Some(SouthWest) } else if (r && cb) || (b && cr) { Some(SouthEast) } else if l { Some(West) } else if r { Some(East) } else if t { Some(North) } else if b { Some(South) } else { None }
    }

    fn key(&mut self, e: &KeyEvent) {
        let m = self.front.ui.mods;
        if let Some(n) = match (&e.logical_key, m.shift, m.ctrl, m.alt) { (WinKey::Named(NamedKey::ContextMenu), ..) => Some("Menu"), (WinKey::Named(NamedKey::F10), true, false, false) => Some("Shift F10"), (WinKey::Named(NamedKey::F10), false, true, false) => Some("Ctrl F10"), (WinKey::Named(NamedKey::F10), false, false, false) => Some("F10"), _ => None } && self.front.reach(n) { return; }
        // a guest has keys of its own, and more of them
        if self.front.guest_key(press_of(e), e.text.as_ref().map(|t| t.as_str()).filter(|t| !t.chars().any(char::is_control))) { return; }
        let m = self.front.ui.mods;
        let typing = self.front.ui.typing();
        let k = match e.key_without_modifiers() {
            WinKey::Named(n) => match n {
                NamedKey::Enter => Some(Key::Enter), NamedKey::Escape => Some(Key::Escape), NamedKey::Tab => Some(Key::Tab), NamedKey::Space => Some(Key::Space), NamedKey::Backspace => Some(Key::Backspace), NamedKey::Delete => Some(Key::Delete),
                NamedKey::ArrowLeft => Some(Key::Left), NamedKey::ArrowRight => Some(Key::Right), NamedKey::ArrowUp => Some(Key::Up), NamedKey::ArrowDown => Some(Key::Down), NamedKey::Home => Some(Key::Home), NamedKey::End => Some(Key::End), NamedKey::PageUp => Some(Key::PageUp), NamedKey::PageDown => Some(Key::PageDown),
                NamedKey::F1 => return self.front.plain("F1"), NamedKey::F2 => return self.front.plain("F2"), NamedKey::F6 => return self.front.plain("F6"),
                _ => None,
            },
            WinKey::Character(s) => { let c = s.chars().next().and_then(|c| c.to_lowercase().next()); if c.is_some_and(|c| c.is_ascii()) || typing && !m.ctrl { c } else { letter(e.physical_key).or(c) }.map(Key::Char) }
            _ => None,
        };
        // a letter held down types on in a field, but it does not press a tool again and again
        if e.repeat && !typing && matches!(k, Some(Key::Char(c)) if !(m.ctrl && matches!(c, 'z' | 'y'))) { return; }
        let text = e.text.as_ref().map(|t| t.as_str()).filter(|t| !m.ctrl && !m.alt && !t.chars().all(char::is_control));
        self.front.key(k, text);
    }

    /// After everything that happened: does what the program asks of the window, and decides when to look again.
    fn after(&mut self, l: &ActiveEventLoop) {
        let by = self.pad.spread();
        if by != 1.0 { self.touch(); self.front.spread(by); }
        // a window that nobody sees may never be asked for a picture, but it goes on saving
        if self.seen && self.asked.is_some_and(|t| self.front.now() - t < LATE) && !self.front.app.wants.iter().any(|w| matches!(w, Want::Close | Want::Carry | Want::Offer)) {
            l.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(LATE / 1e3)));
            return;
        }
        // what still moved in the last picture goes on in the next one
        let busy = std::mem::take(&mut self.busy) || self.front.tick();
        for w in self.front.wants() {
            match w {
                Want::Close => { self.front.portrait(&mut self.draw); self.front.app.save_all(); if let Some(r) = &mut self.front.app.renews.from { r.end(); } if let Some(p) = self.front.app.renews.anew.take() && let Err(e) = crate::renew::open_anew(p.as_deref()) { eprintln!("The program could not be opened again: {e}"); } l.exit(); return; }
                Want::Small => self.window.set_minimized(true),
                Want::Large => { let m = self.window.is_maximized(); self.window.set_maximized(!m); }
                // the desktop takes over the button, so nobody here hears that it is let go
                Want::Carry => { let _ = self.window.drag_window(); let _ = self.front.ui.stop(); }
                Want::Offer => { let (p, k) = (self.front.ui.at, self.front.ui.scale); self.window.show_window_menu(PhysicalPosition::new(p.x * k, p.y * k)); }
                Want::Again => self.again(),
                Want::Snap(p) => { let s = Size { w: self.config.width, h: self.config.height }; let px = self.front.picture(&mut self.draw, s); self.front.app.worker.later(move |_| { let r = px.and_then(|px| png(&px, s.w, s.h).ok_or(say!("it cannot be packed"))).and_then(|b| app_doc::file::replace(&p, &b)); move |a: &mut crate::app::App| a.snapped(&p, r) }) }
                Want::Picture(p) => { match self.front.stage_picture(&mut self.draw) { Ok((s, px)) => self.front.app.worker.later(move |_| { let r = png(&px, s.w, s.h).ok_or(say!("it cannot be packed")).and_then(|b| app_doc::file::replace(&p, &b)); move |a: &mut crate::app::App| a.exported(&p, r) }), Err(e) => self.front.app.exported(&p, Err(e)) } }
            }
        }
        let icon = self.edge.filter(|_| !self.front.ui.pressed()).map_or_else(|| icon_of(self.front.cursor()), edge_icon);
        if icon != self.icon { self.icon = icon; self.window.set_cursor(icon); }
        let a = &self.front.app;
        let title = a.work().map(|w| w.part.name.clone()).or_else(|| a.guests.here().map(|s| s.guest.name())).map_or(who().name.to_string(), |n| format!("{n} - {}", who().name));
        if title != self.title { self.window.set_title(&title); self.title = title; }
        #[cfg(target_os = "macos")] self.lights();
        if self.front.app.listens { let (title, k, f) = (self.title.clone(), self.front.ui.scale, &mut self.front); self.voice.tell(&title, k, || f.things()); }
        // letters that are put together from several keys
        let typing = self.front.typing();
        if typing != self.ime { (self.ime, self.spot) = (typing, None); self.window.set_ime_allowed(typing); }
        // what is offered to choose from opens beside the field
        if typing && let Some(r) = self.front.ui.focused().and_then(|k| self.front.ui.rect(k)) && self.spot != Some(r) {
            let k = self.front.ui.scale;
            self.spot = Some(r);
            self.window.set_ime_cursor_area(PhysicalPosition::new(r.x * k, r.y * k), PhysicalSize::new(r.w * k, r.h * k));
        }
        // the shelf shows the open project as it is now; elsewhere that waits for a quiet moment
        let mut wake = self.front.wake();
        if self.front.app.picture_due().is_some() && !busy {
            let t = if self.front.app.here.is_none() { 0.0 } else { self.touched + REST };
            if self.front.now() >= t { self.front.portrait(&mut self.draw); let _ = self.front.tick(); } else { wake = Some(wake.map_or(t, |w| w.min(t))); }
        }
        if (self.front.stale || busy) && self.seen { self.ask(); }
        // what the first 3D picture needs of the card is made while nobody waits, piece by piece
        else if self.shown && !self.warm {
            let t = self.touched + CALM;
            if self.front.now() >= t { self.warm = !self.draw.warm(); }
            if !self.warm { let t = t.max(self.front.now()); wake = Some(wake.map_or(t, |w| w.min(t))); }
        }
        l.set_control_flow(match wake { Some(t) => ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(((t - self.front.now()) / 1e3).max(0.001))), None => ControlFlow::Wait });
    }

    fn redraw(&mut self) {
        self.asked = None;
        let start = Instant::now();
        self.busy = self.front.tick();
        let view = start.elapsed();
        let mut tries = 0;
        let t = loop {
            use wgpu::CurrentSurfaceTexture as Got;
            match self.surface.get_current_texture() {
                Got::Success(t) => break t,
                Got::Suboptimal(t) => { drop(t); self.surface.configure(&self.draw.gpu.device, &self.config); }
                Got::Outdated => self.surface.configure(&self.draw.gpu.device, &self.config),
                Got::Lost => { if let Ok(s) = self.instance.create_surface(self.window.clone()) { self.surface = s; self.surface.configure(&self.draw.gpu.device, &self.config); } }
                Got::Timeout | Got::Validation => {}
                Got::Occluded => return,
            }
            tries += 1;
            if tries > 3 { return; }
        };
        let start = Instant::now();
        self.front.draw(&mut self.draw, &t.texture.create_view(&Default::default()), Size { w: self.config.width, h: self.config.height });
        self.front.record(&mut self.draw, Size { w: self.config.width, h: self.config.height });
        if self.front.app.paced() {
            // the graphics card counts too
            let _ = self.draw.gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            let every = self.window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).filter(|r| *r > 0).map(|r| 1e6 / r as f64);
            self.front.app.picture_took((view + start.elapsed()).as_secs_f64() * 1e3, every);
        }
        self.window.pre_present_notify();
        self.draw.gpu.queue.present(t);
        if !std::mem::replace(&mut self.shown, true) {
            crate::done("first picture");
            ecad_count::graphics(&self.draw.gpu.card.name);
            ecad_count::shown();
            if let Some(m) = &mut self.front.app.guests.maker { m.shown(); }
            if let Some(r) = &mut self.front.app.renews.from { r.shown(); }
        }
    }

    /// The size of everything or the graphics card was changed in the settings.
    fn again(&mut self) {
        let card = self.front.app.set.card;
        if card != self.picked { self.picked = card; self.take(card); }
        let s = self.window.inner_size();
        self.sized(s);
        let _ = self.front.tick();
    }

    /// Draws with another graphics card from now on.
    fn take(&mut self, card: Card) {
        let (power, wake) = (card.power(), card == Card::Fast && crate::sleeper::sleeps());
        self.front.app.card_waits = false;
        if power == self.power && !wake { return; }
        let got = if wake { self.woken(power) } else { Gpu::new(&self.instance, Some(&self.surface), power) };
        match got {
            Ok(g) if g.card.name == self.draw.gpu.card.name => {
                self.power = power;
                if !crate::sleeper::sleeps() { self.front.app.tell(say!("This computer has only one graphics card"), None); }
            }
            Ok(g) => {
                self.power = power;
                let (c, clear) = configure(&g, &self.surface, PhysicalSize::new(self.config.width, self.config.height), on_wayland(&*self.window));
                (self.draw, self.warm) = (Draw::new(g, c.format), false);
                (self.config, self.clear) = (c, clear);
                self.front.fresh_card();
                let c = &self.draw.gpu.card;
                self.front.app.tell(if c.kind == "Cpu" { say!("Now drawn by the processor") } else { say!("Now drawn by {}", c.name) }, None);
            }
            Err(e) if card == Card::Fast => self.front.app.card_needs_restart(e),
            Err(e) => self.front.app.tell(&say!("That card cannot be used: {e}"), None),
        }
        (self.front.app.card, self.front.app.card_sleeps) = (card_name(&self.draw), crate::sleeper::sleeps());
    }
    /// The card that slept when the program began. The way to the cards that is open knows nothing of it, so a new one is made.
    /// If that leads nowhere, everything stays as it was.
    fn woken(&mut self, power: Power) -> Result<Gpu, Said> {
        crate::sleeper::show_all();
        // only one driver at a time may hold the window: a fresh surface lets go of all that the old one had there
        self.surface = self.instance.create_surface(self.window.clone()).map_err(|e| e.to_string())?;
        let new = || {
            let (i, s, g) = Gpu::for_window(Gpu::way(&self.window), &self.window, power)?;
            if g.card.name == self.draw.gpu.card.name { return Err(say!("the computer does not offer it")); }
            Ok((i, s, g))
        };
        match new() {
            Ok((i, s, g)) => {
                (self.surface, self.instance) = (s, i);
                crate::sleeper::woke();
                if let Some(m) = &mut self.front.app.guests.maker { m.window(&self.window, &self.instance); }
                Ok(g)
            }
            Err(e) => { self.surface.configure(&self.draw.gpu.device, &self.config); Err(e) }
        }
    }
}

/// The name of the card that draws, for the settings.
pub fn card_name(d: &Draw) -> String { let c = &d.gpu.card; if c.kind == "Cpu" { format!("{PROCESSOR} ({})", c.name.split(" (").next().unwrap_or_default()) } else { format!("{} ({})", c.name, c.driver.trim()) } }
/// Draws where no graphics card can.
pub const PROCESSOR: &str = "the processor";

/// How the window's picture is handed over: as soon as the screen takes the next one, with see-through corners where that is possible.
///
/// On Wayland the desktop itself says when the next picture is wanted, and nothing tears. There the driver must not wait
/// as well: with NVIDIA and Intel alike the last picture of a movement was held back until something else moved.
fn configure(g: &Gpu, s: &wgpu::Surface<'_>, size: PhysicalSize<u32>, paced: bool) -> (wgpu::SurfaceConfiguration, bool) {
    let caps = s.get_capabilities(&g.adapter);
    let clear = !cfg!(target_os = "macos") && caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied);
    let c = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: best(&caps.formats), color_space: Default::default(), width: size.width.max(1), height: size.height.max(1), present_mode: if paced && caps.present_modes.contains(&wgpu::PresentMode::Mailbox) { wgpu::PresentMode::Mailbox } else { wgpu::PresentMode::AutoVsync },
        desired_maximum_frame_latency: 1, alpha_mode: if clear { wgpu::CompositeAlphaMode::PreMultiplied } else { wgpu::CompositeAlphaMode::Auto }, view_formats: vec![],
    };
    s.configure(&g.device, &c);
    (c, clear)
}
