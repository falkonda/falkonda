//! Every card of every tool, in the states that change what stands on it. Nothing may be cut off, in any window. With CARDS set to a folder it
//! also keeps a picture of each (SIZE, LOOK = light, dark, clear or clear-dark), to look at them beside the design.
use crate::walk::Desk;

type Setup = fn(&mut Desk);

/// Clicks words on the card, turning the wheel over it where the window is too low to show them, and goes back to its top.
fn press(d: &mut Desk, words: &str) {
    let (w, h) = (d.s.size.w as f32, d.s.size.h as f32);
    d.go(&format!("move {} {}", w - 130.0, h * 0.6));
    for _ in 0..12 { if d.s.place(words, 0).is_some_and(|r| r.bottom() < h - 110.0) { break; } d.go("wheel 60; wait 200"); }
    d.go(&format!("click {words}; wait 300; move {} {}; wheel -4000; wait 300", w - 130.0, h * 0.6));
}

fn new(d: &mut Desk) { d.go("home; click New project; key Enter"); }
fn block(d: &mut Desk) { new(d); d.tool("block").go("type 12; key Tab; type 60; key Tab; type 40; key Enter"); }
fn rod(d: &mut Desk) { new(d); d.tool("cylinder").go("type 30; key Tab; type 10; key Enter"); }
/// A box drawn on top of the block, right in the tool.
fn drawn(d: &mut Desk) {
    block(d);
    d.tool("extrude");
    let (a, b) = (d.on(-12.0, -8.0, 12.0), d.on(12.0, 8.0, 12.0));
    d.go(&format!("drag {} {} {} {}; wait 300", a.x, a.y, b.x - a.x, b.y - a.y));
}
/// A line in space that begins at a corner and leaves the block.
fn bent(d: &mut Desk) { d.go("key Shift W; click Points").hit(30.0, -20.0, 12.0).hit(0.0, 0.0, 12.0).hit(-30.0, 20.0, 12.0).hit(-50.0, 10.0, 12.0); let p = d.on(-18.0, 30.0, 12.0); d.go(&format!("move {} {}; wait 300", p.x, p.y)); }
fn hole(d: &mut Desk) { block(d); d.go("key H").hit(12.0, 4.0, 12.0).go("wait 300"); }
fn four(d: &mut Desk) { block(d); d.go("key H").hit(20.0, 4.0, 12.0).go("key Enter; step Screw hole; key P; wait 300"); }

/// A sketch in the middle of a lying shaft, on its way onto the shaft.
fn round(d: &mut Desk) { new(d); d.go("key Shift S; key 2; key C").click(0.0, 0.0).go("type 40; key Enter; key Esc; key E; click Both; type 60; key Enter; key Shift S; key 1; key R").click(-12.0, -20.0).go("type 24; key Tab; type 34; key Enter; key Esc; key C").click(0.0, 0.0).go("type 12; key Enter; key Esc; key Enter; key Shift P; wait 400"); }

fn sheet(d: &mut Desk) { new(d); d.go("key Shift S; key 1"); }
/// A pencil, also where a small window shows only its picture.
fn pen<'a>(d: &'a mut Desk, id: &'static str) -> &'a mut Desk { d.s.f.app.pencil(Some(id)); d.go("wait 10") }
fn wave(d: &mut Desk) { sheet(d); d.go("key B; click Runs through").click(-24.0, 0.0).click(-8.0, 12.0).click(8.0, -8.0).twice(24.0, 6.0).go("key Esc; key Esc"); }

/// Two plates' worth of holes in an assembly, with the list of standard parts open.
fn bench(d: &mut Desk) { new(d); d.bench(); }

const CARDS: &[(&str, Setup)] = &[
    ("norms 1", |d| { bench(d); }),
    ("norms 2", |d| { bench(d); d.go("type cap; key Enter; wait 200"); let p = d.on(-15.0, 0.0, 12.0); d.go(&format!("move {} {}; wait 200", p.x, p.y)); }),
    ("norms 3", |d| { bench(d); d.go("type cap; key Enter; wait 200").fill(-15.0, 0.0, 12.0).go("wait 3000"); }),
    ("norms 4", |d| { bench(d); d.go("type 6204; key Enter; wait 200"); }),
    ("norms 5", |d| { bench(d); d.go("type 2020; key Enter; wait 200"); }),
    ("norms 6", |d| { bench(d); d.go("type cap; key Enter; wait 200").fill(-15.0, 0.0, 12.0).go("click Done; wait 200"); let c = d.a_norm(); d.s.f.app.norms_edit(c); d.go("wait 300"); }),
    ("norms 7", |d| { bench(d); d.go("type cap; key Enter; wait 200").fill(-15.0, 0.0, 12.0).go("click Done; wait 200"); let c = d.a_norm(); d.s.f.app.asm_pick(Some(crate::asm::On::Comp(c)), false); d.go("wait 300"); }),
    ("norms 8", |d| { block(d); d.go("key Esc"); d.s.f.app.open_norms(); d.go("wait 100; type cap; key Enter; wait 300"); let p = d.on(10.0, 5.0, 12.0); d.go(&format!("click {} {}; wait 500", p.x, p.y)); }),
    ("extrude 1", |d| { block(d); d.tool("extrude"); }),
    ("extrude 2", drawn),
    ("extrude 3", |d| { drawn(d); d.go("click Both; wait 300"); }),
    ("extrude 4", |d| { drawn(d); d.go("click Both; click A distance for each side; wait 300"); }),
    ("extrude 5", |d| { drawn(d); press(d, "Cut"); press(d, "Through"); }),
    ("extrude 6", |d| { drawn(d); d.go("click Up to; wait 300"); }),
    ("extrude 7", |d| { drawn(d); press(d, "Overlap"); }),
    ("extrude 8", |d| { drawn(d); d.go("type -40; wait 400"); }),
    ("revolve", |d| { new(d); d.go("key Shift S; key 2; key R").click(10.0, 0.0).go("type 5; key Tab; type 20; key Enter; key Esc; key Enter").tool("revolve"); }),
    ("sweep", |d| { new(d); d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 6; key Enter; key Esc; key Enter; key Shift S; key 2; key L").click(0.0, 0.0).click(0.0, 40.0).go("key Esc; key Esc; key Enter; key W; wait 300"); }),
    ("curve 1", |d| { new(d); d.go("key Shift W; wait 300"); }),
    ("curve 2", |d| { new(d); d.go("key Shift W; type 30; wait 100"); press(d, "Cone"); press(d, "Turns"); }),
    ("curve 3", |d| { new(d); d.go("key Shift W; click Spiral; wait 300"); }),
    ("curve 4", |d| { new(d); d.go("key Shift W; click Points").hit(-20.0, -10.0, 0.0); let p = d.on(10.0, 10.0, 0.0); d.go(&format!("move {} {}; wait 300", p.x, p.y)); }),
    ("curve 5", |d| { block(d); bent(d); }),
    ("curve 6", |d| { block(d); bent(d); d.go("click Straight; type 4; wait 300"); }),
    ("sweep 2", |d| { new(d); d.go("key Shift W; key Enter; key W; wait 300"); }),
    ("sweep 3", |d| { new(d); d.go("key Shift W; click Cone; type 12; key Enter; key W; click Tube; wait 300"); }),
    ("loft", |d| {
        new(d);
        d.go("key Shift S; key 1; key R").click(-10.0, -10.0).go("type 20; key Tab; type 20; key Enter; key Esc; key Enter").tool("plane").go("type 30; key Enter");
        let plane = d.app().work().unwrap().part.steps[1].name.clone();
        d.go(&format!("step {plane}; key Shift S; key C")).click(0.0, 0.0).go("type 14; key Enter; key Esc; key Enter").tool("loft").go("wait 300");
    }),
    ("project 1", round), ("project 2", |d| { round(d); d.go("click Engraved; wait 400"); }), ("project 3", |d| { round(d); d.go("click Raised; type 3; wait 400"); }),
    ("spline 1", |d| { sheet(d); d.go("key B; click Runs through"); }),
    ("spline 2", |d| { sheet(d); d.go("key B; click Runs through").click(-24.0, 0.0).click(-8.0, 12.0).click(8.0, -8.0).hover(20.0, 4.0).go("wait 300"); }),
    ("spline 3", |d| { sheet(d); d.go("key B; click Is pulled").click(-24.0, 0.0).click(-8.0, 12.0).click(8.0, -8.0).hover(20.0, 4.0).go("wait 300"); }),
    ("spline 4", |d| { wave(d); d.click(-8.0, 12.0).go("wait 300"); }),
    ("spline 5", |d| { wave(d); d.click(-8.0, 12.0).go("click Set the direction here; wait 300"); }),
    ("spline 6", |d| { wave(d); let p = d.halfway(); d.click(p.0, p.1).go("wait 300"); }),
    ("ellipse 1", |d| { sheet(d); pen(d, "ellipse").go("click All of it").click(0.0, 0.0).click(20.0, 0.0).hover(4.0, 9.0).go("wait 300"); }),
    ("ellipse 2", |d| { sheet(d); pen(d, "ellipse").go("click A part").click(0.0, 0.0).click(20.0, 0.0).click(0.0, 10.0).click(20.0, 0.0).hover(10.0, 9.0).hover(-9.0, 9.0).go("wait 300"); }),
    ("ellipse 3", |d| { sheet(d); pen(d, "ellipse").go("click All of it").click(0.0, 0.0).click(20.0, 0.0).click(0.0, 10.0).go("key Esc; key Esc").click(12.0, 8.0).go("wait 300"); }),
    ("conic 1", |d| { sheet(d); pen(d, "conic").click(-20.0, 0.0).click(0.0, 14.0).click(-20.0, 14.0).hover(-15.0, 11.0).go("wait 300"); }),
    ("conic 2", |d| { sheet(d); pen(d, "conic").click(-20.0, 0.0).click(0.0, 14.0).click(-20.0, 14.0).hover(-15.0, 11.0).go("type 0.5; key Enter; key Esc; key Esc").click(-15.0, 10.5).go("wait 300"); }),
    ("block", |d| { new(d); d.tool("block"); }),
    ("cylinder", |d| { new(d); d.tool("cylinder"); }),
    ("cone", |d| { new(d); d.tool("cone"); }),
    ("ball", |d| { new(d); d.tool("ball"); }),
    ("ring", |d| { new(d); d.tool("ring"); }),
    ("block on a part", |d| { block(d); d.tool("block").hit(0.0, 0.0, 12.0).go("wait 300"); }),
    ("hole 1", |d| { block(d); d.go("key H"); }),
    ("hole 2", hole),
    ("hole 3", |d| { hole(d); d.go("click Threaded; wait 300"); }),
    ("hole 4", |d| { hole(d); d.go("click Insert; wait 300"); }),
    ("hole 5", |d| { hole(d); d.go("click On top; click Stops at; wait 300"); }),
    ("hole 6", |d| { hole(d); press(d, "Cone"); press(d, "On a circle"); }),
    ("hole 7", |d| { hole(d); d.go("click All sizes; wait 300"); }),
    ("thread 1", |d| { rod(d); d.tool("thread"); }),
    ("thread 2", |d| { rod(d); d.tool("thread").hit(0.0, -5.0, 15.0).go("wait 400"); }),
    ("thread 3", |d| { rod(d); d.tool("thread").hit(0.0, -5.0, 15.0).go("click Stops at; wait 400; click All sizes; wait 300"); }),
    ("round 1", |d| { block(d); d.go("key F"); }),
    ("round 2", |d| { block(d); d.hit(30.0, -20.0, 6.0).go("key F; type 5; wait 400"); }),
    ("chamfer 1", |d| { block(d); d.hit(0.0, -20.0, 12.0).go("key Shift F; wait 300"); }),
    ("chamfer 2", |d| { block(d); d.hit(0.0, -20.0, 12.0).go("key Shift F; click Two sizes; type 5; wait 400"); }),
    ("shell", |d| { block(d); d.hit(0.0, 0.0, 12.0).tool("shell").go("wait 300"); }),
    ("draft", |d| { block(d); d.tool("draft").hit(0.0, -20.0, 6.0).go("wait 300"); }),
    ("pull", |d| { block(d); d.go("key Q").hit(0.0, 0.0, 12.0).go("wait 300"); }),
    ("pattern 1", four),
    ("pattern 2", |d| { four(d); d.go("click In rows; wait 300"); }),
    ("pattern 3", |d| { four(d); press(d, "In rows"); press(d, "Second direction"); }),
    ("mirror", |d| { block(d); d.go("key H").hit(20.0, 4.0, 12.0).go("key Enter; step Screw hole; key Shift M; wait 300"); }),
    ("split", |d| { block(d); d.tool("split").go("wait 300"); }),
    ("combine", |d| { block(d); d.tool("split").go("key Enter").tool("combine").go("wait 300"); }),
    ("move", |d| { block(d); d.go("key M; wait 300"); }),
    ("plane", |d| { block(d); d.tool("plane").go("wait 300"); }),
    ("measure", |d| { block(d); d.go("key I").hit(0.0, -20.0, 12.0).hit(0.0, -20.0, 0.0).go("wait 300"); }),
    ("section", |d| { block(d); d.go("key X; wait 300"); }),
    ("text 1", |d| { block(d); d.tool("text3d"); }),
    ("text 2", |d| { block(d); d.tool("text3d").hit(0.0, 0.0, 12.0).go("type M8 x 20; wait 400"); }),
    ("fails 1", |d| { block(d); d.hit(30.0, -20.0, 6.0).go("key F; type 50; wait 400"); }),
    ("fails 2", |d| { block(d); d.hit(30.0, -20.0, 6.0).go("key F; type 50; key Enter; wait 400"); }),
];

fn walk(size: &'static str) {
    let mut d = Desk::new(&format!("cards-{size}"));
    d.go(&format!("size {size}"));
    let to = std::env::var("CARDS").ok();
    if to.is_some() {
        let look = std::env::var("LOOK").unwrap_or_default();
        d.go(if look.contains("dark") { "dark" } else { "light" });
        if look.contains("clear") { d.s.f.app.desktop_asks(crate::desktop::Asks { clear: true, dark: look.contains("dark"), ..Default::default() }); }
    }
    let mut bad = vec![];
    let only = std::env::var("ONLY").unwrap_or_default();
    for (name, setup) in CARDS.iter().filter(|c| c.0.starts_with(&only)) {
        // what cannot be done is named too, and the picture shows why
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| setup(&mut d))) { bad.push(format!("{size} {name}: {}", e.downcast_ref::<String>().map_or("it stopped", |s| s))); }
        d.go("wait 10");
        for w in d.s.cut() { bad.push(format!("{size} {name}: {w}")); }
        if let Some(to) = &to { d.go(&format!("shot {to}/{}.png", name.replace(' ', "-"))); }
        d.go("key Esc; key Esc; key Esc");
    }
    assert!(bad.is_empty(), "{} cards are not right:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn every_card_fits_a_large_window() { walk("1600x940"); }
#[test]
fn every_card_fits_a_laptop() { walk("1280x720"); }
#[test]
fn every_card_fits_the_smallest_window() { walk("960x600"); }
/// Only for looking: `CARDS=folder SIZE=1600x940 LOOK=dark ONLY=curve`.
#[test]
#[ignore]
fn pictures() { let s = std::env::var("SIZE").unwrap_or("1600x940".into()); walk(Box::leak(s.into_boxed_str())); }
