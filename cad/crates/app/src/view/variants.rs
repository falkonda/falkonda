//! The table under the part: one row for every size, with what it comes to.
use ecad_say::{Said, say};
use super::V;
use super::left::naming;
use crate::app::{App, BAR, FOOT, Named, STRIP};
use crate::kit::*;
use crate::num::{How, N};
use crate::theme::*;
use crate::variants::ROW;
use crate::work::{Work, swatch};
use app_doc::{At, Part};
use app_doc::sizes::Col;
use app_doc::tables::material;
use app_ui::el::{Cursor, Put, To, col, icon, key, row, text};
use app_ui::geom::Rect;

const HEAD: f32 = 42.0;
const NAMES: f32 = 26.0;
const END: f32 = 42.0;
const GAP: f32 = 8.0;
/// Least widths and weights: name, one number or step, the material, mass, size, what is wrong, the menu.
const NAME: (f32, f32) = (130.0, 1.4);
const ONE: (f32, f32) = (66.0, 0.7);
const STUFF: (f32, f32) = (116.0, 1.0);
const MASS: f32 = 84.0;
const SIZE: f32 = 122.0;
const STATE: (f32, f32) = (28.0, 1.1);
const MORE: f32 = 32.0;

/// Which size is meant, on a page that makes something of the part.
pub fn picker(t: T, w: &Work) -> Option<El> {
    if w.asm.is_some() || w.part.variants.len() < 2 { return None; }
    let now = w.part.variant.and_then(|i| w.part.variants.get(i)).map_or(say!("Own numbers"), |q| Said::name(q.name.clone()));
    Some(section(t, true).kid(row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(say!("Size"), body(), t.ink2)).kid(select(t, "variant", None, now, 30.0, |a, k| a.variants_menu(k)).max_w(196.0).min_w(110.0))))
}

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

/// Rows that are made above and below those in sight.
const BEYOND: usize = 6;

/// Which columns show in so much room, at least one: from the one that is wanted on, and some before it if there is room left.
fn fits(room: f32, from: usize, wide: &[f32]) -> (usize, usize) {
    let (mut a, mut left) = (from.min(wide.len().saturating_sub(1)), room);
    let mut n = 0;
    for w in wide.iter().skip(a) { if *w > left && n > 0 { break; } left -= w; n += 1; }
    while a > 0 && a + n == wide.len() && wide[a - 1] <= left { a -= 1; left -= wide[a]; n += 1; }
    (a, n)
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
    let link_row = |l: Vec<El>, say: Said| row().min_h(END).gap(16.0).pads(0.0, 12.0, 4.0, 36.0).kids(l).kid(line(say, small(), t.ink3).grow(1.0));
    let menu = |name: Said, k: &'static str, go: fn(&mut App, u64)| link(t, name, act(move |a| go(a, key(k)))).id(k).shrink(0.0);
    let sheet = || menu(say!("From a spreadsheet"), "size-sheet", App::spread_menu);
    if p.variants.is_empty() {
        let e = if p.params.is_empty() { link_row(vec![link(t, say!("New parameter"), act(|a| { a.left = true; a.sized(); a.new_param(None); })).shrink(0.0), sheet()], say!("Give a number a name first. Then it can be another one in every size.")) }
            else { link_row(vec![link(t, say!("Add a variant"), act(|a| a.add_size(None))).shrink(0.0), sheet()], say!("One part in several sizes. Each one keeps its own numbers.")) };
        return col().kid(head.kid(close)).kid(e);
    }

    // as many columns as there is room for, the others one step to the side
    let inner = room.w - 12.0;
    let all = &w.table.cols;
    let of = |c: &Col| if *c == Col::Material { STUFF } else { ONE };
    let least = all.iter().map(|c| of(c).0 + GAP).collect::<Vec<_>>();
    let room_for = |sized: bool| fits(inner - (NAME.0 + MASS + if sized { SIZE } else { 0.0 } + STATE.0 + MORE + 4.0 * GAP), w.table.from, &least);
    // what is typed in matters more than how large it gets, which also stands at the right
    let sized = room_for(true).1 == all.len();
    let (from, fit) = room_for(sized);
    if fit < all.len() {
        let to = |n: usize| act(move |a: &mut App| if let Some(w) = a.work_mut() { w.table.from = n; });
        head = head.kid(text(say!("{} to {} of {} columns", from + 1, from + fit, all.len()), small().even()).ink(t.ink3))
            .kid(ib_small(t, "left", false, to(from.saturating_sub(fit))).when(from == 0, |e| e.alpha(0.35)).tip(say!("The ones before"), "", ""))
            .kid(ib_small(t, "right", false, to((from + fit).min(all.len() - 1))).when(from + fit == all.len(), |e| e.alpha(0.35)).tip(say!("The ones after"), "", "")).kid(row().w(10.0));
    }
    if p.variants.len() > 1 { let on = w.table.all; head = head.kid(row().h(30.0).gap(9.0).margin(0.0, 8.0, 0.0, 0.0).cursor(Cursor::Hand).click(act(move |a| a.all_sizes(!on))).kid(text(say!("See all of them"), body()).ink(t.ink2)).kid(knob(t, on))); }

    let cols = &all[from..from + fit];
    let mut want = vec![NAME];
    want.extend(cols.iter().map(of));
    want.extend([(MASS, 0.0), (if sized { SIZE } else { 0.0 }, 0.0), STATE, (MORE, 0.0)]);
    let wide = share(inner - GAP * (want.len() - 1) as f32, &want);
    let end = |i: usize| wide[wide.len() - 4 + i];
    let title = |s: Said, k: f32| row().w(k).justify(Put::End).pads(0.0, 7.0, 0.0, 0.0).kid(line(s, size(14.0), t.ink3));
    let names = row().h(NAMES).pads(0.0, 4.0, 0.0, 8.0).gap(GAP).kid(row().w(wide[0]).kid(line(say!("Name"), size(14.0), t.ink3)))
        .kids(cols.iter().enumerate().map(|(i, c)| {
            let (name, k) = (col_head(p, c), key(("size col", from + i)));
            let note = match c { Col::Num(n) => p.params.iter().find(|q| q.id == *n).map_or(say!("A size in a sketch"), |q| Said::name(q.note.clone())), Col::Step(_) => say!("Whether the step is in it"), Col::Material => say!("What it is made of") };
            let (c1, c2) = (c.clone(), c.clone());
            let e = row().id(k).w(wide[1 + i]).h(NAMES).justify(if *c == Col::Material { Put::Start } else { Put::End }).pads(0.0, 7.0, 0.0, 7.0).round(R1).cursor(Cursor::Hand).hover(t.hover).kid(line(name.clone(), size(14.0), t.ink3));
            e.click(act(move |a| a.head_menu(c1.clone(), k))).menu(act(move |a| a.head_menu(c2.clone(), k))).tip(name, "", note)
        }))
        .kid(title(say!("Mass"), end(0))).maybe(sized.then(|| title(say!("Size"), end(1))));

    // only what is in sight is made, and a little beyond
    let (first, high) = ((w.table.at / ROW) as usize, (rows(a, w) / ROW).ceil() as usize);
    let (lo, hi) = (first.saturating_sub(BEYOND).min(p.variants.len()), (first + high + BEYOND).min(p.variants.len()));
    let mut list = col().h(rows(a, w)).scroll().id("sizes").kid(row().h(lo as f32 * ROW).shrink(0.0));
    for (i, q) in p.variants.iter().enumerate().take(hi).skip(lo) {

        let on = p.variant == Some(i);
        let name = if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Variant(k)) if *k == i) { naming(v) } else { line(q.name.clone(), bold(), t.ink).grow(1.0) };
        let dot = row().size(18.0, 18.0).round(9.0).rim(if on { 5.5 } else { 1.5 }, if on { t.blue } else { t.ink3 });
        let mut r = row().id(("size", i)).h(ROW).pads(0.0, 4.0, 0.0, 8.0).gap(GAP).round(R2).cursor(Cursor::Hand).kid(row().w(wide[0]).gap(9.0).kid(dot).kid(name));
        for (k, q) in cols.iter().enumerate() {
            let cell = row().w(wide[1 + k]);
            r = r.kid(match q {
                Col::Num(n) => cell.justify(Put::End).kid(a.num_as(N::Doc(At::Row(i, n.clone())), "row", How::Cell, None, if p.differs(n) { t.ink } else { t.ink3 })),
                Col::Step(id) => { let (id, off) = (*id, p.off_in(i, *id)); cell.justify(Put::End).pads(0.0, 7.0, 0.0, 0.0).kid(knob(t, !off).id(("size step", i, id)).cursor(Cursor::Hand).click(act(move |a| a.alter(|p| p.switch_in(i, id, !off)))).tip(if off { say!("Without it") } else { say!("With it") }, "", "")) }
                Col::Material => { let (m, k) = (material(p.stuff_in(i)), key(("size stuff", i))); cell.pads(0.0, 0.0, 0.0, 7.0).kid(row().id(k).h(28.0).gap(7.0).pad(6.0, 0.0).round(R1).cursor(Cursor::Hand).hover(t.field).hover_ring(1.0, t.blue_line).click(act(move |a| a.row_stuff_menu(i, k))).kid(row().size(12.0, 12.0).shrink(0.0).round(6.0).fill(swatch(m.id)).rim(1.0, t.edge())).kid(line(if m.known() { crate::stock::called(m) } else { say!("No material") }, mid(), t.ink))) }
            });
        }
        // what it came to before stays, pale, until it is worked out again
        let s = w.size_of(i);
        let ink = if s.is_some_and(|s| s.1) { t.ink } else { t.ink3 };
        let told = |s: Option<Said>, k: f32| row().w(k).justify(Put::End).pads(0.0, 7.0, 0.0, 0.0).kid(text(s.unwrap_or_else(|| "…".into()), mid().even()).ink(ink));
        let mm = |x: f64| fmt(x, if x.abs() < 10.0 { 2 } else { 1 });
        r = r.kid(told(s.map(|s| s.0.mass.map_or("–".into(), grams)), end(0))).maybe(sized.then(|| told(s.map(|s| if s.0.bounds.is_empty() { "–".into() } else { let d = s.0.bounds.size(); format!("{} × {} × {}", mm(d.x), mm(d.y), mm(d.z)) }).map(Said::from), end(1))));
        r = r.kid(match s {
            Some((s, new)) => match &s.bad {
                Some((step, why)) => row().w(end(2)).gap(6.0).kid(icon("stop", 17.0).ink(t.red)).kid(line(step.clone().then(why.clone(), ": "), size(14.0), t.red)).tip(step.clone(), "", why.clone()),
                None => {
                    let e = row().w(end(2)).gap(6.0).kid(icon("check", 18.0).ink(if new { t.green } else { t.ink3 }));
                    // what went with a step that is switched off is no mistake, but it should be known
                    match &s.left[..] { [] => e, l => { let all = l.iter().map(|q| say!("{} goes with {}", q.0, q.1)); let all = Said::join(all, "\n"); e.kid(line(Said::join(l.iter().map(|q| say!("also without {}", q.0)), ", "), size(14.0), t.ink3)).tip(say!("Left out with it"), "", all) } }
                }
            },
            None => row().w(end(2)),
        });
        let k = key(("size more", i));
        r = r.kid(row().w(MORE).justify(Put::End).kid(ib_small(t, "more", false, act(move |a| a.size_menu_of(i, To::Key(k)))).id(k)))
            .click(act(move |a| a.use_variant(i))).double(act(move |a| a.rename(Named::Variant(i)))).menu(act(move |a| a.size_menu_of(i, To::Key(k))))
            .enter(act(move |a| if let Some(w) = a.work_mut() { w.table.hot = Some(i); })).leave(act(|a| if let Some(w) = a.work_mut() { w.table.hot = None; }));
        list = list.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    list = list.kid(row().h((p.variants.len() - hi) as f32 * ROW).shrink(0.0));
    col().kid(head.kid(close)).kid(names).kid(list).kid(link_row(vec![link(t, say!("Add a variant"), act(|a| a.add_size(None))).shrink(0.0), menu(say!("Add a column"), "size-col", App::col_menu), sheet()], say!("Pale numbers are shared by all of them. Change one and it counts only for its row.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_that_have_room() {
        let w = [70.0, 70.0, 120.0, 70.0];
        for (room, from, is) in [(400.0, 0, (0, 4)), (400.0, 3, (0, 4)), (150.0, 0, (0, 2)), (150.0, 2, (2, 1)), (200.0, 2, (2, 2)), (200.0, 3, (2, 2)), (10.0, 1, (1, 1)), (200.0, 9, (2, 2))] { assert_eq!(fits(room, from, &w), is, "{room} {from}"); }
        assert_eq!(fits(100.0, 0, &[]), (0, 0));
    }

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

/// What stands over a column: a name the person gave, or a word of ours.
fn col_head(p: &Part, c: &Col) -> Said { if *c == Col::Material { say!("Material") } else { Said::name(p.col_name(c)) } }
