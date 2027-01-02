//! The card "Make it lighter": what stays, how it is made, and the answers with their weight.
use super::V;
use super::right::{frame, title};

use crate::going::line_of;
use crate::kit::*;
use crate::lighter::{made_name, stands, weighs, why};
use crate::num::{How, N};
use crate::theme::*;
use crate::trial::{Hand, Page, faces_name};
use crate::work::Work;
use app_doc::trial::Trial;
use app_lighter::Made;
use ecad_say::{Said, Say, say};
use app_ui::el::{Cursor, Put, col, icon, row, text};

fn little(t: T, s: impl Say) -> El { para(s, size(14.0), t.ink3) }
fn heading(t: T, name: Said) -> El { row().min_h(36.0).pads(8.0, 0.0, 2.0, 0.0).kid(line(name, size(14.0).weight(600), t.ink2).grow(1.0)) }
fn number(v: &V<'_>, name: Said, k: &'static str, unit: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(N::Trial(0, k), "panel", How::Plain)).kid(text(unit, body()).ink(v.t.ink3))) }

pub fn card(v: &V<'_>, p: &Page, tr: &Trial, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let Some(l) = &p.light else { return row() };
    let head = |s: Said| title(t, Some("slim"), say!("Make it lighter"), Some(para(s, body(), t.ink2)));
    let back = || btn(t, None, say!("Back"), Look::Plain, act(|a| a.close_lighter()));
    if let Some((share, say)) = l.going() {
        let e = section(t, true).kid(para(if say.is_empty() { say!("Looking at the part") } else { say }, body(), t.ink)).kid(line_of(a, t, Some(share), true).h(3.0).margin(8.0, 0.0, 8.0, 0.0)).kid(little(t, say!("It tries many shapes and checks each of them, which takes a minute or two. You can go on working in another tab.")));
        return frame(t, "lighter", vec![head(say!("Takes away what carries little.")), e], Some(row().kid(btn(t, None, say!("Stop"), Look::Plain, act(|a| a.light_stop())).grow(1.0))));
    }
    if !l.list.is_empty() && let Some(at) = l.at(&w.part) {
        let mut e = section(t, true).gap(4.0);
        for i in (1..l.list.len()).chain([0]) {
            let on = i == at;
            let r = row().id(("lighter", i)).min_h(50.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 5.0).gap(10.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.light_take(i)))
                .kid(icon(if on { "finish" } else if i == 0 { "undo" } else { "slim" }, 19.0).ink(if on { t.blue_ink } else { t.ink3 }))
                .kid(col().grow(1.0).kid(line(weighs(l, i), mid(), if on { t.blue_ink } else { t.ink })).kid(line(stands(&l.list[i]), small(), t.ink3)));
            e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover).press(t.press) });
        }
        let mut more = section(t, false).kid(little(t, say!("Bars of {} mm and more, inside corners of {} mm and more. Every answer was built and checked like the part itself.", fmt(l.used.0, 2), fmt(l.used.1, 2))));
        if l.least { more = more.kid(little(t, say!("Even the lightest is stronger than you want. Thinner bars would save more.")).margin(6.0, 0.0, 0.0, 0.0)); }
        if at > 0 { more = more.kid(little(t, say!("It is a drawing and a cut in the list of steps: open \"Lighter, outline\" to change it.")).margin(6.0, 0.0, 0.0, 0.0)); }
        more = more.kid(link(t, say!("Ask for something else"), act(|a| if let Some(l) = a.light_mut() { l.list.clear(); })).margin(10.0, 0.0, 0.0, 0.0));
        return frame(t, "lighter", vec![head(say!("Click one to see it on the part.")), e, more], Some(row().kid(btn(t, None, if at > 0 { say!("Keep this one") } else { say!("Done") }, Look::Main, act(|a| a.close_lighter())).grow(1.0))));
    }
    let mut out = vec![head(say!("Takes away what carries little and checks what is left. What holds and pulls stays."))];
    if let Some(n) = &l.why { let (x, y) = why(n, p.question()); out.push(section(t, true).kid(note(t, Mood::Warn, x.then(y, ". "), vec![]))); }
    else if !l.list.is_empty() { out.push(section(t, true).kid(note(t, Mood::Warn, say!("The part was changed since. Look for lighter ones again."), vec![]))); }
    let made = l.wish.made;
    out.push(section(t, true).kid(heading(t, say!("How it is made"))).kid(seg(t, "lighter-made", true, [Made::Cut, Made::Sides].into_iter().map(|m| (None, made_name(m).0, m == made, act(move |a| if let Some(l) = a.light_mut() { l.wish.made = m; }))).collect())).kid(little(t, made_name(made).1).margin(6.0, 0.0, 0.0, 0.0)));
    let most = l.wish.most;
    let mut e = section(t, false).kid(heading(t, say!("What it still has to stand"))).kid(number(v, say!("Hold at least"), "want", "×"));
    // so far it moves now, and a little more
    let now = p.question().and_then(|q| Some(p.answer_to(q)?.strain.as_ref()?.far.1 * q.ask.times())).unwrap_or(0.1);
    let first = crate::trial::nice_up(now * 2.0);
    e = e.kid(switch(t, say!("Move only so far"), most.is_some(), act(move |a| if let Some(l) = a.light_mut() { l.wish.most = if most.is_some() { None } else { Some(first) }; })));
    if most.is_some() { e = e.kid(number(v, say!("At most"), "lighter most", "mm")); }
    out.push(e.maybe((tr.cases.len() > 1).then(|| little(t, say!("In every load case.")))));
    let (holes, rim, n) = (l.wish.holes, l.wish.outline, l.wish.keep.len());
    let on = p.hand == Some(Hand::Keep);
    out.push(section(t, false).kid(heading(t, say!("What stays"))).kid(switch(t, say!("All round holes"), holes, act(move |a| if let Some(l) = a.light_mut() { l.wish.holes = !holes; }))).kid(switch(t, say!("The outside edge"), rim, act(move |a| if let Some(l) = a.light_mut() { l.wish.outline = !rim; })))
        .kid(pick_field(t, "lighter-keep", t.blue, if n == 0 { say!("Pick faces that stay, too") } else { faces_name(w, &l.wish.keep) }, n == 0, on, act(move |a| { if let Some(p) = &mut a.test { p.hand = if on { None } else { Some(Hand::Keep) }; } a.dirty = true; }), (n > 0).then(|| act(|a| if let Some(l) = a.light_mut() { l.wish.keep.clear(); }))).margin(6.0, 0.0, 0.0, 0.0)));
    let (bar, own) = (l.wish.wall, l.wish.wall.is_some() || l.wish.corner.is_some());
    let mut e = section(t, false).kid(switch(t, say!("Choose the bars myself"), own, act(move |a| if let Some(l) = a.light_mut() { (l.wish.wall, l.wish.corner) = if own { (None, None) } else { (Some(4.0), Some(2.0)) }; })));
    if bar.is_some() { e = e.kid(number(v, say!("Thinnest bar"), "lighter wall", "mm")).kid(number(v, say!("Inside corners"), "lighter corner", "mm")); }
    out.push(e);
    frame(t, "lighter", out, Some(row().gap(8.0).kid(btn(t, Some("slim"), say!("Find lighter shapes"), Look::Main, act(|a| a.light_begin())).grow(1.0)).kid(back())))
}
