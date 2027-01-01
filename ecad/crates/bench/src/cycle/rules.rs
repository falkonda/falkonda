//! What chips ask of a supply that comes, goes, and comes back, from `rules.txt`.

use std::sync::LazyLock;

/// A pin that resets a chip.
#[derive(Clone, PartialEq, Debug)]
pub struct Resets {
    pub names: Vec<&'static str>,
    /// Below this voltage it surely does.
    pub low: f64,
    /// The supply has to be there for so long before the pin goes up, in seconds.
    pub after: f64,
}

/// How its supply has to rise: from this voltage on, in so many seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rise {
    pub from: f64,
    pub least: f64,
    pub most: f64,
}

/// What one kind of chip asks for.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Rule {
    names: Vec<&'static str>,
    /// Below this voltage nobody promises that it works.
    pub works: Option<f64>,
    /// It starts anew after its supply was below this voltage for so many seconds.
    pub clears: Option<(f64, f64)>,
    pub rise: Option<Rise>,
    /// It holds itself in reset whenever its supply is too low.
    pub guards: bool,
    /// It can do that, but not as it is delivered.
    pub fuse: bool,
    /// Its program can do by commands what its own reset does.
    pub told: bool,
    pub pin: Option<Resets>,
    /// The first has to have its supply before the second.
    pub first: Option<(&'static str, &'static str)>,
    /// The first may never be below the second.
    pub above: Option<(&'static str, &'static str)>,
    /// Where that is written.
    pub source: &'static str,
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok()
}

fn read(line: &'static str) -> Option<Rule> {
    let parts: Vec<&str> = line.split(" | ").collect();
    let &[names, asks, source] = &parts[..] else { return None };
    let mut out = Rule { names: names.trim().split('|').collect(), source: source.trim(), ..Rule::default() };
    for ask in asks.split_whitespace() {
        let (key, value) = ask.split_once('=').unwrap_or((ask, ""));
        match key {
            "works" => out.works = Some(number(value)?),
            "clears" => {
                let (volts, ms) = value.split_once('/')?;
                out.clears = Some((number(volts)?, number(ms)? * 1e-3));
            }
            "rise" => {
                let (from, span) = value.split_once(':')?;
                let (least, most) = span.split_once('-')?;
                out.rise = Some(Rise { from: number(from)?, least: number(least)? * 1e-3, most: number(most)? * 1e-3 });
            }
            "guards" => out.guards = true,
            "fuse" => out.fuse = true,
            "told" => out.told = true,
            "pin" => {
                let [names, low, after] = value.split('/').collect::<Vec<_>>()[..] else { return None };
                out.pin = Some(Resets { names: names.split(',').collect(), low: number(low)?, after: number(after)? * 1e-3 });
            }
            "first" => out.first = Some(value.split_once('>')?),
            "above" => out.above = Some(value.split_once('>')?),
            _ => return None,
        }
    }
    Some(out)
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let lines = include_str!("rules.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
    lines.map(|l| read(l).unwrap_or_else(|| panic!("can't read `{l}`"))).collect()
});

/// What a part asks for, by all that it is called, in capitals.
pub fn of(names: &str) -> Option<&'static Rule> {
    let is_at = |word: &str| {
        names.match_indices(word).any(|(i, _)| !names[..i].ends_with(|c: char| c.is_ascii_alphanumeric()))
    };
    RULES.iter().find(|r| r.names.iter().any(|n| is_at(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_read() {
        assert!(RULES.len() >= 7);
        for rule in RULES.iter() {
            assert!(!rule.source.is_empty(), "{:?}", rule.names);
        }
        let display = of("WC1602A WC1602A").unwrap();
        assert_eq!(display.rise, Some(Rise { from: 0.2, least: 1e-4, most: 1e-2 }));
        assert_eq!(of("ESP32-WROOM-32E").unwrap().pin.as_ref().unwrap().low, 0.6);
        assert!(of("AP2112K-3.3").is_none());
        assert!(of("STM32F103C8T6").unwrap().guards);
    }
}
