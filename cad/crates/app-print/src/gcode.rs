//! The steps for the printer as text.
use crate::machines::{Filament, Printer, Speaks};
use crate::settings::{ACCEL_FIRST, Kind, Swap, Tune, bead};
use crate::work::{Print, SLOWEST};
use std::f64::consts::PI;
use std::fmt::Write;

/// How the kinds of strands are called in the text, so that every viewer can colour them.
fn called(k: Kind, bridge: bool) -> &'static str { match k { Kind::Outer => "External perimeter", Kind::Inner => "Perimeter", Kind::Solid if bridge => "Bridge infill", Kind::Solid => "Solid infill", Kind::Infill => "Internal infill", Kind::Support => "Support material", Kind::Brim => "Skirt/Brim", Kind::Iron => "Ironing", Kind::Tower => "Wipe tower" } }
/// A number with at most `d` places behind the point, without zeros at the end.
fn num(o: &mut String, v: f64, d: u32) {
    let ten = 10i64.pow(d);
    let n = (v * ten as f64).round() as i64;
    if n < 0 { o.push('-'); }
    let n = n.unsigned_abs();
    let (a, mut b, mut d) = (n / ten as u64, n % ten as u64, d as usize);
    let _ = write!(o, "{a}");
    if b > 0 { while b.is_multiple_of(10) { b /= 10; d -= 1; } let _ = write!(o, ".{b:0d$}"); }
}
fn hours(s: f64) -> (u64, u64) { let m = (s / 60.0).round() as u64; (m / 60, m % 60) }

/// As long as it is true, it is said on the page, in the file and in the guide.
pub const NEW: &str = ecad_say::word!("Nobody has printed a file from here yet. Stay beside your printer for the first one.");
/// The whole text. `name` = of the part, `by` = the program that made it.
pub fn gcode(r: &Print, p: &Printer, f: &Filament, name: &str, by: &str) -> String { gcode_of(r, p, &[f], name, by) }
/// The same for several filaments, in the order of their numbers.
pub fn gcode_of(r: &Print, p: &Printer, all: &[&Filament], name: &str, by: &str) -> String {
    let of = |ink: u8| all.get(ink as usize).or(all.first()).copied().unwrap_or(&crate::machines::FILAMENTS[1]);
    let mut ink = r.layers.iter().flat_map(|l| &l.steps).next().map_or(0, |s| s.ink);
    let mut f = of(ink);
    let (o, w) = (&r.set, &mut String::with_capacity(r.layers.iter().flat_map(|l| &l.steps).map(|s| s.run.p.len() * 30 + 60).sum::<usize>() + 4000));
    let per = o.feed / (PI * o.strand * o.strand / 4.0);
    macro_rules! say { ($($t:tt)*) => { { let _ = writeln!(w, $($t)*); } } }
    let line = |s: &str| s.replace(['\n', '\r'], " ");
    let (h, m) = hours(r.time);
    say!("; {}, made with {by} for {}", line(name), p.name);
    say!("; {} layers of {} mm, {}, {:.1} g, {:.2} m", r.layers.len(), o.layer, if r.swaps > 0 { let mut l: Vec<String> = vec![]; for (i, _) in r.inks.iter().enumerate().filter(|v| *v.1 > 0.0) { l.push(format!("{}: {}", i + 1, of(i as u8).name)); } format!("{}, {} changes", l.join(", "), r.swaps) } else { f.name.to_owned() }, r.grams(), r.metres());
    say!("; {NEW}");
    say!("; estimated printing time (normal mode) = {h}h {m}m 0s");
    say!("; filament used [g] = {:.2}", r.grams());
    say!("; filament used [mm] = {:.2}", r.metres() * 1000.0);
    say!("; total layers count = {}", r.layers.len());
    if p.speaks == Speaks::Bambu { say!("; This printer takes its jobs from Bambu Studio. This text is only for reading."); }
    say!("");
    if r.swaps > 0 && o.swap == Swap::Own { say!("T{ink}"); }
    start(w, p, f);
    let begun = purge(w, r);
    let mut pulled = begun.is_some();
    let (mut x, mut y) = begun.unwrap_or((f64::MAX, 0.0));
    let (mut last, mut fan, mut accel) = (None, -1, 0.0);
    let klipper = matches!(p.speaks, Speaks::Klipper { .. });
    let mut before = 0.0;
    let mut told = u64::MAX;
    let (mut pull, mut before_z) = (o.pull, -1.0);
    for (i, l) in r.layers.iter().enumerate() {
        say!(";LAYER_CHANGE\n;Z:{:.3}\n;HEIGHT:{:.3}", l.z, l.h);
        let left = ((r.time - before) / 60.0).round() as u64;
        if klipper { if i == 0 { say!("SET_PRINT_STATS_INFO TOTAL_LAYER={}", r.layers.len()); } say!("SET_PRINT_STATS_INFO CURRENT_LAYER={}", i + 1); } else if left != told { say!("M73 P{} R{left}", (before / r.time * 100.0) as u64); told = left; }
        before = l.until;
        // what a test changes here
        for (from, t) in &o.tune { if l.z - l.h >= from - 1e-6 && before_z < from - 1e-6 { match t {
            Tune::Nozzle(t) => if i == 0 { say!("M109 S{t}") } else { say!("M104 S{t}") },
            Tune::Pull(v) => { if pulled { say!("G1 E{} F{}", pull, o.pull_speed * 60.0); pulled = false; } pull = *v; }
            Tune::Press(v) => match p.speaks { Speaks::Klipper { .. } => say!("SET_PRESSURE_ADVANCE ADVANCE={v}"), Speaks::Prusa { whole: false, .. } => say!("M572 S{v}"), _ => say!("M900 K{v}") },
        } } }
        before_z = l.z - l.h;
        if !pulled { say!("G1 E-{} F{}", pull, o.pull_speed * 60.0); pulled = true; }
        w.push_str("G1 Z"); num(w, l.z, 3); w.push_str(" F720\n");
        let mut feed = 0;
        // the fan starts slowly, so that the first layers stick
        let ramp = [0.0, 0.33, 0.66, 1.0][i.min(3)];
        for s in &l.steps {
            let q = &s.run;
            if s.ink != ink {
                if !pulled { say!("G1 E-{} F{}", pull, o.pull_speed * 60.0); pulled = true; }
                let was = f;
                (ink, f) = (s.ink, of(s.ink));
                say!(";COLOR_CHANGE,{}", ink + 1);
                if o.swap == Swap::Own { say!("T{ink}"); } else if klipper { say!("PAUSE ; now filament {}, {}", ink + 1, f.name); } else { say!("M600 ; now filament {}, {}", ink + 1, f.name); }
                if f.nozzle != was.nozzle { say!("M109 S{}", f.nozzle); }
                (fan, accel, feed, x) = (-1, 0.0, 0, f64::MAX);
            }
            let (px, py) = (q.p[0][0] as f64, q.p[0][1] as f64);
            let a = o.accel_of(q.kind, i == 0);
            if a != accel { if klipper { say!("M204 S{a}"); } else { say!("M204 P{a} T{}", if i == 0 { ACCEL_FIRST.max(o.accel / 2.0) } else { o.accel }); } accel = a; }
            if s.pull && !pulled { say!("G1 E-{} F{}", pull, o.pull_speed * 60.0); pulled = true; }
            if (px - x).hypot(py - y) > 0.002 { w.push_str("G0 X"); num(w, px, 3); w.push_str(" Y"); num(w, py, 3); say!(" F{}", o.speed.travel * 60.0); feed = 0; }
            if last != Some((q.kind, q.bridge)) { say!(";TYPE:{}\n;WIDTH:{:.3}", called(q.kind, q.bridge), q.w); last = Some((q.kind, q.bridge)); }
            let want = ((if q.bridge || l.slow > 1.3 { f.fan[1] } else { f.fan[0] }) * ramp * 2.55).round() as i32;
            if want != fan { if want == 0 { say!("M107"); } else { say!("M106 S{want}"); } fan = want; }
            if pulled { say!("G1 E{} F{}", pull, o.pull_speed * 60.0); pulled = false; feed = 0; }
            let v = ((q.v / l.slow).max(SLOWEST.min(q.v)) * 60.0).round() as i64;
            if v != feed { say!("G1 F{v}"); feed = v; }
            (x, y) = (px, py);
            let (mut sx, mut sy) = ((x * 1000.0).round(), (y * 1000.0).round());
            let even = q.vol / q.len.max(1e-9) * per;
            for k in 1..if q.closed { q.p.len() + 1 } else { q.p.len() } {
                let j = k % q.p.len();
                let (a, b) = (q.p[j][0] as f64, q.p[j][1] as f64);
                let (ta, tb) = ((a * 1000.0).round(), (b * 1000.0).round());
                if ta == sx && tb == sy { continue; }
                let e = if q.ws.is_empty() { even } else { bead((q.ws[k - 1] + q.ws[j]) as f64 / 2.0, q.h) * per };
                w.push_str("G1 X"); num(w, a, 3); w.push_str(" Y"); num(w, b, 3); w.push_str(" E"); num(w, e * (a - x).hypot(b - y), 5); w.push('\n');
                (x, y, sx, sy) = (a, b, ta, tb);
            }
        }
    }
    end(w, r, p);
    std::mem::take(w)
}

/// Warm up, find the ends of the axes, feel the plate. In the words of each kind of printer, with nothing it does not need.
fn start(w: &mut String, p: &Printer, f: &Filament) {
    let (n, b) = (f.nozzle, f.bed);
    let _ = match p.speaks {
        // the macro of the printer warms up, finds its way and wipes the nozzle
        Speaks::Klipper { warm: true } => write!(w, "START_PRINT EXTRUDER_TEMP={n} BED_TEMP={b}\nM190 S{b}\nM109 S{n}\n"),
        Speaks::Klipper { warm: false } => write!(w, "G28 ; find home\nSTART_PRINT\nM140 S{b}\nM104 S{n}\nM190 S{b} ; plate\nM109 S{n} ; nozzle\n"),
        Speaks::Prusa { model, whole } => write!(w, "M17\nM862.3 P \"{model}\" ; is this the right printer\nG90\nM83\nM140 S{b} ; plate\nM104 S170 ; warm, too cool to drip\nM109 R170\nG28 ; find home\nM190 S{b}\n{}M104 S{n}\nG0 Z15 F720\nM109 S{n} ; nozzle\n{}",
            if whole { "G29 ; feel the plate\n" } else { "G29 P1 ; feel the plate\nG29 P3.2\nG29 P3.13\nG29 A\n" },
            if whole { "M900 K0.2 ; pressure in the nozzle\n".to_owned() } else { format!("M572 S{} ; pressure in the nozzle\n", f.press) }),
        Speaks::Marlin | Speaks::Bambu => write!(w, "M140 S{b} ; plate\nM104 S160 ; warm, too cool to drip\nM190 S{b}\nG28 ; find home\nM109 S{n} ; nozzle\n"),
    };
    let _ = write!(w, "G21 ; millimetres\nG90 ; places are absolute\nM83 ; the filament is not\nG92 E0\nM107 ; fan off\n");
}
/// A line of plastic beside the part, so that the nozzle is full when it begins: in front, or where else there is room. Gives where it ends.
fn purge(w: &mut String, r: &Print) -> Option<(f64, f64)> {
    let o = &r.set;
    let (px, py) = (o.plate[0], o.plate[1]);
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for q in r.layers.iter().take(1).flat_map(|l| &l.steps).flat_map(|s| &s.run.p) { let (x, y) = (q[0] as f64, q[1] as f64); b = [b[0].min(x - 0.6), b[1].min(y - 0.6), b[2].max(x + 0.6), b[3].max(y + 0.6)]; }
    let (ex, ey) = ((px - 5.0).min(105.0), (py - 5.0).min(105.0));
    let ways = [(b[1] > 7.0, [5.0, 4.0, ex, 4.0]), (b[3] < py - 7.0, [5.0, py - 4.0, ex, py - 4.0]), (b[0] > 7.0, [4.0, 5.0, 4.0, ey]), (b[2] < px - 7.0, [px - 4.0, 5.0, px - 4.0, ey])];
    let z = o.first + 0.05;
    let (_, q) = ways.into_iter().find(|q| q.0)?;
    let _ = write!(w, ";TYPE:Custom\nG1 Z5 F720\nG0 X{} Y{} F6000\nG1 Z{z:.3} F720\nG1 X{} Y{} E12 F1200\nG1 E-{} F{}\nG92 E0\n", q[0], q[1], q[2], q[3], o.pull, o.pull_speed * 60.0);
    Some((q[2], q[3]))
}
fn end(w: &mut String, r: &Print, p: &Printer) {
    let o = &r.set;
    let up = (r.height() + 10.0).min(o.plate[2]);
    let _ = write!(w, ";TYPE:Custom\nG1 E-2 F2400\nG1 Z{up:.3} F720\n");
    if matches!(p.speaks, Speaks::Klipper { .. }) { w.push_str("END_PRINT\n"); return; }
    if up > r.height() + 1.0 { let _ = writeln!(w, "G0 X{} Y{} F9000 ; bring the part to the front", 5.0, o.plate[1] - 10.0); }
    if p.speaks == (Speaks::Prusa { model: "MK4S", whole: false }) || p.speaks == (Speaks::Prusa { model: "COREONE", whole: false }) { w.push_str("M572 S0\n"); }
    w.push_str("M104 S0\nM140 S0\nM107\nM73 P100 R0\nM84\n");
}
