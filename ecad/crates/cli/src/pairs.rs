use crate::track::save;
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_pairs::{Along, Glass, HARM, How, Known, Mended, RULED, Weave, Woven, mend, pairs, weave};
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_signal::material::{Cloth, FOILS, Foil, Laminate};
use ecad_stackup::{Material, turn, turned, with_material};
use std::path::Path;
use std::process::ExitCode;

#[derive(Default)]
struct Words<'a> {
    nets: Vec<&'a str>,
    out: Option<&'a str>,
    speed: Option<f64>,
    glass: Option<&'static Cloth>,
    all: bool,
    mend: bool,
    free: bool,
    zigzag: bool,
    turn: Option<f64>,
    material: Material,
}

fn names<'a>(all: impl Iterator<Item = &'a str>) -> String {
    all.collect::<Vec<_>>().join(", ")
}

fn read<'a>(all: &[&'a str]) -> Result<Words<'a>, String> {
    let mut out = Words::default();
    let mut words = all.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "-o" => out.out = Some(value()?),
            "--all" => out.all = true,
            "--mend" => out.mend = true,
            "--free" => (out.mend, out.free) = (true, true),
            "--zigzag" => out.zigzag = true,
            "--turn" => {
                let angle = value()?.parse::<f64>().ok().filter(|a| (0.0..45.0).contains(a));
                out.turn = Some(angle.ok_or("--turn needs an angle in degrees, 10 is usual and 0 takes it back")?);
            }
            "--speed" => {
                let speed = value()?.parse::<f64>().ok().filter(|v| *v > 0.0);
                out.speed = Some(speed.ok_or("--speed needs a number, in Gbit/s")? * 1e9);
            }
            "--glass" => {
                let name = value()?;
                let known = || names(Cloth::all().iter().map(|c| c.name));
                out.glass = Some(Cloth::named(name).ok_or_else(|| format!("no glass is called {name}. Known are {}", known()))?);
            }
            "--material" => {
                let name = value()?;
                let known = || names(Laminate::all().iter().map(|l| l.name));
                out.material.laminate = Some(Laminate::named(name).ok_or_else(|| format!("no material is known as {name}. Known are {}", known()))?);
                out.material.cloth = Cloth::named(name);
            }
            "--foil" => {
                let name = value()?;
                let known = || names(FOILS.iter().map(|f| f.name));
                out.material.foil = Some(Foil::named(name).ok_or_else(|| format!("no copper foil is called {name}. Known are {}", known()))?);
            }
            w if w.starts_with("--") => return Err(format!("unknown option {w}")),
            net => out.nets.push(net),
        }
    }
    Ok(out)
}

fn advisor(board: &Board) -> Advisor {
    Advisor::new(board, &Rules::load(board, &Places::new(board)))
}

/// `ecad pairs BOARD [NET...] [options]`
pub fn run(path: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    let mut words = read(words)?;
    let mut has_changed = false;
    if words.material.laminate.is_some() || words.material.foil.is_some() {
        words.material.cloth = words.glass.take().or(words.material.cloth);
        let (stack, thickness) = with_material(&board, &words.material).ok_or("no usual stack is known for so many layers, so say first how the board is built")?;
        board.edit("Material", |e| e.set_stackup(&stack, thickness))?;
        has_changed = true;
        println!("The board is made of that now. Tracks of fast signals may need another width: `ecad signals` says it\n");
    }
    if let Some(angle) = words.turn {
        board.edit("Turn against the glass", |e| turn(e, angle))?;
        has_changed = true;
        println!("{}\n", match angle {
            0.0 => "The board lies along the glass again".to_owned(),
            a => format!("A remark on Cmts.User and in the drawing asks the factory to turn the board by {a} degrees. Say it in the order too: some want more money for it"),
        });
    }
    let first = advisor(&board);
    let every = pairs(&first, &board);
    let name = |b: &Board, n: NetId| b.nets[n.0 as usize].trim_start_matches('/').to_owned();
    if let Some(net) = words.nets.iter().find(|t| !board.nets.iter().any(|n| n.contains(**t))) {
        return Err(format!("no net is called {net}").into());
    }
    let is_wanted = |n: &NetId| {
        let own = ecad_pairs::nets_of(&first, *n).into_iter().flatten().flatten();
        own.into_iter().any(|n| words.nets.iter().any(|t| board.nets[n.0 as usize].contains(t)))
    };
    let nets: Vec<NetId> = every.into_iter().filter(|n| words.nets.is_empty() || is_wanted(n)).collect();
    if nets.is_empty() {
        println!("{}", if words.nets.is_empty() { "No pair on this board has tracks" } else { "That is no pair with tracks" });
        return if has_changed { save(&mut board, words.out.unwrap_or(path)) } else { Ok(ExitCode::SUCCESS) };
    }
    crate::widths::about_stack(&first.lines.stack);
    if words.mend {
        let done = mend(&mut board, &nets, How { speed: words.speed, is_free: words.free }, "Mend pairs", has_changed, |_| {})?;
        for (net, m) in nets.iter().zip(&done) {
            tell_mended(&name(&board, *net), m.as_ref());
        }
        if done.iter().flatten().any(|m| m.but == Some(RULED)) {
            println!("--free does it against that rule");
        }
        has_changed |= done.iter().flatten().any(Mended::has_changed);
        println!();
    }
    if words.zigzag {
        for &net in &nets {
            let done = weave(&mut board, net, words.glass, "Zigzag", has_changed)?;
            has_changed |= done.as_ref().is_some_and(|w| w.but.is_none());
            tell_woven(&name(&board, net), done.as_ref());
        }
        println!();
    }
    let now = if has_changed { advisor(&board) } else { first };
    let found: Vec<(NetId, Option<Along>)> = nets.iter().map(|&n| (n, Along::of(&now, &board, n, words.speed))).collect();
    let known: Vec<Along> = found.iter().filter_map(|f| f.1.clone()).collect();
    let glass = Glass::new(&now, words.glass, &known);
    let angle = turned(&board).map_or(0.0, |t| t.0);
    let mut told: Vec<(NetId, Along, Weave)> = found.iter().filter_map(|(n, a)| a.clone().map(|a| (*n, a))).map(|(n, a)| {
        let w = glass.weave(&a, angle);
        (n, a, w)
    }).collect();
    told.sort_by(|a, b| b.1.worry(&b.2).total_cmp(&a.1.worry(&a.2)));
    let bad = told.iter().filter(|(_, a, _)| !a.is_good()).count();
    let woven = told.iter().filter(|(_, a, w)| !w.is_good(a.needs.bit)).count();
    println!("Pairs with a line that is behind for too long: {bad} of {}. Pairs that the glass can harm: {woven}", told.len());
    if bad > 0 {
        println!("{HARM}");
    }
    println!("Glass: {}{}", glass_words(&glass, &told), if angle > 0.0 { format!(". The factory turns the board by {angle} degrees") } else { String::new() });
    let shows_all = words.all || !words.nets.is_empty();
    for (net, a, w) in told.iter().filter(|(_, a, w)| shows_all || !a.is_good() || !w.is_good(a.needs.bit)) {
        tell(&board, &name(&board, *net), a, w, if words.nets.is_empty() { FEW } else { usize::MAX });
    }
    for (net, _) in found.iter().filter(|f| f.1.is_none()) {
        println!("\n{}: its lines don't lead from one part to the same other one yet", name(&board, *net));
    }
    if !shows_all && bad.max(woven) < told.len() {
        println!("\n--all shows the others too, or give the name of a net");
    }
    if has_changed { save(&mut board, words.out.unwrap_or(path)) } else { Ok(ExitCode::SUCCESS) }
}

fn glass_words(glass: &Glass, told: &[(NetId, Along, Weave)]) -> String {
    let mut all: Vec<&str> = told.iter().flat_map(|t| &t.1.marks).flat_map(|m| glass.cloths(m.place.layer)).map(|c| c.name).collect();
    all.sort_unstable();
    all.dedup();
    let from = match glass.known {
        Known::Board => "as the board says",
        Known::Told => "as you say",
        Known::Guess => "a guess from the height of the sheets, as the board doesn't say it. --glass 1080 tells it",
    };
    format!("{} ({from})", all.join(" and "))
}

/// Places on the way of a pair that are told if nobody asked for this pair by its name.
const FEW: usize = 6;

fn tell(board: &Board, name: &str, a: &Along, w: &Weave, few: usize) {
    let part = |p: u32| board.footprints[p as usize].reference();
    let [from, to] = a.ends[0].map(|e| part(e.part));
    println!("\n{name} from {from} to {to}, {:.1} mm: {}", a.length[0], a.head().english());
    println!("  {}", a.why().english());
    let mut order: Vec<usize> = (0..a.jumps.len()).collect();
    order.sort_by(|&i, &k| a.jumps[k].lag.abs().total_cmp(&a.jumps[i].lag.abs()));
    let more = order.split_off(few.min(order.len())).len();
    order.sort_unstable();
    for j in order.into_iter().map(|i| &a.jumps[i]) {
        let at = format!("{:.2}, {:.2} mm", f64::from(j.at.x) * 1e-6, f64::from(j.at.y) * 1e-6);
        println!("  at {:5.1} mm the {:5} line loses {:.2} ps {} ({at}, {})", j.way, if j.lag > 0.0 { "minus" } else { "plus" }, j.lag.abs(), j.cause.words().english(), j.layer.name());
    }
    if more > 0 {
        println!("  and smaller ones: {more}. The name of the net shows all of them");
    }
    println!("  {}", w.words(a.needs.bit, |l| l.name().to_string()).english());
}

fn tell_mended(name: &str, m: Option<&Mended>) {
    let Some(m) = m else { return println!("{name}: not connected all the way yet") };
    if !m.has_changed() {
        return match m.but {
            Some(but) => println!("{name}: left as it was, as {but}"),
            None => println!("{name}: is good already"),
        };
    }
    let off = if m.taken_off > 0 { format!(", old teeth taken off: {}", m.taken_off) } else { String::new() };
    let teeth = if m.put.len() == 1 { "1 place".to_owned() } else { format!("{} places", m.put.len()) };
    let [now, before] = [&m.after, &m.before].map(|a| (a.worst().0.abs(), a.late().iter().fold(0.0, |s, l| s + l[1] - l[0]), a.end.abs()));
    println!(
        "{name}: teeth at {teeth}{off}. Too far behind for {:.0} mm instead of {:.0}. At most {:.1} ps instead of {:.1}, {:.1} instead of {:.1} at the end",
        now.1, before.1, now.0, before.0, now.2, before.2
    );
    for p in &m.put {
        println!("  {:.3} mm more on the {} line, {}", p.add, ["plus", "minus"][p.line], p.cause.words().english());
    }
    if let Some(but) = m.but {
        println!("  Not all of it: {but}");
    }
}

fn tell_woven(name: &str, w: Option<&Woven>) {
    match w {
        None => println!("{name}: not connected all the way yet"),
        Some(Woven { but: Some(but), .. }) => println!("{name}: left as it was, as {but}"),
        Some(w) => println!(
            "{name}: {:.1} mm go in a zigzag. The glass adds up to {:.1} ps instead of {:.1}, and both lines are {:.2} mm longer",
            w.length, w.after.usual, w.before.usual, w.longer
        ),
    }
}
