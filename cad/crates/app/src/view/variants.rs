//! The table under the part: one row for every size, with what it comes to.
use ecad_say::{Said, say};
use super::V;
use super::left::naming;
use crate::app::{App, BAR, FOOT, Named, STRIP};
use crate::kit::*;
use crate::num::{How, N};
use crate::theme::*;
use crate::work::Work;
use app_doc::At;
use app_ui::el::{Cursor, Put, To, col, icon, key, row, text};
use app_ui::geom::Rect;

const HEAD: f32 = 42.0;
const NAMES: f32 = 26.0;
const ROW: f32 = 38.0;
const END: f32 = 42.0;
const GAP: f32 = 8.0;
/// Least widths and weights: name, one parameter, mass, size, what is wrong, the menu.
const NAME: (f32, f32) = (130.0, 1.4);
const ONE: (f32, f32) = (66.0, 0.7);
const MASS: f32 = 84.0;
const SIZE: f32 = 122.0;
const STATE: (f32, f32) = (28.0, 1.1);
const MORE: f32 = 32.0;

/// How high it is, 0 while it is closed.
pub fn high(a: &App) -> f32 {
    let Some(w) = a.work().filter(|w| w.table.open && !w.drawing() && !a.first) else { return 0.0 };
    if w.part.variants.is_empty() { return HEAD + 70.0; }
    HEAD + NAMES + rows(a, w) + END
}
/// Whole rows as long as the part keeps half of the window. A row cut in half says that there are more.
fn rows(a: &App, w: &Work) -> f32 {
    let most = (((a.size.y - BAR - STRIP - FOOT) * 0.5 - HEAD - NAMES - END) / ROW).floor().clamp(2.0, 7.0);
    let n = w.part.variants.len() as f32;
    ROW * if n > most { most - 0.5 } else { n }
}

/// Shares out width as a table does: everything keeps its least width, and what is left goes by weight.
fn share(wide: f32, cols: &[(f32, f32)]) -> Vec<f32> {
    let mut held: Vec<bool> = cols.iter().map(|c| c.1 == 0.0).collect();
    loop {
        let (mut left, mut all) = (wide, 0.0);
        for (c, h) in cols.iter().zip(&held) { if *h { left -= c.0; } else { all += c.1; } }
        let one = if all > 0.0 { left / all } else { 0.0 };
        match (0..cols.len()).find(|i| !held[*i] && cols[*i].1 * one < cols[*i].0) {
            Some(i) => held[i] = true,
            None => return cols.iter().zip(&held).map(|(c, h)| if *h { c.0 } else { c.1 * one }).collect(),
        }
    }
}

pub fn table(v: &mut V<'_>, room: Rect) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    let p = &w.part;
    let mut head = row().min_h(HEAD).pads(6.0, 4.0, 2.0, 10.0).gap(6.0).kid(line(say!("Variants"), size(16.0).weight(600), t.ink).grow(1.0));
    let close = ib_small(t, "close", false, act(|a| a.show_table(false))).tip(say!("Close"), "Esc", "");
    let link_row = |e: El, say: Said| row().min_h(END).gap(14.0).pads(0.0, 12.0, 4.0, 36.0).kid(e).kid(line(say, small(), t.ink3).grow(1.0));
    if p.variants.is_empty() {
        let e = if p.params.is_empty() { link_row(link(t, say!("New parameter"), act(|a| { a.left = true; a.sized(); a.new_param(None); })), say!("Give a number a name first. Then it can be another one in every size.")) }
            else { link_row(link(t, say!("Add a variant"), act(|a| a.add_size(None))), say!("One part in several sizes. Each one keeps its own numbers.")) };
        return col().kid(head.kid(close)).kid(e);
    }

    // as many parameters as there is room for, the others one step to the side
    let inner = room.w - 12.0;
    let fixed = NAME.0 + MASS + SIZE + STATE.0 + MORE + 4.0 * GAP;
    let fit = (((inner - fixed) / (ONE.0 + GAP)).floor().max(1.0) as usize).min(p.params.len());
    let from = w.table.from.min(p.params.len() - fit);
    if fit < p.params.len() {
        let to = |n: usize| act(move |a: &mut App| if let Some(w) = a.work_mut() { w.table.from = n; });
        head = head.kid(text(say!("{} to {} of {} parameters", from + 1, from + fit, p.params.len()), small().even()).ink(t.ink3))
            .kid(ib_small(t, "left", false, to(from.saturating_sub(fit))).when(from == 0, |e| e.alpha(0.35)).tip(say!("The ones before"), "", ""))
            .kid(ib_small(t, "right", false, to((from + fit).min(p.params.len() - fit))).when(from + fit == p.params.len(), |e| e.alpha(0.35)).tip(say!("The ones after"), "", "")).kid(row().w(10.0));
    }
    if p.variants.len() > 1 { let on = w.table.all; head = head.kid(row().h(30.0).gap(9.0).margin(0.0, 8.0, 0.0, 0.0).cursor(Cursor::Hand).click(act(move |a| a.all_sizes(!on))).kid(text(say!("See all of them"), body()).ink(t.ink2)).kid(knob(t, on))); }

    let cols = &p.params[from..from + fit];
    let mut want = vec![NAME];
    want.extend(cols.iter().map(|_| ONE));
    want.extend([(MASS, 0.0), (SIZE, 0.0), STATE, (MORE, 0.0)]);
    let wide = share(inner - GAP * (want.len() - 1) as f32, &want);
    let end = |i: usize| wide[wide.len() - 4 + i];
    let title = |s: Said, k: f32| row().w(k).justify(Put::End).pads(0.0, 7.0, 0.0, 0.0).kid(line(s, size(14.0), t.ink3));
    let names = row().h(NAMES).pads(0.0, 4.0, 0.0, 8.0).gap(GAP).kid(row().w(wide[0]).kid(line(say!("Name"), size(14.0), t.ink3)))
        .kids(cols.iter().enumerate().map(|(i, q)| { let e = title(Said::name(q.id.clone()), wide[1 + i]); if q.note.is_empty() { e } else { e.tip(q.id.clone(), "", q.note.clone()) } }))
        .kid(title(say!("Mass"), end(0))).kid(title(say!("Size"), end(1)));

    let mut list = col().h(rows(a, w)).scroll().id("sizes");
    for (i, q) in p.variants.iter().enumerate() {
        let on = p.variant == Some(i);
        let name = if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Variant(k)) if *k == i) { naming(v) } else { line(q.name.clone(), bold(), t.ink).grow(1.0) };
        let dot = row().size(18.0, 18.0).round(9.0).rim(if on { 5.5 } else { 1.5 }, if on { t.blue } else { t.ink3 });
        let mut r = row().id(("size", i)).h(ROW).pads(0.0, 4.0, 0.0, 8.0).gap(GAP).round(R2).cursor(Cursor::Hand).kid(row().w(wide[0]).gap(9.0).kid(dot).kid(name));
        for (k, q) in cols.iter().enumerate() {
            let own = p.differs(&q.id);
            r = r.kid(row().w(wide[1 + k]).justify(Put::End).kid(a.num_as(N::Doc(At::Row(i, q.id.clone())), "row", How::Cell, None, if own { t.ink } else { t.ink3 })));
        }
        // what it came to before stays, pale, until it is worked out again
        let s = w.size_of(i);
        let ink = if s.is_some_and(|s| s.1) { t.ink } else { t.ink3 };
        let told = |s: Option<Said>, k: f32| row().w(k).justify(Put::End).pads(0.0, 7.0, 0.0, 0.0).kid(text(s.unwrap_or_else(|| "…".into()), mid().even()).ink(ink));
        let mm = |x: f64| fmt(x, if x.abs() < 10.0 { 2 } else { 1 });
        r = r.kid(told(s.map(|s| s.0.mass.map_or("–".into(), grams)), end(0))).kid(told(s.map(|s| if s.0.bounds.is_empty() { "–".into() } else { let d = s.0.bounds.size(); format!("{} × {} × {}", mm(d.x), mm(d.y), mm(d.z)) }).map(Said::from), end(1)));
        r = r.kid(match s {
            Some((s, new)) => match &s.bad {
                Some((step, why)) => row().w(end(2)).gap(6.0).kid(icon("stop", 17.0).ink(t.red)).kid(line(step.clone().then(why.clone(), ": "), size(14.0), t.red)).tip(step.clone(), "", why.clone()),
                None => row().w(end(2)).kid(icon("check", 18.0).ink(if new { t.green } else { t.ink3 })),
            },
            None => row().w(end(2)),
        });
        let k = key(("size more", i));
        r = r.kid(row().w(MORE).justify(Put::End).kid(ib_small(t, "more", false, act(move |a| a.size_menu_of(i, To::Key(k)))).id(k)))
            .click(act(move |a| a.use_variant(i))).double(act(move |a| a.rename(Named::Variant(i)))).menu(act(move |a| a.size_menu_of(i, To::Key(k))))
            .enter(act(move |a| if let Some(w) = a.work_mut() { w.table.hot = Some(i); })).leave(act(|a| if let Some(w) = a.work_mut() { w.table.hot = None; }));
        list = list.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    col().kid(head.kid(close)).kid(names).kid(list).kid(link_row(link(t, say!("Add a variant"), act(|a| a.add_size(None))), say!("Pale numbers are shared by all of them. Change one and it counts only for its row.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_fills_its_width_and_keeps_the_least() {
        for wide in [1000.0f32, 700.0, 480.0] {
            let cols = [NAME, ONE, ONE, ONE, (MASS, 0.0), STATE];
            let s = share(wide, &cols);
            let least: f32 = cols.iter().map(|c| c.0).sum();
            assert!((s.iter().sum::<f32>() - wide.max(least)).abs() < 0.01, "{wide}: {s:?}");
            assert!(s.iter().zip(&cols).all(|(s, c)| *s >= c.0 - 0.01) && s[1] == s[2] && s[4] == MASS, "{wide}: {s:?}");
        }
    }
}
