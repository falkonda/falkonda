use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_returns::{Back, Step, bears};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::path::Path;

/// `ecad returns BOARD [NET...] [--all]`
pub fn run(path: &str, words: &[&str]) -> crate::Outcome {
    let board = Board::open(Path::new(path))?;
    let rules = Rules::load(&board, &Places::new(&board));
    let advisor = Advisor::new(&board, &rules);
    let name = |n: NetId| board.nets[n.0 as usize].trim_start_matches('/');
    let (options, nets): (Vec<&str>, Vec<&str>) = words.iter().partition(|w| w.starts_with("--"));
    if let Some(o) = options.iter().find(|o| **o != "--all") {
        return Err(format!("unknown option {o}").into());
    }
    if let Some(net) = nets.iter().find(|t| !board.nets.iter().any(|n| n.contains(**t))) {
        return Err(format!("no net is called {net}").into());
    }
    let shows_all = !options.is_empty() || !nets.is_empty();
    let is_wanted = |n: NetId| {
        // A whole name is only that net, such as D1 and not also D10.
        let is_one = |t: &str| {
            let has_own = board.nets.iter().any(|o| o == t || o.trim_start_matches('/') == t);
            if has_own { name(n) == t.trim_start_matches('/') } else { name(n).contains(t) }
        };
        if nets.is_empty() { advisor.intent.net(n).bus.is_fast() } else { nets.iter().any(|t| is_one(t)) }
    };
    let has_tracks = |n: NetId| board.tracks.iter().any(|t| t.net == n);
    let mut done: Vec<NetId> = Vec::new();
    // Each signal once, with how much harm its way back does.
    let mut signals: Vec<(NetId, f64)> = Vec::new();
    for net in (0..board.nets.len() as u32).map(NetId).filter(|&n| is_wanted(n) && has_tracks(n)) {
        if !done.contains(&net) {
            done.extend(ecad_returns::nets_of(&advisor, net));
            signals.push((net, ecad_returns::harm(&advisor, net)));
        }
    }
    let flaws = signals.iter().filter(|s| s.1 >= 1.0).count();
    let kind = if nets.is_empty() { "fast signals" } else { "signals" };
    println!("{flaws} of {} {kind} have a way back that does harm", signals.len());
    if !board.zones.iter().any(|z| !z.fills.is_empty()) {
        println!("No area of ground or supply is filled on this board. `ecad fill` does it");
    }
    // What does no harm takes a second each to work out, and nobody asked for it.
    let mut found: Vec<(NetId, Back)> = Vec::new();
    for &(net, _) in signals.iter().filter(|s| shows_all || s.1 >= 1.0) {
        match if nets.is_empty() { Back::of(&advisor, &board, net) } else { Back::finely(&advisor, &board, net) } {
            Ok(back) => found.push((net, back)),
            Err(fault) => {
                println!();
                println!("{}: {fault}", name(net));
                for t in advisor.troubles(net).iter().filter(|t| t.is_flaw()) {
                    println!("  {}. {}", t.title.english(), t.says.english());
                }
            }
        }
    }
    found.sort_by(|a, b| worth(&b.1).total_cmp(&worth(&a.1)));
    let part = |p: u32| board.footprints[p as usize].reference();
    for (net, back) in &found {
        let [from, to] = back.ways[0].ends.map(|e| part(e.part));
        let (words, q) = (back.words(), &back.quick);
        println!();
        println!("{} from {from} to {to}, {:.0} mm: {}", name(*net), back.ways[0].length(), words.head.english());
        println!("  {}", words.why.english());
        if let Some(help) = &words.help {
            println!("  {}", help.english());
        }
        for t in &back.troubles {
            let at = format!("{:.2}, {:.2} mm", f64::from(t.at.x) * 1e-6, f64::from(t.at.y) * 1e-6);
            let far = t.aside.map_or("no way across".to_owned(), |a| format!("{a:.1} mm aside"));
            println!("  at {at}: {}, {far}. {}", t.title.english(), bears(t).english());
        }
        if back.ways.len() == 2 {
            println!("  {:.0} % on the other line of the pair, the rest in the ground", q.near * 100.0);
            continue;
        }
        println!("  {:.0} % within {:.1} mm of the track, half of it up to {:.1} mm aside", q.near * 100.0, back.reach, q.aside);
        println!("  a loop of {:.1} mm² and {:.1} nH; over whole copper it had {:.1} mm² and {:.1} nH", q.area, q.coil, back.least, back.least_coil);
        let caps = q.jumps.iter().filter(|j| j.amps.abs() > 0.2);
        let caps: Vec<String> =
            caps.filter_map(|j| Some(format!("{:.0} % through {}", j.amps.abs() * 100.0, part(j.part?)))).collect();
        if !caps.is_empty() {
            println!("  {}", caps.join(", "));
        }
        let holes = back.ways[0].steps.iter().filter(|s| matches!(s, Step::Hole { .. })).count();
        if holes > 0 {
            println!("  the signal changes the layer {holes} time{}", if holes == 1 { "" } else { "s" });
        }
    }
    if !shows_all && flaws < signals.len() {
        println!();
        println!("--all shows the others too, or give the name of a net");
    }
    Ok(std::process::ExitCode::SUCCESS)
}

/// The worse, the larger: what does harm first, then the largest loop against its length.
fn worth(back: &Back) -> f64 {
    let harm = back.troubles.first().filter(|t| t.is_flaw()).map_or(0.0, |t| 1e6 * t.part / t.bearable);
    let is_pair = back.ways.len() == 2;
    harm + if is_pair { 0.0 } else { back.quick.area / back.least.max(1e-6) }
}
