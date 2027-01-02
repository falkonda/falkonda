//! The page that shows two versions against each other: what is compared on the left, the list of differences on the right.
use ecad_say::{Said, code, say};
use super::V;
use super::right::{frame, title};
use crate::app::*;
use crate::differ::page::{Other, Page, Show};
use crate::files::ago;
use crate::kit::*;
use crate::theme::*;
use app_differ::{Change, Did, summary};
use app_ui::geom::Color;
use app_ui::el::{Cursor, Put, Side, To, col, icon, row, text};

fn little(t: T, s: impl ecad_say::Say) -> El { para(s, size(14.0), t.ink3) }
fn ink(t: T, d: Did) -> Color { match d { Did::Added => t.green, Did::Removed => t.red, Did::Changed => t.blue_ink } }
fn mark(d: Did) -> &'static str { match d { Did::Added => "+", Did::Removed => "−", Did::Changed => "•" } }

// ---- left: what with what ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.differs() else { return row() };
    let mut s = section(t, true).kid(head(t, say!("Compare versions")));
    let other = p.other.as_ref().map(Other::name);
    s = s.kid(select(t, "differ-with", None, other.clone().unwrap_or_else(|| say!("Choose a file")), 34.0, |a, k| a.differ_menu(k)).tip(say!("Compare with something else"), "", say!("An earlier version, a commit of git, or a file that somebody sent")));
    let (x, y) = (other.unwrap_or_else(|| say!("Nothing yet")), say!("As it is open now"));
    let (before, after) = if p.newer { (y, x) } else { (x, y) };
    let side = |c: Color, n: Said, w: Said| row().min_h(44.0).gap(10.0).align(Put::Center).kid(row().w(10.0).h(10.0).round(5.0).fill(c)).kid(col().grow(1.0).kid(line(n, small(), t.ink3)).kid(line(w, mid(), t.ink)));
    s = s.kid(side(t.red, say!("Before, red"), before).margin(8.0, 0.0, 0.0, 0.0)).kid(side(t.green, say!("After, green"), after));
    if p.other.is_some() { s = s.kid(btn(t, Some("flip"), say!("Swap the two"), Look::Plain, act(|a| a.differ_swap())).id("differ-swap").margin(6.0, 0.0, 0.0, 0.0)); }
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0).kid(s);
    e = e.kid(section(t, false).kid(switch(t, say!("Also how it looks"), p.all, act(|a| a.differ_all())).id("differ-all").tip(say!("Also how it looks"), "", say!("Colours, names of steps and their order too: what changes nothing about the shape"))));
    if p.found.is_some() && matches!(p.other, Some(Other::File(_))) && !p.loose() {
        e = e.kid(section(t, false).kid(head(t, say!("Two people's work"))).kid(little(t, say!("Takes over what only they changed. Where you both changed the same, yours stays and you are told.")))
            .kid(btn(t, Some("combine"), say!("Put both together"), Look::Plain, act(|a| a.differ_join(None))).id("differ-join").margin(10.0, 0.0, 0.0, 0.0).tip(say!("Put both together"), "", say!("It finds by itself which version you both began with\nAlso known as merge"))));
    }
    if p.loose() { e = e.kid(section(t, false).kid(head(t, say!("Only a shape"))).kid(little(t, say!("This file has no steps and no parameters, so the shapes are compared. How another program cut a surface into faces makes no difference.")))); }
    e
}
impl App {
    pub fn differ_menu(&mut self, k: u64) {
        let Some(p) = self.differs() else { return };
        let mut l = vec![entry(Some("folder"), say!("Another file"), act(|a| a.differ_file())).hint(say!("From a colleague or a supplier: .cad, STEP, Fusion 360, SolidWorks"))];
        let now = p.other.clone();
        let mut kept = vec![];
        let mut done = vec![];
        for o in p.choices.iter().take(40) {
            let (q, on) = (o.clone(), Some(o) == now.as_ref());
            let e = entry(None, o.name(), act(move |a| a.differ_with(q.clone()))).on(on);
            match o { Other::Kept(..) => kept.push(e), Other::Commit(c) => done.push(e.hint(ago(c.when))), Other::File(_) => l.push(e) }
        }
        for (n, q) in [(12, kept), (20, done)] { if !q.is_empty() { l.push(divider()); l.extend(q.into_iter().take(n)); } }
        self.open_menu(To::Key(k), Side::Below, l);
    }
}

// ---- right: the list ----
pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.differs() else { return row() };
    if p.other.is_none() {
        return frame(t, "differ", vec![title(t, Some("differ"), say!("Compare with what?"), Some(para(say!("There is no earlier version yet. The first one is kept with the next change. Until then, take another file."), body(), t.ink2)))], Some(btn(t, Some("folder"), say!("Choose a file"), Look::Main, act(|a| a.differ_file())).id("differ-file")));
    }
    if let Some(e) = &p.no { return frame(t, "differ", vec![title(t, Some("warn"), say!("It cannot be compared"), Some(para(e.clone(), body(), t.ink2)))], Some(btn(t, Some("folder"), say!("Choose another file"), Look::Main, act(|a| a.differ_file())))); }
    let Some(f) = p.found.as_ref() else { return frame(t, "differ", vec![title(t, Some("differ"), say!("Comparing"), Some(para(say!("Both versions are built and held against each other."), body(), t.ink2)))], None) };
    let list = p.list();
    let shown: Vec<Change> = list.iter().map(|c| c.1.clone()).collect();
    let more = f.changes.len() - list.len();
    let none = list.is_empty();
    let big = if none { say!("No difference") } else { say!("{n} difference|{n} differences", n = list.len()) };
    let under = if none { if more > 0 { say!("{n} thing only looks different|{n} things only look different", n = more) } else { say!("Both are the same") } } else { summary(&shown) };
    let mut l = vec![title(t, Some(if none { "check" } else { "differ" }), big, Some(para(under, body(), t.ink2)))];
    if let Some(j) = &p.joined { l.push(joined(t, j)); }
    let several = f.old.project.items.len().max(f.new.project.items.len()) > 1;
    let mut items: Vec<u32> = vec![];
    for (_, c) in &list { if !items.contains(&c.item) { items.push(c.item); } }
    for k in &f.looks { if !items.contains(&k.item) && !k.sums().is_empty() { items.push(k.item); } }
    let at = p.look().map(|k| k.item);
    for id in items {
        let look = f.look(id).filter(|_| id != 0);
        let mut s = col().pads(4.0, 8.0, 10.0, 8.0).line_top(t.line2);
        let name = list.iter().find(|c| c.1.item == id).map(|c| Said::name(c.1.of.clone())).filter(|n| !n.is_empty()).or_else(|| look.map(|k| Said::name(k.name.clone())));
        if let (true, Some(n)) = (several, name.filter(|_| id != 0)) { s = s.kid(row().min_h(34.0).pads(6.0, 8.0, 0.0, 8.0).gap(8.0).kid(icon(if look.is_some_and(|k| k.new.iter().chain(&k.old).any(|q| q.comp.is_some())) { "asm" } else { "part" }, 18.0).ink(if at == Some(id) { t.blue_ink } else { t.ink2 })).kid(line(n, size(16.0).weight(620), t.ink).grow(1.0))); }
        if let Some(k) = look {
            for (n, x, y) in k.sums() { s = s.kid(col().pads(4.0, 8.0, 2.0, 8.0).kid(line(n, small(), t.ink3)).kid(row().gap(7.0).kid(para(say!("{x} → {y}"), mid(), t.ink)))); }
            if let Some(e) = &k.trouble { s = s.kid(row().pad(8.0, 4.0).kid(check(t, Mood::Warn, say!("The shape could not be compared: {e}"), None))); }
        }
        let mut kind = None;
        for (i, c) in list.iter().filter(|c| c.1.item == id) {
            if kind != Some(c.kind) { s = s.kid(row().min_h(30.0).pads(10.0, 8.0, 2.0, 8.0).kid(line(c.kind.name(), size(14.0).weight(600), t.ink2))); kind = Some(c.kind); }
            s = s.kid(one(t, p, *i, c));
        }
        l.push(s);
    }
    if more > 0 && !none { l.push(section(t, false).kid(link(t, say!("{more} more only looks different|{more} more only look different"), act(|a| a.differ_all())))); }
    frame(t, "differ", l, (!none).then(|| row().kid(btn_key(t, if p.pick.is_some() { say!("Next difference") } else { say!("Show one after the other") }, "W", act(|a| { a.differ_key("W"); })).grow(1.0))))
}
fn one(t: T, p: &Page, i: usize, c: &Change) -> El {
    let on = p.pick == Some(i);
    let mut e = col().id(("differ", i)).pad(8.0, 6.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a: &mut App| { let on = a.differs().is_some_and(|p| p.pick == Some(i)); a.differ_pick(if on { None } else { Some(i) }); }))
        .kid(row().align(Put::Start).gap(9.0).kid(text(mark(c.did), size(17.0).weight(700)).ink(ink(t, c.did)).w(13.0).shrink(0.0)).kid(col().grow(1.0).gap(1.0).kid(para(c.name.clone(), mid(), if on { t.blue_ink } else { t.ink })).maybe((!c.words.is_empty()).then(|| para(c.words.clone(), size(14.0), t.ink2)))));
    if on && p.can_take(c) { e = e.kid(row().pads(4.0, 0.0, 2.0, 21.0).kid(btn_key(t, if p.newer { say!("Take this over") } else { say!("Bring this back") }, code("Enter"), act(move |a| a.differ_take(i))).id(("differ-take", i)).tip(if p.newer { say!("Take this over") } else { say!("Bring this back") }, code("Enter"), say!("Only this changes, all else stays. Ctrl Z takes it back")))); }
    if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) }
}
fn joined(t: T, j: &crate::differ::page::Joined) -> El {
    let mut s = section(t, false).kid(head(t, say!("Put together")));
    let open: Vec<usize> = (0..j.clashes.len()).filter(|i| !j.done.contains(i)).collect();
    s = s.kid(check(t, if open.is_empty() { Mood::Good } else { Mood::Warn }, if open.is_empty() { say!("All of {} is in it. Nobody has seen both together yet, so look through it once", j.theirs) } else { say!("You both changed {n} thing. Yours is in it|You both changed {n} things. Yours is in it", n = open.len()) }, None));
    for i in open {
        let c = &j.clashes[i];
        let or = |s: &Said| if s.is_empty() { say!("nothing") } else { s.clone() };
        s = s.kid(col().id(("differ-clash", i)).pads(8.0, 0.0, 6.0, 0.0).gap(4.0).kid(para(c.what.clone(), mid(), t.ink)).kid(para(say!("Yours: {}", or(&c.mine)), size(14.0), t.ink2)).kid(para(say!("Theirs: {}", or(&c.theirs)), size(14.0), t.ink2))
            .kid(row().gap(8.0).pads(4.0, 0.0, 0.0, 0.0).kid(btn(t, None, say!("Keep yours"), Look::Plain, act(move |a| a.differ_settled(i))).id(("differ-mine", i))).kid(btn(t, None, say!("Take theirs"), Look::Plain, act(move |a| a.differ_decide(i))).id(("differ-theirs", i)))));
    }
    s.kid(little(t, say!("You both began with this version: {}", j.base)).margin(8.0, 0.0, 0.0, 0.0))
}

// ---- the strip and the foot ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some(p) = v.a.differs() else { return r };
    r.kid(tool("left", say!("Back"), false, act(|a| a.close_differ())).id("differ-back").tip(say!("Back to the part"), code("Esc"), "")).kid(rule())
        .kid(tool("differ", say!("Both"), p.show == Show::Both, act(|a| a.differ_show(Show::Both))).id("differ-both").tip(say!("Both"), "", say!("What is gone in red, what is new in green")))
        .kid(tool("eye", say!("Before"), p.show == Show::Before, act(|a| a.differ_show(Show::Before))).id("differ-before").tip(say!("Before"), "B", say!("Only the older one. Space goes to and fro")))
        .kid(tool("eye", say!("After"), p.show == Show::After, act(|a| a.differ_show(Show::After))).id("differ-after").tip(say!("After"), "A", say!("Only the newer one. Space goes to and fro")))
        .kid(rule()).kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/compare.md"))).tip(say!("How to"), "F1", say!("Compare two versions, and put two together")))
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.differs() else { return Said::default() };
    if p.busy() { say!("Comparing both versions") } else if p.pick.is_some() { say!("**Esc** shows all of them again, **Space** goes between before and after") } else { say!("**Click** a line, or a coloured face, to see one difference") }
}
pub fn busy(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let since = a.differs()?.since()?;
    if a.clock - since < 300.0 { return None; }
    Some(col().abs(Some(16.0), Some(16.0), None, None).w(200.0).pad(12.0, 9.0).gap(7.0).round(R2).floats(t).through().kid(line(say!("Comparing"), size(14.0), t.ink)).kid(crate::going::line_of(a, t, None, true)))
}
