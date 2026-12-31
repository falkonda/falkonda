//! The phone beside a board with Bluetooth, by the command line: `ecad live BOARD phone write Lamp=1`.

use ecad_bench::{Live, Near, Phone, Stage, Tap};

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
    }
}

fn of(live: &Live, part: u32) -> Option<&Phone> {
    live.phones().iter().find(|p| p.part == part)
}

/// Joins the first board that lets others in, if none is joined yet, and gives its chip.
fn joined(live: &mut Live) -> Result<u32, String> {
    if let Some(phone) = live.phones().iter().find(|p| p.is_ready()) {
        return Ok(phone.part);
    }
    let open = |live: &Live| {
        let who = |p: &Phone| p.hand.near.iter().find(|n| n.is_open).map(|n| (p.part, n.who));
        live.phones().iter().find_map(who)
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
pub fn act(live: &mut Live, words: &[&str], typed: impl Fn(&str) -> Vec<u8>) -> Result<usize, String> {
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

fn named(near: &Near) -> String {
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
