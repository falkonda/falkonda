//! What somebody is told before a tool turns: whether it will work, where not, and a way out.
use crate::gcode::{File, out, tools, zero_say};
use crate::plan::{Hold, Note, Plan, Step};
use crate::sim::{Fault, Report, Spot};
use crate::way::{Go, Move, times};
use crate::tools::{Held, Kind, Tool, machines, num};
use app_print::Grade;
use ecad_say::{Said, Word, plain, say, word};
use std::fmt::Write;

/// A way out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fix { Machine(&'static str), Hold(Hold), /** On both sides. */ Both, /** A quarter around. */ Turn, /** So much around the part. */ Side(f64), /** Feeds times this. */ Hurry(f64), Tabs, /** Not only one's own tools. */ AnyTool, /** Everything is milled again. */ AllSteps }
impl Fix {
    pub fn say(&self) -> Said {
        match self {
            Self::Machine(id) => say!("Use the {}", Word(crate::machine(id).short)), Self::Hold(Hold::Board) => say!("Mill it out of a plate"), Self::Hold(Hold::Vise) => say!("Hold it in a vise"), Self::Both => say!("Mill both sides"), Self::Turn => say!("Turn it by 90°"),
            Self::Side(s) => say!("Leave {} mm around it", num(*s, 0)), Self::Hurry(h) => say!("Feed at {} %", num(h * 100.0, 0)), Self::Tabs => say!("Leave tabs"), Self::AnyTool => say!("Take other tools too"), Self::AllSteps => say!("Do all steps"),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Check { pub grade: Grade, pub say: Said, /** On which side of the work, and where there. */ pub side: usize, pub at: Vec<[f64; 3]>, pub fix: Option<Fix> }

/// Has to be said wherever the G-code leaves the app.
pub const NEW: &str = word!("Nobody has milled with this yet. It was only checked by simulation. Run it above the block first, with a hand on the stop button.");

/// Worst first.
pub fn checks(p: &Plan, files: &[File], r: &Report) -> Vec<Check> {
    use Grade::{Bad, Good, Warn};
    let mut l: Vec<Check> = vec![];
    let mut add = |grade, say: Said, side, at: Vec<[f64; 3]>, fix| l.push(Check { grade, say, side, at, fix });
    let all = tools(p);
    let m = &p.job.machine;
    let two = p.sides.len() > 1;
    let named = |t: usize| all.get(t).map_or(say!("tool"), |t| t.name().inside());
    let off = p.sides.iter().any(|s| s.ops.iter().any(|o| !o.on));
    if files.is_empty() { add(Bad, if off { say!("Every step is switched off") } else { say!("There is nothing to mill") }, 0, vec![], off.then_some(Fix::AllSteps)); return l; }
    if let Some((f, w)) = &r.wrong { add(Bad, say!("The G-code is faulty, don't use it. Line {} of {}: {}", w.line + 1, files.get(*f).map_or("", |f| f.name.as_str()), w.say), 0, vec![], None); }
    let spots = |l: &[&Spot]| -> (usize, Vec<[f64; 3]>) { (l.first().map_or(0, |s| s.side), l.iter().filter(|s| s.side == l[0].side).take(12).map(|s| s.at).collect()) };

    for f in &r.found {
        // stands behind a sentence: where, with which tool, how often
        let (tool, side) = (Said::name(plain!("T{}", f.tool + 1)), f.side + 1);
        let place = match (two, f.times > 1) { (true, true) => say!("on side {side} ({tool}, {n} times)", n = f.times), (true, false) => say!("on side {side} ({tool})"), (false, true) => say!("({tool}, {n} times)", n = f.times), (false, false) => say!("({tool})") };
        let put = |s: Said| s.then(place, " ");
        let fix = off.then_some(Fix::AllSteps);
        match f.fault {
            Fault::Gouge => add(Bad, put(say!("The {} cuts {} mm into the part", named(f.tool), num(f.much, 2))), f.side, vec![f.at], fix),
            Fault::Rapid => add(Bad, put(say!("The {} runs into the block at full speed", named(f.tool))), f.side, vec![f.at], fix),
            Fault::Holder => add(Bad, put(say!("The holder of the {} hits the block", named(f.tool))).sentence().then(say!("Let the tool stick out {} mm more, if it can", num(f.much.ceil(), 0)), " "), f.side, vec![f.at], fix.or(p.job.only.then_some(Fix::AnyTool))),
            Fault::Flute => add(Bad, put(say!("The {} goes {} mm deeper than its edges are long", named(f.tool), num(f.much, 1))), f.side, vec![f.at], fix.or(p.job.only.then_some(Fix::AnyTool))),
            Fault::Jaws => add(Bad, put(say!("The {} hits the jaws of the vise", named(f.tool))), f.side, vec![f.at], Some(Fix::Hold(Hold::Board))),
            Fault::Heavy => add(Warn, put(say!("The {} takes {} times as much at once as it should", named(f.tool), num(f.much, 1))), f.side, vec![f.at], fix),
            Fault::Power => { let h = (p.job.hurry / f.much * 0.95 * 20.0).floor() / 20.0; add(Warn, put(say!("The {} needs {} times the power of the spindle at the hardest place", named(f.tool), num(f.much, 1))), f.side, vec![f.at], (h >= 0.1).then_some(Fix::Hurry(h))); }
        }
    }
    if !r.lack.is_empty() { let s: Vec<&Spot> = r.lack.iter().collect(); let (side, at) = spots(&s); add(Bad, say!("Material is missing from the part, up to {} mm", num(s.iter().map(|s| s.high).fold(0.0, f64::max), 2)), side, at, off.then_some(Fix::AllSteps)); }

    // the machine
    let mut span = [0.0f64; 3];
    for (s, side) in r.span.iter().zip(&p.sides) { for k in 0..3 { let block = side.hi[k] - side.lo[k]; let go = s[1][k] - s[0][k]; let v = if k < 2 { go } else { go.max(block) }; if v.is_finite() { span[k] = span[k].max(v); } } }
    if (0..3).any(|k| span[k] > m.room[k]) {
        let fits = |r: [f64; 3]| (0..3).all(|k| span[k] <= r[k]);
        let turned = span[1] <= m.room[0] && span[0] <= m.room[1] && span[2] <= m.room[2];
        let fix = if turned { Some(Fix::Turn) } else { machines().filter(|q| fits(q.room)).min_by(|a, b| (a.room[0] * a.room[1]).total_cmp(&(b.room[0] * b.room[1]))).map(|q| Fix::Machine(q.id)) };
        add(Bad, say!("It doesn't fit the machine: the tool travels {} x {} x {} mm, the machine {} x {} x {}", num(span[0], 0), num(span[1], 0), num(span[2], 0), num(m.room[0], 0), num(m.room[1], 0), num(m.room[2], 0)), 0, vec![], fix);
    }
    let mid = |i: usize| { let s = &p.sides[i.min(p.sides.len() - 1)]; vec![[s.part.size[0] / 2.0, s.part.size[1] / 2.0, s.part.size[2]]] };
    let turnable = p.notes.contains(&Note::Turned);
    for n in &p.notes {
        match n {
            Note::Slips(_) => add(Bad, say!("The jaws find no flat, upright faces at its front and back to hold it"), 1, vec![], Some(if turnable { Fix::Turn } else { Fix::Hold(Hold::Board) })),
            Note::Turned => {}
            Note::Thin(h) => add(Warn, say!("With {} mm it is thin for a vise, and may bend or jump out", num(*h, 1)), 1, vec![], Some(Fix::Hold(Hold::Board))),
            Note::Rim(s) => add(Bad, say!("Too little of the plate stays around the part to clamp it. It needs {} mm", num(*s, 0)), 0, vec![], Some(Fix::Side(*s))),
            Note::Hidden(v, at) => add(Warn, say!("{} inside it can't be reached by a tool from above or below. It stays full there", volume(*v)), 0, vec![*at], None),
            Note::Below(v, at) => add(Warn, say!("{} are open only from below", volume(*v)), 0, vec![*at], Some(Fix::Both)),
            Note::NoDrill(d, l) => add(Warn, say!("No tool for a hole of {d} mm: it is left out|No tool for {n} holes of {d} mm: they are left out", n = l.len(), d = num(*d, 2)), 0, l.clone(), p.job.only.then_some(Fix::AnyTool)),
            Note::Long(d, f) => add(Warn, say!("The {} mm drill has to be a long one, with {} mm of flutes", num(*d, 2), num(*f, 0)), 0, vec![], None),
            Note::Slab(h) => add(Warn, say!("{} mm of the block stay under the part, as only one side is milled", num(*h, 1)), 0, vec![], Some(Fix::Both)),
            // a little is what the board is for: the instructions say it
            Note::Into(d) if *d <= INTO => {}
            Note::Into(d) => add(Warn, say!("The drill goes {} mm into the board under the plate. Keep screws and metal away from there", num(*d, 1)), 0, vec![], None),
            Note::NoTools => add(Bad, say!("There is no end mill among the tools"), 0, vec![], p.job.only.then_some(Fix::AnyTool)),
        }
    }
    // what stays
    let last_of = |s: &&Spot| s.mm3 > 0.01;
    let rest: Vec<&Spot> = r.left.iter().filter(|s| !s.corner).filter(last_of).collect();
    let round: Vec<&Spot> = r.left.iter().filter(|s| s.corner).filter(last_of).collect();
    let v: f64 = rest.iter().map(|s| s.mm3).sum();
    // a few grains that a finger wipes off are not worth a word
    let much = v > 0.5 || rest.iter().any(|s| s.high > 0.3);
    if much {
        let (side, at) = spots(&rest);
        add(Warn, say!("{much} stay on the part in one place, where no tool gets in or a step is missing|{much} stay on the part in {n} places, where no tool gets in or a step is missing", much = volume(v), n = rest.len()), side, at, if off { Some(Fix::AllSteps) } else { p.job.only.then_some(Fix::AnyTool) });
    }
    if !round.is_empty() { let (side, at) = spots(&round); let d = p.sides[side].ops.iter().filter(|o| o.on && o.tool.kind == Kind::Flat).map(|o| o.tool.d).fold(f64::INFINITY, f64::min); add(Warn, say!("Sharp inside corners stay round, with a radius of {} mm. A round tool can't do them", num(d / 2.0, 2)), side, at, None); }
    for (i, s) in p.sides.iter().enumerate() { if !s.pointed.is_empty() { add(Warn, say!("The drill leaves a cone at the bottom of a hole that is drawn flat|The drill leaves a cone at the bottom of {n} holes that are drawn flat", n = s.pointed.len()), i, s.pointed.iter().map(|h| { let h = &s.part.holes[*h]; [h.mid[0], h.mid[1], h.top] }).collect(), None); } }
    if p.hold == Hold::Board && p.job.tabs == Some(false) { add(Warn, say!("Without tabs the part comes loose at the last cut and can be thrown. Stick it down with tape on the whole face"), p.sides.len() - 1, mid(p.sides.len() - 1), Some(Fix::Tabs)); }
    // tools and material
    let stuff = Said::known(p.job.stuff.name).inside();
    if let Some(slow) = p.sides.iter().flat_map(|s| &s.ops).find(|o| o.on && o.run.held == Some(Held::Slow)) { add(Warn, say!("The spindle can't turn slowly enough for the {} in {}. It gets hot and wears quickly", slow.tool.name().inside(), stuff), 0, vec![], machines().find(|q| q.turns[0] < 1500.0 && q.stiff > m.stiff).map(|q| Fix::Machine(q.id))); }
    if m.stiff < 0.3 && p.job.stuff.force > 1500.0 { add(Warn, say!("A light machine is hardly up to {}. Expect chatter, and take less than proposed", stuff), 0, vec![], None); }
    if let Some(s) = p.job.stuff.mind { add(Warn, Said::known(s), 0, vec![], None); }
    let thin = all.iter().filter(|t| t.kind == Kind::Flat && t.d <= 1.5 && p.job.stuff.metal).count();
    if thin > 0 { add(Warn, say!("Tools of 1.5 mm and less break easily in metal. Check their number of turns and how true they run"), 0, vec![], None); }

    let bad = l.iter().any(|c| c.grade == Bad);
    let off = num(r.off.max(0.01), 2);
    if !bad { l.push(Check { grade: Good, say: if much || !round.is_empty() { say!("The finished G-code was run on a simulated block: nothing collides, and but for these places the part comes out within {off} mm") } else { say!("The finished G-code was run on a simulated block: nothing collides, and the part comes out within {off} mm") }, side: 0, at: vec![], fix: None }); }
    l.sort_by_key(|c| c.grade);
    l
}
fn volume(v: f64) -> Said { Said::measure(if v < 1000.0 { plain!("{} mm³", num(v, if v < 10.0 { 1 } else { 0 })) } else { plain!("{} cm³", num(v / 1000.0, 1)) }) }

/// What to have at hand and to do, in order, as plain text: a file, and so in English.
pub fn sheet(p: &Plan, files: &[File], checks: &[Check], name: &str) -> String {
    let mut o = String::new();
    let m = &p.job.machine;
    let all = tools(p);
    let _ = writeln!(o, "{name}\n{}\n\nMade by Falkonda. {NEW}\n", "=".repeat(name.chars().count()));
    let _ = writeln!(o, "Machine    {} ({})\nMaterial   {}\nCooling    {}\nTime       about {}\n", m.name, p.control().name(), p.job.stuff.name, p.job.stuff.cool, app_print::hours(p.secs()).english());
    let _ = writeln!(o, "Tools\n");
    for (i, t) in all.iter().enumerate() {
        let r = p.sides.iter().flat_map(|s| &s.ops).find(|q| q.tool == *t).map(|q| q.run);
        let _ = writeln!(o, "  T{:<3} {:<26} {} flutes, edges {} mm long, sticks out {} mm{}", i + 1, t.name().english(), t.teeth, num(t.flute, 1), num(p.sides.first().map_or(0.0, |s| out(s, t)), 0), r.map_or(String::new(), |r| format!("\n       {} turns a minute, {} mm/min, down {} mm/min{}", num(r.turns, 0), num(r.feed, 0), num(r.down, 0), if t.kind == Kind::Flat { format!(", {} mm deep each time", num(r.deep, 2)) } else { String::new() })));
    }
    for (i, s) in p.sides.iter().enumerate() {
        let _ = writeln!(o, "\n{}\n", if p.sides.len() > 1 { format!("Side {}", i + 1) } else { "On the machine".into() });
        let size = [0, 1, 2].map(|k| num(s.hi[k] - s.lo[k], 1));
        let mut n = 0;
        let mut step = |t: String| { n += 1; let _ = writeln!(o, "  {n}. {t}"); };
        match (p.hold, i) {
            (Hold::Vise, 0) => step(format!("Clamp the block in the vise: {} x {} x {} mm (left to right, front to back, height). The jaws hold the lowest {} mm, front and back.", size[0], size[1], size[2], num(p.grip, 1))),
            (Hold::Vise, _) => step(format!("Turn the part over, front to back: the edge that was in front is now at the back. Clamp the finished sides, {} mm deep, resting on parallels.", num(s.floor - 1.0, 1))),
            (Hold::Board, 0) => step(format!("Put the plate on a board that may be cut: {} x {} x {} mm. Clamp or screw it down at its rim, not further in than {} mm.{}", size[0], size[1], size[2], num((p.margins[0] - rough(p) * 1.25 - 3.0).max(0.0), 0), into(p).map_or(String::new(), |d| format!(" The drill goes {} mm into the board: no screws and no metal below the holes.", num(d, 1))))),
            (Hold::Board, _) => step("Turn the plate over, front to back: the edge that was in front is now at the back. Clamp it down again.".into()),
        }
        step(format!("Set the zero point: {}.", zero_say(p, i).english()));
        for (k, f) in files.iter().enumerate().filter(|f| f.1.side == i) {
            let t: Vec<String> = f.tools.iter().map(|t| format!("T{}", t + 1)).collect();
            if p.control().one_each() { step(format!("Put in {} ({}), set Z 0 again, and run file {}: {}.{}", t[0], all[f.tools[0]].name().english(), k + 1, f.name, p.control().end())); } else { step(format!("Measure the lengths of {}, then run {}.{}", t.join(", "), f.name, p.control().end())); }
        }
        if !s.tabs.is_empty() { step(format!("The part hangs on {} tabs, {} mm thick. Cut them and file the edge smooth.", s.tabs.len(), num(s.tabs[0].top, 1))); }
        if s.ops.iter().any(|q| q.on && q.step == Step::Drill) && i + 1 == p.sides.len() { step("Threads are cut by hand afterwards.".into()); }
    }
    if checks.iter().any(|c| c.grade != Grade::Good) { let _ = writeln!(o, "\nTo know first\n"); for c in checks.iter().filter(|c| c.grade != Grade::Good) { let _ = writeln!(o, "  {} {}", if c.grade == Grade::Bad { "STOP:" } else { "-" }, c.say.english()); } }
    o
}
/// So deep a drill may go into the board without a warning, mm.
const INTO: f64 = 3.0;
/// How deep a drill goes into the board under a plate.
pub fn into(p: &Plan) -> Option<f64> { p.notes.iter().find_map(|n| if let Note::Into(d) = n { Some(*d) } else { None }) }
fn rough(p: &Plan) -> f64 { p.sides.iter().flat_map(|s| &s.ops).filter(|o| o.tool.kind == Kind::Flat).map(|o| o.tool.d).fold(0.0, f64::max) }
/// The tools with their numbers.
pub fn numbered(p: &Plan) -> Vec<(usize, Tool)> { tools(p).into_iter().enumerate().map(|(i, t)| (i + 1, t)).collect() }

#[derive(Clone)]
/// Everything that comes out of a part and a job.
pub struct Work { pub plan: std::sync::Arc<Plan>, pub files: Vec<File>, pub report: std::sync::Arc<Report>, pub checks: Vec<Check> }
/// Slower wherever the simulation found the spindle too weak, and not as a rapid where a splinter still stood that the plan had not seen, but only there.
/// A feed that somebody typed stays. False if there was nothing to do.
pub fn ease(p: &mut Plan, r: &Report) -> bool {
    let all = tools(p);
    let m = p.job.machine;
    let mut any = false;
    for (si, s) in p.sides.iter_mut().enumerate() {
        // by the numbers that stand in the text
        let key = |q: [f64; 3]| [0, 1, 2].map(|k| ((q[k] - s.zero[k]) * 1000.0).round() as i64);
        let mut slow: std::collections::HashMap<(usize, [i64; 3]), f64> = Default::default();
        for (_, i, k) in r.heavy.iter().filter(|h| h.0 == si) { let w = &r.ways[si][*i]; let f = slow.entry((w.tool, key(w.m.to))).or_insert(f64::INFINITY); *f = f.min(w.m.feed * 0.95 / k); }
        let mut rush: std::collections::HashMap<(usize, [i64; 3]), f64> = Default::default();
        for (_, i, h) in r.rush.iter().filter(|h| h.0 == si) { let w = &r.ways[si][*i]; let f = rush.entry((w.tool, key(w.m.to))).or_insert(0.0); *f = f.max(*h); }
        if slow.is_empty() && rush.is_empty() { continue; }
        for o in s.ops.iter_mut().filter(|o| o.on) {
            if let Some(t) = all.iter().position(|t| *t == o.tool) {
                let mut i = 1;
                while i < o.moves.len() {
                    let (a, m) = (o.moves[i - 1].to, o.moves[i]);
                    // straight down only: what goes across must be free, and that is said
                    if m.go == Go::Rapid && a[2] > m.to[2] && a[0] == m.to[0] && a[1] == m.to[1] && let Some(h) = rush.get(&(t, key(m.to))) && *h <= o.run.deep {
                        let feed = o.moves[i..].iter().find(|v| v.go != Go::Rapid).map_or(o.run.down, |v| v.feed.min(o.run.down));
                        o.moves[i] = Move { go: Go::Line, feed, ..m };
                        let z = m.to[2] + h + 1.0;
                        if z < a[2] { o.moves.insert(i, Move { to: [a[0], a[1], z], ..m }); i += 1; }
                        any = true;
                    }
                    i += 1;
                }
            }
            if p.job.tools.iter().any(|q| q.feed.is_some() && q.tool.id() == o.tool.id()) { continue; }
            let Some(t) = all.iter().position(|t| *t == o.tool) else { continue };
            let mut did = false;
            for v in o.moves.iter_mut().filter(|v| v.go != Go::Rapid) { if let Some(f) = slow.get(&(t, key(v.to))) && *f < v.feed { v.feed = f.max(1.0); did = true; } }
            if did { o.secs = times(o.moves.first().map_or([0.0; 3], |m| m.to), &o.moves, m.rapid, m.accel).iter().sum(); any = true; }
        }
    }
    any
}
/// Plans, writes, reads again, runs and judges. `None` if it was stopped or there is no part.
pub fn make(shape: crate::form::Shape, turn: &crate::form::Place, job: &crate::plan::Job, name: &str, watch: &app_print::Watch) -> Option<Work> {
    let mut plan = crate::plan::plan(shape, turn, job, watch)?;
    let quiet = app_print::Watch { stop: watch.stop.clone(), ..Default::default() };
    let mut files = crate::gcode::write(&plan, name);
    let mut report = crate::sim::simulate(&plan, &files, &tools(&plan), &quiet)?;
    // what is written is always what was run last
    for _ in 0..2 {
        if !ease(&mut plan, &report) { break; }
        files = crate::gcode::write(&plan, name);
        report = crate::sim::simulate(&plan, &files, &tools(&plan), &quiet)?;
    }
    let checks = checks(&plan, &files, &report);
    Some(Work { plan: std::sync::Arc::new(plan), files, report: std::sync::Arc::new(report), checks })
}
