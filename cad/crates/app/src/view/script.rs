//! The part as text. Every step has its lines, every number in them is a caliper, and a line that is typed below becomes a step.
use ecad_say::{Said, say};
use super::V;
use crate::kit::*;
use crate::num::How;
use crate::script::{Answer, number_of, number_text};
use crate::theme::*;
use crate::work::{Sel, Work};
use app_engine::Is;
use app_engine::script::{Bit, Of};
use app_ui::el::{Cursor, Field, Put, Span, col, field, icon, key, rich, row, space, span, stack, text};
use app_ui::font::Type;
use std::collections::HashMap;
use std::rc::Rc;

const FS: f32 = 13.5;
const HIGH: f32 = 21.0;
/// A line goes on this far to the right below its beginning.
const IN: f32 = 19.0;
/// The column with the numbers of the lines.
const SIDE: f32 = 34.0;

pub fn panel(v: &mut V<'_>, w: &Work) -> El {
    let t = v.t;
    let head = row().min_h(40.0).shrink(0.0).pads(6.0, 10.0, 6.0, 16.0).gap(2.0).kid(line(say!("Script"), size(16.0).weight(600), t.ink).grow(1.0)).kid(super::left::play(v, w)).kid(super::left::flip(v));
    let mut l = col().id("script").scroll().grow(1.0).pads(2.0, 0.0, 14.0, 0.0);
    match &w.code.text {
        None => l = l.kid(para(if w.part.steps.is_empty() { say!("Every step becomes a line of text here. Type one below, such as b=box(40,30,10).") } else { say!("Writing…") }, body(), t.ink3).margin(0.0, 16.0, 0.0, 16.0)),
        Some(_) => l = l.kids(lines(v, w)),
    }
    col().kid(head).kid(l).kid(typing(v, w))
}

/// What is chosen for the picture or the film, as text.
pub fn films(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let lines = a.film_lines();
    let now = a.page().filter(|_| a.pic().is_some_and(|p| p.film > 0)).and_then(crate::picture::Page::scene);
    let head = row().min_h(40.0).shrink(0.0).pads(6.0, 10.0, 6.0, 16.0).gap(2.0).kid(line(if now.is_some() { say!("Video as a script") } else { say!("Picture as a script") }, size(16.0).weight(600), t.ink).grow(1.0))
        .kid(ib_small(t, "copy", false, act(|a| a.film_copy())).id("film-copy").tip(say!("Copy the whole script"), "", say!("The part, and everything here")))
        .kid(ib_small(t, "script", true, act(|a| a.show_script(false))).id("flip").tip(say!("Back to the ready looks"), "", ""));
    let mut l = col().id("script").scroll().grow(1.0).pads(2.0, 0.0, 14.0, 0.0);
    for (i, q) in lines.iter().enumerate() {
        let mut pieces = vec![];
        paint(&q.text, t, false, &mut pieces);
        let mut e = row().id(("fl", i)).align(Put::Start).pads(1.0, 12.0, 1.0, 0.0)
            .kid(row().w(SIDE).h(HIGH).shrink(0.0).justify(Put::End).pads(0.0, 12.0, 0.0, 0.0).kid(text((i + 1).to_string(), Type::code(12.5)).ink(t.ink3.fade(0.8))))
            .kid(flow(pieces).grow(1.0));
        if let Some(s) = q.scene {
            e = e.cursor(Cursor::Hand).no_focus().click(act(move |a| a.reel_scene(s)));
            (e.on.focus, e.on.keys) = (false, true);
        }
        // a line can be taken down, changed and sent again
        let (one, two) = (q.text.clone(), q.text.clone());
        if !one.starts_with('#') { e = e.keys().named(one.clone()).menu(act(move |a| { let (one, two) = (one.clone(), two.clone()); a.open_here(vec![entry(Some("edit"), say!("Put it into the line below"), act(move |a| a.take_next(&one))), entry(Some("copy"), say!("Copy this line"), act(move |a| { a.clip = Some(two.clone()); a.tell(say!("The line is copied"), None); }))]); })); }
        let on = q.scene.is_some() && q.scene == now;
        l = l.kid(if on { e.fill(t.blue_soft).kid(row().abs(Some(0.0), Some(0.0), None, Some(0.0)).w(3.0).fill(t.blue).through()) } else if q.scene.is_some() { e.hover(t.hover) } else { e });
    }
    // nobody has to know the words
    let words = app_film::words::help().into_iter().map(|h| { let w = h.0; chip(t, None, w, act(move |a| a.take_next(&format!("{w}(")))).tip(w, "", &Said::name(ecad_say::plain!("{w}({}", h.1)).then(h.2, "  ")) });
    l = l.kid(col().pads(18.0, 16.0, 0.0, 16.0).gap(8.0).kid(para(say!("Click a word to begin a new line with it:"), size(14.0), t.ink3)).kid(row().wrap().gap(5.0).kids(words)));
    col().kid(head).kid(l).kid(typing(v, w))
}

/// A piece of a line: letters, or a number that can be slid.
enum Piece { Text(Span), El(El) }

fn lines(v: &mut V<'_>, w: &Work) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(s) = &w.code.text else { return vec![] };
    let picked = w.step_picked();
    let own = w.tool.as_ref().and_then(|t| t.step);
    let from: Vec<u32> = w.sel.iter().filter(|p| !matches!(p.what, Sel::Step(_))).filter_map(|p| w.made_by(&p.what)).collect();
    let mut told = false;
    let mut often: HashMap<app_doc::At, usize> = HashMap::new();
    let mut out = vec![];
    for (i, l) in s.lines.iter().enumerate() {
        let step = if let Of::Step(id) = l.of { Some(id) } else { None };
        let is = step.and_then(|id| w.built.as_ref()?.step(id)).map(|d| &d.is);
        let off = step.and_then(|id| w.part.step(id)).is_some_and(|s| s.off);
        let gone = step.is_some_and(|id| w.part.step(id).is_none());
        let bad = matches!(is, Some(Is::Fails(_))) && !off;
        let on = step.is_some() && (step == picked || step == own);
        let near = !on && step.is_some_and(|id| from.contains(&id));
        let mut pieces: Vec<Piece> = vec![];
        let note = l.is_note();
        for (k, b) in l.bits.iter().enumerate() {
            match b {
                Bit::Code(c) => paint(c, t, bad, &mut pieces),
                Bit::Say(c) => for w in c.split_inclusive(' ') { pieces.push(Piece::Text(span(w, Type::code(FS)).color(t.ink3))); }
                Bit::Long(c) => if w.code.wide.contains(&(i, k)) { paint(c, t, bad, &mut pieces); pieces.push(Piece::El(fold(t, i, k, true, 0))); } else { pieces.push(Piece::El(fold(t, i, k, false, c.split("],").count()))); },
                Bit::Num { at, code, .. } => {
                    // the same number a second time in the script needs a key of its own
                    let n = often.entry(at.clone()).or_default();
                    *n += 1;
                    let place = ["code", "code 2", "code 3", "code 4"].get(*n - 1).copied();
                    let is = number_of(b).filter(|_| !gone).and_then(|n| a.info(&n).map(|_| n));
                    match (place, is) {
                        (Some(place), Some(n)) => { let ink = if note { t.ink2 } else { t.ink }; pieces.push(Piece::El(a.num_as(n, place, How::Code, Some(&|v| Said::name(number_text(b, v))), ink))); }
                        _ => pieces.push(Piece::Text(span(code.clone(), Type::code(FS).weight(600)).color(t.ink))),
                    }
                }
            }
        }
        let mut e = row().id(("ln", i)).align(Put::Start).pads(1.0, 12.0, 1.0, 0.0)
            .kid(row().w(SIDE).h(HIGH).shrink(0.0).justify(Put::End).pads(0.0, 12.0, 0.0, 0.0).kid(text((i + 1).to_string(), Type::code(12.5)).ink(t.ink3.fade(0.8))))
            .kid(flow(pieces).grow(1.0));
        if let Some(id) = step {
            e = e.cursor(Cursor::Hand).no_focus().click(act(move |a| a.pick(Sel::Step(id), false))).double(act(move |a| a.edit_step(id))).enter(act(move |a| a.hover_step(Some(id)))).leave(act(move |a| a.hover_step(None)));
            e.on.focus = false;
        }
        let says: String = l.bits.iter().map(|b| match b { Bit::Code(c) | Bit::Say(c) | Bit::Long(c) => c.as_str(), Bit::Num { code, .. } => code.as_str() }).collect();
        e = e.menu(act(move |a| a.line_menu(i, step))).keys().named(format!("{}  {says}", i + 1));
        if on { e = e.fill(t.blue_soft); } else if step.is_some() { e = if w.hot_step == step { e.fill(t.hover) } else { e.hover(t.hover) }; }
        if on || near { e = e.kid(row().abs(Some(0.0), Some(0.0), None, Some(0.0)).w(3.0).fill(if on { t.blue } else { t.blue.fade(0.5) }).through()); }
        if off || matches!(is, Some(Is::Later)) { e = e.alpha(0.5); } else if matches!(is, Some(Is::Waits(_))) { e = e.alpha(0.62); }
        out.push(e);
        // the first one that does not work says why, with what would help
        if let (Some(Is::Fails(f)), Some(id), false) = (is, step, told || own == step) {
            told = true;
            let fixes = w.mends.get(&id).cloned().unwrap_or_default();
            out.push(col().margin(3.0, 14.0, 8.0, SIDE).gap(6.0).kid(para(f.why.clone(), size(14.5), t.red)).maybe((!fixes.is_empty()).then(|| row().wrap().gap(5.0).kids(fixes.iter().take(3).map(|f| { let g = f.clone(); chip(t, None, &f.say, act(move |a| a.mend(&g))) })))));
        }
    }
    out
}

/// A lot of numbers that say little: folded until somebody wants to see them.
fn fold(t: T, i: usize, k: usize, open: bool, many: usize) -> El {
    let e = row().id(("fold", i, k)).h(18.0).margin(1.5, 2.0, 1.5, 2.0).pad(6.0, 0.0).gap(3.0).round(R1).fill(t.well).ink(t.ink2).cursor(Cursor::Hand).hover(t.press).click(act(move |a| a.unfold(i, k)));
    if open { e.kid(icon("up", 13.0)).tip(say!("Fold it again"), "", "") } else { e.kid(text(if many > 1 { say!("{many} points") } else { Said::same("…") }, size(12.5))).kid(icon("down", 13.0)).tip(say!("Show all of it"), "", "") }
}

/// Colours of the language: remarks pale, names in quotes green, its own words orange, calls strong.
fn paint(c: &str, t: T, bad: bool, out: &mut Vec<Piece>) {
    let ty = Type::code(FS);
    let s: Vec<(usize, char)> = c.char_indices().collect();
    let at = |i: usize| s.get(i).map_or(c.len(), |x| x.0);
    let mut put = |a: usize, b: usize, ty: Type, ink| { let p = span(&c[at(a)..at(b)], ty).color(ink); out.push(Piece::Text(if bad { p.under(t.red) } else { p })); };
    let mut i = 0;
    while i < s.len() {
        let from = i;
        let ch = s[i].1;
        if ch == '#' { while i < s.len() { i += 1; } put(from, i, ty, t.ink3); }
        else if ch == '"' { i += 1; while i < s.len() && s[i].1 != '"' { i += 1; } i = (i + 1).min(s.len()); put(from, i, ty, t.green); }
        else if ch.is_alphabetic() || ch == '_' {
            while i < s.len() && (s[i].1.is_alphanumeric() || s[i].1 == '_') { i += 1; }
            let w = &c[at(from)..at(i)];
            let calls = s.get(i).is_some_and(|x| x.1 == '(') || from > 0 && s[from - 1].1 == '.';
            if matches!(w, "def" | "return" | "for" | "in" | "if" | "else" | "and" | "or" | "not" | "True" | "False") { put(from, i, ty, t.orange_ink); } else { put(from, i, if calls { ty.weight(600) } else { ty }, t.ink); }
        } else if ch.is_ascii_digit() { while i < s.len() && (s[i].1.is_ascii_digit() || s[i].1 == '.') { i += 1; } put(from, i, ty, t.ink); }
        // the line may go on below after a comma, a bracket or a space
        else { i += 1; put(from, i, ty, t.ink); }
    }
}

/// Sets the pieces one after the other like letters, and breaks them where a line of code may be broken.
fn flow(pieces: Vec<Piece>) -> El {
    let mut chunks: Vec<El> = vec![];
    let (mut now, mut spans): (Vec<El>, Vec<Span>) = (vec![], vec![]);
    let set = |now: &mut Vec<El>, spans: &mut Vec<Span>| if !spans.is_empty() { now.push(rich(std::mem::take(spans)).high(HIGH / FS)); };
    for p in pieces {
        match p {
            Piece::Text(s) => { let ends = s.text.ends_with([',', '(', ' ']); spans.push(s); if ends { set(&mut now, &mut spans); chunks.push(row().h(HIGH).kids(std::mem::take(&mut now))); } }
            Piece::El(e) => { set(&mut now, &mut spans); now.push(e); }
        }
    }
    set(&mut now, &mut spans);
    if !now.is_empty() { chunks.push(row().h(HIGH).kids(now)); }
    if let Some(f) = chunks.first_mut() { f.s.margin.left = -IN; }
    row().wrap().min_h(HIGH).pads(0.0, 0.0, 0.0, IN).kids(chunks)
}

/// The last answers, what could come next, and the field.
fn typing(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = col().shrink(0.0).pads(7.0, 12.0, 8.0, 12.0).line_top(t.line2);
    let told = &w.code.told;
    for q in told.iter().skip(told.len().saturating_sub(3)) {
        let (say, ink) = match &q.is { Answer::Wait => (Said::same("…"), t.ink3), Answer::Good(s) => (s.clone(), t.ink), Answer::Bad(s) => (s.clone(), t.red) };
        let ask = q.ask.clone();
        let q1 = row().shrink(1.0).cursor(Cursor::Hand).no_focus().click(act(move |a| a.take_next(&ask))).tip(say!("Use this line again"), "", "").kid(text(q.ask.clone(), Type::code(13.0)).ink(t.ink2).shrink(1.0));
        // a short answer stands beside the question, a long one below it
        let (wide, room) = (v.f.line(&q.ask, Type::code(13.0)).width + v.f.line(&app_ui::tongue::shown(&say), size(14.0).weight(500)).width, a.left_wide() - 48.0);
        let words = para(say, size(14.0).weight(500), ink);
        e = e.kid(if wide < room { row().pad(4.0, 2.0).gap(12.0).kid(q1).kid(space()).kid(words.shrink(0.0)) } else { col().pad(4.0, 2.0).kid(row().kid(q1)).kid(words) });
    }
    if !told.is_empty() { e = e.kid(row().h(4.0)); }
    for n in a.line_next() {
        let l = n.line.clone();
        // what a call wants stands right in its brackets, everything else a little beside the word
        let gap = if n.word.ends_with('(') { 0.0 } else { 14.0 };
        e = e.kid(row().id(("next", &n.word)).min_h(26.0).pad(6.0, 2.0).round(R1).cursor(Cursor::Hand).no_focus().hover(t.hover).click(act(move |a| a.take_next(&l))).kid(text(n.word, Type::code(13.0).weight(600)).ink(t.ink).shrink(0.0)).kid(text(n.say, Type::code(12.5)).ink(t.ink3).shrink(1.0).margin(0.0, 0.0, 0.0, gap)));
    }
    let focus = key("cmd");
    let f = field(Field {
        text: a.typed.now.clone(), hint: if a.page().is_some() { say!("Type a line, like {}", ecad_say::plain!("look({},\"black anodised\")", w.main_body())) } else { hint(w) }, ty: Type::code(FS), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start,
        change: Some(Rc::new(|s| act(move |a| { a.typed.now.clone_from(&s); a.dirty = true; }))), enter: Some(Rc::new(|s| act(move |a| a.run_line(&s)))), leave: None, cancel: Some(act(|a| a.line_escape())),
    }).id("cmd").h(34.0).grow(1.0);
    e.kid(stack().kid(row().h(36.0).pads(0.0, 10.0, 0.0, 6.0).gap(6.0).round(R2).fill(t.field).ring(0.5, t.line).cursor(Cursor::Text).click(act(move |a| { a.focus = Some(focus); a.dirty = true; })).no_focus().kid(icon("right", 18.0).ink(t.ink3)).kid(f)))
}
/// With an example that works with this very part.
fn hint(w: &Work) -> Said { if w.code.like.is_empty() { say!("Type a line") } else { say!("Type a line, like {}", w.code.like) } }
