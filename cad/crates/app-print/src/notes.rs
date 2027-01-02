//! What to look out for in a print.
use crate::area::{Area, U, around, box_of, offset, or, size, sub, total};
use crate::below::{Over, Under};
use crate::settings::Settings;
use crate::skin::Skin;
use crate::walls::Slender;
use crate::work::Print;

/// Something to know about a print, with the place on the plate it is about. Lengths in mm.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Empty, /** Thinner than one line. */ Tiny,
    TooTall, /** `turn` = by how many degrees it has to be turned to fit. */ TooLong { long: f64, plate: f64, turn: Option<u32> }, OverTheEdge,
    /// It lies where the printer wipes its nozzle. Turned by so many degrees it would not.
    Corner { turn: Option<u32> },
    /// The skin has gaps.
    Gaps,
    /// Little of it touches the plate for how high it is.
    Loose { touch: f64, high: f64 },
    /// The thinnest place that has no room for two loops.
    Thin { t: f64, lost: bool, at: [f64; 3] },
    /// The longest one.
    Bridge { len: f64, at: [f64; 3] },
    /// There is no room beside the parts for the tower on which the nozzle is cleaned.
    NoTower,
    /// Hangs out with nothing below. `low` = the lower edge starts almost flat.
    Hangs { by: f64, layers: usize, low: bool, at: [f64; 3] },
}

#[allow(clippy::too_many_arguments)]
pub fn notes(p: &Print, skins: &[Skin], tops: &[f64], shapes: &[Area], gid: &[usize], oid: &[Option<usize>], overs: &[Over], under: &[Under], thin: &[Vec<Slender>], open: usize) -> Vec<Note> {
    let (o, n) = (&p.set, tops.len());
    if n == 0 { return vec![Note::Empty]; }
    let mut out = vec![];
    let (size3, plate) = ([p.hi[0] - p.lo[0], p.hi[1] - p.lo[1], p.hi[2] - p.lo[2]], o.plate);
    if size3[2] > plate[2] + 1e-6 { out.push(Note::TooTall); }
    if size3[0] > plate[0] + 1e-6 || size3[1] > plate[1] + 1e-6 {
        let k = if size3[0] > plate[0] { 0 } else { 1 };
        out.push(Note::TooLong { long: size3[k], plate: plate[k], turn: turned(skins, o) });
    } else if (0..2).any(|k| p.lo[k] < -1e-6 || p.hi[k] > plate[k] + 1e-6) { out.push(Note::OverTheEdge); }
    else if p.lo[0] - o.brim < o.keep[0] && p.lo[1] - o.brim < o.keep[1] && p.layers.iter().any(|l| l.steps.iter().any(|s| s.run.p.iter().any(|q| f64::from(q[0]) < o.keep[0] && f64::from(q[1]) < o.keep[1]))) { out.push(Note::Corner { turn: turned(skins, o) }); }
    if open > 0 { out.push(Note::Gaps); }
    if p.vol < 1e-3 { out.push(Note::Tiny); }
    // is it held on the plate
    let b = box_of(&shapes[gid[0]]);
    let foot = (b[2] - b[0]).min(b[3] - b[1]) as f64 / U;
    if o.brim == 0.0 && p.touch > 0.0 && size3[2] > 3.0 && (p.touch < 60.0 || size3[2] > 5.0 * foot || size3[2] * size3[2] > p.touch * 14.0) { out.push(Note::Loose { touch: p.touch, high: size3[2] }); }
    // the thinnest place speaks for all like it
    // a wall goes on from layer to layer, a sliver does not
    let wall = |i: usize, s: &Slender| s.long > 1.5 && (1..=3).all(|k| [i.checked_sub(k), i.checked_add(k)].into_iter().flatten().filter_map(|j| thin.get(j)).any(|l| l.iter().any(|q| (q.at[0] - s.at[0]).hypot(q.at[1] - s.at[1]) < s.long.max(1.0) && (q.t / s.t - 1.0).abs() < 0.3)));
    if let Some((i, s)) = thin.iter().enumerate().flat_map(|(i, l)| l.iter().map(move |s| (i, s))).filter(|(i, s)| (*i == 0 || gid[*i - 1] != gid[*i] || *i == 1) && wall(*i, s)).min_by(|a, b| a.1.t.total_cmp(&b.1.t)) { out.push(Note::Thin { t: s.t, lost: s.lost || s.t < 0.27, at: [s.at[0], s.at[1], tops[i]] }); }
    let far = (1..n).filter_map(|i| oid[i].map(|v| (i, v))).flat_map(|(i, v)| overs[v].bridges.iter().map(move |b| (i, b))).max_by(|a, b| a.1.len.total_cmp(&b.1.len));
    if let Some((i, b)) = far && b.len > 2.0 { out.push(Note::Bridge { len: b.len, at: [b.at[0], b.at[1], tops[i] - p.layers[i].h] }); }
    // places with less than half a strand below them and no support, told by layers that follow each other
    let mut hangs: Vec<Note> = vec![];
    let mut run: Option<(usize, usize, usize, f64, [f64; 3])> = None;
    let mut say = |r: &mut Option<(usize, usize, usize, f64, [f64; 3])>| if let Some((i0, i1, layers, by, at)) = r.take() { hangs.push(Note::Hangs { by, layers: if i0 <= 3 { i1 + 1 } else { layers }, low: i0 <= 3 && by < 1.2 && tops[i1] < 1.5, at }); };
    for i in 1..n {
        match (oid[i].and_then(|v| hanging(&overs[v], i, under, o.width)), &mut run) {
            (Some((by, at)), Some(r)) if r.1 == i - 1 => { r.1 = i; r.2 += 1; if by > r.3 { r.3 = by; r.4 = [at[0], at[1], tops[i]]; } }
            (Some((by, at)), r) => { say(r); *r = Some((i, i, 1, by, [at[0], at[1], tops[i]])); }
            (None, r) => if r.is_some_and(|r| i - r.1 > 1) { say(r); }
        }
    }
    say(&mut run);
    hangs.sort_by(|a, b| { let v = |n: &Note| if let Note::Hangs { by, .. } = n { *by } else { 0.0 }; v(b).total_cmp(&v(a)) });
    hangs.truncate(12);
    out.extend(hangs);
    out
}
/// How far something hangs out at this layer, and where.
fn hanging(v: &Over, i: usize, under: &[Under], w: f64) -> Option<(f64, [f64; 2])> {
    if v.loose.is_empty() { return None; }
    let mut l = v.loose.clone();
    // the support ends a layer or two below, and what goes on beside it holds something else
    for (_, u) in (1..=6).filter_map(|k| i.checked_sub(k)).filter_map(|k| under[k].as_ref()) { if l.is_empty() { break; } l = sub(&l, &offset(u, 0.8 * U, 50.0)); }
    if !v.bridges.is_empty() && !l.is_empty() { let b: Vec<Area> = v.bridges.iter().map(|b| offset(&b.l, 0.8 * U, 50.0)).collect(); l = sub(&l, &or(&b.iter().map(|b| b.as_slice()).collect::<Vec<_>>())); }
    let (a, long) = (total(&l), l.iter().map(|r| around(r)).sum::<f64>() / 2.0);
    if a <= 0.02 * U * U || long <= 1.5 * U || a / long < 0.1 * U { return None; }
    let r = l.iter().max_by(|a, b| size(a).total_cmp(&size(b)))?;
    Some((a / long / U + 0.55 * w, [r[0][0] as f64 / U, r[0][1] as f64 / U]))
}
/// Where the front left corner of a box goes: in the middle, or as near to it as the corner that has to stay free allows. None where there is no room.
pub fn spot(size: [f64; 2], brim: f64, plate: [f64; 3], keep: [f64; 2]) -> Option<[f64; 2]> {
    let mid: [f64; 2] = std::array::from_fn(|k| (plate[k] - size[k]) / 2.0);
    if mid.iter().any(|v| *v < brim - 1e-9) { return None; }
    if (0..2).any(|k| mid[k] - brim >= keep[k]) { return Some(mid); }
    (0..2).filter_map(|k| { let v = keep[k] + brim + 0.5; let mut at = mid; at[k] = v; (v + size[k] + brim <= plate[k]).then_some((v - mid[k], at)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|v| v.1)
}
/// Whether the part fits the plate when it is turned, with 1 mm to spare on every side.
pub fn fits(s: &[Skin], deg: f64, o: &Settings) -> bool {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in s.iter().flat_map(|s| &s.x) { let q = [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]; for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } }
    spot([hi[0] - lo[0], hi[1] - lo[1]], o.brim + 1.0, o.plate, o.keep).is_some()
}
fn turned(s: &[Skin], o: &Settings) -> Option<u32> { [90, 45].into_iter().chain(1..180).find(|a| fits(s, *a as f64, o)) }
