//! `against FILE MODEL [LISTENER]`: a pin of an IBIS file sends over some lines to another one, here and in ngspice.
//! Says how far the two are apart at the receiver, as a part of the swing.

use ecad_ibis::{Buffer, Corner, Meeting, Play, Seat, Side, open};
use ecad_wave::{Branch, GROUND, Network};
use std::fmt::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

/// Ohms and seconds of each line, one after the other, what hangs between them, and whether a branch leaves there.
struct Way {
    name: &'static str,
    lines: &'static [(f64, f64)],
    series: f64,
    /// Farads at each joint.
    joint: f64,
}

const WAYS: [Way; 3] = [
    Way { name: "one line", lines: &[(50.0, 0.8e-9)], series: 0.0, joint: 0.0 },
    Way { name: "a resistor and two kinds of line", lines: &[(40.0, 0.3e-9), (65.0, 0.6e-9)], series: 22.0, joint: 0.4e-12 },
    Way { name: "a short line", lines: &[(70.0, 0.12e-9)], series: 0.0, joint: 0.0 },
];

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let opened = open(Path::new(&names[0])).expect("a file");
    let f = &opened.files[0];
    let model = |n: &str| f.model(n).unwrap_or_else(|| panic!("no model {n}"));
    let sender = Buffer::new(f, model(&names[1]), Corner::Typical, Side::Sends).unwrap();
    let receiver = Buffer::new(f, model(names.get(2).unwrap_or(&names[1])), Corner::Typical, Side::Hears).unwrap();
    let c = &f.components[0];
    let pin = c.pins.iter().find(|p| f.choices(p).iter().any(|m| m.0.name == names[1])).unwrap_or(&c.pins[0]);
    let way = f.way(c, pin, Corner::Typical);
    println!("{}: {} of {:.0}/{:.0} ohms, {:.2} pF, case {:.2} nH {:.2} pF, edge {:.0} ps", f.name, names[1],
        sender.ohms(true), sender.ohms(false), sender.farads * 1e12, way.henries * 1e9, way.farads * 1e12, sender.lasts() * 1e12);
    for w in &WAYS {
        let mut net = Network::default();
        let mut text = String::from("a line\n");
        let (die, pad) = (net.point(), net.point());
        let case = Branch { ohms: way.ohms.max(1e-3), henries: way.henries.max(1e-12), ..Branch::default() };
        net.branch(case, die, pad);
        net.branch(Branch::capacitor(way.farads.max(1e-15)), pad, GROUND);
        let _ = writeln!(text, "Rs1 n{die} s1 {:e}\nLs1 s1 n{pad} {:e}\nCs1 n{pad} 0 {:e}", case.ohms, case.henries, way.farads.max(1e-15));
        let mut at = pad;
        for (i, &(ohms, seconds)) in w.lines.iter().enumerate() {
            if i == 0 && w.series > 0.0 {
                let next = net.point();
                net.branch(Branch::resistor(w.series), at, next);
                let _ = writeln!(text, "Rser n{at} n{next} {}", w.series);
                at = next;
            }
            let next = net.point();
            net.ideal(ohms, seconds, at, next);
            net.branch(Branch::capacitor(w.joint.max(1e-15)), next, GROUND);
            let _ = writeln!(text, "T{i} n{at} 0 n{next} 0 Z0={ohms} TD={seconds:e}\nCj{i} n{next} 0 {:e}", w.joint.max(1e-15));
            at = next;
        }
        let end = net.point();
        net.branch(case, at, end);
        net.branch(Branch::capacitor(way.farads.max(1e-15)), at, GROUND);
        let _ = writeln!(text, "Rs2 n{at} s2 {:e}\nLs2 s2 n{end} {:e}\nCs2 n{at} 0 {:e}", case.ohms, case.henries, way.farads.max(1e-15));
        let long = 60e-9f64;
        // Up, down after a while, and up again before all is calm.
        let changes = [(2e-9, true), (2e-9 + 6.0 * sender.lasts().max(1e-9), false), (2e-9 + 7.5 * sender.lasts().max(1e-9), true)];
        text += &sender.spice("tx", &format!("n{die}"), false, &changes, long);
        text += &receiver.spice("rx", &format!("n{end}"), false, &[], long);
        let every = long / 16384.0;
        let clock = Instant::now();
        let seats = [Seat { at: die, farads: sender.farads, is_in: false }, Seat { at: end, farads: receiver.farads, is_in: false }];
        let highest = (6.0 / (sender.lasts() / 4.0)).min(0.45 / every).max(20e9);
        let meeting = Meeting::new(&net, &seats, every, 16384, highest).unwrap();
        let plays = [Play { buffer: &sender, starts_high: false, changes: changes.to_vec() }, Play::quiet(&receiver)];
        let own = meeting.play(&plays).unwrap();
        let took = clock.elapsed();
        let folder = std::env::temp_dir().join("ecad-ibis-against");
        std::fs::create_dir_all(&folder).unwrap();
        let _ = write!(text, ".options reltol=1e-4\n.tran {:e} {long:e} 0 {:e}\n.control\nrun\nset wr_singlescale\nwrdata out.txt v(n{die}) v(n{end})\nquit\n.endc\n.end\n", every, 2.0 * every);
        std::fs::write(folder.join("net.cir"), &text).unwrap();
        let _ = std::fs::remove_file(folder.join("out.txt"));
        let said = Command::new("timeout").args(["20", "ngspice", "-b", "net.cir"]).current_dir(&folder).output().expect("ngspice");
        let Ok(out) = std::fs::read_to_string(folder.join("out.txt")) else {
            println!("  {}: ngspice finds no end: {}", w.name, String::from_utf8_lossy(&said.stderr).lines().last().unwrap_or("it took too long"));
            continue;
        };
        let rows: Vec<Vec<f64>> =
            out.lines().filter_map(|l| l.split_whitespace().map(|w| w.parse().ok()).collect()).filter(|r: &Vec<f64>| r.len() == 3).collect();
        for (k, place) in ["at the sender", "at the receiver"].into_iter().enumerate() {
            let theirs = |t: f64| {
                let i = rows.partition_point(|r| r[0] <= t).clamp(1, rows.len() - 1);
                let (a, b) = (&rows[i - 1], &rows[i]);
                a[k + 1] + (b[k + 1] - a[k + 1]) * (t - a[0]) / (b[0] - a[0])
            };
            let swing = own[k].iter().fold([f64::MAX, f64::MIN], |s, v| [s[0].min(*v), s[1].max(*v)]);
            let far: Vec<f64> = own[k].iter().enumerate().map(|(i, v)| (v - theirs(i as f64 * every)).abs() / (swing[1] - swing[0])).collect();
            let most = far.iter().copied().fold(0.0, f64::max);
            let mean = (far.iter().map(|v| v * v).sum::<f64>() / far.len() as f64).sqrt();
            let when = far.iter().position(|v| *v == most).unwrap_or(0) as f64 * every;
            println!("  {}, {place}: {:.2} % at most (at {:.2} ns), {:.3} % in the mean of {:.2} V; {took:.1?}", w.name, 100.0 * most, when * 1e9, 100.0 * mean, swing[1] - swing[0]);
        }
    }
}
