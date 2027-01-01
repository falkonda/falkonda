//! The phone and the sensor beside a board with Bluetooth, by the command line: `ecad live BOARD phone write Lamp=1`,
//! `ecad live BOARD sensor Temperature=30`.

use ecad_bench::{Adjust, Beside, BlueKind, Nearby, Live, Phone, Stage, Tap, typed};

/// How long the board may take to show itself, to be joined, and to answer, in seconds.
const PATIENCE: f64 = 15.0;
/// Between two looks.
const LOOK: f64 = 0.02;

/// Runs the board until something is there.
fn until<T>(live: &mut Live, what: impl Fn(&Live) -> Option<T>, no: &str) -> Result<T, String> {
    let from = live.time();
    loop {
        if let Some(found) = what(live) {
            return Ok(found);
        }
        if live.time() - from > PATIENCE {
            return Err(no.into());
        }
        live.run(LOOK)?;
        // That is for the steps beside it.
        live.go_on();
    }
}

fn of(live: &Live, part: u32) -> Option<&Phone> {
    live.phones().find(|p| p.part == part)
}

/// Joins the first board that lets others in, if none is joined yet, and gives its chip.
fn joined(live: &mut Live) -> Result<u32, String> {
    if let Some(phone) = live.phones().find(|p| p.is_ready()) {
        return Ok(phone.part);
    }
    let open = |live: &Live| {
        let who = |p: &Phone| p.hand.near.iter().find(|n| n.is_open).map(|n| (p.part, n.who));
        live.phones().find_map(who)
    };
    let (part, who) = until(live, open, "the board shows nothing over Bluetooth that a phone could join")?;
    live.tap(part, Tap::Join(who));
    until(live, |l| of(l, part)?.is_ready().then_some(()), "the board could not be joined over Bluetooth")?;
    Ok(part)
}

/// The places of a value with a name, or with a number of the standard.
fn value(live: &Live, part: u32, name: &str) -> Result<(usize, usize), String> {
    let services = &of(live, part).ok_or("the phone is gone")?.hand.services;
    let all = || services.iter().enumerate().flat_map(|(s, own)| own.values.iter().enumerate().map(move |(v, o)| ((s, v), o)));
    let found = all().find(|(_, v)| v.name().eq_ignore_ascii_case(name) || v.kind.to_string().eq_ignore_ascii_case(name));
    found.map(|f| f.0).ok_or_else(|| {
        let names: Vec<String> = all().map(|(_, v)| v.name()).collect();
        format!("the board offers no `{name}` over Bluetooth. It offers {}", names.join(", "))
    })
}

/// Does one thing with the phone, and gives how many words that took.
pub fn act(live: &mut Live, words: &[&str]) -> Result<usize, String> {
    let part = joined(live)?;
    let (tap, used) = match words {
        ["leave", ..] => (Tap::Leave, 1),
        ["read", name, ..] => {
            let (s, v) = value(live, part, name)?;
            (Tap::Read(s, v), 2)
        }
        ["listen", name, ..] => {
            let (s, v) = value(live, part, name)?;
            (Tap::Listen(s, v, true), 2)
        }
        ["write", what, ..] => {
            let (name, text) = what.split_once('=').ok_or("phone write needs NAME=TEXT")?;
            let (s, v) = value(live, part, name)?;
            (Tap::Write(s, v, typed(text)), 2)
        }
        ["join", ..] => return Ok(1),
        _ => return Err("phone needs join, read NAME, write NAME=TEXT, listen NAME or leave".into()),
    };
    live.tap(part, tap);
    until(live, |l| (!of(l, part)?.hand.is_busy()).then_some(()), "the board doesn't answer over Bluetooth")?;
    Ok(used)
}

fn named(near: &Nearby) -> String {
    near.name.as_ref().map_or_else(|| "without a name".into(), |n| format!("as \"{n}\""))
}

/// What a phone beside a chip shows.
pub fn shown(name: &str, phone: &Phone) -> Vec<String> {
    let hand = &phone.hand;
    let mut lines = Vec::new();
    for near in &hand.near {
        let open = if near.is_open { "" } else { ", and lets nobody join it" };
        lines.push(format!("{name} shows itself over Bluetooth {}{open}", named(near)));
    }
    if hand.near.is_empty() && hand.stage().is_none() {
        lines.push(format!("{name} uses Bluetooth, and doesn't show itself now"));
    }
    if hand.stage().is_none() && hand.near.iter().any(|n| n.is_open) {
        lines.push("The step `phone join` lets a phone join it and look what it offers".into());
    }
    lines.extend(hand.gone.map(|why| format!("The phone isn't joined any more. {why}")));
    if matches!(hand.stage(), Some(Stage::Joins(_) | Stage::Looks(_))) {
        lines.push("The phone is joining it".into());
    }
    if hand.wants_pairing {
        lines.push("It wants a pairing, which isn't simulated yet, so some things don't work".into());
    }
    if !phone.is_ready() {
        return lines;
    }
    lines.push("The phone has joined it and finds".into());
    for service in &hand.services {
        lines.push(format!("  {}", service.name()));
        for value in &service.values {
            let can = [
                (value.can_read, "read"),
                (value.can_write, "write"),
                (value.can_tell && !value.is_told, "listen"),
                (value.is_told, "tells by itself"),
            ];
            let can: Vec<&str> = can.iter().filter(|c| c.0).map(|c| c.1).collect();
            let now = value.words().map_or(String::new(), |w| format!(": {w}"));
            let trouble = value.trouble.map_or(String::new(), |t| format!(". {t}"));
            lines.push(format!("    {}{now} ({}){trouble}", value.name(), can.join(", ")));
        }
    }
    lines
}

/// Changes the sensor near the board, once the program has looked for one.
pub fn adjust(live: &mut Live, what: &str) -> Result<(), String> {
    let first = |live: &Live| live.sensors().first().cloned();
    let beside = until(live, first, "the program doesn't look for others over Bluetooth")?;
    let sensor = &beside.gadget.sensor;
    let (name, text) = what.split_once('=').unwrap_or((what, ""));
    let kind = || BlueKind::read(text).ok_or_else(|| format!("`{text}` is no number or name of a service or value"));
    let change = match name {
        "on" | "off" => Adjust::Near(name == "on"),
        "name" => Adjust::Name(text.to_owned()),
        "service" => Adjust::Service(kind()?),
        "add" => Adjust::Add(kind()?),
        _ => {
            let kind = BlueKind::read(name);
            let own = sensor.offers.iter().position(|o| Some(&o.kind) == kind.as_ref()).or_else(|| {
                let number = name.parse::<usize>().ok()?;
                (1..=sensor.offers.len()).contains(&number).then(|| number - 1)
            });
            let own = own.ok_or_else(|| {
                let names: Vec<String> = sensor.offers.iter().map(|o| o.kind.called()).collect();
                format!("the sensor has no `{name}`. It has {}. Say 1 for the first, or add=NUMBER", names.join(", "))
            })?;
            Adjust::Now(own, sensor.offers[own].kind.of_words(text).unwrap_or_else(|| typed(text)))
        }
    };
    live.change_sensor(beside.part, change);
    Ok(())
}

/// What the sensor beside a chip says.
pub fn sensor(name: &str, beside: &Beside) -> Vec<String> {
    let sensor = &beside.gadget.sensor;
    let state = match (sensor.is_joined, beside.is_near) {
        (true, _) => format!("{name} has joined it"),
        (false, true) => format!("{name} can find it"),
        (false, false) => "It is away".into(),
    };
    let mut lines = vec![format!("A sensor over Bluetooth, \"{}\", with {}. {state}", sensor.name, sensor.service.called())];
    for (k, o) in sensor.offers.iter().enumerate() {
        let told = if o.is_told { " (told when it changes)" } else { "" };
        lines.push(format!("  {} {}: {}{told}", k + 1, o.kind.called(), o.words()));
    }
    lines
}
