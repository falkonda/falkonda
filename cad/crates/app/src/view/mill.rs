//! The page for milling: how the block is held and what cuts it on the left, what comes out of it on the right, the block between them.
use ecad_say::{Name, Said, Word, say};
use super::V;
use super::marks::Plate;
use super::right::{frame, title};
use crate::app::App;
use crate::gcode::HIGH;
use crate::going::line_of;
use crate::kit::*;
use crate::mill::{lasts, stuff_of, use_of};
use crate::num::{How, N};
use crate::theme::*;
use app_doc::mill::{Held, Mill as Asked, Sides, Zero};
use app_mill::{Check, Grade, Hold, Kind, NEW, Op, STUFFS, Step, Tool, machines};
use app_ui::el::{Cursor, Phase, Put, Raw, Side as At, To, col, draw, icon, row, stack, text};
use app_ui::geom::{Rect, pt, rect};

fn own(k: &'static str) -> N { N::Own(k) }
fn little(t: T, s: impl ecad_say::Say) -> El { para(s, size(14.0), t.ink3) }
fn line_with(t: T, name: impl ecad_say::Say, e: El) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(e) }
/// A number with its unit. One that was only proposed is paler.
fn field(v: &V<'_>, name: Said, k: &'static str, unit: &str, mine: bool, say: Said) -> El {
    let t = v.t;
    line_with(t, &name, row().gap(5.0).kid(v.a.num_as(own(k), "panel", How::Plain, None, if mine { t.ink } else { t.ink2 })).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(t.ink3)))).tip(name, "", if mine { say } else { say.sentence().then(say!("Proposed, change it if you know better"), " ") })
}
/// What a tool is called, as `Tool::name` says it in English.
fn called(x: &Tool) -> Said { x.name() }
/// With its number in the machine.
fn numbered(i: usize, x: &Tool, gap: &str) -> Said { Said::join([Said::name(format!("T{}", i + 1)), called(x)], gap) }
/// Every tool has its own colour, on the scale and in the lists.
pub fn hue(t: T, i: usize) -> app_ui::geom::Color {
    const DAY: [u32; 8] = [0x9f85fb, 0xd39200, 0x508877, 0x16224b, 0x493d5c, 0x51acbb, 0xba6505, 0x715550];
    const NIGHT: [u32; 8] = [0x6491ee, 0xf0c860, 0xc8e5c1, 0xd2699b, 0xf49795, 0x55bff4, 0x8c753d, 0x99b00c];
    app_ui::geom::rgb(if t.dark { NIGHT } else { DAY }[i % 8])
}
fn sign_of(k: Kind) -> &'static str { match k { Kind::Flat | Kind::Ball => "cutter", Kind::Point => "chamfer", Kind::Drill => "hole" } }

// ---- above ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let a = v.a;
    let Some(p) = a.mills() else { return r };
    let d = p.done.as_ref();
    let none = d.is_none_or(|d| d.film.ways.is_empty());
    let both = d.is_some_and(|d| d.plan().sides.len() > 1);
    r.kid(tool("left", say!("Back to the part"), false, act(|a| a.close_mill())).id("mill-back").tip(say!("Back to the part"), "Esc", "")).kid(rule())
        .kid(off(tool("turn", say!("Turn 90°"), false, act(|a| a.mill_fix(app_mill::Fix::Turn))).id("mill-turn").tip(say!("Turn 90°"), "", say!("Lays the part a quarter around, so that the jaws hold its other two sides")), d.is_none()))
        .kid(off(tool("flip", say!("Both sides"), both, act(move |a| a.mill_put(|p| p.sides = if both { Sides::One } else { Sides::Both }))).id("mill-both").tip(say!("Both sides"), "", say!("Milled from above, then turned over and milled from the other side")), d.is_none())).kid(rule())
        .kid(off(tool(if p.play { "pause" } else { "play" }, if p.play { say!("Stop") } else { say!("Simulate") }, p.play, act(|a| a.mill_play())).id("mill-play").tip(say!("Simulate"), "Space", say!("Runs the finished G-code on a simulated block")), none))
        .kid(off(tool("toolpath", say!("Toolpaths"), p.ways, act(|a| a.mill_ways())).id("mill-ways").tip(say!("Toolpaths"), "W", say!("The ways of the tool as lines: blue through the material, orange through the air")), none)).kid(rule())
        .kid(off(tool("script", say!("G-code"), p.code.is_some(), act(|a| a.mill_code())).id("mill-code").tip(say!("G-code"), "G", say!("The text for the machine. A click on a line shows what it does")), none))
        .kid(off(tool("export", say!("Save"), false, act(|a| a.mill_save())).id("mill-save-strip").tip(say!("Save"), "", say!("The G-code with a setup sheet")), none || !p.exact() || d.is_some_and(|d| d.bad())))
        .kid(rule()).kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/milling.md"))).tip(say!("How to"), "F1", say!("Milling, step by step")))
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.mills() else { return Said::default() };
    if p.empty { return say!("**Esc** goes back to the part"); }
    if p.play { return say!("**Space** stops, **drag** to turn the view"); }
    say!("**Space** runs it, **drag the scale** below to any moment, **Up** and **Down** go from step to step, **Left** and **Right** move by move")
}
pub fn foot(a: &App) -> Option<Said> { let p = a.mills()?; let d = p.done.as_ref().filter(|_| p.exact())?; Some(say!("{n} move, planned and simulated in {s} s|{n} moves, planned and simulated in {s} s", n = d.film.ways.len(), s = fmt(d.ms / 1000.0, 1))) }

// ---- left: what it is milled with ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w), Some(d)) = (a.mills(), a.work(), a.mill_doc()) else { return row() };
    if p.code.is_some() { return code(v); }
    let (m, s) = (a.machine(), a.mill_stuff());
    let plan = p.done.as_ref().map(|d| d.plan());
    let named = |name: Said, e: El| col().kid(label(t, name)).kid(e);
    let solid = w.shown.iter().filter(|s| !s.solid.body.sheet && !w.part.look(s.solid.id).hide).count();
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    let mut q = section(t, true);
    if solid > 1 && let Some(i) = crate::mill::body_of(w) { q = q.kid(named(say!("Body"), select(t, "mill-body", None, &w.body_name(w.shown[i].solid.id), 32.0, |a, k| a.mill_body_menu(k)))); }
    q = q.kid(named(say!("Machine"), select(t, "mill-machine", None, Word(m.name), 32.0, |a, k| a.machine_menu(k)))).kid(little(t, Word(m.say)).margin(5.0, 0.0, 0.0, 0.0)).kid(named(say!("Material"), select(t, "mill-stuff", None, Word(s.name), 32.0, |a, k| a.stuff_menu(k))));
    if d.stuff.is_empty() && p.form.is_some() && a.mill_made_of().is_none() { q = q.kid(little(t, say!("The part has no material that can be milled, so check this.")).margin(5.0, 0.0, 0.0, 0.0)); }
    e = e.kid(q);

    // ---- how it is held ----
    let board = plan.map_or(d.held == Held::Plate, |p| p.hold == Hold::Board);
    let both = plan.map_or(d.sides == Sides::Both, |p| p.sides.len() > 1);
    let mut q = section(t, false).kid(head(t, say!("Hold it")))
        .kid(seg_words(t, "mill-held", vec![(None, say!("Vise"), !board, act(|a| a.mill_put(|p| p.held = Held::Vise))), (None, say!("Plate"), board, act(|a| a.mill_put(|p| p.held = Held::Plate)))]).tip(say!("Hold it"), "", if board { say!("A plate on a board that may be cut, clamped at its rim. The part is cut out of it") } else { say!("A block between two jaws, which hold it from below") }))
        .kid(seg_words(t, "mill-sides", vec![(None, say!("One side"), !both, act(|a| a.mill_put(|p| p.sides = Sides::One))), (None, say!("Both sides"), both, act(|a| a.mill_put(|p| p.sides = Sides::Both)))]).margin(6.0, 0.0, 0.0, 0.0));
    if board && both == (d.sides == Sides::Both) { let on = d.tabs; q = q.kid(switch(t, say!("Tabs"), on, act(move |a| a.mill_put(|p| p.tabs = !on))).tip(say!("Tabs"), "", say!("Small pieces that keep the part in the plate until the end. They are cut by hand afterwards"))); }
    e = e.kid(q);

    // ---- the block ----
    let mut q = section(t, false).kid(head(t, if board { say!("Plate") } else { say!("Stock") }));
    if let Some(s) = plan.map(|p| &p.sides[0]) { q = q.kid(kv(t, say!("Size"), value(t, Said::measure([0, 1, 2].map(|k| fmt(s.hi[k] - s.lo[k], 1)).join(" × ")))).tip(say!("Size"), "", say!("Left to right, front to back, height, in mm. Have it at least this large"))); }
    q = q.kid(field(v, say!("Around the part"), "mill around", "mm", d.around >= 0.0, say!("So much larger than the part on all four sides"))).kid(field(v, say!("Above it"), "mill above", "mm", d.above >= 0.0, say!("Milled away first, so that the top gets flat")));
    if !board { q = q.kid(field(v, say!("Below it"), "mill below", "mm", d.below >= 0.0, say!("Stays in the jaws while the first side is milled"))).kid(field(v, say!("Held by the jaws"), "mill grip", "mm", d.grip >= 0.0, say!("How deep the jaws hold the block"))); }
    e = e.kid(q);

    // ---- cutting ----
    let round = plan.is_some_and(|p| p.sides.iter().any(|s| s.ops.iter().any(|o| o.step == Step::Surface)));
    let mut q = section(t, false).kid(head(t, say!("Cutting")))
        .kid(field(v, say!("Feeds"), "mill hurry", "", true, say!("All feeds at once, compared to those proposed. Begin with less on a machine you don't know")))
        .kid(field(v, say!("Stock to leave"), "mill leave", "mm", d.leave >= 0.0, say!("Stays on walls while the rough work is done, and is cut off in one fine pass")))
        .maybe(round.then(|| field(v, say!("Scallop height"), "mill ridge", "mm", true, say!("So high the lines may be that a ball leaves on curved faces. Half as high takes about 1.4 times as long"))))
        .kid(field(v, say!("Fastest spindle"), "mill spindle", "", d.spindle > 0.0, say!("Turns a minute that this machine reaches")));
    let (mid, table) = (d.zero == Zero::Middle, d.table);
    q = q.kid(label(t, say!("Zero point of X and Y"))).kid(seg_words(t, "mill-zero", vec![(None, say!("Front corner"), !mid, act(|a| a.mill_put(|p| p.zero = Zero::Corner))), (None, say!("Middle"), mid, act(|a| a.mill_put(|p| p.zero = Zero::Middle)))]))
        .kid(label(t, say!("Zero point of Z"))).kid(seg_words(t, "mill-z", vec![(None, say!("Top"), !table, act(|a| a.mill_put(|p| p.table = false))), (None, say!("Underneath"), table, act(|a| a.mill_put(|p| p.table = true)))]));
    e = e.kid(q);
    e = e.kid(tools(v, d));
    let start = Asked { machine: d.machine.clone(), stuff: d.stuff.clone(), lay: d.lay.clone(), body: d.body, ..Default::default() };
    if *d != start { e = e.kid(section(t, false).kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(link(t, say!("Settings as at the start"), act(|a| a.mill_reset()))))); }
    e
}
/// The tools that are used, in the order in which they come, then one's own that have nothing to do.
fn tools(v: &V<'_>, d: &Asked) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.mills() else { return row() };
    let used: Vec<Tool> = p.done.as_ref().map_or(vec![], |d| d.tools.clone());
    let same = |a: &Tool, b: &Tool| a.kind == b.kind && (a.d - b.d).abs() < 1e-6;
    let mine: Vec<Tool> = d.tools.iter().filter_map(|c| Tool::read(&c.tool)).collect();
    let k = app_ui::el::key("mill-tool-add");
    let mut q = section(t, false).kid(head(t, say!("Tools")).kid(ib_small(t, "plus", false, act(move |a| a.tool_menu(k))).id("mill-tool-add").tip(say!("A tool of your own"), "", say!("It is used wherever it fits"))));
    let idle: Vec<&Tool> = mine.iter().filter(|m| !used.iter().any(|u| same(u, m))).collect();
    for (i, x) in used.iter().map(|u| (true, u)).chain(idle.into_iter().map(|m| (false, m))).enumerate() {
        let (on, x) = x;
        let id = x.id();
        let open = p.tool.as_deref().and_then(Tool::read).is_some_and(|q| same(&q, x));
        let has = mine.iter().any(|m| same(m, x));
        let go = id.clone();
        let mut r = row().id(("mill-tool", id.clone())).min_h(34.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 0.0).gap(8.0).round(R1).cursor(Cursor::Hand).click(act(move |a| a.mill_tool_open(&go)))
            .kid(icon(sign_of(x.kind), 19.0).ink(if on { hue(t, i) } else { t.ink3 })).kid(line(if on { numbered(i, x, "  ") } else { called(x) }, body(), if on { t.ink } else { t.ink3 }).grow(1.0))
            .maybe((!on).then(|| text(say!("not needed"), small()).ink(t.ink3))).kid(icon(if open { "up" } else { "down" }, 14.0).ink(t.ink3)).tip(called(x), "", use_of(x.kind).sentence().then(say!("{n} flute, edges {long} mm long|{n} flutes, edges {long} mm long", n = x.teeth as usize, long = fmt(x.flute, 1)), " "));
        r = if open { r.fill(t.well) } else { r.hover(t.hover).press(t.press) };
        q = q.kid(r);
        if !open { continue; }
        let c = a.mill_own(&id).and_then(|i| d.tools.get(i));
        let f = |name: Said, k: &'static str, unit: &str, mine: bool, say: Said| field(v, name, k, unit, mine, say);
        let mut b = col().pads(2.0, 0.0, 10.0, 10.0);
        // the size can be changed of one's own only: the planner chooses the others
        if has { b = b.kid(f(say!("Diameter"), "mill t d", "mm", true, say!("Across its edges"))).kid(f(say!("Edges", as "of a cutter"), "mill t flute", "mm", true, say!("How long its edges are. It never goes deeper"))); if x.kind != Kind::Drill { b = b.kid(f(say!("Flutes"), "mill t teeth", "", true, say!("How many edges it has"))); } }
        b = b.kid(f(say!("Spindle speed"), "mill t turns", "/min", c.is_some_and(|c| c.turns > 0.0), say!("How fast the spindle turns"))).kid(f(say!("Feed"), "mill t feed", "mm/min", c.is_some_and(|c| c.feed > 0.0), if x.kind == Kind::Drill { say!("How fast it goes down") } else { say!("How fast it goes through the material") }));
        if x.kind == Kind::Flat { b = b.kid(f(say!("Depth of a cut"), "mill t deep", "mm", c.is_some_and(|c| c.deep > 0.0), say!("So deep it goes at once when it clears material"))); }
        if has { let id = id.clone(); b = b.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, if on { say!("As proposed again") } else { say!("Take it away") }, act(move |a| a.mill_tool_drop(&id))))); }
        q = q.kid(b);
    }
    if !mine.is_empty() { let on = d.only; q = q.kid(switch(t, say!("Only my tools"), on, act(move |a| a.mill_put(|p| p.only = !on))).tip(say!("Only my tools"), "", say!("Nothing is planned with a tool that you haven't added or changed here")).margin(4.0, 0.0, 0.0, 0.0)); }
    else { q = q.kid(little(t, say!("Proposed for this part. Open one to change its numbers, or add those you have.")).margin(4.0, 0.0, 0.0, 0.0)); }
    q
}

/// The G-code, line by line.
fn code(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(c)) = (a.mills(), a.mills().and_then(|p| p.code.as_ref())) else { return row() };
    let mut top = col().pads(6.0, 10.0, 6.0, 16.0).gap(4.0).kid(row().min_h(36.0).gap(4.0).kid(line(say!("G-code"), size(16.0).weight(600), t.ink).grow(1.0)).kid(ib_small(t, "close", false, act(|a| a.mill_code())).id("mill-code-close").tip(say!("Back to the settings"), "G", "")));
    let files = p.done.as_ref().map_or(&[][..], |d| &d.work.files);
    if files.len() > 1 && let Some(f) = files.get(c.file) { top = top.kid(select(t, "mill-file", None, &file_name(f, c.file), 32.0, |a, k| a.mill_file_menu(k))); }
    let x = &c.text;
    let n = x.len();
    let rows = a.code_rows() - 2.0;
    let (from, shift) = (c.top.floor() as usize, (c.top.fract() * f64::from(HIGH)) as f32);
    let here = a.mill_line().filter(|l| l.0 == c.file).map(|l| l.1);
    let mut list = stack();
    for (k, i) in (from..(from + rows as usize + 2).min(n)).enumerate() {
        let s = x.line(i);
        let w = s.trim_start_matches(|c: char| c == 'N' || c.is_ascii_digit()).trim_start();
        let ink = if s.starts_with('(') || s.starts_with(';') { t.green } else if w.starts_with("G0") { t.amber } else if w.starts_with(['G', 'X', 'Y', 'Z', 'I']) { t.ink } else { t.blue_ink };
        let mut e = row().abs(Some(0.0), Some(k as f32 * HIGH - shift), Some(0.0), None).h(HIGH).gap(10.0).pads(0.0, 14.0, 0.0, 0.0).cursor(Cursor::Hand).click(act(move |a| a.mill_code_go(i))).no_focus()
            .kid(text((i + 1).to_string(), size(12.0).even()).ink(t.ink3).w(58.0).put(Put::End).shrink(0.0)).kid(text(Name(s), size(13.0).even()).ink(ink).shrink(1.0));
        e = if here == Some(i) { e.fill(t.blue_soft) } else { e.hover(t.press) };
        list = list.kid(e);
    }
    let (share, at) = ((rows / n.max(1) as f64).min(1.0) as f32, (c.top / (n as f64 - rows).max(1.0)) as f32);
    let bar = draw(move |b, m| { if share < 1.0 { let h = (m.r.h * share).max(28.0); b.fill(rect(m.r.x + 3.0, m.r.y + (m.r.h - h) * at, 5.0, h), 2.5, t.ink3.fade(if m.hover { 0.8 } else { 0.4 })); } }).abs(None, Some(0.0), Some(0.0), Some(0.0)).w(11.0).id("mill-code-bar")
        .raw(move |r, m| match r { Raw::Down(d) | Raw::Drag(d) => { let to = f64::from(((d.at.y - m.y) / m.h.max(1.0)).clamp(0.0, 1.0)); Some(act(move |a| { let (n, now, rows) = (a.mills().and_then(|p| p.code.as_ref()).map_or(0, |c| c.text.len()) as f64, a.mills().and_then(|p| p.code.as_ref()).map_or(0.0, |c| c.top), a.code_rows() - 2.0); a.mill_code_scroll((n - rows).max(0.0) * to - now); })) } _ => None }).steps(|n| Some(act(move |a| a.mill_code_scroll(-n)))).named(say!("Lines of the program"));
    let wheel = row().cover().id("mill-code-lines").raw(|r, _| if let Raw::Wheel(_, by, _) = r { Some(act(move |a| a.mill_code_scroll(f64::from(by / HIGH)))) } else { None });
    let foot = col().pads(10.0, 16.0, 12.0, 16.0).line_top(t.line2).kid(text(say!("{n} line|{n} lines"), small().even()).ink(t.ink3));
    col().id("left").kid(top).kid(list.kid(wheel.through()).kid(bar).grow(1.0).clip()).kid(foot)
}
fn file_name(f: &app_mill::File, i: usize) -> Said { let s = f.name.rfind(" side ").map_or_else(|| f.name.rsplitn(3, ' ').next().unwrap_or("").to_string(), |k| f.name[k + 1..].to_string()); let no = i + 1; if f.tools.len() == 1 { let tool = f.tools[0] + 1; if f.side > 0 || s.starts_with("side") { say!("{no}. T{tool}, side {}", f.side + 1) } else { Said::name(format!("{no}. T{tool}")) } } else { say!("Side {}", f.side + 1) } }

impl App {
    pub fn machine_menu(&mut self, k: u64) { let now = self.machine().id; let l = machines().map(|m| { let id = m.id; entry(None, Said::known(m.name), act(move |a| a.mill_on(id))).hint(Said::known(m.say)).on(id == now) }).collect(); self.open_menu(To::Key(k), At::Below, l); }
    pub fn stuff_menu(&mut self, k: u64) {
        let (now, made) = (self.mill_doc().map_or(String::new(), |d| d.stuff.clone()), self.mill_made_of());
        let mut l = vec![entry(None, say!("What the part is made of"), act(|a| a.mill_put(|p| p.stuff = String::new()))).hint(made.map_or(say!("Not known"), |m| Said::known(app_mill::stuff(m).name))).on(now.is_empty()), divider()];
        l.extend(STUFFS.iter().map(|s| { let id = s.id; entry(None, Said::known(s.name), act(move |a| a.mill_put(|p| p.stuff = id.into()))).on(id == now) }));
        self.open_menu(To::Key(k), At::Below, l);
    }
    pub fn mill_body_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let now = crate::mill::body_of(w);
        let l = w.shown.iter().enumerate().filter(|(_, s)| !s.solid.body.sheet && !w.part.look(s.solid.id).hide).map(|(i, s)| { let id = s.solid.id; entry(None, w.body_name(id), act(move |a| a.mill_put(|p| { p.body = Some(id); p.lay = vec![]; p.off.clear(); }))).hint(stuff_of(w.part.material_of(id)).map_or(Said::default(), |m| Said::known(app_mill::stuff(m).name))).on(Some(i) == now) }).collect();
        self.open_menu(To::Key(k), At::Below, l);
    }
    pub fn mill_file_menu(&mut self, k: u64) {
        let Some((d, now)) = self.mills().and_then(|p| Some((p.done.clone()?, p.code.as_ref()?.file))) else { return };
        let l = d.work.files.iter().enumerate().map(|(i, f)| entry(None, file_name(f, i), act(move |a| { a.mill_code_file(i); if let Some(t) = a.mills().and_then(|p| p.done.as_ref()?.film.when(i, 0)) { a.mill_go(t); } })).hint(if f.tools.len() == 1 { d.tools.get(f.tools[0]).map_or(Said::default(), called) } else { say!("{n} tool|{n} tools", n = f.tools.len()) }).on(i == now)).collect();
        self.open_menu(To::Key(k), At::Below, l);
    }
    pub fn tool_menu(&mut self, k: u64) {
        let l = Kind::ALL.into_iter().map(|q| entry(Some(sign_of(q)), q.name(), act(move |a| a.mill_size_menu(k, q))).hint(use_of(q))).collect();
        self.open_menu(To::Key(k), At::BelowEnd, l);
    }
    fn mill_size_menu(&mut self, k: u64, q: Kind) {
        let sizes: &[f64] = match q { Kind::Flat => &[1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0], Kind::Ball => &[1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0], Kind::Point => &[3.0, 6.0, 8.0, 10.0, 12.0], Kind::Drill => &[2.0, 2.5, 3.0, 3.3, 4.0, 4.2, 5.0, 6.0, 6.8, 8.0, 8.5, 10.0] };
        let l = sizes.iter().map(|d| { let t = Tool::new(q, *d); entry(Some(sign_of(q)), called(&t), act(move |a| a.mill_tool_add(t))) }).collect();
        self.open_menu(To::Key(k), At::BelowEnd, l);
    }
    pub fn pace_menu(&mut self, k: u64) {
        let now = self.mills().map_or(0.0, |p| p.pace);
        let l = [(0.0, say!("All of it in 45 seconds")), (1.0, say!("As fast as the machine")), (5.0, say!("5 times as fast")), (20.0, say!("20 times as fast")), (100.0, say!("100 times as fast"))].map(|(v, n)| entry(None, n, act(move |a| { if let Some(p) = &mut a.mill { p.pace = v; } a.dirty = true; })).on(v == now)).into_iter().collect();
        self.open_menu(To::Key(k), At::AboveMid, l);
    }
}

// ---- right: what comes out ----
fn mood(g: Grade) -> Mood { match g { Grade::Bad => Mood::Bad, Grade::Warn => Mood::Warn, Grade::Good => Mood::Good } }
fn check_row(v: &V<'_>, c: &Check) -> El {
    let t = v.t;
    let now = v.a.mills().and_then(|p| p.spot.as_ref()).filter(|s| s.check == *c).map(|s| s.no);
    let mut more = vec![];
    if let Some(f) = c.fix { more.push(chip(t, None, f.say(), act(move |a| a.mill_fix(f))).id(("mfix", c.say.english().to_owned()))); }
    if !c.at.is_empty() { let q = c.clone(); let n = c.at.len(); more.push(chip(t, None, &match now { Some(i) if n > 1 => say!("Next, {} of {n}", i + 1), _ => say!("Show") }, act(move |a| a.mill_look(&q))).id(("mshow", c.say.english().to_owned()))); }
    if c.grade == Grade::Good { return check(t, Mood::Good, &c.say, None); }
    note(t, mood(c.grade), &c.say, more).margin(0.0, 0.0, 6.0, 0.0)
}
/// One step: a switch, what it does and with which tool, how long it takes. Open it shows its numbers.
fn step(v: &V<'_>, o: &Op, tool: Option<usize>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.mills() else { return row() };
    let (open, at) = (p.open.as_deref() == Some(o.id.as_str()), !p.end && p.now().is_some_and(|n| a.mill_scene(&o.id) == Some(n.scene)));
    let [on1, over, go, flip] = [o.id.clone(), o.id.clone(), o.id.clone(), o.id.clone()];
    let on = o.on;
    let c = tool.map_or(t.ink3, |i| hue(t, i));
    let tick = draw(move |b, n| { let r = rect(n.r.x + 2.0, n.r.y + 2.0, 16.0, 16.0); b.panel(r, 4.0, if on { t.blue } else { t.field }, 1.0, if on { t.blue } else { t.ink3 }); if on { let m = r.mid(); let w = app_ui::geom::rgb(0xffffff); b.line(pt(m.x - 4.0, m.y + 0.2), pt(m.x - 1.2, m.y + 3.0), 1.8, w); b.line(pt(m.x - 1.2, m.y + 3.0), pt(m.x + 4.2, m.y - 3.2), 1.8, w); } }).size(20.0, 20.0).shrink(0.0).id(("mill-on", on1)).cursor(Cursor::Hand).click(act(move |a| a.mill_step_on(&flip))).tip(if on { say!("Leave it out") } else { say!("Do it") }, "", "");
    let mut e = row().id(("mill-step", over.clone())).align(Put::Start).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 5.0).gap(8.0).round(R2).enter(act(move |a| a.mill_hover(Some(over.clone())))).leave(act(|a| a.mill_hover(None))).kid(tick);
    let words = col().grow(1.0).kid(line(o.step.name(), mid(), if on { t.ink } else { t.ink3 })).kid(row().gap(6.0).kid(row().size(9.0, 9.0).round(4.5).fill(c)).kid(line(tool.map_or_else(|| called(&o.tool), |i| numbered(i, &o.tool, "  ")), small(), t.ink3)));
    e = e.kid(words).kid(text(if on { lasts(o.secs) } else { say!("left out") }, small().even()).ink(t.ink3).shrink(0.0));
    if on { e = e.cursor(Cursor::Hand).click(act(move |a| a.mill_step(&go))); }
    let e = if open || at { e.fill(t.blue_soft) } else { e.hover(t.hover) };
    if !open || !on { return e; }
    let k = |n: Said, s: Said| kv(t, n, value(t, s));
    let r = &o.run;
    let mut b = col().pads(2.0, 0.0, 8.0, 20.0).kid(k(say!("Spindle speed"), say!("{} /min", fmt(r.turns, 0)))).kid(k(say!("Feed"), say!("{} mm/min", fmt(if o.tool.kind == Kind::Drill { r.down } else { r.feed }, 0))));
    if matches!(o.step, Step::Rough | Step::Rest | Step::Out) { b = b.kid(k(say!("Depth of a cut"), say!("{} mm", fmt(r.deep, 2)))); }
    if matches!(o.step, Step::Rough | Step::Rest) { b = b.kid(k(say!("Beside the last way"), say!("{} mm", fmt(r.beside, 2)))); }
    let id = o.tool.id();
    b = b.maybe(r.held.map(|h| little(t, match h { app_mill::Held::Fast => say!("The spindle can't turn faster, that sets the feed."), app_mill::Held::Slow => say!("The spindle can't turn slower. The edge gets hotter than is good."), app_mill::Held::Feed => say!("The machine can't go faster, so it turns slower than it could."), app_mill::Held::Power => say!("The power of the spindle sets the depth.") }).margin(4.0, 0.0, 0.0, 0.0)))
        .kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, say!("Change its numbers"), act(move |a| { a.left = true; if let Some(p) = &mut a.mill { (p.code, p.tool) = (None, Some(id.clone())); } a.sized(); }))));
    col().kid(e).kid(b)
}
pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.mills(), a.work()) else { return row() };
    if p.empty { return frame(t, "mill", vec![title(t, Some("mill"), say!("Nothing to mill yet"), None), section(t, true).kid(para(say!("The part has no solid. Its first steps need to work before it can be milled."), body(), t.ink2))], Some(col().kid(btn(t, None, say!("Open the part"), Look::Plain, act(|a| a.close_mill()))))); }
    let name = w.shown.iter().filter(|s| !s.solid.body.sheet).nth(1).and_then(|_| p.form.as_ref()).map_or_else(|| Said::name(w.part.called()), |f| w.body_name(f.key.0));
    let Some(d) = p.done.as_ref() else {
        let stuck = !a.mill_busy();
        let s = section(t, true).kid(if stuck { note(t, Mood::Bad, say!("This part cannot be planned"), vec![]) } else { little(t, if p.form.is_none() { say!("Looking at it from all sides") } else { say!("Choosing tools and their ways") }) }).maybe((!stuck).then(|| line_of(a, t, p.planning().map(|s| s.0 as f32), true).margin(8.0, 0.0, 0.0, 0.0)));
        return frame(t, "mill", vec![title(t, Some("mill"), if stuck { say!("Milling") } else { say!("Planning") }, Some(para(name, body(), t.ink2))), s], None);
    };
    let (plan, exact) = (d.plan(), p.exact());
    let two = plan.sides.len() > 1;
    let nothing = d.film.ways.is_empty();
    let time = app_mill::hours(plan.secs());
    let mut l = vec![title(t, Some("mill"), &if nothing { say!("Nothing to mill") } else if exact { time } else { say!("About {time}") }, Some(para(Said::join([if two { say!("Both sides") } else { say!("One side") }, say!("{n} tool|{n} tools", n = d.tools.len()), say!("{n} file|{n} files", n = d.work.files.len())], ", "), body(), t.ink2)))];
    l.extend(super::variants::picker(t, w));
    // ---- whether it will work ----
    let mut s = section(t, true).kid(head(t, say!("Will it work?")));
    for c in &d.work.checks { s = s.kid(check_row(v, c)); }
    l.push(s);
    // ---- the steps ----
    for (i, q) in plan.sides.iter().enumerate() {
        let mut s = section(t, false).kid(head(t, &if two { say!("Side {}", i + 1) } else { say!("Steps") }));
        s = s.kid(little(t, held(plan, i)).margin(0.0, 0.0, 6.0, 0.0));
        for o in &q.ops { s = s.kid(step(v, o, d.tools.iter().position(|x| *x == o.tool))); }
        l.push(s);
    }
    // ---- the side that looks up ----
    let (all, now) = (a.mill_lays(), a.mill_turn());
    if all.len() > 1 {
        let mut s = section(t, false).kid(head(t, say!("Which side up?")));
        // the same for both sides, but each only once
        for (i, q) in all.iter().take(5).enumerate() {
            let (turn, on) = (q.turn, now.is_some_and(|n| q.is(&n)));
            let lost = q.lost(two);
            let say = if lost > 1.0 { say!("{} no tool gets to", Said::measure(if lost >= 1000.0 { format!("{} cm³", fmt(lost / 1000.0, 1)) } else { format!("{} mm³", fmt(lost, 0)) })) } else if !q.holds { say!("Every place is reached, but a vise finds no hold") } else { say!("Every place is reached") };
            let e = col().id(("mill-lay", i)).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 6.0).round(R2)
                .kid(row().gap(7.0).kid(line(Word(q.name), mid(), if on { t.blue_ink } else { t.ink })).maybe((i == 0).then(|| text(say!("Best"), size(12.5).weight(600)).ink(t.green))).kid(gap()).kid(text(Said::measure(q.size.map(|v| fmt(v, 0)).join(" × ")), small().even()).ink(t.ink3)))
                .kid(para(say, small(), if lost > 1.0 { t.amber } else { t.ink3 }));
            s = s.kid(if on { e.fill(t.blue_soft) } else { e.cursor(Cursor::Hand).click(act(move |a| a.mill_take(turn))).hover(t.hover).press(t.press) });
        }
        l.push(s);
    }
    let bad = d.bad();
    let foot = col().gap(8.0).kid(little(t, Word(NEW))).kid(off(btn(t, Some("export"), say!("Save the G-code"), Look::Main, act(|a| a.mill_save())).id("mill-save").tip(say!("Save the G-code"), "", say!("All files with a setup sheet: what to clamp, where zero is, which tools in which order")), nothing || !exact || bad))
        .maybe((bad && !nothing && exact).then(|| row().justify(Put::Center).kid(link(t, say!("Save it all the same"), act(|a| a.mill_save())).id("mill-save-bad"))));
    frame(t, "mill", l, Some(foot))
}
fn held(p: &app_mill::Plan, i: usize) -> Said {
    let s = &p.sides[i];
    match (p.hold, i) { (Hold::Vise, 0) => say!("The jaws hold the lowest {} mm of the block.", fmt(p.grip, 1)), (Hold::Vise, _) => say!("Turned over front to back. The jaws hold the finished sides {} mm deep.", fmt((s.floor - 1.0).max(0.0), 1)), (Hold::Board, 0) => say!("The plate lies on a board and is clamped at its rim.").then(app_mill::into(p).map_or(Said::default(), |d| say!("The drill goes {} mm into the board.", fmt(d, 1))), " "), _ => say!("The plate is turned over front to back.") }
}

// ---- on the stage ----
pub fn busy(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let (share, since) = a.mills()?.planning()?;
    if a.clock - since < 250.0 { return None; }
    Some(col().abs(Some(16.0), Some(16.0), None, None).w(200.0).pad(12.0, 9.0).gap(7.0).round(R2).floats(t).through()
        .kid(row().justify(Put::Between).gap(10.0).kid(line(say!("Planning"), size(14.0), t.ink)).kid(text(Said::measure(format!("{} %", fmt(share * 100.0, 0))), size(14.0).even()).ink(t.ink3).shrink(0.0))).kid(line_of(a, t, Some(share as f32), true)))
}
fn clock(s: f64) -> String { let s = s.round() as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
/// The whole run as a line below: every step in the colour of its tool, and a grip that travels through it.
pub fn scale(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let p = a.mills()?;
    let d = p.done.clone().filter(|d| !d.film.ways.is_empty())?;
    let room = a.stage();
    let now = p.now()?;
    let at = if p.end { d.film.secs() } else { p.t };
    let share = d.share(at) as f32;
    let sc = d.film.scenes.get(now.scene)?;
    let o = &d.plan().sides[sc.side].ops[sc.op];
    let two = d.plan().sides.len() > 1;
    let words = if p.end { say!("Finished") } else { let (step, tool) = (o.step.name(), numbered(now.tool, &o.tool, " ")); if two { say!("Side {}: {step}, {tool}", sc.side + 1) } else { Said::join([step, tool], ", ") } };
    let run = d.cutting();
    let k = app_ui::el::key("mill-pace");
    let pace = a.mill_pace();
    let top = row().h(26.0).gap(8.0).kid(ib_small(t, if p.play { "pause" } else { "play" }, p.play, act(|a| a.mill_play())).id("mill-run").tip(if p.play { say!("Stop") } else { say!("Simulate") }, "Space", ""))
        .kid(line(words, size(14.0).weight(500), t.ink).grow(1.0)).kid(text(say!("{} of {} cutting", clock(d.share(at) * run), clock(run)), size(14.0).even()).ink(t.ink2).shrink(0.0))
        .kid(row().id("mill-pace").h(24.0).pad(7.0, 0.0).gap(2.0).round(R1).shrink(0.0).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.pace_menu(k))).kid(text(Said::measure(format!("{}×", fmt(pace, if pace < 10.0 { 1 } else { 0 }))), small().even()).ink(t.ink2)).kid(icon("down", 12.0).ink(t.ink3)).tip(say!("How fast it runs here"), "", say!("Changing tools takes no time here")));
    let (hot, dd) = (p.hot.as_deref().and_then(|h| a.mill_scene(h)), d.clone());
    let bar = draw(move |b, n| {
        let (x, w) = (n.r.x + 8.0, n.r.w - 16.0);
        let (y, h) = (n.r.y + 8.0, 12.0);
        let mut last = x;
        b.cut(rect(x, y, w, h), 4.0);
        for (i, s) in dd.film.scenes.iter().enumerate() {
            let e = x + dd.share(s.to) as f32 * w;
            let side = dd.film.scenes.get(i + 1).is_some_and(|q| q.side != s.side);
            b.fill(rect(last, y, (e - last - if side { 3.0 } else { 1.0 }).max(0.6), h), 0.0, hue(t, s.tool).fade(if hot.is_some_and(|k| k != i) { 0.25 } else { 1.0 }));
            last = e;
        }
        let g = x + share * w;
        // what is still to come steps back
        b.fill(rect(g, y, (x + w - g).max(0.0), h), 0.0, t.float.fade(0.62));
        b.back();
        let r = rect(g - 5.0, y - 4.0, 10.0, h + 8.0);
        b.shadow(r, 4.0, pt(0.0, 1.0), 4.0, t.shade[1]);
        b.panel(r, 4.0, t.field, 1.5, t.blue);
    }).h(28.0).own(Put::Fill).id("mill-scale").cursor(Cursor::Slide).raw(|r, n| match r {
        Raw::Down(q) | Raw::Drag(q) => { let s = share_at(q.at.x, n); Some(act(move |a| a.mill_slide(s))) }
        Raw::Up(q) if q.phase != Phase::Stop => { let s = share_at(q.at.x, n); Some(act(move |a| a.mill_slide(s))) }
        Raw::Wheel(_, by, _) => { let s = -f64::from(by.signum()) * 0.005; Some(act(move |a| { a.mill_slide(a.mill_share() + s); })) }
        _ => None,
    }).steps(|n| Some(act(move |a| a.mill_slide(a.mill_share() + n * 0.005)))).named(say!("Time of the milling")).holds(format!("{} %", fmt(a.mill_share() * 100.0, 0)));
    Some(col().abs(Some(12.0), None, None, Some(12.0)).w((room.w - 24.0).max(120.0)).pads(5.0, 8.0, 4.0, 8.0).round(R3).fill(t.float.fade(0.92)).ring(0.5, t.line).solid().kid(top).kid(bar))
}
fn share_at(x: f32, n: Rect) -> f64 { f64::from(((x - n.x - 8.0) / (n.w - 16.0).max(1.0)).clamp(0.0, 1.0)) }
impl App {
    /// How much of the milling is over at the moment that is shown.
    fn mill_share(&self) -> f64 { self.mills().and_then(|p| { let d = p.done.as_ref()?; Some(d.share(if p.end { d.film.secs() } else { p.t })) }).unwrap_or(0.0) }
    pub fn mill_slide(&mut self, share: f64) { if let Some(t) = self.mills().and_then(|p| Some(p.done.as_ref()?.moment(share))) { if let Some(p) = &mut self.mill { p.spot = None; } self.mill_go(t); } }
}

pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.mills(), a.work()) else { return };
    // where the machine counts from
    if let Some([o, x, y, z]) = a.mill_axes().filter(|_| p.exact()) {
        let m = w.seen_at(o);
        for (e, n, c) in [(x, "X", t.red), (y, "Y", t.green), (z, "Z", t.blue)] {
            let q = w.seen_at(e);
            if (q - m).len() < 6.0 { continue; }
            let u = (q - m).unit();
            plate.line(vec![m, q], 2.0, c, false);
            plate.tip(q + u * 4.0, u, c);
            let l = q + u * 14.0;
            plate.set(rect(l.x - 8.0, l.y - 9.0, 16.0, 18.0), row().size(16.0, 18.0).justify(Put::Center).through().kid(text(Name(n), size(13.0).weight(600)).ink(c)));
        }
        plate.set(rect(m.x - 5.0, m.y - 5.0, 10.0, 10.0), draw(move |b, n| b.disc(n.r.mid(), 4.0, t.field, 2.0, t.ink)).size(10.0, 10.0).tip(say!("Zero point"), "", p.done.as_ref().map_or(Said::default(), |d| app_mill::zero_say(d.plan(), p.now().map_or(0, |n| n.side)))));
    }
    if let Some(s) = &p.spot && w.flight.is_none() && let Some(q) = s.check.at.get(s.no) {
        let m = w.seen_at(kern_math::Vec3::new(q[0], q[1], q[2]));
        let words = if s.check.at.len() > 1 { say!("Here, {} of {}", s.no + 1, s.check.at.len()) } else { say!("Here") };
        let wide = app_ui::tongue::shown(&words).chars().count() as f32 * 7.6 + 22.0;
        let c = match s.check.grade { Grade::Bad => t.red, Grade::Warn => t.amber, Grade::Good => t.green };
        let to = m + pt(26.0, -34.0);
        plate.line(vec![m, to], 1.5, c, false);
        plate.set(rect(m.x - 5.0, m.y - 5.0, 10.0, 10.0), draw(move |b, n| b.disc(n.r.mid(), 4.0, c, 1.5, t.field)).size(10.0, 10.0).through());
        plate.set(rect(to.x, to.y - 15.0, wide, 30.0), row().size(wide, 30.0).justify(Put::Center).round(R2).floats(t).through().kid(text(words, mid().even()).ink(t.ink)));
    }
}
