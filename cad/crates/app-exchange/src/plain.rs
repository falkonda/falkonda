//! Files that hold shapes and nothing of how they were made: IGES, Rhino, Parasolid and ACIS. Many of them, IGES above all, have a solid only
//! as a heap of single surfaces. Those are stitched where they meet, and what closes all round is a solid again.
use ecad_say::{Said, code, plain, say, word};
use crate::faces::became;
use crate::look::{Look, Looks};
use crate::parts::{self, Design};
use crate::report::{How, Report};
use crate::solid::{Solid, Solids};
use crate::whole::{self, Find, Tell};
use crate::{Apart, Kind, Opened, Res, Taken, bad};
use app_doc::pic::Wear;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::ids::{BodyId, FaceId};
use cadmpeg_ir::topology::BodyKind;
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::Ctx;
use std::collections::HashMap;

/// How far apart two edges may lie that belong together, in millimetres. The smallest that closes everything is taken.
const GAPS: [f64; 4] = [0.001, 0.01, 0.05, 0.2];
/// More surfaces than this are not stitched: it takes too long.
const MOST: usize = 20_000;

/// Whether a file says how it was made. Without that there are only shapes in it.
pub fn is_one(ir: &CadIr) -> bool { ir.design.scopes.is_empty() }

/// Which of these a file is, told by its first bytes.
pub fn told(bytes: &[u8]) -> Option<Kind> {
    let head = &bytes[..bytes.len().min(1 << 16)];
    let words = String::from_utf8_lossy(&head[..head.len().min(400)]).into_owned();
    if head.windows(RHINO.len()).any(|w| w == RHINO) { return Some(Kind::Rhino); }
    if words.starts_with("ACIS BinaryFile") || words.starts_with("ASM BinaryFile") { return Some(Kind::Acis); }
    if words.starts_with("**ABCDEFG") || words.starts_with("PS\0") { return Some(Kind::Parasolid); }
    // the first line of a text of ACIS is four whole numbers, the version first
    let mut first = words.lines().next().unwrap_or_default().split_whitespace().map(str::parse::<i64>);
    if matches!((first.next(), first.next(), first.next(), first.next(), first.next()), (Some(Ok(105..)), Some(Ok(_)), Some(Ok(_)), Some(Ok(0..=1)), None)) { return Some(Kind::Acis); }
    // IGES has cards of 80 letters, and the 73rd says which part of the file they are
    let card = |l: &str| l.len() >= 73 && l.is_char_boundary(72) && matches!(l.as_bytes()[72], b'S' | b'C' | b'G') && l[73..].trim().chars().all(|c| c.is_ascii_digit());
    if words.lines().next().is_some_and(card) { return Some(Kind::Iges); }
    None
}
const RHINO: &[u8] = b"3D Geometry File Format";

fn cx() -> Ctx { Ctx::new(0, Default::default()) }

/// The part with all shapes of the file.
pub fn open(d: &Taken, name: &str, find: Find<'_>, tell: Tell<'_>, apart: &Apart) -> Res<Opened> {
    let ir = d.ir();
    if !ir.model.occurrences.is_empty() && ir.model.product_definitions.iter().any(|d| !d.bodies.is_empty()) { return whole::open(&[], d, name, find, tell, apart, false); }
    let mut report = Report { exact: true, plain: Some(0), ..Report::default() };
    tell(1, 2, word!("The solids"));
    let all: Vec<BodyId> = ir.geometry.bodies.iter().map(|b| b.id.clone()).collect();
    let solids = bodies(ir, &d.solids, &all, &mut report, &|| tell(2, 2, word!("Stitching the surfaces")))?;
    if solids.is_empty() { return Err(bad(nothing(ir))); }
    let part = parts::solid_part(&Design { name: name.into(), part: None, solids: solids.clone() }, &mut report.notes)?;
    report.solids = solids.iter().filter(|s| !s.0.body.sheet).count();
    report.plain = Some(solids.len() - report.solids);
    if d.gap > GAPS[1] { report.notes.push(String::from(say!("Gaps of up to {} mm between surfaces were closed.", d.gap))); }
    Ok(Opened { kind: d.kind, part, report, parts: vec![], whole: None })
}
/// Why there is nothing to show.
fn nothing(ir: &CadIr) -> &'static str {
    let g = &ir.geometry;
    if !g.bodies.is_empty() { word!("None of the shapes in this file could be read.") }
    else if !g.curves.is_empty() || !g.points.is_empty() { word!("There are only lines and points in this file, and no surface or solid. If it is a drawing, save it as DXF or DWG and open that.") }
    else { word!("There is no shape in this file.") }
}

/// The bodies of a design, its surfaces stitched. What cannot be read is told.
pub fn bodies(ir: &CadIr, solids: &Solids, all: &[BodyId], report: &mut Report, sewing: &dyn Fn()) -> Res<Vec<(Solid, Look)>> {
    let looks = Looks::new(ir);
    let (good, lost, _) = solids.read(&ir.geometry, all);
    if let Some(f) = solids.flaws(&good) { report.notes.push(f); }
    let mut out: Vec<(Solid, Look)> = good.into_iter().map(|s| { let l = looks.body(&s); (s, l) }).collect();
    let skins: Vec<BodyId> = ir.geometry.bodies.iter().filter(|b| all.contains(&b.id) && matches!(b.kind, BodyKind::Sheet | BodyKind::Solid | BodyKind::General) && !out.iter().any(|s| s.0.id == b.id)).map(|b| b.id.clone()).collect();
    let mut gone = lost.len();
    if !skins.is_empty() {
        sewing();
        let (l, unread) = skin(ir, &skins, report);
        // a solid that could not be closed may still be there as its skin
        if l.iter().any(|s| s.0.body.sheet) || unread > 0 { report.exact &= lost.is_empty(); }
        gone = unread.min(gone.max(unread));
        out.extend(l);
    }
    if gone > 0 { report.exact = false; let why = lost.first().map_or(String::new(), |l| format!(" {}: {}", l.0, l.1)); report.add(&String::from(say!("{n} shape|{n} shapes", n = gone)), How::Lost(String::from(say!("The kernel cannot read {n} shape.{why}|The kernel cannot read {n} shapes.{why}", n = gone)))); }
    let wires = ir.geometry.bodies.iter().filter(|b| all.contains(&b.id) && b.kind == BodyKind::Wire).count();
    if wires > 0 { report.notes.push(String::from(say!("{n} line was left out, as it is not part of a surface or solid.|{n} lines were left out, as they are not part of a surface or solid.", n = wires))); }
    Ok(out)
}

/// Reads surfaces and stitches them. Gives them back with how many could not be read.
fn skin(ir: &CadIr, ids: &[BodyId], report: &mut Report) -> (Vec<(Solid, Look)>, usize) {
    let (mut had, unread) = read(&ir.geometry, ids);
    if had.is_empty() { return (vec![], unread); }
    let n = had.iter().filter(|b| b.sheet).map(|b| b.parts.faces.len()).sum::<usize>();
    let mut gap: f64 = 0.0;
    if n > 1 && n <= MOST {
        // first each by itself, as parts that touch each other are not one. Then what is still open, all together
        let mut open = vec![];
        let mut done = vec![];
        for b in had {
            if !b.sheet { done.push(b); continue; }
            let one = std::slice::from_ref(&b);
            match closest(one) { Some((l, g)) => { gap = gap.max(g); for b in l { if b.sheet { open.push(b); } else { done.push(b); } } } None => open.push(b) }
        }
        if open.len() > 1 && let Some((l, g)) = closest(&open) { gap = gap.max(g); open = l; }
        done.extend(open);
        had = done;
    }
    let solid = had.iter().filter(|b| !b.sheet).count();
    let sheets = had.len() - solid;
    if solid > 0 && n > 0 { let s = say!("{surfaces} stitched into {solids}.", surfaces = say!("{n} surface|{n} surfaces"), solids = say!("{n} solid|{n} solids", n = solid)); let s = if gap > GAPS[1] { s.then(say!("Gaps of up to {gap} mm were closed."), " ") } else { s }; report.notes.push(String::from(s)); }
    if sheets > 0 { report.notes.push(String::from(say!("{n} surface stays open, so it has no inside and no weight. Patch closes an opening, and Thicken gives a surface a thickness.|{n} surfaces stay open, so they have no inside and no weight. Patch closes an opening, and Thicken gives a surface a thickness.", n = sheets))); }
    let faces = faces_of(&ir.geometry, ids);
    let colors: Vec<Option<Wear>> = faces.iter().map(|f| f.1.map(Wear::Paint)).collect();
    let order: Vec<&FaceId> = faces.iter().map(|f| f.0).collect();
    let name = |i: usize| if had.len() == ids.len() { ir.geometry.bodies.iter().find(|b| b.id == ids[i]).and_then(|b| b.name.clone()) } else { None };
    let l = had.iter().enumerate().map(|(i, b)| {
        let mut look = Look::default();
        if colors.iter().any(Option::is_some) && let Ok(here) = b.faces() {
            let (l, _) = became(&ir.geometry, &order, here, b.reach().size().norm(), &colors);
            // what most faces have is the colour of the body
            let mut count: HashMap<String, (usize, Wear)> = HashMap::new();
            for (_, w) in &l { count.entry(format!("{w:?}")).or_insert((0, *w)).0 += 1; }
            look.wear = count.into_values().max_by_key(|c| c.0).filter(|c| 2 * c.0 > here.len()).map(|c| c.1);
            look.faces = l.into_iter().filter(|f| Some(f.1) != look.wear).collect();
        }
        (Solid { id: ids[i.min(ids.len() - 1)].clone(), name: name(i), hidden: false, body: b.clone(), lay: None, piece: None }, look)
    }).collect();
    (l, unread)
}
/// Every surface as one of the kernel. Where all at once are refused, each is tried alone, so that a broken one does not take the others along.
fn read(t: &Topology, ids: &[BodyId]) -> (Vec<Body>, usize) {
    let of = |l: &[BodyId]| -> Option<Vec<Body>> {
        let text = Solids::skins(&only(t, l), l, &[], &HashMap::new())?.0;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Occt.read(&cx(), text.as_bytes()).ok())).ok().flatten()
    };
    fn half(of: &dyn Fn(&[BodyId]) -> Option<Vec<Body>>, l: &[BodyId], out: &mut Vec<Body>) -> usize {
        match of(l) {
            Some(b) if b.len() >= l.len() => { out.extend(b); 0 }
            r if l.len() == 1 => match r { Some(b) if !b.is_empty() => { out.extend(b); 0 } _ => 1 },
            _ => { let (a, b) = l.split_at(l.len() / 2); half(of, a, out) + half(of, b, out) }
        }
    }
    let mut out = vec![];
    let gone = half(&of, ids, &mut out);
    (out, gone)
}
/// What is hidden in the file is there too, only not shown. A surface has to be seen to be written.
fn only(t: &Topology, ids: &[BodyId]) -> Topology {
    let mut t = t.clone();
    for b in &mut t.bodies { if ids.contains(&b.id) { b.visible = None; } }
    t
}
/// Surfaces stitched with the gap that leaves the fewest open edges, and the gap. None if nothing got better.
fn closest(l: &[Body]) -> Option<(Vec<Body>, f64)> {
    let edges = |l: &[Body]| -> usize { l.iter().filter(|b| b.sheet).map(|b| b.parts.open_edges()).sum() };
    let sheets = |l: &[Body]| l.iter().filter(|b| b.sheet).count();
    let mut best = (edges(l), sheets(l));
    let mut out = None;
    for g in GAPS {
        let Some(s) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sewn(l, g))).ok().flatten() else { continue };
        let now = (edges(&s), sheets(&s));
        if now < best { (best, out) = (now, Some((s, g))); }
        if now.0 == 0 { break; }
    }
    out
}
fn sewn(l: &[Body], gap: f64) -> Option<Vec<Body>> {
    let of: Vec<&Body> = l.iter().filter(|b| b.sheet).collect();
    if of.is_empty() { return None; }
    let mut out: Vec<Body> = l.iter().filter(|b| !b.sheet).cloned().collect();
    out.extend(Occt.sew(&cx(), &of, gap).ok()?);
    Some(out)
}
/// The faces of bodies with their colours, or that of their body.
fn faces_of<'a>(t: &'a Topology, ids: &[BodyId]) -> Vec<(&'a FaceId, Option<[u8; 3]>)> {
    let bodies: HashMap<_, _> = t.bodies.iter().filter(|b| ids.contains(&b.id)).map(|b| (&b.id, b.color)).collect();
    let regions: HashMap<_, _> = t.regions.iter().filter_map(|r| Some((&r.id, *bodies.get(&r.body)?))).collect();
    let shells: HashMap<_, _> = t.shells.iter().filter_map(|s| Some((&s.id, *regions.get(&s.region)?))).collect();
    t.faces.iter().filter_map(|f| Some((&f.id, f.color.or(*shells.get(&f.shell)?).map(crate::look::bytes)))).collect()
}
