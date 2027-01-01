use ecad_bench::trust::{Kind, says};
use ecad_bench::{Bench, By, Choice, Grade, Hum, Lasts, Life, Mostly, Quiet, Reached, Runs, Settings, State, Switched, Way, Work, Why, amps, three};
use ecad_board::{Board, Layer, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use std::path::Path;
use std::process::ExitCode;

/// What to do, from the command line.
#[derive(Default)]
pub(crate) struct Options<'a> {
    supplies: Vec<(&'a str, f64)>,
    /// Their last field: whether these are watts.
    loads: Vec<(&'a str, f64, bool)>,
    around: Option<f64>,
    wind: f64,
    picture: Option<&'a str>,
    /// The net whose losses are asked for.
    lost: Option<&'a str>,
    only_netlist: bool,
    over_time: bool,
    pub table: Option<&'a str>,
    pub all: bool,
    /// The case that it is in: its STEP file, or what was kept beside the board.
    pub case: Option<Option<&'a str>>,
}

/// Takes `+3V3=1.2` or `U1=80m` apart.
pub fn pair(text: &str) -> Result<(&str, f64), String> {
    let wrong = || format!("`{text}` should look like NAME=NUMBER");
    let (name, value) = text.rsplit_once('=').ok_or_else(wrong)?;
    let value = value.trim_end_matches(['V', 'A', 'v', 'a']);
    let sign = if value.starts_with('-') { -1.0 } else { 1.0 };
    let value = ecad_roles::value::number(value.trim_start_matches(['-', '+'])).ok_or_else(wrong)?;
    Ok((name, sign * value))
}

impl<'a> Options<'a> {
    pub fn read(mut options: &[&'a str]) -> Result<Options<'a>, String> {
        let mut out = Options::default();
        loop {
            options = match options {
                ["--supply", supply, rest @ ..] => {
                    out.supplies.push(pair(supply)?);
                    rest
                }
                ["--load", load, rest @ ..] => {
                    let bare = load.trim_end_matches(['W', 'w']);
                    let (name, value) = pair(bare)?;
                    out.loads.push((name, value, bare.len() < load.len()));
                    rest
                }
                ["--around", celsius, rest @ ..] => {
                    let number = celsius.parse().map_err(|_| format!("`{celsius}` is no number"))?;
                    out.around = Some(number);
                    rest
                }
                ["--wind", speed, rest @ ..] => {
                    out.wind = speed.parse().map_err(|_| format!("`{speed}` is no number"))?;
                    rest
                }
                ["--picture", file, rest @ ..] => {
                    out.picture = Some(file);
                    rest
                }
                ["--lost", net, rest @ ..] => {
                    out.lost = Some(net);
                    rest
                }
                ["--netlist", rest @ ..] => {
                    out.only_netlist = true;
                    rest
                }
                ["--over-time", rest @ ..] => {
                    out.over_time = true;
                    rest
                }
                ["--table", file, rest @ ..] => {
                    out.table = Some(file);
                    rest
                }
                ["--case", rest @ ..] => {
                    let file = rest.first().filter(|f| !f.starts_with('-'));
                    out.case = Some(file.copied());
                    &rest[usize::from(file.is_some())..]
                }
                ["--all", rest @ ..] => {
                    out.all = true;
                    rest
                }
                [] => return Ok(out),
                [other, ..] => return Err(format!("unknown or incomplete option {other} for a board")),
            };
        }
    }

    /// Of what was said about the boards of a product, such as `Main.U1=2W`, what is about one of them.
    pub fn of_board(&self, name: &str, is_only: bool) -> Options<'a> {
        let own = |n: &'a str| n.strip_prefix(name).and_then(|n| n.strip_prefix('.')).or(is_only.then_some(n));
        Options {
            supplies: self.supplies.iter().filter_map(|s| Some((own(s.0)?, s.1))).collect(),
            loads: self.loads.iter().filter_map(|l| Some((own(l.0)?, l.1, l.2))).collect(),
            around: self.around,
            wind: self.wind,
            ..Options::default()
        }
    }

    /// Whether each name says which board of the product it is on.
    pub fn are_of(&self, product: &ecad_product::Product) -> Result<(), String> {
        let is_one = |n: &str| product.boards.len() == 1 || product.boards.iter().any(|b| n.strip_prefix(&*b.name).is_some_and(|n| n.starts_with('.')));
        match self.supplies.iter().map(|s| s.0).chain(self.loads.iter().map(|l| l.0)).find(|n| !is_one(n)) {
            Some(name) => Err(format!("which {name}? Say the board as well, such as {}.{name}", product.boards.first().map_or("Main", |b| &b.name))),
            None => Ok(()),
        }
    }

    pub fn settings(&self, board: &Board, roles: &Roles) -> Result<Settings, String> {
        let net = |name: &str| net_of(board, name);
        let part = |name: &str| roles.parts.iter().position(|p| p.reference.eq_ignore_ascii_case(name));
        let mut out = Settings::default();
        for &(name, volts) in &self.supplies {
            out.volts.push((net(name).ok_or_else(|| format!("there is no net {name}"))?, volts));
        }
        for &(name, amount, is_heat) in &self.loads {
            match (net(name), part(name)) {
                (_, Some(part)) if is_heat => out.heat.push((part as u32, amount)),
                (Some(_), _) if is_heat => {
                    return Err(format!("{name} is a net: tell what is taken from it in amperes, as in {name}=0.5"));
                }
                (Some(net), _) => out.loads.push((net, amount)),
                (_, Some(part)) => out.parts.push((part as u32, amount)),
                _ => return Err(format!("there is no net or part {name}")),
            }
        }
        out.around = self.around.unwrap_or(out.around);
        out.wind = self.wind;
        Ok(out)
    }
}

/// The net that a person means by a name, with or without the sheet it is on.
fn net_of(board: &Board, name: &str) -> Option<NetId> {
    let is_it = |n: &String| n == name || n.rsplit('/').next() == Some(name);
    board.nets.iter().position(is_it).map(|i| NetId(i as u32))
}

fn mostly(mostly: Mostly) -> String {
    match mostly {
        Mostly::Tracks { layer, width } => format!("tracks of {} mm on {}", three(width), layer.name()),
        Mostly::Vias => "vias".to_owned(),
        Mostly::Areas => "areas".to_owned(),
    }
}

/// Lines of a table, with every column as wide as it has to be.
pub fn table(rows: &[Vec<String>]) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |c: usize| rows.iter().filter_map(|r| r.get(c)).map(|t| t.chars().count()).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns).map(width).collect();
    for row in rows {
        let cells: Vec<String> = row.iter().zip(&widths).map(|(t, &w)| format!("{t:<w$}")).collect();
        println!("  {}", cells.join("  ").trim_end());
    }
}

fn watts(watts: f64) -> String {
    amps(watts).replace('A', "W")
}

pub fn seconds(seconds: f64) -> String {
    amps(seconds).replace('A', "s")
}

pub fn volts(volts: f64) -> String {
    amps(volts).replace('A', "V")
}

pub fn hertz(hertz: f64) -> String {
    match hertz {
        h if h >= 0.9995e6 => format!("{} MHz", three(h / 1e6)),
        h => format!("{} kHz", three(h / 1e3)),
    }
}

/// What the parts and nets of a board are for.
pub fn known(file: &str, board: &Board) -> (Roles, Intent) {
    // Files that other programs write often have no names of pins.
    let design = ecad_bench::drawn_beside(board, Path::new(file));
    let pins = ecad_bench::all_pins(board, design.as_ref());
    let roles = Roles::with_pins(board, &Drawn::default(), &pins);
    let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
    (roles, intent)
}

/// Powers a board up and tells what happens.
pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let options = Options::read(&options)?;
    let mut board = crate::variants::board(Path::new(file), variant)?;
    if !options.only_netlist {
        board = ecad_bench::filled(board)?;
    }
    let (roles, intent) = known(file, &board);
    let mut settings = options.settings(&board, &roles)?;
    if let Some(case) = options.case.filter(|_| !options.only_netlist) {
        crate::case::into(&mut settings, file, case, &board, &roles)?;
    }
    let bench = Bench::new(&board, &roles, &intent, &settings);
    if options.only_netlist {
        let text = match options.over_time {
            true => bench.story_as_spice(&bench.run(Work::Normal)?, &bench.run(Work::Most)?),
            false => bench.to_spice(Work::Normal),
        };
        print!("{text}");
        return Ok(ExitCode::SUCCESS);
    }
    let body = bench.warm_body().ok_or("this board has no size")?;
    let runs = bench.run_all(&body)?;
    let Runs { normal, most, losses, warmth, .. } = &runs;
    let net = |n: NetId| board.nets[n.0 as usize].as_str();
    let part = |p: u32| {
        let value = board.footprints[p as usize].value();
        format!("{} ({value})", roles.parts[p as usize].reference)
    };

    println!("Powered by");
    let rows = bench.inputs.iter().filter(|i| options.all || most.amps[i.element][0].abs() > 1e-5);
    let rows: Vec<Vec<String>> = rows.map(|i| {
        let from = i.part.map_or("nothing found that feeds it".to_owned(), part);
        let guess = match (i.is_mains, i.is_guess) {
            (true, _) => " (the mains, on average)",
            (_, true) => " (a guess)",
            _ => "",
        };
        let at = |s: &State| amps(-s.amps[i.element][0]);
        vec![
            if i.net == NetId::NONE { "USB".to_owned() } else { net(i.net).to_owned() },
            format!("{} V{guess}", three(i.volts)),
            at(normal),
            format!("at most {}", at(most)),
            from,
        ]
    }).collect();
    table(&rows);

    println!("\nSupplies");
    let at_most = bench.supplies(most);
    let mut rows = Vec::new();
    for s in bench.supplies(normal) {
        let most = at_most.iter().find(|o| o.net == s.net).map_or(0.0, |o| o.amps.max(s.amps));
        if !options.all && most < 1e-5 {
            continue;
        }
        let mut from: Vec<&str> = Vec::new();
        for &e in &s.from {
            let name = roles.parts.get(bench.elements[e].part as usize).map(|p| p.reference.as_str());
            from.extend(name.filter(|n| !from.contains(n)));
        }
        from.truncate(3);
        rows.push(vec![
            net(s.net).to_owned(),
            format!("{} V", three(s.volts)),
            amps(s.amps),
            format!("at most {}", amps(most)),
            if from.is_empty() { String::new() } else { format!("from {}", from.join(", ")) },
        ]);
    }
    table(&rows);
    asleep(&bench, options.all, &net, &part)?;

    match &runs.story {
        Ok(story) => {
            println!("\nPlugged in, and then all chips take their most at once");
            let rows = story.courses.iter().filter(|c| options.all || c.rest.abs() > 0.5).map(|c| {
                vec![
                    net(c.net).to_owned(),
                    c.up.map_or("never up".into(), |t| format!("up after {}", seconds(t))),
                    if c.peak.abs() > 1.05 * c.rest.abs() { format!("jumps to {}", volts(c.peak)) } else { String::new() },
                    if (c.dip / c.rest) < 0.998 { format!("falls to {} of {}", volts(c.dip), volts(c.rest)) } else { String::new() },
                ]
            });
            table(&rows.collect::<Vec<_>>());
            for p in story.plugged.iter().filter(|p| !net(bench.inputs[p.input].net).is_empty() && (options.all || p.peak > 0.01)) {
                println!("  {} takes up to {} at first", net(bench.inputs[p.input].net), amps(p.peak));
            }
            if let Some(file) = options.table {
                let mut text = "seconds".to_owned();
                for c in &story.courses {
                    text += &format!(",{}", net(c.net));
                }
                for (i, t) in story.times.iter().enumerate() {
                    text += &format!("\n{t:e}");
                    story.courses.iter().for_each(|c| text += &format!(",{:.5}", c.volts[i]));
                }
                ecad_save::write(file, text + "\n")?;
            }
        }
        Err(why) => println!("\nOver time: {why}"),
    }

    let noise = &runs.noise;
    let share = |v: f64, s: &Hum| v / s.volts.abs();
    let loudest = |s: &Hum| {
        let most = s.chips.first().map_or(0.0, Quiet::volts);
        s.ripples.iter().map(|r| r.volts).fold(most, f64::max)
    };
    let (loud, quiet): (Vec<&Hum>, Vec<&Hum>) =
        noise.supplies.iter().partition(|s| options.all || share(loudest(s), s) >= 0.005);
    let rows: Vec<Vec<String>> = loud.iter().map(|s| {
        let of = |v: f64| format!("{} ({} %)", volts(v), three(100.0 * share(v, s)));
        let chip = s.chips.first().map_or(String::new(), |c| {
            let on = if c.net == s.net { String::new() } else { format!(" on {}", net(c.net)) };
            format!("{} by steps of {} at {}{on}, {} Ω at {}", of(c.volts()), amps(c.step),
                roles.parts[c.part as usize].reference, three(c.worst.1), hertz(c.worst.0))
        });
        let ripple = s.ripples.iter().max_by(|a, b| a.volts.total_cmp(&b.volts)).map_or(String::new(), |r| {
            let guess = if r.is_guess { "about " } else { "" };
            format!("{} from {} at {guess}{}", of(r.volts), roles.parts[r.part as usize].reference, hertz(r.hertz))
        });
        vec![net(s.net).to_owned(), chip, ripple]
    }).collect();
    if !noise.supplies.is_empty() {
        let guess = if noise.has_plane { "" } else { ", without a plane of ground only roughly" };
        println!("\nNoise on the supplies, by the steps of chips and by regulators that switch{guess}");
        table(&rows);
        if !quiet.is_empty() {
            let names: Vec<&str> = quiet.iter().map(|s| net(s.net)).collect();
            println!("  Below 0.5 %: {}", names.join(", "));
        }
    }

    let is_shown = |w: &&Way| options.all || w.to.first().is_some_and(|r| r.volts.abs() >= 1e-3);
    let ways: Vec<&Way> = losses.ways.iter().filter(is_shown).collect();
    if !ways.is_empty() {
        println!("\nLost in the copper, at most");
        let says = |r: &Reached| format!("{} at {}", volts(r.volts.abs()), roles.parts[r.part as usize].reference);
        let rows: Vec<Vec<String>> = ways.iter().take(if options.all { ways.len() } else { 8 }).map(|w| {
            vec![
                net(w.net).to_owned(),
                w.to.first().map_or(String::new(), says),
                format!("{} from {}", amps(w.amps), roles.parts[w.from as usize].reference),
                watts(w.watts),
                format!("mostly in {}", mostly(w.mostly)),
            ]
        }).collect();
        table(&rows);
    }
    let spreads = &runs.spreads;
    let own: Vec<_> = spreads.nets.iter().filter(|s| options.all || !s.is_only_fed()).collect();
    if !own.is_empty() {
        println!("\nHow far voltages can be off, as no part has exactly its value");
        let shown = if options.all { own.len() } else { 12 };
        let rows: Vec<Vec<String>> = own.iter().take(shown).map(|s| {
            let by: Vec<&str> = s.by.iter().filter(|b| b.1 > 0.1).map(|b| match b.0 {
                Some(part) => roles.parts[part as usize].reference.as_str(),
                None => "what comes in",
            }).collect();
            let range = |off: f64| format!("{} to {} V", three(s.volts - off), three(s.volts + off));
            vec![net(s.net).to_owned(), range(s.likely), if s.worst > 1.02 * s.likely { format!("at worst {}", range(s.worst)) } else { String::new() }, match s.knob {
                Some(knob) => format!("set at {}", roles.parts[knob as usize].reference),
                None => format!("mostly {}", by.join(", ")),
            }]
        }).collect();
        table(&rows);
        if rows.len() < own.len() {
            println!("  {} more with --all.", own.len() - rows.len());
        }
        println!("  997 of 1,000 boards stay within the first range, if what comes in is within 5 %. For {} parts a usual tolerance is taken, as nothing tells theirs.", spreads.guessed);
        if spreads.left_out > 0 {
            println!("  {} parts that change least were left out.", spreads.left_out);
        }
    }
    let around = bench.air().celsius;
    let air = if options.wind > 0.0 { format!("wind of {} m/s", three(options.wind)) } else { "still air".into() };
    println!("\nWarmest parts, in {air} at {} °C", three(around));
    let hot = bench.hot(&runs);
    let shown = if options.all { hot.len() } else { 8 };
    let rows: Vec<Vec<String>> = hot.iter().take(shown).map(|h| {
        vec![
            part(h.part),
            watts(h.normal),
            format!("at most {}", watts(h.most)),
            ecad_bench::degrees(h.celsius),
        ]
    }).collect();
    table(&rows);
    let warmest = [Layer::F_CU, Layer::B_CU].map(|l| warmth.warmest(&body, l).map(|w| (w, l)));
    if let Some(((at, celsius), layer)) = warmest.into_iter().flatten().max_by(|a, b| a.0.1.total_cmp(&b.0.1)) {
        let mm = |v: i32| three(f64::from(v) * 1e-6);
        println!(
            "  The board itself gets {} warm, at {}, {} on {}, from {} in all.", ecad_bench::degrees(celsius),
            mm(at.x), mm(at.y), layer.name(), watts(warmth.watts)
        );
    }
    let lives = bench.lives(&runs);
    if !lives.is_empty() {
        println!("\nHow long parts last that dry out, if the board is on all the time");
        let shown = if options.all { lives.len() } else { 12 };
        let (told, unknown): (Vec<&Life>, Vec<&Life>) = lives.iter().partition(|l| l.endures.is_some());
        let rows: Vec<Vec<String>> = told.iter().take(shown).map(|l| {
            let of = |s: &Lasts| match s.hours {
                Some(hours) => format!("{} at {:.0} °C", ecad_bench::years(hours), s.celsius + s.warmer),
                None => format!("no number at {:.0} °C", s.celsius + s.warmer),
            };
            let by = l.endures.map_or(String::new(), |e| {
                let by = if e.by == By::Library { ", by its order number" } else { "" };
                format!("made for {} hours at {} °C{by}", e.hours, e.celsius)
            });
            vec![part(l.part), of(&l.normal), format!("at most {}", of(&l.most)), by]
        }).collect();
        table(&rows);
        if rows.len() < told.len() {
            println!("  {} more with --all.", told.len() - rows.len());
        }
        if !unknown.is_empty() {
            let mut names: Vec<&str> = unknown.iter().map(|l| roles.parts[l.part as usize].reference.as_str()).collect();
            let more = names.len().saturating_sub(shown);
            names.truncate(shown);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            println!("  Not known for {}{more}: nothing tells their hours. Write them into a field Life, such as 2000 h at 105 °C.", names.join(", "));
        }
        if !told.is_empty() {
            println!("  Twice as long for each 10 °C less, by the rule of Nippon Chemi-Con (CAT. No. E1001A), and never more than 15 years.");
        }
    }
    let states = runs.states();
    let strains = bench.strains(&states);
    // From half on it is worth a look.
    let shown = strains.iter().filter(|s| options.all || s.share() >= 0.5).take(if options.all { usize::MAX } else { 8 });
    let rows: Vec<Vec<String>> = shown.map(|s| {
        let by = match s.by {
            By::Drawing => "as drawn",
            By::Library => "by its name",
            By::Usual => "usual for its kind",
        };
        let share = if s.share().is_finite() { format!("{:.0} %", 100.0 * s.share()) } else { String::new() };
        vec![part(s.part), s.shown(), s.about().to_owned(), share, by.to_owned()]
    }).collect();
    if !strains.is_empty() {
        println!("\nClosest to what they are made for, of {} that are known", strains.len());
        table(&rows);
        if rows.is_empty() {
            println!("  None gets more than half of it.");
        }
    }
    let choices = bench.choices(&states);
    if !choices.is_empty() {
        println!("\nCapacitors that don't say their voltage should be made for");
        let names = |c: &Choice| {
            let mut names: Vec<&str> = c.parts.iter().map(|&p| roles.parts[p as usize].reference.as_str()).collect();
            let more = names.len().saturating_sub(if options.all { usize::MAX } else { 12 });
            names.truncate(names.len() - more);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            vec![format!("{} V", three(c.volts)), names.join(", ") + &more]
        };
        table(&choices.iter().map(names).collect::<Vec<_>>());
    }
    let lost = match options.lost {
        Some(name) => {
            let own = net_of(&board, name).ok_or_else(|| format!("there is no net {name}"))?;
            if losses.unfilled.contains(&own) {
                return Err(format!("the areas of {name} aren't filled, so nothing is known about its copper").into());
            }
            let found = runs.lost.iter().find(|l| l.net == own);
            let found = found.ok_or_else(|| format!("{name} carries no current that is worth a look, or no copper joins its parts"))?;
            println!("\nLost along {}, with all chips at their most", net(own));
            let arrives = |r: &Reached| match found.volts {
                0.0 => String::new(),
                all => format!("{} of {} V arrive, {} % less", three(all + r.volts), three(all), three(100.0 * r.volts.abs() / all.abs())),
            };
            let rows: Vec<Vec<String>> = found.to.iter().map(|r| {
                vec![part(r.part), format!("takes {}", amps(r.amps.abs())), format!("{} lost", volts(r.volts.abs())), arrives(r)]
            }).collect();
            table(&rows);
            println!("  From {}, mostly lost in {}.", part(found.from), mostly(found.mostly));
            if !found.apart.is_empty() {
                let names: Vec<String> = found.apart.iter().map(|&p| part(p)).collect();
                println!("  No copper reaches {}.", names.join(", "));
            }
            Some(found)
        }
        None => None,
    };
    if let Some((file, lost)) = options.picture.zip(lost) {
        let picture = lost.picture(&body, 1800);
        let png = crate::draw::png(&picture.dots, picture.width as u32, picture.height as u32)?;
        ecad_save::write(file, png)?;
        println!("  {file} shows how much is lost where.");
    } else if let Some(file) = options.picture {
        let picture = warmth.picture(&body, around, 1800);
        let png = crate::draw::png(&picture.dots, picture.width as u32, picture.height as u32)?;
        ecad_save::write(file, png)?;
        println!("  {file} shows how warm it gets where.");
    }

    let notes = bench.all_notes(&runs, &body);
    if !notes.is_empty() {
        println!("\nLook at");
        for i in bench.inputs.iter().filter(|i| i.is_guess && most.amps[i.element][0].abs() > 1e-5) {
            println!(
                "  The {} V of {} are a guess, and what follows can depend on it. Set it with --supply {}=VOLTS.",
                three(i.volts), net(i.net), net(i.net)
            );
        }
        notes.iter().for_each(|n| println!("  {}", n.text));
    }

    let of = |grade: Grade| -> Vec<u32> {
        (0..bench.parts.len() as u32).filter(|&p| bench.parts[p as usize].grade == grade).collect()
    };
    let list = |parts: &[u32]| {
        let says = |&p: &u32| vec![part(p), bench.parts[p as usize].says.clone()];
        table(&parts.iter().map(says).collect::<Vec<_>>());
    };
    let (known, guessed, out) = (of(Grade::Known), of(Grade::Guess), of(Grade::Out));
    println!(
        "\nModels of parts: {} by their value, {} as is common for their family, {} guessed, {} left out.",
        of(Grade::Value).len(), known.len(), guessed.len(), out.len()
    );
    let typical: Vec<String> = bench.typical().into_iter().map(part).collect();
    if !typical.is_empty() {
        println!(
            "Typical values that nobody has checked against the data sheets: {}",
            typical.join(", ")
        );
    }
    if options.all {
        println!("\nCommon for the family");
        list(&known);
        println!("\nGuessed");
        list(&guessed);
    }
    if !out.is_empty() {
        println!("Left out");
        list(&out);
    }
    if !bench.switched.is_empty() {
        println!("Taken as on, though a chip on the board decides");
        let says = |s: &Switched| vec![net(s.net).to_owned(), format!("by {}, which {} turns on", part(s.part), part(s.by))];
        table(&bench.switched.iter().map(says).collect::<Vec<_>>());
    }
    let programs: Vec<&str> =
        bench.programs().into_iter().map(|p| roles.parts[p as usize].reference.as_str()).collect();
    if !programs.is_empty() {
        println!("Programs are not simulated, so these only take their current: {}", programs.join(", "));
    }
    println!("\nHow far off such numbers were where others measured real boards");
    for kind in [Kind::Awake, Kind::Asleep, Kind::Warmth, Kind::RippleIn, Kind::RippleOut, Kind::Jump, Kind::Start, Kind::Lost] {
        println!("  {}", says(kind));
    }
    if !options.all {
        println!("--all lists every part. --supply NAME=VOLTS and --load NAME=AMPS replace a guess.");
    }
    Ok(ExitCode::SUCCESS)
}

/// What the board takes while all of its programs sleep, and who takes it.
fn asleep<'a>(bench: &Bench, is_all: bool, net: &dyn Fn(NetId) -> &'a str, part: &dyn Fn(u32) -> String) -> Result<(), String> {
    let Some(own) = bench.asleep()? else { return Ok(()) };
    let title = if bench.programs().is_empty() { "With nothing to do" } else { "Asleep" };
    let feeds = if own.is_battery { "from the battery alone, " } else { "" };
    println!("\n{title}, {feeds}{} from {} at {} V", amps(own.amps), net(own.net), three(own.volts));
    let count = if is_all { usize::MAX } else { 5 };
    let rows: Vec<Vec<String>> = own.takers.iter().filter(|t| is_all || t.amps > 0.02 * own.amps).take(count).map(|t| {
        let how = match t.how {
            Why::Sheet => "",
            Why::Guess => "a guess, a field Sleep such as 5uA tells it",
            Why::Follows => "always on",
        };
        vec![part(t.part), amps(t.amps), how.to_owned()]
    }).collect();
    table(&rows);
    if own.is_battery {
        println!("  1,000 mAh last {} like this.", own.lasts());
    }
    Ok(())
}
