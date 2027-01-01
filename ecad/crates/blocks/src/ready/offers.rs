//! Two or three supplies side by side, and what a person writes to ask for them.

use ecad_say::{Said, say, word};
use super::Ready;
use super::chips::Way;
use super::pair::pairs;
use super::supply::{Figures, Supply, Worked, work_out, work_out_with};

/// What counts most. Without a word about it, a bit of everything.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Wish {
    #[default]
    Balanced,
    Quiet,
    Cool,
    Small,
    Cheap,
}

/// One of the answers.
#[derive(Clone, Debug)]
pub struct Offer {
    /// The name of the chip, or of both, as `SGM61137A + SGM2212`.
    pub chip: String,
    /// How it works, in a word or two.
    pub kind: &'static str,
    /// What it is better at than the others here: `quietest`, `coolest`, `smallest`, `cheapest`.
    pub best: Vec<&'static str>,
    pub figures: Figures,
    pub ready: Ready,
}

/// How many are shown side by side.
const MOST: usize = 3;

/// The best supplies for this, the one to take first. The error says in words what does not fit.
pub fn offers(ask: Supply, wish: Wish) -> Result<Vec<Offer>, Said> {
    let alone = work_out(&ask);
    let mut all = if wish == Wish::Quiet { pairs(&ask) } else { Vec::new() };
    all.extend(alone?);
    let least = |of: fn(&Figures) -> f64| all.iter().map(|w| of(&w.figures)).fold(f64::MAX, f64::min).max(1e-9);
    let (loss, area) = (least(|f| f.loss), least(|f| f.area));
    let gives = ask.output * ask.current;
    let balanced = |f: &Figures| {
        // A few hundredths of a watt more or less are nothing to anybody.
        let warm = (f.loss - loss) / (0.05 * gives + 0.1);
        let close_to_limit = ((f.hot - 100.0) / 12.0).max(0.0);
        warm + close_to_limit + f.area / area + 0.7 * f64::from(f.price)
    };
    // The largest supplies first, as one wins by a hair else.
    let key = |w: &Worked| {
        let f = &w.figures;
        let first = match wish {
            Wish::Balanced => 0.0,
            Wish::Quiet => (f.ripple * 1e3).round(),
            Wish::Cool => (f.loss * 50.0).round(),
            Wish::Small => (f.area / 5.0).round(),
            Wish::Cheap => f64::from(f.price),
        };
        (first, balanced(f))
    };
    all.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    // After the first one those that beat it at something, so that there is something to choose.
    let mut out = vec![all.remove(0)];
    let ways: [fn(&Figures) -> f64; 3] = [|f| f.loss, |f| f.area, |f| f.ripple];
    for of in ways {
        let best = all.iter().enumerate().min_by(|a, b| of(&a.1.figures).total_cmp(&of(&b.1.figures))).map(|b| b.0);
        let has = out.iter().map(|w| of(&w.figures)).fold(f64::MAX, f64::min);
        if let Some(i) = best.filter(|&i| out.len() < MOST && of(&all[i].figures) < 0.9 * has) {
            out.push(all.remove(i));
        }
    }
    // And what is not much worse than the first one.
    let first = balanced(&out[0].figures);
    while let Some(next) = all.first().filter(|_| out.len() < MOST) {
        if out.len() > 1 && balanced(&next.figures) > 2.0 * first {
            break;
        }
        out.push(all.remove(0));
    }
    Ok(told(out))
}

/// The supply with the chip that a person wants, also if it would get too hot, which it says then.
pub fn offer_with(ask: Supply, chip: &str) -> Result<Offer, Said> {
    work_out_with(&ask, chip).map(|w| told(vec![w]).remove(0))
}

pub(super) fn kind(way: Way) -> &'static str {
    match way {
        Way::Linear => word!("Linear"),
        Way::Down => word!("Switched, down"),
        Way::DownWithDiode => word!("Switched, diode"),
        Way::Up => word!("Switched, up"),
        Way::Both => word!("Up and down"),
    }
}

fn told(all: Vec<Worked>) -> Vec<Offer> {
    let ways: [(&'static str, fn(&Figures) -> f64); 4] =
        [(word!("coolest"), |f| f.loss), (word!("quietest"), |f| f.ripple), (word!("smallest"), |f| f.area), (word!("cheapest"), |f| f64::from(f.price))];
    let figures: Vec<Figures> = all.iter().map(|w| w.figures).collect();
    let best = |i: usize| {
        let wins = |of: fn(&Figures) -> f64| figures.len() > 1 && (0..figures.len()).all(|k| k == i || of(&figures[i]) < 0.97 * of(&figures[k]));
        ways.iter().filter(|w| wins(w.1)).map(|w| w.0).collect()
    };
    let bests: Vec<Vec<&'static str>> = (0..figures.len()).map(best).collect();
    all.into_iter().zip(bests).map(|(w, best)| Offer { chip: w.name, kind: w.kind, best, figures: w.figures, ready: w.ready }).collect()
}

impl Figures {
    /// How efficient it is, such as `89 to 92%`.
    pub fn percent(&self) -> Said {
        let (a, b) = (100.0 * self.efficiency.0.min(self.efficiency.1), 100.0 * self.efficiency.0.max(self.efficiency.1));
        if a.round() == b.round() { Said::measure(format!("{a:.0}%")) } else { say!("{a:.0} to {b:.0}%") }
    }

    /// `low`, `medium` or `high`.
    pub fn price_class(&self) -> &'static str {
        [word!("low"), word!("medium"), word!("high")][usize::from(self.price.clamp(1, 3)) - 1]
    }
}

/// What to compare them by, line by line: its name, and what each of them has there.
pub fn table(all: &[Offer]) -> Vec<(&'static str, Vec<Said>)> {
    let row = |name, of: fn(&Figures) -> Said| (name, all.iter().map(|o| of(&o.figures)).collect());
    let milli = |v: f64| if v > 0.0 { Said::measure(format!("{:.*} mV", if v < 1e-3 { 2 } else { 1 }, 1e3 * v)) } else { say!("None") };
    let dips = |v: f64| if v > 0.0 { say!("about {:.0} mV", 1e3 * v) } else { say!("Not known") };
    let quiet: Vec<Said> = all.iter().map(|o| milli(o.figures.ripple)).collect();
    let before: Vec<Said> = all.iter().map(|o| milli(o.figures.input_ripple)).collect();
    vec![
        (word!("How it works"), all.iter().map(|o| Said::known(o.kind)).collect()),
        row(word!("Efficiency"), Figures::percent),
        row(word!("Heat"), |f| Said::measure(format!("{:.2} W", f.loss))),
        row(word!("Chip gets"), |f| Said::measure(format!("{:.0} °C", f.hot))),
        (word!("Output ripple"), quiet),
        (word!("Input ripple"), before),
        (word!("Phase margin"), all.iter().map(|o| o.figures.steady.words()).collect()),
        (word!("Dips if load jumps"), all.iter().map(|o| dips(o.figures.dips)).collect()),
        row(word!("Room on the board"), |f| Said::measure(format!("{:.0} mm²", f.area))),
        row(word!("Parts"), |f| Said::measure(f.parts.to_string())),
        row(word!("Price"), |f| Said::known(f.price_class())),
    ]
}

/// How warm the air around the board is, if nobody says so.
const AMBIENT: f64 = 40.0;
const CURRENT: f64 = 0.5;

/// What people call a source, and the volts between which it is.
const SOURCES: [(&[&str], (f64, f64)); 9] = [
    (&["usb-c", "usb c", "usb"], (4.5, 5.5)),
    (&["li-ion", "li ion", "lithium", "lipo", "18650"], (3.0, 4.2)),
    (&["2 aa", "two aa", "2xaa", "2x aa"], (1.8, 3.1)),
    (&["3 aa", "three aa", "3xaa", "3x aa"], (2.7, 4.7)),
    (&["4 aa", "four aa", "4xaa", "4x aa"], (3.6, 6.2)),
    (&["1 aa", "one aa", "aa cell", "aa battery"], (0.9, 1.6)),
    (&["24v battery", "24 v battery", "truck"], (20.0, 28.8)),
    (&["12v battery", "12 v battery", "car battery", "lead battery"], (10.5, 14.7)),
    (&["9v battery", "9 v battery"], (6.0, 9.6)),
];

/// Reads what a person writes, such as `12 V battery, 5 V at 3 A, quiet`, `9-15V to 1.8V 500mA` or `usb 3.3V`.
/// `None` if that is about something else, an error if something is missing.
pub fn read(typed: &str) -> Option<Result<(Supply, Wish), Said>> {
    let hint = || Some(Err(Said::known(HINT)));
    let mut words = format!(" {} ", typed.trim().to_lowercase().replace(',', " ").replace('–', "-"));
    let mut wish = Wish::Balanced;
    let wishes = [
        (Wish::Quiet, &["quiet", "low noise", "clean", "low ripple"][..]),
        (Wish::Cool, &["efficient", "cool", "battery life"]),
        (Wish::Small, &["small", "tiny"]),
        (Wish::Cheap, &["cheap", "low cost"]),
    ];
    for (w, names) in wishes {
        for name in names {
            if words.contains(name) {
                (wish, words) = (w, words.replace(name, " "));
            }
        }
    }
    let mut source = None;
    for (names, range) in SOURCES {
        if let Some(name) = names.iter().find(|n| words.contains(&format!(" {n} "))) {
            (source, words) = (Some(range), words.replacen(name, " ", 1));
            break;
        }
    }
    let (mut volts, mut current, mut ambient) = (Vec::new(), None, AMBIENT);
    let mut rest = words.as_str();
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        // A name such as SGM61430 is no voltage.
        if rest[..start].chars().next_back().is_some_and(char::is_alphabetic) {
            return None;
        }
        let number = &rest[start..];
        let end = number.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(number.len());
        let value: f64 = number[..end].trim_end_matches('.').parse().ok()?;
        rest = &number[end..];
        match rest.trim_start() {
            r if r.starts_with("ma") => current = Some(value / 1000.0),
            r if r.starts_with('a') && !r.starts_with("at") => current = Some(value),
            r if r.starts_with('°') || r.starts_with("c ") => ambient = value,
            r if r.starts_with(['v', '-']) || r.starts_with("to ") => volts.push(value),
            _ => return None,
        }
    }
    let (input, output) = match (source, &volts[..]) {
        (None, []) | (Some(_), []) if source.is_none() || current.is_none() => return None,
        (Some(range), &[output]) => (range, output),
        (None, &[input, output]) => ((input, input), output),
        (None, &[low, high, output]) => ((low, high), output),
        _ => return hint(),
    };
    Some(Ok((Supply { input, output, current: current.unwrap_or(CURRENT), ambient }, wish)))
}

/// What to write to get an answer.
pub const HINT: &str = word!("Type what goes in and what shall come out, such as 12V to 5V 3A, or usb to 3.3V 500mA quiet");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_understood() {
        let ask = |s: &str| read(s).unwrap().unwrap();
        let (supply, wish) = ask("12 V battery, 5 V at 3 A, quiet");
        assert_eq!((supply.input, supply.output, supply.current, wish), ((10.5, 14.7), 5.0, 3.0, Wish::Quiet));
        let (supply, wish) = ask("9-15V to 1.8V 500mA");
        assert_eq!((supply.input, supply.output, supply.current, wish), ((9.0, 15.0), 1.8, 0.5, Wish::Balanced));
        assert_eq!(ask("usb 3.3V 1A 60°C small").0, Supply { input: (4.5, 5.5), output: 3.3, current: 1.0, ambient: 60.0 });
        assert_eq!(ask("12v to 3.3v").0.current, 0.5);
        assert!(read("12V").unwrap().is_err());
        for other in ["lm358", "SGM61430", "usb", "10k", "cooler", ""] {
            assert!(read(other).is_none(), "{other}");
        }
    }
}
