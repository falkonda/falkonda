//! Runs netlists here and in ngspice, and lists where the results differ.
//!
//! `cargo run --release -p ecad-sim --example against_ngspice -- FILE...`
//!
//! `NGSPICE` names the program, `BEHAVIOUR` the dialect (`ltpsa` as in KiCad, or empty).
//! With `LIST=1` all quantities are listed, not only the worst.
//!
//! `-- --makers FOLDER [WORD]` does it with the circuits of `makers.txt` around models of chip makers, which
//! lie in the folder, and sums up how many run and how far they are from ngspice.

use ecad_sim::{Error, Failure, Probe, Results, Samples, Simulation};
use ecad_spice::{Analysis, Dialect, Netlist};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long each side may take for one file.
const PATIENCE: Duration = Duration::from_secs(90);

/// One table of a raw file. Complex numbers have two values.
struct Plot {
    name: String,
    variables: Vec<String>,
    /// For each variable, its values.
    values: Vec<Vec<[f64; 2]>>,
}

fn plots(bytes: &[u8]) -> Vec<Plot> {
    let mut plots = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (mut name, mut complex, mut count, mut points) = (String::new(), false, 0, 0);
        let mut variables = Vec::new();
        let mut in_variables = false;
        loop {
            let Some(end) = bytes[at..].iter().position(|&b| b == b'\n') else { return plots };
            let line = String::from_utf8_lossy(&bytes[at..at + end]).to_string();
            at += end + 1;
            if line == "Binary:" {
                break;
            }
            if in_variables && line.starts_with('\t') {
                variables.push(line.split('\t').nth(2).unwrap_or("").to_ascii_lowercase());
                continue;
            }
            let (key, value) = line.split_once(':').unwrap_or((&line, ""));
            match key {
                "Plotname" => name = value.trim().to_string(),
                "Flags" => complex = value.contains("complex"),
                "No. Variables" => count = value.trim().parse().unwrap_or(0),
                "No. Points" => points = value.trim().parse().unwrap_or(0),
                "Variables" => in_variables = true,
                _ => {}
            }
        }
        let mut values = vec![Vec::with_capacity(points); count];
        let mut number = || {
            let bytes = bytes.get(at..at + 8).map_or([0; 8], |b| b.try_into().unwrap());
            at += 8;
            f64::from_le_bytes(bytes)
        };
        for _ in 0..points {
            for list in &mut values {
                let real = number();
                list.push([real, if complex { number() } else { 0.0 }]);
            }
        }
        plots.push(Plot { name, variables, values });
    }
    plots
}

fn probe(simulation: &Simulation, name: &str) -> Option<Probe> {
    if let Some(node) = name.strip_prefix("v(").and_then(|rest| rest.strip_suffix(')')) {
        return simulation.voltage(node);
    }
    if let Some(name) = name.strip_prefix("i(").and_then(|rest| rest.strip_suffix(')')) {
        let name = name.strip_suffix("#branch").unwrap_or(name);
        // Inside subcircuits, ngspice puts the letter of the element first: `v.x1.vin`.
        let inner = name.get(1..2).filter(|dot| *dot == ".").map(|_| &name[2..]);
        return simulation.current(inner.unwrap_or(name));
    }
    simulation.voltage(name)
}

fn between(axis: &[f64], values: &[[f64; 2]], at: f64) -> [f64; 2] {
    let next = axis.partition_point(|&x| x < at);
    if next == 0 {
        return values[0];
    }
    if next >= axis.len() {
        return values[axis.len() - 1];
    }
    let part = (at - axis[next - 1]) / (axis[next] - axis[next - 1]);
    let (low, high) = (values[next - 1], values[next]);
    [low[0] + part * (high[0] - low[0]), low[1] + part * (high[1] - low[1])]
}

fn compare(analysis: &Analysis, results: &Results, plot: &Plot, places: &[usize], list: bool) -> f64 {
    let axis: Vec<f64> = plot.values[0].iter().map(|v| v[0]).collect();
    let mine = &results.axis;
    let mut same_axis = mine.len() == axis.len();
    if same_axis {
        let close = |(a, b): (&f64, &f64)| (a - b).abs() <= 1e-6 * a.abs().max(b.abs());
        same_axis =
            matches!(analysis, Analysis::OperatingPoint) || mine.iter().zip(&axis).all(close);
    }
    let mut worst: Vec<(f64, f64, String)> = Vec::new();
    for (probe, &place) in places.iter().enumerate() {
        let theirs = &plot.values[place];
        let values: Vec<[f64; 2]> = match &results.samples[probe] {
            Samples::Real(list) => list.iter().map(|&v| [v, 0.0]).collect(),
            Samples::Complex(list) => list.iter().map(|v| [v.re, v.im]).collect(),
        };
        let name = &plot.variables[place];
        let is_current = name.starts_with("i(");
        let size = theirs.iter().map(|v| v[0].hypot(v[1])).fold(0.0, f64::max);
        // Differences below what the simulation settles to do not count.
        let least = if is_current { 1e-9 } else { 1e-3 };
        let least = match analysis {
            Analysis::SmallSignal { .. } => {
                if is_current {
                    1e-12
                } else {
                    1e-9
                }
            }
            _ => least,
        };
        let (mut most, mut sum) = (0f64, 0f64);
        for (i, value) in values.iter().enumerate() {
            let other = match same_axis {
                true => theirs[i],
                false => between(&axis, theirs, mine[i]),
            };
            let difference = (value[0] - other[0]).hypot(value[1] - other[1]);
            let difference = if difference.is_nan() { f64::INFINITY } else { difference };
            most = most.max(difference / size.max(least));
            sum += (difference / size.max(least)).powi(2);
        }
        let average = (sum / values.len().max(1) as f64).sqrt();
        worst.push((most, average, format!("{name} (up to {size:.4e})")));
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    if list && !same_axis && !matches!(analysis, Analysis::OperatingPoint) {
        // Where the steps part, and how much the values differed just before.
        let same = mine.iter().zip(&axis).take_while(|(a, b)| (*a - *b).abs() <= 1e-9 * b.abs());
        let count = same.count();
        println!(
            "    the same steps up to {}: {:?} here, {:?} there",
            count,
            mine.get(count),
            axis.get(count)
        );
        for at in count.saturating_sub(4)..count {
            for (probe, &place) in places.iter().enumerate() {
                if let Samples::Real(list) = &results.samples[probe] {
                    let (a, b) = (list[at], plot.values[place][at][0]);
                    println!(
                        "      {at} {:.6e} {:<12} {a:.12e} {:.1e}",
                        mine[at],
                        plot.variables[place],
                        a - b
                    );
                }
            }
        }
    }
    let points = match same_axis {
        true => format!("{} points, the same", mine.len()),
        false => format!("{} points, ngspice has {}", mine.len(), axis.len()),
    };
    let most = worst.first().map_or(0.0, |w| w.0);
    let average = worst.iter().map(|w| w.1).fold(0.0, f64::max);
    println!(
        "  {}: {points}; {} quantities, difference at most {:.2e}, on average {average:.1e}",
        plot.name,
        worst.len(),
        most
    );
    let shown = if list {
        worst.len()
    } else if most > 1e-3 {
        3
    } else {
        0
    };
    for (most, average, name) in worst.iter().take(shown) {
        println!("    {most:.2e} {average:.2e} {name}");
    }
    average
}

/// What came of a file.
#[derive(Default)]
struct Outcome {
    /// How far the results are from ngspice, the worst quantity of all analyses, on average over its points.
    /// Nothing if ngspice has none.
    away: Option<f64>,
    /// Why there are no or not all results here, and why in ngspice.
    fault: Option<String>,
    fault_there: Option<String>,
    seconds: [f64; 2],
    /// For digital parts: whether all edges are the same, and how many seconds they are apart at most.
    edges: Option<(bool, f64)>,
}

/// When a voltage goes through the middle, and whether up.
fn edges(axis: &[f64], values: &[f64]) -> Vec<(f64, bool)> {
    let most = values.iter().copied().fold(f64::MIN, f64::max);
    let least = values.iter().copied().fold(f64::MAX, f64::min);
    let middle = (most + least) / 2.0;
    if most - least < 0.5 {
        return Vec::new();
    }
    let crossing = |at: usize| {
        let (a, b) = (values[at - 1], values[at]);
        let part = (middle - a) / (b - a);
        ((a > middle) != (b > middle))
            .then(|| (axis[at - 1] + part * (axis[at] - axis[at - 1]), b > a))
    };
    (1..values.len()).filter_map(crossing).collect()
}

/// Compares only when what goes up and down: the interfaces of ngspice have levels of their own.
fn compare_edges(results: &Results, plot: &Plot, places: &[usize]) -> (bool, f64) {
    let axis: Vec<f64> = plot.values[0].iter().map(|v| v[0]).collect();
    let (mut are_same, mut apart) = (true, 0f64);
    for (probe, &place) in places.iter().enumerate() {
        let name = &plot.variables[place];
        let theirs: Vec<f64> = plot.values[place].iter().map(|v| v[0]).collect();
        let Samples::Real(mine) = &results.samples[probe] else { continue };
        let (mine, theirs) = (edges(&results.axis, mine), edges(&axis, &theirs));
        let is_same = mine.len() == theirs.len() && mine.iter().zip(&theirs).all(|(a, b)| a.1 == b.1);
        let most = mine.iter().zip(&theirs).map(|(a, b)| (a.0 - b.0).abs()).fold(0.0, f64::max);
        println!("    {name}: {} edges here, {} there, up to {:.2} ns apart", mine.len(), theirs.len(), 1e9 * most);
        are_same &= is_same;
        if is_same {
            apart = apart.max(most);
        }
    }
    (are_same, apart)
}

/// Libraries of PSpice have the delays behind the parts, where ngspice doesn't look for them: they have to be
/// inside.
fn delays_inside(library: &str) -> String {
    let mut models = std::collections::HashMap::<String, String>::new();
    let mut statements: Vec<String> = Vec::new();
    for line in library.lines().map(|line| line.trim_end().trim_matches('\u{1a}')) {
        match (line.strip_prefix('+'), statements.last_mut()) {
            (Some(_), Some(last)) => *last += &format!("\n{line}"),
            _ => statements.push(line.to_owned()),
        }
    }
    for statement in &statements {
        let words: Vec<String> =
            statement.split_whitespace().take(3).map(str::to_ascii_lowercase).collect();
        if let [command, name, kind] = &words[..]
            && command == ".model"
            && ["ugate", "utgate", "ueff", "ugff", "udly"].iter().any(|k| kind.starts_with(k))
        {
            models.insert(name.clone(), statement.clone());
        }
    }
    let mut text = String::new();
    let mut used: Vec<&String> = Vec::new();
    for statement in &statements {
        if statement.to_ascii_lowercase().starts_with(".ends") {
            for model in used.drain(..) {
                text += &format!("{model}\n");
            }
        } else if statement.starts_with(['u', 'U']) {
            for word in statement.split_whitespace() {
                if let Some(model) = models.get(&word.to_ascii_lowercase())
                    && !used.contains(&model)
                {
                    used.push(model);
                }
            }
        }
        text += &format!("{statement}\n");
    }
    text
}

/// Goes around two things ngspice stumbles over: `int` in a parameter, and a first line without the star
/// of a comment.
fn for_ngspice(library: &str) -> String {
    let lower = library.to_ascii_lowercase();
    let lines = lower.replace("(int(", "(floor(").replace("-int(", "-floor(").replace("+int(", "+floor(");
    let lines = lines.lines().map(|line| match line.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("* {line}\n"),
        false => format!("{line}\n"),
    });
    lines.collect()
}

/// `there` is the file for ngspice if it needs another one.
fn run(file: &str, home: Option<&Path>, there: Option<&Path>, is_logic: bool) -> Result<Outcome, String> {
    let mut outcome = Outcome::default();
    let behaviour = std::env::var("BEHAVIOUR").unwrap_or("ltpsa".to_string());
    let list = std::env::var_os("LIST").is_some();
    let raw = std::env::temp_dir().join({
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        format!("against-{}-{}.raw", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))
    });
    let folder = Path::new(file).parent().filter(|p| !p.as_os_str().is_empty());
    let name = there.unwrap_or(Path::new(file)).file_name().unwrap();
    let mut command = Command::new(std::env::var("NGSPICE").unwrap_or("ngspice".to_string()));
    if !behaviour.is_empty() {
        command.arg("-D").arg(format!("ngbehavior={behaviour}"));
    }
    command.arg("-b").arg("-r").arg(&raw).arg(name).current_dir(folder.unwrap_or(Path::new(".")));
    if let Some(home) = home {
        command.env("HOME", home);
    }
    let began = Instant::now();
    let errors = raw.with_extension("txt");
    let to = std::fs::File::create(&errors).map_err(|e| e.to_string())?;
    command.stdin(Stdio::null()).stdout(to.try_clone().map_err(|e| e.to_string())?).stderr(to);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if began.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            outcome.fault_there = Some("takes too long".to_string());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let time = began.elapsed().as_secs_f64();
    let plots = plots(&std::fs::read(&raw).unwrap_or_default());
    let _ = std::fs::remove_file(&raw);
    if plots.is_empty() {
        let text = String::from_utf8_lossy(&std::fs::read(&errors).unwrap_or_default()).to_string();
        let lines: Vec<&str> =
            text.lines().filter(|l| l.to_ascii_lowercase().contains("error")).take(3).collect();
        println!("  ngspice gives nothing: {}", lines.join(" | "));
        outcome.fault_there.get_or_insert_with(|| lines.join(" | "));
    }
    let _ = std::fs::remove_file(&errors);

    let dialect = if behaviour.is_empty() { Dialect::NGSPICE } else { Dialect::LTSPICE_PSPICE };
    let began = Instant::now();
    let opened = Netlist::open(Path::new(file), dialect).map_err(|e| e.to_string());
    let failed = |mut outcome: Outcome, error: String| {
        println!("  {error}");
        outcome.fault = Some(error);
        Ok(outcome)
    };
    let netlist = match opened {
        Ok(netlist) => netlist,
        Err(error) => return failed(outcome, error),
    };
    let simulation = match Simulation::new(&netlist) {
        Ok(simulation) => simulation,
        Err(error) => return failed(outcome, error.to_string()),
    };
    let mut plots = plots.iter().filter(|plot| {
        // `.tran` and `.ac` also give their state at rest when `.op` is there.
        plot.values.first().is_some_and(|first| !first.is_empty())
    });
    let mut left: Vec<&Plot> = plots.by_ref().collect();
    for analysis in netlist.analyses().map_err(|e| e.to_string())? {
        let word = match &analysis {
            Analysis::OperatingPoint => "Operating",
            Analysis::Transient { .. } => "Transient",
            Analysis::SmallSignal { .. } => "AC",
            Analysis::Sweep(_) => "DC",
        };
        // Of several analyses of a kind, ngspice runs the last one first.
        let plot = left.iter().rposition(|plot| plot.name.starts_with(word));
        let plot = plot.map(|at| left.remove(at));
        let mut probes = Vec::new();
        let mut places = Vec::new();
        if let Some(plot) = plot {
            for (place, name) in plot.variables.iter().enumerate() {
                let is_axis = place == 0 && word != "Operating";
                if is_axis {
                    continue;
                }
                match probe(&simulation, name) {
                    Some(probe) => {
                        probes.push(probe);
                        places.push(place);
                    }
                    None if list => println!("    not here: {name}"),
                    None => {}
                }
            }
        }
        let results = match simulation.run(&analysis, &probes, &mut |_| began.elapsed() < PATIENCE) {
            Ok(results) => results,
            Err(Error::Partly(failure, results)) => {
                println!("  {word}: ended early: {failure}");
                outcome.fault = Some(format!("{word}: {failure}"));
                if matches!(failure, Failure::NoSolution(_)) && results.axis.is_empty() {
                    continue;
                }
                *results
            }
            Err(error) => {
                println!("  {word}: {error}");
                outcome.fault = Some(format!("{word}: {error}"));
                continue;
            }
        };
        match plot {
            Some(plot) if is_logic => {
                outcome.edges = Some(compare_edges(&results, plot, &places));
            }
            Some(plot) => {
                let away = compare(&analysis, &results, plot, &places, list);
                outcome.away = Some(outcome.away.map_or(away, |other: f64| other.max(away)));
            }
            None => {
                println!("  {word}: ngspice has no results, here {}", results.axis.len());
                outcome.fault_there.get_or_insert_with(|| format!("nothing for {word}"));
            }
        }
        if list {
            println!("    solved {} times", results.rounds);
        }
    }
    println!("  {:.2} s here, {time:.2} s in ngspice", began.elapsed().as_secs_f64());
    outcome.seconds = [began.elapsed().as_secs_f64(), time];
    Ok(outcome)
}

/// Runs the circuits of `makers.txt` whose line has a word in it.
fn makers(folder: &Path, word: &str) {
    let text = include_str!("makers.txt");
    let mut templates = std::collections::HashMap::<&str, String>::new();
    let mut circuits: Vec<(Vec<&str>, String)> = Vec::new();
    let mut template = None;
    for line in text.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if let Some(name) = line.strip_prefix(':') {
            template = Some(name);
        } else if let Some(head) = line.strip_prefix('=') {
            template = None;
            circuits.push((head.split('|').map(str::trim).collect(), String::new()));
        } else {
            let into = match template {
                Some(name) => templates.entry(name).or_default(),
                None => &mut circuits.last_mut().unwrap().1,
            };
            *into += line;
            into.push('\n');
        }
    }
    // Where ngspice finds no state at rest it runs over time for a while. The usual while is too short.
    let home = std::env::temp_dir().join(format!("ngspice-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".spiceinit"), "optran 1 1 1 1u 10m 0\n").unwrap();
    circuits.retain(|(head, _)| head[..3].concat().contains(word));
    let one = |(head, body): &(Vec<&'static str>, String), at: usize| {
        let [kind, maker, name, template] = head[..] else { panic!("a line is wrong: {head:?}") };
        println!("{kind}, {maker}, {name}");
        let file = match template {
            "file" => folder.join(body.trim()),
            _ => {
                let common = templates.get(template).map_or("", String::as_str);
                let file = folder.join(format!("circuit-{}-{at}.cir", std::process::id()));
                // Sources first: in that order ngspice finds the state at rest directly more often.
                std::fs::write(&file, format!("{name}\n{common}{body}.end\n")).unwrap();
                file
            }
        };
        let is_strange = body.lines().filter_map(|line| line.strip_prefix(".include ")).any(|name| {
            let library = std::fs::read(folder.join(name)).unwrap_or_default();
            let library = String::from_utf8_lossy(&library).to_ascii_lowercase();
            library.contains("-int(") || library.starts_with(|c: char| c.is_ascii_digit())
        });
        let there = (template == "logic" || is_strange).then(|| {
            let there = folder.join(format!("there-{}-{at}.cir", std::process::id()));
            let text = std::fs::read_to_string(&file).unwrap();
            let mut whole = String::new();
            for line in text.lines() {
                match line.strip_prefix(".include ") {
                    Some(name) => {
                        let bytes = std::fs::read(folder.join(name)).unwrap_or_default();
                        let library = ecad_spice::decode(bytes);
                        whole += &match is_strange {
                            true => for_ngspice(&library),
                            false => delays_inside(&library),
                        };
                        whole += "\n";
                    }
                    None => whole += &format!("{line}\n"),
                }
            }
            std::fs::write(&there, whole.replace("\n.end\n", "\n.param vcc=5\n.end\n")).unwrap();
            there
        });
        let outcome = run(&file.to_string_lossy(), Some(&home), there.as_deref(), template == "logic").unwrap_or_else(|error| {
            println!("  {error}");
            Outcome { fault: Some(error), ..Outcome::default() }
        });
        if let Some(there) = &there
            && std::env::var_os("KEEP").is_none()
        {
            let _ = std::fs::remove_file(there);
        }
        if template != "file" {
            let _ = std::fs::remove_file(&file);
        }
        (at, kind, maker, name, outcome)
    };
    // Several at once, unless one wants to read about a single one.
    let next = AtomicUsize::new(0);
    let many = std::thread::available_parallelism().map_or(1, |n| n.get()).min(circuits.len());
    let work = || {
        let mut rows = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(circuit) = circuits.get(at) else { return rows };
            rows.push(one(circuit, at));
        }
    };
    let mut rows = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..many).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect::<Vec<_>>()
    });
    rows.sort_by_key(|row| row.0);
    let _ = std::fs::remove_dir_all(&home);
    println!("\n| Kind | Maker | Model | Here | ngspice | Difference | Seconds here, there |");
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for (_, kind, maker, name, o) in &rows {
        let says = |fault: &Option<String>| fault.clone().unwrap_or("runs".to_string());
        let away = match (o.away, o.edges) {
            (Some(away), _) => format!("{:.3} %", 100.0 * away),
            (_, Some((true, apart))) => format!("same edges, {:.1} ns apart", 1e9 * apart),
            (_, Some((false, _))) => "other edges".to_string(),
            _ => String::new(),
        };
        let [here, there] = o.seconds;
        let (ours, theirs) = (says(&o.fault), says(&o.fault_there));
        println!("| {kind} | {maker} | {name} | {ours} | {theirs} | {away} | {here:.2}, {there:.2} |");
    }
    let mut kinds: Vec<&str> = rows.iter().map(|row| row.1).collect();
    kinds.dedup();
    println!("\n| Kind | Tried | Run here | Run in ngspice | Within 0.1 % | Within 1 % | Within 5 % |");
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    let sum = |kind: &str, is_in: &dyn Fn(&str) -> bool| {
        let all: Vec<&Outcome> = rows.iter().filter(|r| is_in(r.1)).map(|r| &r.4).collect();
        let count = |f: &dyn Fn(&Outcome) -> bool| all.iter().filter(|o| f(o)).count();
        let within = |part: f64| count(&|o| o.fault.is_none() && o.away.is_some_and(|a| a <= part));
        println!(
            "| {kind} | {} | {} | {} | {} | {} | {} |",
            all.len(),
            count(&|o| o.fault.is_none()),
            count(&|o| o.fault_there.is_none()),
            within(1e-3),
            within(1e-2),
            within(5e-2)
        );
    };
    let mut seen = Vec::new();
    for kind in kinds {
        if !seen.contains(&kind) {
            seen.push(kind);
            sum(kind, &|other| other == kind);
        }
    }
    sum("all", &|_| true);
    let digital = rows.iter().filter(|row| row.4.edges.is_some());
    let same = digital.clone().filter(|row| row.4.edges.is_some_and(|(is_same, _)| is_same));
    println!("\nDigital parts with the same edges: {} of {}", same.count(), digital.count());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let ["--makers", folder, rest @ ..] = &args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        return makers(Path::new(folder), rest.first().unwrap_or(&""));
    }
    for file in std::env::args().skip(1) {
        println!("{file}");
        if let Err(error) = run(&file, None, None, false) {
            println!("  {error}");
        }
    }
}
