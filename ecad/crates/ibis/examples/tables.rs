//! `tables [--each] FILE...`: reads IBIS files, lets each driver switch into the loads that its maker measured it with,
//! and says how far it is from what stands in the file.

use ecad_ibis::{Buffer, Corner, Flaw, Side, open};
use std::path::Path;

/// Seconds.
const BESIDE: f64 = 5e-12;

fn main() {
    let mut names: Vec<String> = std::env::args().skip(1).collect();
    let each = names.iter().any(|n| n == "--each");
    names.retain(|n| n != "--each");
    println!("{:<34}{:>5}{:>7}{:>7}{:>7}{:>8}{:>8}{:>8}{:>8}  not used", "file", "ver", "parts", "pins", "models", "waves", "mean %", "95 % in", "worst");
    for name in names {
        let opened = match open(Path::new(&name)) {
            Ok(o) => o,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        opened.failed.iter().for_each(|f| println!("{f}: no IBIS file"));
        for f in &opened.files {
            let mut off: Vec<(f64, String, f64, f64)> = Vec::new();
            let mut flaws: Vec<(&str, Flaw)> = Vec::new();
            for m in f.models.iter().filter(|m| m.kind.sends()) {
                for corner in [Corner::Typical, Corner::Slow, Corner::Fast] {
                    let b = match Buffer::new(f, m, corner, Side::Sends) {
                        Ok(b) => b,
                        Err(e) => {
                            if corner == Corner::Typical {
                                flaws.push((&m.name, e));
                            }
                            continue;
                        }
                    };
                    for (waves, rises) in [(&m.rising, true), (&m.falling, false)] {
                        for (i, w) in waves.iter().enumerate().filter(|w| w.1.ohms > 0.0) {
                            let table = w.table.at(corner);
                            let Some(end) = table.last() else { continue };
                            let every = end[0] / 4000.0;
                            let got = b.alone(w.ohms, w.volts.at(corner), w.farads, !rises, &[(0.0, rises)], every, 4001);
                            let swing = table.points().iter().fold([f64::MAX, f64::MIN], |s, p| [s[0].min(p[1]), s[1].max(p[1])]);
                            let swing = (swing[1] - swing[0]).max(0.01);
                            // Steep edges are far off in volts when they are a little off in time, and makers write whole picoseconds.
                            let far = |early: f64| {
                                let off = |(k, v): (usize, &f64)| {
                                    let t = k as f64 * every + b.waits;
                                    let (a, m, z) = (table.held(t - early), table.held(t), table.held(t + early));
                                    (v - v.clamp(a.min(m).min(z), a.max(m).max(z))).abs() / swing
                                };
                                got.iter().enumerate().map(off).fold(0.0, f64::max)
                            };
                            let (far, soft) = (far(0.0), far(BESIDE));
                            off.push((far, format!("{} {corner:?} {} {i}", m.name, if rises { "up" } else { "down" }), b.contradicts, soft));
                        }
                    }
                }
            }
            off.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mean = off.iter().map(|o| o.0).sum::<f64>() / off.len().max(1) as f64;
            let most = off.get((off.len() * 95 / 100).min(off.len().saturating_sub(1))).map_or(0.0, |o| o.0);
            let pins: usize = f.components.iter().map(|c| c.pins.len()).sum();
            let worst = off.last().map_or(0.0, |o| o.0);
            let within = off.iter().filter(|o| o.0 <= 0.02).count();
            let near = off.iter().filter(|o| o.3 <= 0.02).count();
            let own = off.iter().filter(|o| o.0 > 0.02 && o.2 > 0.02).count();
            println!(
                "{:<34}{:>5}{:>7}{pins:>7}{:>7}{:>8}{:>8.2}{:>8.2}{:>8.2}  {} of {} within 2 %, {near} if 5 ps beside count, {own} contradict themselves, {} models without use, {} remarks",
                f.name, f.version, f.components.len(), f.models.len(), off.len(), 100.0 * mean, 100.0 * most, 100.0 * worst,
                within, off.len(), flaws.len(), f.problems.len(),
            );
            if each {
                off.iter().rev().take(5).for_each(|o| println!("      {:.1} %: {}, contradicts itself by {:.1} %", 100.0 * o.0, o.1, 100.0 * o.2));
                flaws.iter().take(8).for_each(|o| println!("      {}: {}", o.0, o.1));
                f.problems.iter().take(8).for_each(|p| println!("      line {}: {}", p.line, p.what));
            }
        }
    }
}
