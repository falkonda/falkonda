//! "When this pin falls", "when the supply goes below 3 V": said in words, and kept while the board runs.

use ecad_bench::{Live, When};
use ecad_board::NetId;

/// Something at which the board stands still.
#[derive(Clone, PartialEq, Debug)]
pub struct Wanted {
    /// The number that the board gave it.
    pub id: u32,
    pub net: NetId,
    /// The name of the net, as it is on the board.
    pub name: String,
    pub when: When,
}

impl Wanted {
    /// The words that [`read`] takes: `LED falls`, `+3V3 < 3 V`.
    pub fn text(&self) -> String {
        let name = &self.name;
        match self.when {
            When::Falls => format!("{name} falls"),
            When::Rises => format!("{name} rises"),
            When::Below(volts) => format!("{name} < {volts} V"),
            When::Above(volts) => format!("{name} > {volts} V"),
        }
    }
}

/// All that the board stands still at, with the names of its nets.
#[derive(Clone, Default, Debug)]
pub struct Eyes {
    nets: Vec<String>,
    pub all: Vec<Wanted>,
}

impl Eyes {
    /// `nets` in the order of the board.
    pub fn new(nets: Vec<String>) -> Eyes {
        Eyes { nets, all: Vec::new() }
    }

    /// Takes something like `LED falls`, `LED rises`, `+3V3 < 3 V` or `+3V3 above 3.4`. Gives what it understood.
    pub fn add(&mut self, live: &mut Live, text: &str) -> Result<Wanted, String> {
        let (name, when) = read(text)?;
        let net = find(&self.nets, name)?;
        let own = self.nets[net].clone();
        if let Some(same) = self.all.iter().find(|w| (w.net.0 as usize, w.when) == (net, when)) {
            return Ok(same.clone());
        }
        let net = NetId(net as u32);
        let id = live.look_for(net, when).map_err(|e| format!("{own}: {e}"))?;
        let wanted = Wanted { id, net, name: own, when };
        self.all.push(wanted.clone());
        Ok(wanted)
    }

    /// Takes one away by its place, or all of them.
    pub fn take_away(&mut self, live: &mut Live, which: Option<usize>) {
        let gone: Vec<Wanted> = match which {
            Some(k) if k < self.all.len() => vec![self.all.remove(k)],
            Some(_) => Vec::new(),
            None => std::mem::take(&mut self.all),
        };
        gone.iter().for_each(|w| live.look_away(w.id));
    }

    pub fn by_id(&self, id: u32) -> Option<&Wanted> {
        self.all.iter().find(|w| w.id == id)
    }
}

/// The name of the net, and what its voltage has to do.
pub fn read(text: &str) -> Result<(&str, When), String> {
    let text = text.trim();
    let low = text.to_ascii_lowercase();
    // The words are plain letters, so they are at the same place in both.
    let ends = |words: &[&str]| {
        words.iter().find(|w| low.ends_with(*w)).map(|w| text[..text.len() - w.len()].trim_end())
    };
    if let Some(name) = ends(&[" falls", " goes low", " low"]) {
        return Ok((name, When::Falls));
    }
    if let Some(name) = ends(&[" rises", " goes high", " high"]) {
        return Ok((name, When::Rises));
    }
    for (word, is_below) in [(" below ", true), (" under ", true), ("<", true), (" above ", false), (" over ", false), (">", false)] {
        let Some(at) = low.rfind(word) else { continue };
        let (name, rest) = (text[..at].trim(), low[at + word.len()..].trim());
        let (number, unit) = match rest.find(|c: char| !c.is_ascii_digit() && !".-+".contains(c)) {
            Some(k) => (&rest[..k], rest[k..].trim()),
            None => (rest, ""),
        };
        let scale = match unit {
            "" | "v" | "volt" | "volts" => 1.0,
            "mv" => 1e-3,
            _ => return Err(format!("{unit:?} is no unit of a voltage.")),
        };
        let volts = number.parse::<f64>().map_err(|_| format!("{rest:?} is no voltage."))? * scale;
        return Ok((name, if is_below { When::Below(volts) } else { When::Above(volts) }));
    }
    Err("Say for example: LED falls, LED rises, +3V3 < 3 V, main.c:42, or the name of a function.".to_owned())
}

/// A net by its name, as on the board, without its first line, or without the name of its sheet.
fn find(nets: &[String], name: &str) -> Result<usize, String> {
    let own = |f: &dyn Fn(&str) -> bool| {
        let all: Vec<usize> = (0..nets.len()).filter(|k| !nets[*k].is_empty() && f(&nets[*k])).collect();
        (!all.is_empty()).then_some(all)
    };
    let low = name.to_lowercase();
    let last = |n: &str| n.rsplit('/').next().unwrap_or(n).to_lowercase();
    let found = own(&|n| n == name)
        .or_else(|| own(&|n| n.trim_start_matches('/') == name.trim_start_matches('/')))
        .or_else(|| own(&|n| n.trim_start_matches('/').to_lowercase() == low.trim_start_matches('/')))
        .or_else(|| own(&|n| last(n) == low));
    match found.as_deref() {
        Some([one]) => Ok(*one),
        Some(several) => {
            let names: Vec<&str> = several.iter().take(4).map(|k| nets[*k].as_str()).collect();
            Err(format!("Several nets are called {name}: {}.", names.join(", ")))
        }
        None => Err(format!("There is no net {name:?} on the board.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_understood() {
        assert_eq!(read("LED falls"), Ok(("LED", When::Falls)));
        assert_eq!(read(" /Sheet/CS goes high "), Ok(("/Sheet/CS", When::Rises)));
        assert_eq!(read("+3V3 < 3 V"), Ok(("+3V3", When::Below(3.0))));
        assert_eq!(read("+3V3<2.9"), Ok(("+3V3", When::Below(2.9))));
        assert_eq!(read("Net-(U1-FB) above 850mV"), Ok(("Net-(U1-FB)", When::Above(0.85))));
        assert!(read("LED").is_err() && read("LED < red").is_err() && read("LED > 3 A").is_err());
    }

    #[test]
    fn nets_are_found_by_what_people_call_them() {
        let nets = ["", "/LED", "/Power/EN", "/Motor/EN", "+3V3"].map(str::to_owned);
        assert_eq!(find(&nets, "LED"), Ok(1));
        assert_eq!(find(&nets, "led"), Ok(1));
        assert_eq!(find(&nets, "Power/EN"), Ok(2));
        assert!(find(&nets, "EN").unwrap_err().contains("/Motor/EN"));
        assert!(find(&nets, "").is_err());
    }
}
