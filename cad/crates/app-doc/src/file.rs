//! A project and how it is written down: plain text, one line for each step, so that two versions can be compared
//! and kept in Git. A file is written next to the old one first and then takes its place, so a crash or a full disk
//! never leaves half a file.
use ecad_say::{Said, say};
use crate::assembly::{Assembly, Comp, Pose};
use crate::part::{BodyLook, Param, Part, Variant};
use crate::names::Body;
use crate::materials::{lent, long_known, sawn};
use crate::pic::Pic;
use crate::steps::{Does, Cast, Source, Step};
use crate::cloth::Cloth;
use crate::metal::{Brake, Chart};
use crate::mill::Mill;
use crate::print::Print;
use crate::trial::Trial;
use crate::tree::{Bad, Node, Read, Save, bad, word};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

/// Rises when an older program could not read the file any more. A file says 1 as long as nothing newer is in it:
/// 2 came with the case around a board, 3 with pictures, 4 with smooth rounds, 5 with a case
/// that its board has to follow, 6 with a photo as light, 7 with the scenes of a film, 8 with assemblies,
/// 9 with workshop drawings, 10 with what a part has to stand, 11 with lamps, logos, music and coloured grounds in pictures, and surfaces that spare own colours,
/// 12 with what is projected into or from a sketch, other than plain edges, 14 with ellipses, splines and conics in sketches.
/// 13 came with surfaces of faces, bodies and components, and with more materials. 15 with curves in space, and wires and tubes along them,
/// 16 with thin walls and pulls that begin away from their sketch, 17 with ribs, 18 with rounds that change their radius,
/// 19 with faces that are deleted or replaced, 20 with surfaces, 23 with surfaces laid aside, longer, or as a knife, 24 with patches.
/// 21 came with standard parts, 22 with pictures to draw over, 25 with sheet metal, 26 with strips along edges, 27 with texts in sketches,
/// 28 with how a part is printed, 29 with patterns in sketches,
/// 30 with lines where a sketch cuts through the part.
/// 31 with curves from a formula.
/// 32 with curves in space that are projected into sketches.
/// 33 with copies of free curves at a distance.
/// 34 with equal curvature, and splines whose ends say how much they bend.
/// 35 with ellipses and splines that follow an edge, a cut or a line of another sketch.
/// 36 with chamfers by a size and an angle.
/// 37 with faces that are offset.
/// 38 with bodies that are scaled by another size in each direction.
/// 39 with faces that are divided.
/// 40 with materials of other programs that say from where their strength is, and files that were asked for them.
/// 41 with curves where two things meet.
/// 42 with bridges between curves.
/// 43 with lines in space whose points hold on to something or go on in their own way.
/// 44 with shapes that stand in the plane through the axis of the helix they are led along.
/// 45 with rounds and chamfers that end with the chosen edges.
/// 46 with assemblies that run together with the circuit board in them.
/// 47 with how a part is milled. 48 with soft forms.
/// 50 with meshes that stay meshes.
/// 51 with parts that push each other when an assembly runs. 48 and 49 are taken by other changes.
/// 52 with gears, belts, racks and cams in an assembly, and which parts they were read off.
/// 53 with drawings that have hole tables, lists of other parts of the app or changes.
/// 54 with holes at the points of a sketch, tapered ones, and those for pipes and for screws in inches, with standard parts in inches,
/// with copies of a pattern that are left out or differ, and with axes, points and planes that go by something.
/// 55 with assemblies that have to stand something, parts that press on each other, loads that come often, and vibration.
/// 56 with cables, hoses and pipes in assemblies.
/// 57 with frames of profiles, their caps and gussets, and nets of lines.
/// 58 with clips and voices in films, and words that move in other ways.
/// 59 with parts that take edges and faces of the parts beside them.
/// 60 with rows, circles and mirrored copies of components.
/// 61 with what simulators of robots want to know.
/// 62 with the order in which an assembly goes together.
/// 63 with plastic parts.
/// 64 with air and water around, through or in a part, and cases with slits or a fan.
/// 65 with moulds.
/// 67 with variants of assemblies, and assemblies inside of others that stand in a position of their own. 66 is taken by another change.
/// 69 with gaps in an assembly that are watched, and how far sizes may be off.
/// 70 with notes that are pinned to a place. 68 is taken by another change.
/// 71 with gears, and sets of them in assemblies.
/// 72 with solids that become sheet metal, louvers and other pressed forms, lofted bends, bend tables and the order of bends.
/// 74 with rows of the table that switch steps, name a material, or size a sketch. 73 is taken by another change.
/// 75 with supports like trees, layers of changing height, places, colours and several parts on the plate of the printer.
/// 76 with shafts, springs, roller bearings and what was asked of machine parts.
/// 77 with bodies that are bent, twisted, tapered or stretched.
/// 78 with patterns for fabric and leather.
/// 80 with cabinets, boxes, joints of boards, edge bands and the grain of bodies. 79 is taken by another change.
/// 87 with drawings that look straight at slanted faces, along several planes or at a piece of the part, or keep the rules of a company.
/// 81 to 86 are taken by other changes.
const VERSION: u32 = 87;
const HEAD: &str = "cad-project";

/// One thing in a project: what a tab shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub id: u32, pub what: What }
#[derive(Clone, Debug, PartialEq)]
pub enum What { Part(Part), Assembly(Assembly) }
impl Item {
    pub fn name(&self) -> &str { match &self.what { What::Part(p) => &p.name, What::Assembly(a) => &a.name } }
    pub fn part(&self) -> Option<&Part> { match &self.what { What::Part(p) => Some(p), What::Assembly(_) => None } }
    pub fn assembly(&self) -> Option<&Assembly> { match &self.what { What::Assembly(a) => Some(a), What::Part(_) => None } }
    pub fn part_mut(&mut self) -> Option<&mut Part> { match &mut self.what { What::Part(p) => Some(p), What::Assembly(_) => None } }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Project { pub name: String, pub items: Vec<Item>, pub last: u32 }

impl Project {
    pub fn new(name: &str) -> Self { Self { name: name.into(), ..Self::default() } }
    pub fn add(&mut self, what: What) -> u32 { self.last += 1; self.items.push(Item { id: self.last, what }); self.last }
    pub fn item(&self, id: u32) -> Option<&Item> { self.items.iter().find(|i| i.id == id) }
    pub fn item_mut(&mut self, id: u32) -> Option<&mut Item> { self.items.iter_mut().find(|i| i.id == id) }

    pub fn write(&self) -> String {
        // the oldest that can hold what is in it
        let worn = |p: &Part| !p.faces.is_empty() || p.pic.covers() || !long_known(&p.material) || p.bodies.values().any(|l| l.coat.is_some() || !long_known(&l.material));
        let wooden = |p: &Part| sawn(&p.material) || p.bodies.values().any(|l| sawn(&l.material) || l.grain != crate::wood::Grain::Auto);
        let paper = |l: &[Arc<app_paper::Sheet>]| if l.iter().any(|s| s.version() > 2) { 87 } else if l.iter().any(|s| s.version() > 1) { 53 } else if l.is_empty() { 1 } else { 9 };
        let part = |p: &Part| p.steps.iter().map(|s| match &s.does { Does::Cabinet(_) | Does::Chest(_) | Does::Joinery(_) | Does::Banding(_) => 80, Does::Gear(_) => 71, Does::Flex(_) => 77, Does::Shaft(_) | Does::Spring(_) => 76, Does::Norm(n) if n.rolls_new() => 76, Does::Mould(_) => 65, Does::Beside(_) => 59, Does::Frame(_) | Does::Cap(_) | Does::Gusset(_) => 57, Does::Curve(c) if c.how == crate::steps::Bow::Net => 57, _ if s.newest() => 54, Does::Clay(_) => 48, Does::Span(_) | Does::Net(_) | Does::Match(_) | Does::Untrim(_) => 49, Does::Patch(q) if q.bend || !q.odd.is_empty() || !q.through.is_empty() => 49, Does::Loft(q) if !q.a.is_empty() || !q.b.is_empty() => 49, Does::Split(q) if q.of != 0 => 49, Does::Round(r) if r.ends => 45, Does::Chamfer(c) if c.ends => 45, Does::Sweep(e) if e.axial => 44, _ if s.skin() => 20, Does::Ruled(_) => 26, Does::Patch(_) => 24, Does::Extend(_) => 23, Does::Sheet(q) if q.d.0 != "0" => 23, Does::Split(q) if q.with.is_some() => 23, Does::Sheet(_) | Does::Thicken(_) | Does::Sew(_) => 20, Does::Erase(_) | Does::Swap(_) => 19, Does::Push(_) => 37, Does::Score(_) => 39, Does::Meet(_) => 41, Does::Bridge(_) => 42,
            Does::Meshed(_) => 50, Does::File(f) if f.is_mesh() => 50,
            Does::Curve(c) if c.stops.iter().any(|s| s.tie.is_some() || s.leg.is_some() || s.round.is_some()) => 43, Does::Move(m) if m.each => 38, Does::Chamfer(c) if c.angle.is_some() || c.turn => 36, Does::Round(r) if r.vary.is_some() => 18, Does::Round(r) if r.smooth => 4, Does::Case(c) if c.leads() => 5, Does::Case(_) => 2, Does::File(f) if f.seen => 40, Does::Circuit(_) => 8, Does::Norm(_) => 21, Does::Convert(_) | Does::Stamp(_) | Does::Morph(_) => 72, Does::Plate(_) | Does::Flange(_) | Does::Hem(_) | Does::Fold(_) => 25, Does::Plastic(_) => 63, Does::Project(_) => 12, Does::Image(_) => 22, Does::Rib(_) => 17, Does::Extrude(e) if e.thin.is_some() || e.start.0 != "0" => 16, Does::Revolve(e) if e.thin.is_some() => 16, Does::Curve(c) if c.how == crate::steps::Bow::Formula => 31, Does::Curve(_) => 15, Does::Sweep(e) if e.wire.is_some() || e.put => 15, Does::Sketch(k) if k.follows_curves() => 35, Does::Sketch(k) if k.draw.0.bends() => 34, Does::Sketch(k) if k.draw.0.entities().iter().any(|e| e.what.beside().is_some()) => 33, Does::Sketch(k) if k.ties.iter().any(|t| matches!(t.1, Source::Cast(Cast::Line(((_, 0), _))))) => 32, Does::Sketch(k) if k.ties.iter().any(|t| matches!(t.1, Source::Cast(Cast::Cut(_)))) => 30, Does::Sketch(k) if !k.repeats.is_empty() => 29, Does::Sketch(k) if !k.texts.is_empty() => 27, Does::Sketch(k) if k.draw.0.entities().iter().any(|e| e.what.is_curve()) => 14, Does::Sketch(k) if k.ties.iter().any(|t| matches!(t.1, Source::Cast(_))) => 12, _ => 1 }).max().unwrap_or(1).max(if p.trial.newest() { 55 } else if p.pic.newest() { 11 } else if p.trial != Trial::default() { 10 } else if p.pic.reel != crate::reel::Reel::default() || p.pic.newer() { 7 } else if p.pic.photo.is_some() { 6 } else if p.pic != Pic::default() { 3 } else { 1 }).max(paper(&p.sheets)).max(if worn(p) { 13 } else { 1 }).max(if lent(&p.material) || p.bodies.values().any(|l| lent(&l.material)) { 40 } else { 1 }).max(if p.print == Print::default() { 1 } else if p.print.newest() { 75 } else { 28 }).max(if wooden(p) { 80 } else { 1 }).max(if p.pic.reel.newest() { 58 } else { 1 }).max(if p.mill == Mill::default() { 1 } else { 47 }).max(if p.cloth == Cloth::default() { 1 } else { 78 }).max(if p.variants.iter().any(|q| q.no.is_some() || !q.off.is_empty() || !q.material.is_empty() || q.v.keys().any(|k| !p.params.iter().any(|a| a.id == *k))) { 74 } else { 1 }).max(if p.charts.is_empty() && p.brake == Brake::default() { 1 } else { 72 });
        let version = self.items.iter().map(|i| match &i.what { What::Part(p) => part(p).max(if p.remarks.is_empty() { 1 } else { 70 }), What::Assembly(a) => if !a.gears.is_empty() { 71 } else if !a.remarks.is_empty() { 70 } else if !a.stacks.none() { 69 } else if a.has_setups() { 67 } else if !a.duties.is_empty() { 76 } else if !a.howto.none() { 62 } else if !a.robot.none() { 61 } else if !a.manys.is_empty() || a.comps.values().any(|c| c.flip) { 60 } else if a.pic.reel.newest() { 58 } else if !a.cables.is_empty() { 56 } else if a.trial != Trial::default() { 55 } else if !a.drives.is_empty() || a.mech.links().iter().any(app_joint::Link::is_new) { 52 } else if a.runs.touches() { 51 } else if !a.runs.none() { 46 } else if a.comps.values().any(Comp::newest) || a.pic.covers() { 13 } else if a.pic.newest() { 11 } else { 8 }.max(paper(&a.sheets)) }).max().unwrap_or(1);
        let blows = |t: &Trial| t.flow != Default::default() || t.asks == crate::trial::Asks::Flow;
        let airy = |p: &Part| blows(&p.trial) || p.steps.iter().any(|s| matches!(&s.does, Does::Case(c) if c.fan.is_some() || !c.slits.is_empty()));
        let version = if self.items.iter().any(|i| match &i.what { What::Part(p) => airy(p), What::Assembly(a) => blows(&a.trial) }) { version.max(64) } else { version };
        let mut out = format!("({HEAD} {version} ");
        self.name.save().write(&mut out);
        out.push_str(")\n");
        let mut line = |deep: &str, w: &str, rest: Vec<Node>| {
            out.push_str(deep);
            Node::List(std::iter::once(word(w)).chain(rest).collect()).write(&mut out);
            out.push('\n');
        };
        for i in &self.items {
            let p = match &i.what {
                What::Part(p) => p,
                What::Assembly(a) => {
                    line("\n", "assembly", vec![i.id.save(), a.name.save()]);
                    // the joints write themselves, one thing in each line
                    for l in a.mech.to_text().lines() { line("  ", "mech", vec![Node::Text(l.into())]); }
                    for (c, v) in &a.comps { line("  ", "comp", vec![c.save(), v.save()]); }
                    for (j, g) in &a.grips { line("  ", "grip", vec![j.save(), g.save()]); }
                    for (l, d) in &a.drives { line("  ", "drive", vec![l.save(), d.save()]); }
                    for v in &a.poses { line("  ", "pose", vec![v.save()]); }
                    for v in &a.setups { line("  ", "variant", vec![v.save()]); }
                    if let Some(v) = a.setup { line("  ", "use", vec![v.save()]); }
                    for v in &a.meant { line("  ", "meant", vec![v.save()]); }
                    for s in &a.sheets { for t in s.to_text().lines() { line("  ", "drawing", vec![t.to_string().save()]); } }
                    for v in &a.manys { line("  ", "many", vec![v.save()]); }
                    if !a.runs.none() { line("  ", "runs", vec![a.runs.save()]); }
                    for (c, l) in &a.robot.limbs { line("  ", "limb", vec![c.save(), l.save()]); }
                    for (j, m) in &a.robot.muscles { line("  ", "muscle", vec![j.save(), m.save()]); }
                    for (n, d) in &a.robot.nets { line("  ", "net", vec![n.save(), d.save()]); }
                    if !a.howto.none() { line("  ", "howto", vec![a.howto.save()]); }
                    if !a.stacks.none() { line("  ", "stacks", vec![a.stacks.save()]); }
                    for r in &a.remarks { line("  ", "note", vec![r.save()]); }
                    for (k, d) in &a.duties { line("  ", "duty", vec![k.save(), d.save()]); }
                    for (k, c) in &a.cables { line("  ", "cable", vec![k.save(), c.save()]); }
                    for (k, g) in &a.gears { line("  ", "gears", vec![k.save(), g.save()]); }
                    if a.pic != Pic::default() { line("  ", "picture", vec![a.pic.save()]); }
                    if a.trial != Trial::default() { line("  ", "trial", vec![a.trial.save()]); }
                    continue;
                }
            };
            line("\n", "part", vec![i.id.save(), p.name.save(), word("material"), p.material.save(), word("now"), p.now.save(), word("last"), p.last.save()]);
            for q in &p.params { line("  ", "param", vec![q.save()]); }
            for s in &p.steps { line("  ", "step", vec![s.save()]); }
            for (b, l) in &p.bodies { line("  ", "body", vec![b.save(), l.save()]); }
            for (f, w) in &p.faces { line("  ", "face", vec![f.save(), w.save()]); }
            for v in &p.variants { line("  ", "variant", vec![v.save()]); }
            if let Some(v) = p.variant { line("  ", "use", vec![v.save()]); }
            if p.pic != Pic::default() { line("  ", "picture", vec![p.pic.save()]); }
            for s in &p.sheets { for t in s.to_text().lines() { line("  ", "drawing", vec![t.to_string().save()]); } }
            if p.print != Print::default() { line("  ", "print", vec![p.print.save()]); }
            for c in &p.charts { line("  ", "bendtable", vec![c.save()]); }
            if p.brake != Brake::default() { line("  ", "brake", vec![p.brake.save()]); }
            if p.mill != Mill::default() { line("  ", "mill", vec![p.mill.save()]); }
            if p.cloth != Cloth::default() { line("  ", "cloth", vec![p.cloth.save()]); }
            for r in &p.remarks { line("  ", "note", vec![r.save()]); }
            if p.trial != Trial::default() { line("  ", "trial", vec![p.trial.save()]); }
        }
        out
    }

    /// The error says which line it is about.
    pub fn read(text: &str) -> Result<Self, Said> {
        let nodes = Node::read(text).map_err(|(l, e)| say!("Line {l}: {e}", e = e.0))?;
        let mut it = nodes.iter();
        let old;
        let mut p = match it.next().and_then(|(_, n)| n.list().ok()) {
            Some([h, v, n]) if h.str().is_ok_and(|h| h == HEAD) => {
                let v = u32::load(v).map_err(|e| say!("Line 1: {e}", e = e.0))?;
                if v > VERSION { return Err(say!("This file was made by a newer version of the program")); }
                old = v < 13;
                Project::new(n.str().map_err(|e| say!("Line 1: {e}", e = e.0))?)
            }
            _ => return Err(say!("This is not a project of this program")),
        };
        let (mut mech, mut rows) = (String::new(), String::new());
        for (l, n) in it { p.take(n, &mut mech, &mut rows).map_err(|e| say!("Line {l}: {e}", e = e.0))?; }
        if !mech.is_empty() { return Err(say!("The file ends in the middle of an assembly")); }
        if !rows.is_empty() { return Err(say!("The end of a drawing is missing")); }
        for i in &mut p.items { if let What::Assembly(a) = &mut i.what { a.sweep(); } }
        // before, a ready look lay over the colours of the design without anybody asking for that
        if old { for i in &mut p.items { let q = match &mut i.what { What::Part(p) => &mut p.pic, What::Assembly(a) => &mut a.pic }; q.keep |= q.coat.is_some(); } }
        for i in &mut p.items { if let What::Part(p) = &mut i.what { p.fillets(); } }
        p.last = p.items.iter().map(|i| i.id).max().unwrap_or(0).max(p.last);
        p.link();
        Ok(p)
    }

    /// `mech` holds the lines of an assembly until its last one is there, `rows` those of a drawing.
    fn take(&mut self, n: &Node, mech: &mut String, rows: &mut String) -> Read<()> {
        let [w, rest @ ..] = n.list()? else { return bad(say!("an empty line")) };
        if !rows.is_empty() && w.str()? != "drawing" { return bad(say!("the end of a drawing is missing before it")); }
        if w.str()? == "part" {
            let [id, name, more @ ..] = rest else { return bad(say!("a part has a number and a name")) };
            let mut p = Part::new(name.str()?);
            for (k, v) in Node::List(more.to_vec()).pairs()? {
                match k { "material" => p.material = String::load(v)?, "now" => p.now = usize::load(v)?, "last" => p.last = u32::load(v)?, _ => return Err(Bad::unknown(k)) }
            }
            let id = u32::load(id)?;
            if self.item(id).is_some() { return bad(say!("two parts have the same number")); }
            self.items.push(Item { id, what: What::Part(p) });
            return Ok(());
        }
        if w.str()? == "assembly" {
            let [id, name] = rest else { return bad(say!("an assembly has a number and a name")) };
            let id = u32::load(id)?;
            if self.item(id).is_some() { return bad(say!("two parts have the same number")); }
            self.items.push(Item { id, what: What::Assembly(Assembly::new(name.str()?)) });
            return Ok(());
        }
        if let Some(Item { what: What::Assembly(a), .. }) = self.items.last_mut() {
            match (w.str()?, rest) {
                ("mech", [l]) => {
                    let l = l.str()?;
                    mech.push_str(l);
                    mech.push('\n');
                    if l == "end" { a.mech = app_joint::Assembly::from_text(&std::mem::take(mech)).map_err(|e| Bad(e.why.into()))?; }
                }
                ("comp", [c, v]) => { a.comps.insert(u32::load(c)?, Comp::load(v)?); }
                ("grip", [j, g]) => { a.grips.insert(u32::load(j)?, Save::load(g)?); }
                ("pose", [v]) => a.poses.push(Pose::load(v)?),
                ("drawing", [t]) => drawn(rows, t.str()?, &mut a.sheets)?,
                ("variant", [v]) => a.setups.push(Save::load(v)?),
                ("use", [v]) => a.setup = Some(u32::load(v)?),
                ("meant", [v]) => { a.meant.insert(Save::load(v)?); }
                ("many", [v]) => a.manys.push(Save::load(v)?),
                ("picture", [v]) => a.pic = Pic::load(v)?,
                ("limb", [c, l]) => { a.robot.limbs.insert(u32::load(c)?, Save::load(l)?); }
                ("muscle", [j, m]) => { a.robot.muscles.insert(u32::load(j)?, Save::load(m)?); }
                ("net", [n, d]) => { a.robot.nets.insert(u32::load(n)?, Save::load(d)?); }
                ("trial", [v]) => a.trial = Trial::load(v)?,
                ("drive", [l, d]) => { a.drives.insert(u32::load(l)?, Save::load(d)?); }
                ("runs", [v]) => a.runs = crate::runs::Runs::load(v)?,
                ("note", [v]) => a.remarks.push(Save::load(v)?),
                ("howto", [v]) => a.howto = crate::howto::HowTo::load(v)?,
                ("duty", [k, d]) => { a.duties.insert(u32::load(k)?, Save::load(d)?); }
                ("stacks", [v]) => a.stacks = crate::stack::Stacks::load(v)?,
                ("cable", [k, c]) => { a.cables.insert(u32::load(k)?, Save::load(c)?); }
                ("gears", [k, g]) => { a.gears.insert(u32::load(k)?, Save::load(g)?); }
                (w, _) => return Err(Bad::unknown(w)),
            }
            return Ok(());
        }
        let Some(p) = self.items.last_mut().and_then(Item::part_mut) else { return bad(say!("this belongs to a part, and there is none before it")) };
        match (w.str()?, rest) {
            ("param", [q]) => p.params.push(Param::load(q)?),
            ("step", [s]) => {
                let s = Step::load(s)?;
                if s.id == 0 || p.step(s.id).is_some() { return bad(say!("two steps have the same number")); }
                if let Some(u) = s.uses().iter().find(|u| p.step(**u).is_none()) { return bad(say!("{} needs step {u}, which does not come before it", s.name)); }
                if s.id < crate::beside::FROM { p.last = p.last.max(s.id); }
                p.steps.push(Arc::new(s));
            }
            ("body", [b, l]) => { p.bodies.insert(Body::load(b)?, BodyLook::load(l)?); }
            ("face", [f, w]) => { p.faces.insert(Save::load(f)?, Save::load(w)?); }
            ("variant", [v]) => p.variants.push(Variant::load(v)?),
            ("drawing", [t]) => drawn(rows, t.str()?, &mut p.sheets)?,
            ("picture", [v]) => p.pic = Pic::load(v)?,
            ("print", [v]) => p.print = Print::load(v)?,
            ("bendtable", [v]) => p.charts.push(Chart::load(v)?),
            ("brake", [v]) => p.brake = Brake::load(v)?,
            ("mill", [v]) => p.mill = Mill::load(v)?,
            ("cloth", [v]) => p.cloth = Cloth::load(v)?,
            ("note", [v]) => p.remarks.push(Save::load(v)?),
            ("trial", [v]) => p.trial = Trial::load(v)?,
            ("use", [v]) => p.variant = Some(usize::load(v)?),
            (w, _) => return Err(Bad::unknown(w)),
        }
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self, Said> {
        let bytes = std::fs::read(path).map_err(|e| why(&e))?;
        let text = String::from_utf8(bytes).map_err(|_| say!("This is not a project of this program"))?;
        let mut p = Self::read(&text)?;
        for i in &mut p.items { if let Some(q) = i.part_mut() { q.now = q.now.min(q.steps.len()); } }
        Ok(p)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), Said> { replace(path, self.write().as_bytes()) }
}

/// A sheet has many lines, and "end" is the last one of each.
fn drawn(rows: &mut String, line: &str, to: &mut Vec<Arc<app_paper::Sheet>>) -> Read<()> {
    rows.push_str(line);
    rows.push('\n');
    if line == "end" { to.push(Arc::new(app_paper::Sheet::from_text(rows).or_else(bad)?)); rows.clear(); }
    Ok(())
}

/// Writes a file so that at every moment either the old or the new one is complete.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), Said> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().ok_or(say!("The file needs a name"))?.to_string_lossy().into_owned();
    // A link stays a link: what it points to is replaced.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let new = dir.join(format!(".{name}.{}.new", std::process::id()));
    let work = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&new)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(old) = std::fs::metadata(&path) { let _ = std::fs::set_permissions(&new, old.permissions()); }
        std::fs::rename(&new, &path)
    };
    work().map_err(|e| { let _ = std::fs::remove_file(&new); why(&e) })
}

fn why(e: &std::io::Error) -> Said {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::NotFound => say!("The file or its folder is not there"),
        K::PermissionDenied => say!("This place does not allow it"),
        K::StorageFull => say!("The disk is full"),
        K::ReadOnlyFilesystem => say!("This disk can only be read"),
        _ => say!("The disk says: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::Project;
    use crate::names::{Face, Side};
    use crate::steps::*;

    fn project() -> Project {
        let mut p = Part::new("Upper \"link\"");
        p.params.push(Param { id: "reach".into(), v: "150".into(), note: "Shoulder to elbow".into() });
        let a = p.add(Does::Simple(Simple { w: "reach".into(), ..Default::default() }));
        let b = p.add(Does::Round(Round { at: vec![Pick::Face(Face { step: a, side: Side::End(0), copy: 0, comp: 0, near: [1.0, 2.0, 3.0] })], r: "reach / 50".into(), ..Default::default() }));
        p.set_look(Body { step: a, piece: 0 }, BodyLook { name: "Arm".into(), ..Default::default() });
        p.variants.push(Variant { name: "Long".into(), v: [("reach".to_string(), Num::from(180.0))].into(), ..Variant::default() });
        p.variant = Some(0);
        p.now = 1;
        assert_eq!(b, 2);
        let mut q = Project::new("Robot arm");
        q.add(What::Part(p));
        q.add(What::Part(Part::new("Empty")));
        q
    }

    #[test]
    fn an_assembly_comes_back_the_same() {
        let mut p = project();
        assert!(p.write().starts_with("(cad-project 1 "), "a project without an assembly stays readable for older programs");
        p.add(What::Assembly(crate::assembly::tests::arm(1, 2)));
        p.add(What::Part(Part::new("After it")));
        let t = p.write();
        assert!(t.starts_with("(cad-project 8 "), "{t}");
        let q = Project::read(&t).unwrap();
        assert_eq!(q, p);
        assert_eq!(q.write(), t);
        // what one of its parts has to stand is newer than assemblies
        let mut both = p.clone();
        both.items[0].part_mut().unwrap().trial.case_mut().weight = true;
        let u = both.write();
        assert!(u.starts_with("(cad-project 10 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // how it is printed, with a side that was chosen
        both.items[0].part_mut().unwrap().print = crate::Print { printer: "p1s".into(), infill: 35.0, lay: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0], ..crate::Print::default() };
        let u = both.write();
        assert!(u.starts_with("(cad-project 28 "), "{u}");
        let back = Project::read(&u).unwrap();
        assert_eq!(back, both);
        assert!(back.items[0].part().unwrap().print.laid().is_some() && crate::Print::default().laid().is_none());
        both.items[0].part_mut().unwrap().print = crate::Print { hold: crate::print::Hold::Trees, vary: true, bands: vec![crate::print::Band::default()], spots: vec![crate::print::Spot { at: [1.0, 2.5, -3.0], ..Default::default() }], seam: crate::print::Seam::Back, iron: true, mates: vec![crate::print::Mate { body: crate::names::Body { step: 2, piece: 1 }, color: "#ff8800".into() }], apart: true, copies: 3, changes: vec![crate::print::Change { at: 4.0, color: "#102030".into() }], swaps: true, ..crate::Print::default() };
        let u = both.write();
        assert!(u.starts_with("(cad-project 75 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        both.items[0].part_mut().unwrap().print = crate::Print::default();
        // how it is milled, with a tool of one's own and a step left out
        both.items[0].part_mut().unwrap().mill = crate::Mill { machine: "haas".into(), sides: crate::mill::Sides::Both, tools: vec![crate::mill::Cutter { tool: "flat 6 20 3".into(), feed: 900.0, ..Default::default() }], off: vec!["1-rough-6".into()], lay: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0], ..Default::default() };
        let u = both.write();
        assert!(u.starts_with("(cad-project 47 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // how it is bent, and the table it goes by
        {
            use crate::metal::{Brake, Chart, Sample};
            let q = both.items[0].part_mut().unwrap();
            q.charts = vec![Chart { name: "Shop \"A\"".into(), rows: vec![Sample::default(), Sample { r: 1.0, angle: 45.0, v: 0.7 }], ..Default::default() }];
            q.brake = Brake { order: vec![Face { step: 1, side: Side::Wall(1), copy: 0, near: [0.0; 3], comp: 0 }], punch: "gooseneck".into() };
        }
        let u = both.write();
        assert!(u.starts_with("(cad-project 72 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // a cover of it, with a seam on an edge and a drawn one
        let f = crate::Face { step: 1, side: crate::names::Side::Wall(2), copy: 0, near: [1.0, 2.0, 3.0], comp: 0 };
        both.items[0].part_mut().unwrap().cloth = Cloth { faces: vec![f], own: true, edges: vec![crate::Edge::new(f, crate::Face { side: crate::names::Side::End(0), ..f }, [0.5, 0.0, 9.0])], cuts: vec![crate::cloth::Cut { at: [1.0, 2.0, 3.0], from: Some([0.0, 0.25, 0.0]), ..Default::default() }], stuff: "woven".into(), thread: crate::cloth::Thread::Z, allow: 0.0, ..Cloth::default() };
        let u = both.write();
        assert!(u.starts_with("(cad-project 78 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // a board that runs together with it
        let mut both = p.clone();
        {
            use crate::runs::{Down, Feels, Lead, Runs};
            let What::Assembly(a) = &mut both.items[2].what else { unreachable!() };
            let j = a.mech.joints()[0].id.number();
            a.runs = Runs { leads: vec![Lead { motor: "M1".into(), joint: (j, 0), per: -1.5, rubs: 0.02, zero: Some(45.0), most: Some(0.18) }], feels: vec![Feels { to: "SW2".into(), joint: (j, 0), from: 88.0, till: 95.0, gives: None }, Feels { to: "RV1".into(), joint: (j, 0), from: -90.0, till: 90.0, gives: Some([0.0, 1.0]) }], programs: [("U1".to_string(), "barrier/a \"b\".elf".to_string())].into(), down: Down::Front, ..Runs::default() };
        }
        let u = both.write();
        assert!(u.starts_with("(cad-project 46 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // parts that push each other, and one that falls
        {
            let What::Assembly(a) = &mut both.items[2].what else { unreachable!() };
            let c = a.mech.components()[0].id.number();
            (a.runs.loose, a.runs.grip, a.runs.bounce, a.runs.floor) = (vec![c, 9999], 0.6, 0.25, false);
            a.sweep();
            assert_eq!(a.runs.loose, [c]);
        }
        let u = both.write();
        assert!(u.starts_with("(cad-project 51 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // an order that somebody chose. A part that goes takes its place in it along
        {
            use crate::howto::{Built, Did, Goes, HowTo};
            let What::Assembly(a) = &mut both.items[2].what else { unreachable!() };
            let c: Vec<u32> = a.mech.components().iter().map(|c| c.id.number()).collect();
            a.howto = HowTo { built: vec![Built { name: "All".into(), steps: vec![Did { puts: vec![Goes::One((c[0], 0))], note: "Slowly".into(), ..Did::default() }, Did { puts: vec![Goes::One((c[1], 0)), Goes::One((9999, 0))], ..Did::default() }] }] };
            a.sweep();
            assert_eq!(a.howto.parts().collect::<Vec<_>>(), [(c[0], 0), (c[1], 0)]);
        }
        let u = both.write();
        assert!(u.starts_with("(cad-project 62 "), "{u}");
        assert_eq!(Project::read(&u).unwrap(), both);
        // notes on a part and on a component, and none on what is gone
        {
            use crate::remark::Remark;
            let v = |x, y, z| app_joint::Vec3::new(x, y, z);
            let mut noted = p.clone();
            let Some(What::Assembly(a)) = noted.items.get_mut(2).map(|i| &mut i.what) else { unreachable!() };
            let c = a.mech.components()[1].id.number();
            a.remarks = vec![Remark::new(c, v(1.5, -2.0, 1e-9), v(0.0, 3.0, 0.0), " Say \"when\" (or 30°)\n"), Remark::new(9999, v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), "Gone")];
            a.sweep();
            assert_eq!(a.remarks.len(), 1);
            noted.items[0].part_mut().unwrap().remarks.push(Remark::new(0, v(0.0, 0.0, 5.0), v(0.0, 0.0, 1.0), &"x".repeat(5000)));
            let t = noted.write();
            assert!(t.starts_with("(cad-project 70 "), "{t}");
            assert_eq!(Project::read(&t).unwrap(), noted);
            // a cabinet with a note needs the newer of the two
            noted.items[0].part_mut().unwrap().material = "chipboard".into();
            assert!(noted.write().starts_with("(cad-project 80 "));
            noted.items[0].part_mut().unwrap().material = p.items[0].part().unwrap().material.clone();
            assert_eq!(noted.items[0].part().unwrap().remarks[0].words.len(), Remark::MOST);
        }
        // gears, a cam, and which parts they were read off
        let mut geared = p.clone();
        {
            use app_joint::{Couple, How};
            let What::Assembly(a) = &mut geared.items[2].what else { unreachable!() };
            let (base, arm) = (a.mech.components()[0].id, a.mech.components()[1].id);
            let up = |c, x| app_joint::Connector::along(c, app_joint::Vec3::new(x, 0.0, 0.0), app_joint::Vec3::Z);
            let wheel = a.insert("Wheel", Default::default(), app_joint::Place::shift(0.0, 90.0, 0.0));
            let j = a.mech.joints()[0].id;
            let k = a.mech.tie(app_joint::Kind::Turning.between(up(base, 50.0), up(wheel, 0.0))).unwrap();
            let l = a.mech.couple(Couple::new(j, k, -0.5).how(How::Gears { a: 12.0, b: 24.0, teeth: true, inside: false }).name("Gears")).unwrap();
            a.drives.insert(l.number(), crate::assembly::Drive { a: arm.number(), b: wheel.number(), own: true, da: 24.0, db: 48.0 });
            a.drives.insert(99, Default::default());
            a.sweep();
            assert_eq!(a.drives.len(), 1);
        }
        let g = geared.write();
        assert!(g.starts_with("(cad-project 52 "), "{g}");
        assert_eq!(Project::read(&g).unwrap(), geared);
        {
            use app_joint::{Couple, Law};
            let What::Assembly(a) = &mut geared.items[2].what else { unreachable!() };
            let (j, k) = (a.mech.joints()[0].id, a.mech.joints()[1].id);
            let l = a.mech.links()[0].id;
            a.mech.remove_link(l);
            a.sweep();
            assert!(a.drives.is_empty());
            a.mech.couple(Couple::cam(j, k, Law::new(vec![1.0, 2.5, 3.0, 2.0, 1.25]).unwrap())).unwrap();
        }
        assert!(geared.write().starts_with("(cad-project 52 "));
        assert_eq!(Project::read(&geared.write()).unwrap(), geared);
        // what hangs on a joint goes with it
        let What::Assembly(a) = &mut both.items[2].what else { unreachable!() };
        a.remove_joint(a.mech.joints()[0].id);
        assert!(a.runs.leads.is_empty() && a.runs.feels.is_empty() && !a.runs.programs.is_empty());
        // cut off in the middle, or with a number twice, it says so instead of losing something
        let cut = t.lines().take_while(|l| !l.contains("\"end\"")).collect::<Vec<_>>().join("\n");
        assert_eq!(Project::read(&cut).unwrap_err(), "The file ends in the middle of an assembly");
        assert!(Project::read(&t.replace("(assembly 3 ", "(assembly 1 ")).unwrap_err().contains("the same number"));
    }

    #[test]
    fn films_with_clips_come_back() {
        use crate::pic::Sound;
        use crate::reel::{Clip, Come, Place, Reel, Scene, Show, Voice};
        let mut p = project();
        let pic = &mut p.items[0].part_mut().unwrap().pic;
        pic.film = 6;
        pic.reel = Reel { scenes: vec![Scene { come: Come::Each, ..Scene::default() }], ..Reel::default() };
        let words = p.write();
        assert!(words.starts_with("(cad-project 58 "), "{}", &words[..30]);
        let pic = &mut p.items[0].part_mut().unwrap().pic;
        let (clip, sound) = (pic.reel.take_clip(Clip { name: "My talk (1).mp4".into(), w: 1280, h: 720, ms: 4000, heard: true, px: "AbC+/".into() }), pic.reel.take_voice(Sound { name: "hello.wav".into(), ms: 900, px: "x".into() }));
        pic.reel.scenes.push(Scene { show: Some(Show { clip, from: 1.5, speed: 2.0, loud: 40.0, whole: true, near: [1.0, 1.2] }), voice: Some(Voice { sound, at: 0.5, loud: 90.0 }), place: Place::Under, ..Scene::default() });
        assert_eq!(Project::read(&p.write()).unwrap(), p);
        assert_eq!(Project::read(&words).unwrap().items[0].part().unwrap().pic.reel.scenes[0].come, Come::Each);
    }

    /// Air and water, slits and a fan are newer than everything older programs read.
    #[test]
    fn air_and_water_come_back() {
        use crate::trial::{Asks, Flow, Place};
        let with = |f: &dyn Fn(&mut Part)| { let mut p = project(); let q = p.items[0].part_mut().unwrap(); q.pic.reel.clips.push(Default::default()); f(q); p };
        let case = |c: crate::case::Case| with(&|q| { q.add(Does::Case(c.clone())); });
        for p in [with(&|q| q.trial.asks = Asks::Flow), with(&|q| q.trial.flow = Flow { place: Place::Case, ..Flow::default() }), case(crate::case::Case { slits: vec![crate::case::Look::Front], ..Default::default() }), case(crate::case::Case { fan: Some(crate::case::Look::Front), ..Default::default() })] {
            let t = p.write();
            assert!(t.starts_with("(cad-project 64 "), "{t}");
            assert_eq!(Project::read(&t).unwrap(), p);
        }
    }

    /// Older programs can't read a material that says from where its strength is.
    #[test]
    fn a_material_of_another_program_is_new() {
        let steel = crate::meant::Stuff { name: "SAE 1020".into(), density: Some(7.84), ..Default::default() }.material();
        let mut p = Project::new("Part");
        p.add(What::Part(Part { material: steel.id.into(), ..Part::new("Shaft") }));
        let t = p.write();
        assert!(t.starts_with("(cad-project 40 "), "{t}");
        assert_eq!(Project::read(&t).unwrap(), p);
        p.items[0].part_mut().unwrap().material = "steel".into();
        assert!(p.write().starts_with("(cad-project 1 "));
    }

    #[test]
    fn a_project_comes_back_as_it_was() {
        let p = project();
        let t = p.write();
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        assert_eq!(t.lines().filter(|l| l.trim_start().starts_with("(step")).count(), 2);
        assert!(t.starts_with("(cad-project 1 "), "older programs could read this one");
        let (mut p, What::Part(q)) = (p.clone(), p.items[1].what.clone()) else { panic!() };
        p.items[1].what = What::Part({ let mut q = q; q.add(Does::Case(crate::case::tests::case())); q });
        let t = p.write();
        assert!(t.starts_with("(cad-project 2 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let face = Face { step: 1, side: Side::Bore, copy: 2, comp: 0, near: [1.0, 2.5, -3.0] };
        let pic = &mut p.items[1].part_mut().unwrap().pic;
        *pic = Pic { light: crate::pic::Light::Own, lens: 100.0, view: Some(Default::default()), ..Pic::default() };
        pic.faces.insert(face, crate::pic::Skin::Glossy.into());
        pic.bodies.insert(Body { step: 1, piece: 0 }, crate::pic::Skin::Brass.into());
        let t = p.write();
        assert!(t.starts_with("(cad-project 3 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let What::Part(q) = &mut p.items[1].what else { panic!() };
        q.add(Does::Round(Round { smooth: true, ..Default::default() }));
        let t = p.write();
        assert!(t.starts_with("(cad-project 4 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let What::Part(q) = &mut p.items[1].what else { panic!() };
        let mut c = crate::case::tests::case();
        c.wide = Some(90.0.into());
        (c.own_mut(5).wall, c.own_mut(5).along) = (Some(crate::case::Look::Back), Some("wide / 2".into()));
        q.add(Does::Case(c.clone()));
        let t = p.write();
        assert!(t.starts_with("(cad-project 5 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let pic = &mut p.items[1].part_mut().unwrap().pic;
        for i in 0..Pic::SETUPS.len() { pic.set_up(i); assert_eq!(pic.setup(), Some(i)); }
        pic.alter_lamp(2, |l| (l.turn, l.tall) = (12.0, 4.8));
        assert!(pic.setup().is_none() && pic.lamp(2).turn == 12.0 && pic.lamp_count() == 3);
        let t = p.write();
        assert!(t.starts_with("(cad-project 11 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        // a surface that covers own colours has to be asked for: in an older file nobody was asked, and it spares them from now on
        let mut q = Project::new("Box");
        let id = q.add(What::Part(Part::default()));
        let pic = |q: &mut Project, keep: bool| { let i = q.items.iter().position(|i| i.id == id).unwrap(); q.items[i].part_mut().unwrap().pic = Pic { coat: Some(crate::pic::Skin::Blue.into()), keep, ..Pic::default() }; };
        for (keep, v) in [(false, "(cad-project 13 "), (true, "(cad-project 11 ")] { pic(&mut q, keep); let t = q.write(); assert!(t.starts_with(v)); assert_eq!(Project::read(&t).unwrap(), q, "{t}"); }
        pic(&mut q, false);
        let old = Project::read(&q.write().replacen("cad-project 13", "cad-project 3", 1)).unwrap();
        pic(&mut q, true);
        assert_eq!(old, q);
        c.follow();
        assert!(!c.leads() && c.own(5).is_some_and(|o| o.room.is_some()), "only what the board follows goes");
        let What::Part(q) = &mut p.items[1].what else { panic!("a part") };
        let mut s = app_paper::Sheet::new(app_paper::Paper::A4, true);
        let v = s.add(app_paper::What::From(app_paper::Look::ABOVE), kern_math::Vec2::new(100.0, 90.5));
        s.measure(v, app_paper::Measure::Note { of: Some(app_paper::Ref { body: 1 << 32, part: app_paper::Part::Face, id: face.number(), near: kern_math::Vec3::X }), text: "Say \"when\" (or 30°)".into() });
        s.title.title = "Gehäuse \\ \"links\"".into();
        q.sheets = vec![Arc::new(s), Arc::default()];
        let t = p.write();
        assert!(t.starts_with("(cad-project 11 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let cut = t.lines().filter(|l| !l.contains("\"end\"") && !l.contains("drawing end")).collect::<Vec<_>>().join("\n");
        assert!(Project::read(&cut).unwrap_err().contains("end of"), "{cut}");
        p.items[1].part_mut().unwrap().trial.case_mut().weight = true;
        let t = p.write();
        assert!(t.starts_with("(cad-project 11 "));
        let mut plain = p.clone();
        for i in &mut plain.items { if let Some(p) = i.part_mut() { p.pic = Pic::default(); } }
        assert!(plain.write().starts_with("(cad-project 10 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    /// Only a drawing with something new in it needs the newest program, also beside other new things.
    #[test]
    fn new_drawings_need_a_new_program() {
        use app_paper::{Break, Look, Paper, Rules, Sheet, What as View};
        let mut p = Project::new("Shaft");
        let id = p.add(What::Part(Part::default()));
        let put = |p: &mut Project, s: &Sheet, note: bool| {
            let q = p.item_mut(id).unwrap().part_mut().unwrap();
            q.sheets = vec![Arc::new(s.clone())];
            q.remarks = if note { vec![crate::remark::Remark::new(0, kern_math::Vec3::X, kern_math::Vec3::Z, "Look")] } else { vec![] };
        };
        let mut s = Sheet::new(Paper::A4, true);
        let v = s.add(View::From(Look::FRONT), kern_math::Vec2::new(100.0, 90.0));
        let mut short = s.clone();
        short.view_mut(v).unwrap().breaks = vec![Break { up: false, from: -30.5, to: 1e-3 }];
        let mut ruled = s.clone();
        ruled.rules = Some(Arc::new(Rules { name: "Gehäuse \\ \"GmbH\"".into(), scales: vec![0.5, 1.0 / 3.0], materials: vec!["Steel, 1.0038".into()], ..Rules::default() }));
        for (s, note, v) in [(&s, false, 9), (&s, true, 70), (&ruled, false, 87), (&ruled, true, 87), (&short, false, 9)] {
            put(&mut p, s, note);
            let t = p.write();
            assert!(t.starts_with(&format!("(cad-project {v} ")), "{v}: {t}");
            assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        }
    }

    /// What a face, a body and a component look like is kept, and only a file with something of that in it is new.
    #[test]
    fn appearances_come_back() {
        use crate::pic::{Coat, Skin, Tint, Wear};
        let (brass, red) = (Wear::Coat(Skin::Brass.into()), Wear::Paint([200, 55, 45]));
        let glossy = Wear::Coat(Coat { skin: Skin::Glossy, tint: Tint::Blue });
        let body = Body { step: 1, piece: 0 };
        let face = Face { step: 1, side: Side::Bore, copy: 2, comp: 0, near: [1.0, 2.5, -3.0] };
        let same = |p: &Project, v: u32| { let t = p.write(); assert!(t.starts_with(&format!("(cad-project {v} ")), "{t}"); assert_eq!(Project::read(&t).unwrap(), *p, "{t}"); };
        let mut p = project();
        let part = |p: &mut Project, f: &dyn Fn(&mut Part)| f(p.items[0].part_mut().unwrap());
        // a plain colour is as old as bodies are
        part(&mut p, &|q| q.set_wear(body, Some(red)));
        same(&p, 1);
        part(&mut p, &|q| q.set_wear(body, Some(brass)));
        assert_eq!((p.items[0].part().unwrap().look(body).wear(), p.items[0].part().unwrap().look(body).color.as_str()), (Some(brass), ""));
        same(&p, 13);
        part(&mut p, &|q| { q.set_wear(body, None); q.set_face(face, Some(red)); q.set_face(Face { copy: 3, ..face }, Some(glossy)); });
        assert_eq!(p.items[0].part().unwrap().look(body).name, "Arm");
        same(&p, 13);
        assert!(Project::read(&p.write().replace("#c8372d", "#c837")).unwrap_err().contains("is not a colour"));
        // a face goes with its step
        part(&mut p, &|q| { q.remove(&[1]); assert!(q.faces.is_empty()); });
        let mut p = project();
        p.add(What::Assembly(crate::assembly::tests::arm(1, 2)));
        same(&p, 8);
        let What::Assembly(a) = &mut p.items[2].what else { panic!() };
        let c = a.comps.values_mut().next().unwrap();
        c.set_wear(Some(brass));
        assert_eq!([(None, false), (Some(red), true)].map(|(w, m)| c.on(body, w, m)), [Some(brass); 2]);
        c.keep = true;
        assert_eq!([(None, false), (Some(red), true), (None, true)].map(|(w, m)| c.on(body, w, m)), [Some(brass), Some(red), None]);
        c.bodies.insert(body, glossy);
        assert_eq!(c.on(body, Some(red), true), Some(glossy));
        same(&p, 13);
    }

    #[test]
    fn free_curves_come_back_as_they_were() {
        let mut p = project();
        let mut s = app_sketch::Sketch::new();
        let l: Vec<app_sketch::Place> = [[0.0, 0.0], [9.7, -4.1], [20.3, 6.0], [8.0, 15.0]].map(Into::into).to_vec();
        s.ellipse_arc([40.0, 0.0], [51.0, 3.0], 6.0, [51.0, 3.0], [30.0, 0.0]).unwrap();
        s.conic([0.0, 40.0], [20.0, 40.0], [20.0, 60.0], 0.3).unwrap();
        s.spline_pulled(&l, 3, false).unwrap();
        let m = s.spline(&l, true).unwrap();
        s.set_handle(m.ents[0], m.pts[1], true).unwrap();
        p.items[1].part_mut().unwrap().add(Does::Sketch(crate::steps::Sketch { draw: Drawing(s), ..Default::default() }));
        let t = p.write();
        assert!(t.starts_with("(cad-project 14 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn curves_in_space_come_back_as_they_were() {
        let mut p = project();
        let mut c = crate::steps::Curve::default();
        c.stops = [["0", "0", "0"], ["10", "4", "-2"], ["w * 2", "0", "7.5"]].iter().map(|[x, y, z]| crate::steps::Stop { x: Num(x.to_string()), y: Num(y.to_string()), z: Num(z.to_string()), ..Default::default() }).collect();
        for how in [crate::steps::Bow::Helix, crate::steps::Bow::Spiral, crate::steps::Bow::Through] { c.how = how; p.items[1].part_mut().unwrap().add(Does::Curve(c.clone())); }
        let t = p.write();
        assert!(t.starts_with("(cad-project 15 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn a_curve_where_things_meet_comes_back_as_it_was() {
        let mut p = project();
        let m = crate::steps::Meet { a: crate::steps::Party { of: 1, lines: vec![4], ..Default::default() }, b: crate::steps::Party { by: Some(crate::steps::On::Right), ..Default::default() }, which: 1 };
        p.items[1].part_mut().unwrap().add(Does::Meet(m));
        let t = p.write();
        assert!(t.starts_with("(cad-project 41 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn a_bridge_comes_back_as_it_was() {
        let mut p = project();
        let b = crate::steps::Bridge { a: crate::steps::Tip { of: 1, line: 4, last: true, pull: "w".into(), ..Default::default() }, b: crate::steps::Tip { of: 1, line: 3, how: crate::steps::Joint::Flow, ..Default::default() }, whole: true };
        p.items[1].part_mut().unwrap().add(Does::Bridge(b));
        let t = p.write();
        assert!(t.starts_with("(cad-project 42 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn what_came_with_axes_and_holes_for_pipes_says_so() {
        use crate::steps::{Axle, Fit, Hole, Lies, Pattern, Plane, Point, Sketch, Thread};
        let of = |d: Does| { let mut p = Part::new("a"); p.add(Does::Sketch(Sketch::default())); p.add(d); let mut q = Project::new("a"); q.add(What::Part(p)); let t = q.write(); assert_eq!(Project::read(&t).unwrap(), q); t.split(' ').nth(1).unwrap().parse::<u32>().unwrap() };
        let hole = Hole { fit: Fit::Plain, ..Hole::default() };
        for d in [Does::Axle(Axle::default()), Does::Point(Point::default()), Does::Plane(Plane { how: Lies::Three, ..Plane::default() }), Does::Hole(Hole { of: 1, ..Hole::default() }), Does::Hole(Hole { screw: "1/4-20 UNC".into(), ..Hole::default() }), Does::Hole(Hole { fit: Fit::Pipe, screw: "G 1/4".into(), ..Hole::default() }), Does::Hole(Hole { taper: Some(1.0.into()), ..hole.clone() }), Does::Pattern(Pattern { skip: vec![(1, 0)], ..Pattern::default() }), Does::Thread(Thread { size: "1/4-18 NPT".into(), ..Thread::default() }), Does::Norm(crate::norms::Norm::new(crate::norms::family("b18.3").unwrap()))] { assert_eq!(of(d.clone()), 54, "{d:?}"); }
        for d in [Does::Plane(Plane::default()), Does::Hole(Hole::default()), Does::Hole(hole), Does::Pattern(Pattern::default()), Does::Thread(Thread::default())] { assert_eq!(of(d.clone()), 1, "{d:?}"); }
    }
    #[test]
    fn a_line_in_space_that_holds_on_comes_back_as_it_was() {
        use crate::steps::{Bow, Curve, Leg, Stop, Tip};
        let mut p = project();
        let far = Stop { x: "40".into(), ..Default::default() };
        let mut c = Curve { how: Bow::Through, stops: vec![Stop::default(), far.clone()], ..Default::default() };
        let id = p.items[1].part_mut().unwrap().add(Does::Curve(c.clone()));
        assert!(!p.write().starts_with("(cad-project 43 "), "a plain one is still for older programs");
        c.stops = vec![Stop { tie: Some(Tip { of: 1, line: 4, last: true, ..Default::default() }), z: "w / 2".into(), leg: Some(Leg::Straight), ..Default::default() }, Stop { round: Some(3.0.into()), ..far }];
        p.items[1].part_mut().unwrap().step_mut(id).unwrap().does = Does::Curve(c);
        let t = p.write();
        assert!(t.starts_with("(cad-project 43 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn rounds_that_end_with_the_edge_come_back_as_they_were() {
        for does in [Does::Round(Round::default()), Does::Chamfer(crate::steps::Chamfer::default())] {
            let mut p = project();
            let id = p.items[1].part_mut().unwrap().add(does);
            assert!(!p.write().starts_with("(cad-project 45 "), "a plain one is still for older programs");
            match &mut p.items[1].part_mut().unwrap().step_mut(id).unwrap().does { Does::Round(r) => r.ends = true, Does::Chamfer(c) => c.ends = true, _ => {} }
            let t = p.write();
            assert!(t.starts_with("(cad-project 45 "), "older programs could not");
            assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        }
    }

    #[test]
    fn a_thread_that_is_led_along_comes_back_as_it_was() {
        let mut p = project();
        let id = p.items[1].part_mut().unwrap().add(Does::Sweep(crate::steps::Sweep { of: 1, along: 1, put: true, ..Default::default() }));
        assert!(!p.write().starts_with("(cad-project 44 "), "a plain one is still for older programs");
        if let Does::Sweep(e) = &mut p.items[1].part_mut().unwrap().step_mut(id).unwrap().does { e.axial = true; }
        let t = p.write();
        assert!(t.starts_with("(cad-project 44 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn a_formula_comes_back_as_it_was() {
        let mut p = project();
        let c = crate::steps::Curve { how: crate::steps::Bow::Formula, fx: "(20 + 3*cos(12 * t)) * cos(t)".into(), fz: "w / 2".into(), low: "-90".into(), ..Default::default() };
        p.items[1].part_mut().unwrap().add(Does::Curve(c));
        let t = p.write();
        assert!(t.starts_with("(cad-project 31 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn walls_come_back_as_they_were() {
        let mut p = project();
        let had = p.write();
        p.items[1].part_mut().unwrap().add(Does::Extrude(crate::steps::Extrude { of: 1, thin: Some(1.2.into()), stands: crate::steps::Stands::Out, ..Default::default() }));
        let t = p.write();
        assert!(t.starts_with("(cad-project 16 ") && !had.starts_with("(cad-project 16 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
    }

    #[test]
    fn a_robot_comes_back_as_it_was() {
        use crate::robot::*;
        let mut p = Project::new("Robot");
        let mut a = Assembly::new("Robot");
        let own = |a: &mut Assembly, n: &str| a.insert(n, Comp::default(), app_joint::Place::HOME).number();
        let (foot, arm) = (own(&mut a, "Foot"), own(&mut a, "Arm"));
        assert!(!p.write().contains("limb"));
        let touch = |form| Touch { name: "a \"b\"".into(), form, at: [1.0, -2.5, 1e-7], turn: [0.5, 0.5, -0.5, 0.5], grip: Some(0.8) };
        a.robot.set_limb(foot, Limb { heft: Some(Heft { grams: 1234.5, middle: [0.1, 0.2, 0.3], about: [1.0, 2.0, 3.0, -0.1, 0.2, -0.3] }), own: true, ..Limb::default() });
        a.robot.set_limb(arm, Limb { touch: Some([Form::Box([1.0, 2.0, 3.0]), Form::Cylinder([1.0, 2.0]), Form::Capsule([1.0, 2.0]), Form::Ball(4.0), Form::Egg([1.0, 2.0, 3.0]), Form::Net(1)].map(touch).to_vec()), between: true, ..Limb::default() });
        a.robot.nets.insert(1, Arc::new("abc+/=".into()));
        let c = |i: u32| app_joint::Connector::along(app_joint::CompId::new(i), kern_math::Vec3::ZERO, kern_math::Vec3::Z);
        let j = a.mech.tie(app_joint::Kind::Turning.between(c(foot), c(arm)).name("J")).unwrap().number();
        a.robot.set_muscle(j, Muscle { force: Some(40.0), speed: Some(3.0), damping: 0.1, rubs: 0.2, armature: 0.01, spring: 5.0, rest: -0.5, motors: vec![Motor { name: "M".into(), does: Drives::Place([100.0, 10.0]), gear: 9.0, told: Some([-1.0, 1.0]), force: None }, Motor { does: Drives::Speed(2.0), ..Motor::default() }, Motor::default()] });
        let id = p.add(What::Assembly(a.clone()));
        let t = p.write();
        assert!(t.starts_with("(cad-project 61 "), "older programs could not");
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        // what is deleted takes along what was known of it
        a.remove(&[app_joint::CompId::new(arm)]);
        a.sweep();
        assert!(a.robot.limbs.len() == 1 && a.robot.muscles.is_empty() && a.robot.nets.is_empty(), "{:?}", a.robot);
        p.items.iter_mut().find(|i| i.id == id).unwrap().what = What::Assembly(a);
        assert_eq!(Project::read(&p.write()).unwrap(), p);
        for i in 0..t.len() { if t.is_char_boundary(i) { let _ = Project::read(&t[..i]); } }
    }

    #[test]
    fn a_broken_file_is_explained() {
        let t = project().write();
        assert_eq!(Project::read("hello").unwrap_err(), "This is not a project of this program");
        assert_eq!(Project::read(&t.replacen("cad-project 1", "cad-project 99", 1)).unwrap_err(), "This file was made by a newer version of the program");
        assert!(Project::read(&t[..t.len() / 2]).unwrap_err().starts_with("Line "));
        assert!(Project::read(&t.replacen("(step (id 1", "(step (id 7", 1)).unwrap_err().contains("needs step 1"));
        // Whatever is cut or damaged gives a sentence, never a crash.
        for i in 0..t.len() { if t.is_char_boundary(i) { let _ = Project::read(&t[..i]); let mut u = t.clone().into_bytes(); u[i] = b'('; if let Ok(u) = String::from_utf8(u) { let _ = Project::read(&u); } } }
    }

    #[test]
    fn saving_replaces_the_file_in_one_go() {
        let dir = std::env::temp_dir().join(format!("app-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a b.cad");
        let p = project();
        p.save_to(&f).unwrap();
        p.save_to(&f).unwrap();
        assert_eq!(Project::open(&f).unwrap(), p);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(p.save_to(&dir.join("no/such/a.cad")).unwrap_err(), "The file or its folder is not there");
        std::fs::remove_file(&f).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
