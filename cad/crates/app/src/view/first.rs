//! The very first start: every choice can be tried on a real part at once. It is asked one single time.
use ecad_say::{Said, say};
use super::V;
use crate::app::*;
use crate::kit::*;
use crate::set::{Card, Steer};
use crate::theme::*;
use app_ui::el::{Put, col, icon, row, text};

/// How wide the choices are, beside the part.
pub const WIDE: f32 = 448.0;

pub fn panel(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let part = |name: Said, top: f32, e: El| col().margin(top, 0.0, 0.0, 0.0).kid(text(name, size(14.0).weight(600)).ink(t.ink2).margin(0.0, 0.0, 9.0, 0.0)).kid(e);
    let line_of = |name: Said, e: El| row().min_h(41.0).gap(14.0).justify(Put::Between).kid(line(name, body(), t.ink)).kid(e);
    let change = |f: fn(&mut App)| act(move |a| f(a));
    let card = a.set.card;
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let sizes: [(f64, &'static str, fn(&mut App)); 4] = [(1.0, "100 %", |a| a.sized_by(1.0)), (1.15, "115 %", |a| a.sized_by(1.15)), (1.3, "130 %", |a| a.sized_by(1.3)), (1.5, "150 %", |a| a.sized_by(1.5))];
    let head = super::bar::carried(row().align(Put::Start).justify(Put::Between).pads(if a.lights { 40.0 } else { 12.0 }, 8.0, 0.0, 22.0)
        .kid(row().gap(11.0).pads(4.0, 0.0, 0.0, 0.0).kid(icon("mark", 32.0).ink(t.ink)).kid(line(crate::who().name, size(27.0).weight(600), t.ink))).kid(super::bar::window_buttons(v)));
    if a.asks.is_some() { return col().align(Put::Fill).kid(head).kid(crate::uses::ask(a, t)); }
    let list = col().id("first").grow(1.0).scroll().pads(16.0, 22.0, 14.0, 22.0)
        .kid(text(say!("Set it up once"), size(28.0).weight(600)).ink(t.ink)).kid(para(say!("Try each choice on the part. All of it can be changed later."), body(), t.ink2).margin(3.0, 0.0, 0.0, 0.0))
        .kid(part(say!("Steer like"), 26.0, super::sheets::steer_cards(v, true)))
        .kid(part(say!("Colours"), 30.0, super::sheets::look_cards(v)))
        .kid(col().margin(22.0, 0.0, 0.0, 0.0)
            .kid(line_of(say!("Size of everything"), seg(t, "first scale", false, sizes.into_iter().map(|(k, name, f)| (None, Said::same(name), (a.set.scale - k).abs() < 0.01, change(f))).collect())))
            .kid(line_of(say!("Drawn by", as "graphics card"), seg(t, "first card", false, vec![(None, say!("Automatic"), card == Card::Auto, change(|a| a.drawn_by(Card::Auto))), (None, say!("Fast card"), card == Card::Fast, change(|a| a.drawn_by(Card::Fast))), (None, say!("Saves power"), card == Card::Thrifty, change(|a| a.drawn_by(Card::Thrifty)))]))))
        .kid(para(say!("Now drawn by {}. All {cores} processor cores build your parts, unless you say otherwise in the settings.", a.card), small(), t.ink3).margin(10.0, 0.0, 0.0, 0.0));
    let start = btn(t, None, say!("Start"), Look::Main, act(|a| a.begun())).id("start").h(36.0).min_w(128.0).kid(text("Enter", size(13.0)).ink(t.main_ink.fade(0.7)));
    let foot = row().line_top(t.line2).pads(12.0, 22.0, 16.0, 22.0).gap(14.0).shrink(0.0).kid(start).kid(line(say!("No account. Nothing is sent anywhere."), small(), t.ink3));
    col().align(Put::Fill).kid(head).kid(list).kid(foot)
}

pub fn hint(a: &App) -> Said {
    let (turn, go) = a.set.steer.says();
    let turn = if a.set.steer == Steer::Own { turn.inside() } else { say!("left or {}", turn.inside()) };
    say!("**Try:** {turn} turns, {} moves, wheel zooms", go.inside())
}

impl App {
    /// Shows the choices beside a part that is there only to try them on.
    pub fn begin(&mut self) {
        self.first = true;
        self.left = false;
        self.sample();
        if let Some(w) = self.work_mut() { w.planes.clear(); w.own_view = true; }
        self.sized();
    }
    /// The choices are made.
    pub fn begun(&mut self) {
        if !self.first { return; }
        (self.first, self.left) = (false, true);
        self.works.clear();
        self.tabs.clear();
        self.here = None;
        self.file = Default::default();
        self.keep_settings();
        self.look_at_shelf();
        self.dirty = true;
        self.guests_lost();
    }
    pub fn sized_by(&mut self, k: f64) { self.set.scale = k; self.wants.push(Want::Again); self.keep_settings(); }
    /// Said at once and in the middle: a line somewhere below is not seen.
    pub fn card_needs_restart(&mut self, why: Said) {
        self.card_waits = true;
        let busy = self.at_work().map_or(Said::default(), Said::from);
        self.sheet = Some(Sheet::Ask(Ask {
            title: say!("Restart to use the fast card"),
            text: say!("{} could not switch to it while it is open: {why}. A restart begins with the fast card, and your project opens again.", crate::who().name).then(busy, " "),
            ways: vec![(say!("Later"), Look::Plain, act(|a| a.sheet = None)), (say!("Restart now"), Look::Main, act(|a| a.restart_same()))],
        }));
        self.dirty = true;
    }
    pub fn drawn_by(&mut self, c: Card) { self.set.card = c; self.wants.push(Want::Again); self.keep_settings(); }
}
