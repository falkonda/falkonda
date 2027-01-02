//! Settings of the 3D mouse, the trackpad and the touch screen.
use ecad_say::{Said, say};
use super::V;
use super::sheets::{change, group, setting};
use crate::app::App;
use crate::fly::{DOES, called, Fingers, Takes};
use crate::kit::*;
use crate::theme::*;
use app_puck::{Layout, Why, allow::Denied};
use app_ui::el::{Side, To, col, draw, row, text};
use app_ui::geom::rect;

/// How fast the cap can go. The buttons "Slower" and "Faster" walk along these.
pub static PACES: [(f64, Said); 5] = [(0.5, say!("Half")), (0.75, say!("Slower")), (1.0, say!("Normal")), (1.5, say!("Faster")), (2.25, say!("Fastest"))];
static LIKE: [(Said, &str); 6] = [(say!("Push left and right"), "right"), (say!("Lift and press"), "up"), (say!("Pull and push"), "toward"), (say!("Tilt"), "tilt"), (say!("Twist"), "twist"), (say!("Lean to the side"), "lean")];

pub fn page(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    // who has a 3D mouse finds it first, and who has none is not asked about it
    let some = a.puck.name.is_some() || a.puck.shut.is_some();
    let puck = || col().kid(group(t, say!("3D mouse"))).kid(state(a, t)).maybe(a.puck.name.is_some().then(|| cap(a, t)));
    col().maybe(some.then(puck)).kid(group(t, say!("Two fingers on a trackpad"))).kid(pad(a, t))
        .kid(group(t, say!("Touch screen")))
        .kid(para(say!("One finger is the left button: tap to pick, drag to turn the view or to pull at an arrow. Hold it still for the menu of the right button. Two fingers move the view, spread them to come nearer, twist them to turn it. Lists scroll under a finger."), body(), t.ink2)).maybe((!some).then(puck))
        .kid(row().margin(14.0, 0.0, 0.0, 0.0).kid(btn(t, Some("info"), say!("How to"), Look::Plain, act(|a| a.open_guide("parts/3d-mouse-and-touch.md")))))
}

/// Whether there is one, and what to do if it cannot be read.
fn state(a: &App, t: T) -> El {
    if let Some((n, why)) = &a.puck.shut {
        let n = called(n);
        let taken = *why == Why::Taken;
        let say = if taken { say!("Another program holds it, such as its own driver. Close that, then pull the plug out and put it in again.") } else { say!("This computer lets only its administrator read it. One click changes that for good; it asks for your password.") };
        let e = setting(t, say!("{n} is there, but it cannot be read"), say, if taken || !cfg!(target_os = "linux") { row() } else { btn(t, None, if a.puck.asks_now { say!("Waiting for the password") } else { say!("Allow it") }, Look::Main, act(|a| a.allow_puck())) });
        return match a.puck.asks.as_ref().map(denied) { Some(s) => col().kid(e).kid(para(s, small(), t.amber)), None => e };
    }
    let Some((n, _)) = &a.puck.name else { return para(say!("Plug one in, and it works: no driver is needed. Push, lift, tilt and twist its cap, and the view follows. SpaceMouse and SpaceNavigator are known, and most others by 3Dconnexion."), body(), t.ink2) };
    let n = called(n);
    let now = a.puck.axes.0;
    let against = &a.set.hands.against;
    let ways = LIKE.iter().enumerate().map(|(i, (name, way))| {
        let v = now[i] as f32;
        let bar = draw(move |b, n| {
            let (r, m) = (n.r, n.r.mid().x);
            b.fill(r, r.h / 2.0, t.well);
            let w = r.w / 2.0 * v.abs().min(1.0);
            b.fill(rect(if v < 0.0 { m - w } else { m }, r.y, w, r.h), 2.0, t.blue);
            b.fill(rect(m - 0.5, r.y - 2.0, 1.0, r.h + 4.0), 0.0, t.ink3);
        }).size(150.0, 6.0).shrink(0.0);
        let (way, on) = (*way, against.iter().any(|w| w == way));
        row().id(("way", i)).min_h(30.0).gap(14.0).cursor(app_ui::el::Cursor::Hand).click(change(move |a| a.set.hands.swap(way))).kid(line(name, body(), t.ink).grow(1.0)).kid(bar).kid(line(say!("Other way round"), small(), t.ink3)).kid(knob(t, on))
    });
    col().kid(para(say!("{n} is ready. Move its cap to see what each way does here."), body(), t.ink2).margin(0.0, 0.0, 6.0, 0.0)).kids(ways)
}

fn cap(a: &App, t: T) -> El {
    let h = &a.set.hands;
    let takes = |ic, name: Said, k: Takes| (ic, name, h.takes == k, change(move |a| a.set.hands.takes = k));
    let mut e = col();
    if let Some((_, l)) = &a.puck.name {
        e = e.kid(word(t, say!("Its buttons")));
        e = e.kid(match a.puck.button {
            None => para(say!("Press a button of the 3D mouse, and choose here what it does."), body(), t.ink2),
            Some(n) => { let (l, name) = (*l, l.button_name(n)); let now = h.does(l, n); setting(t, match name { Some(b) => say!("Button {name}", name = Said::same(b)), None => say!("Button {n}") }, say!("Press another one to change that one"), select(t, "puck button", None, says(now), 30.0, move |a, k| a.button_menu(l, n, k)).w(210.0)) }
        });
        if !h.buttons.is_empty() { e = e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(btn(t, None, say!("All buttons as they were"), Look::Plain, change(|a| a.set.hands.buttons.clear())))); }
    }
    e
        .kid(word(t, say!("How fast"))).kid(seg_words(t, "puck speed", PACES.iter().map(|(s, name)| { let s = *s; (None, name.clone(), (h.speed - s).abs() < 0.01, change(move |a| a.set.hands.speed = s)) }).collect()))
        .kid(word(t, say!("What the cap does"))).kid(seg_words(t, "puck takes", vec![takes(None, say!("Everything"), Takes::All), takes(None, say!("One thing at a time"), Takes::One), takes(None, say!("Only turns"), Takes::Turn), takes(None, say!("Only moves"), Takes::Move)]))
        .kid(word(t, say!("What you hold in your hand"))).kid(seg_words(t, "puck holds", vec![(None, say!("The part"), !h.camera, change(|a| a.set.hands.camera = false)), (None, say!("The camera"), h.camera, change(|a| a.set.hands.camera = true))]))
        .kid(switch(t, say!("Lift the cap to come nearer"), h.lift, change(|a| a.set.hands.lift = !a.set.hands.lift)).margin(8.0, 0.0, 0.0, 0.0))
        .kid(switch(t, say!("The view can lean to the side"), h.free, change(|a| a.set.hands.free = !a.set.hands.free)))
        .kid(para(say!("Off, the ground stays level. On, you can turn any way and over the top. Fit to window brings the level ground back."), small(), t.ink3).margin(0.0, 0.0, 4.0, 0.0))}
fn word(t: T, s: Said) -> El { text(s, body()).ink(t.ink2).margin(10.0, 0.0, 5.0, 0.0) }
fn says(does: &str) -> Said { DOES.iter().find(|d| d.0 == does).map_or_else(|| Said::name(does.to_string()), |d| d.1.clone()) }
fn denied(d: &Denied) -> Said {
    match d {
        Denied::Closed => say!("That did not work: nothing was changed."),
        Denied::Unanswered => say!("That did not work: the password was wrong, or this desktop did not ask for it."),
        Denied::Missing(why) => say!("That did not work: this desktop cannot ask for the password ({why})."),
        Denied::Told(why) => say!("That did not work: {why}"),
    }
}

fn pad(a: &App, t: T) -> El {
    let h = &a.set.hands;
    let does = |name: Said, k: Fingers| (None, name, h.fingers == k, change(move |a| a.set.hands.fingers = k));
    let say = match h.fingers {
        Fingers::Turn => say!("Two fingers turn the view, and with Shift they move it. Drawings, flat sheets and sketches have nothing to turn, so there they move."),
        Fingers::Move => say!("Two fingers move the view, and with Shift they turn it."),
        Fingers::Zoom => say!("Two fingers come nearer and go away, like the wheel of a mouse."),
    };
    col().kid(seg_words(t, "fingers", vec![does(say!("Turn"), Fingers::Turn), does(say!("Move"), Fingers::Move), does(say!("Zoom like a wheel"), Fingers::Zoom)]))
        .kid(para(Said::join([say, say!("Spread them to come nearer.")], " "), small(), t.ink3).margin(7.0, 0.0, 0.0, 0.0))
        .kid(word(t, say!("How fast"))).kid(seg_words(t, "fingers speed", PACES.iter().map(|(s, name)| { let s = *s; (None, name.clone(), (h.quick - s).abs() < 0.01, change(move |a| a.set.hands.quick = s)) }).collect()))
        .kid(switch(t, say!("The other way round"), h.reverse, change(|a| a.set.hands.reverse = !a.set.hands.reverse)).margin(8.0, 0.0, 0.0, 0.0))
}

impl App {
    fn button_menu(&mut self, l: Layout, n: u16, k: u64) {
        let now = self.set.hands.does(l, n).to_string();
        let list = DOES.iter().map(|(d, name)| { let d = *d; entry(None, name.clone(), change(move |a| a.set.hands.give(l, n, d))).on(now == d) }).collect();
        self.open_menu(To::Key(k), Side::Before, list);
    }
    /// The desktop asks for the password, and nothing waits for it meanwhile.
    fn allow_puck(&mut self) {
        if self.puck.asks_now { return; }
        #[cfg(target_os = "linux")]
        {
            self.puck.asks_now = true;
            self.worker.quiet(|| {
                let r = app_puck::allow::allow();
                // the system hands it over a moment later, and then it is read by itself
                move |a: &mut App| { a.puck.asks_now = false; a.puck.asks = r.err(); a.dirty = true; }
            });
        }
    }
}
