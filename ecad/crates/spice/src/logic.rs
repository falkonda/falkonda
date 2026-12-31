//! Digital parts: gates and flip-flops, and what joins them to voltages.

/// What a digital node says.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    Low,
    High,
    /// It could be either.
    #[default]
    Unknown,
    /// Nobody drives it.
    Open,
}

impl Level {
    pub fn from_bool(is_high: bool) -> Level {
        if is_high { Level::High } else { Level::Low }
    }

    /// Reads a level as PSpice names it in its models and stimuli.
    pub fn named(name: &str) -> Option<Level> {
        Some(match name {
            "0" => Level::Low,
            "1" => Level::High,
            "x" => Level::Unknown,
            "z" => Level::Open,
            _ => return None,
        })
    }

    pub fn is_known(self) -> bool {
        matches!(self, Level::Low | Level::High)
    }

    pub fn inverted(self) -> Level {
        match self {
            Level::Low => Level::High,
            Level::High => Level::Low,
            _ => Level::Unknown,
        }
    }

    pub fn and(self, other: Level) -> Level {
        match (self, other) {
            (Level::Low, _) | (_, Level::Low) => Level::Low,
            (Level::High, Level::High) => Level::High,
            _ => Level::Unknown,
        }
    }

    pub fn or(self, other: Level) -> Level {
        self.inverted().and(other.inverted()).inverted()
    }

    pub fn xor(self, other: Level) -> Level {
        if self.is_known() && other.is_known() {
            Level::from_bool(self != other)
        } else {
            Level::Unknown
        }
    }
}

/// A digital part, or what joins one to voltages.
#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    /// Reads a voltage. Nodes: the voltage, the low and the high supply, the digital node.
    Sense(Sense),
    /// Makes a voltage. The same nodes.
    Drive(Drive),
    /// Nodes: inputs, outputs, and the high and the low supply if it has one.
    Gate(Box<Gate>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Sense {
    pub bands: Vec<Band>,
    /// Whether the bands are parts of the supply instead of volts.
    pub is_part: bool,
}

/// Voltages that stand for a level. Bands may overlap, then the one stays that it came from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Band {
    /// None between two levels: the level stays as it was.
    pub level: Option<Level>,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Drive {
    /// A resistance to each supply. For a level: how long it takes to get there, in seconds, and the
    /// resistances to the low and the high one.
    Divider(Vec<(Level, f64, [f64; 2])>),
    /// A voltage behind a resistance.
    Source {
        /// Volts for low, high and unknown.
        volts: [f64; 3],
        /// Seconds up and down.
        times: [f64; 2],
        /// Ohms at low and at high.
        ohms: [f64; 2],
    },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Gate {
    pub does: Does,
    pub inputs: usize,
    pub outputs: usize,
    /// The pins that say the opposite.
    pub inverted: Vec<bool>,
    /// The usual ones, and those of the inputs for set and clear.
    pub delays: [Delays; 2],
    /// Whether pulses that are shorter than the delay go lost.
    pub swallows: bool,
    /// The resistance with which it drives low and high. Of several gates on one node the one with
    /// the least wins.
    pub ohms: [f64; 2],
    /// Capacitance of an input and of an output.
    pub load: [f64; 2],
    pub has_supply: bool,
    /// Which of the interfaces of its model it uses.
    pub interface: usize,
}

/// Seconds from an input to the output.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Delays {
    pub rise: f64,
    pub fall: f64,
    pub low_open: f64,
    pub high_open: f64,
    pub open_low: f64,
    pub open_high: f64,
}

impl Delays {
    pub fn new(rise: f64, fall: f64) -> Delays {
        let (low_open, high_open, open_low, open_high) = (rise, fall, fall, rise);
        Delays { rise, fall, low_open, high_open, open_low, open_high }
    }

    pub fn between(&self, from: Level, to: Level) -> f64 {
        match (from, to) {
            (Level::Open, Level::Low) => self.open_low,
            (Level::Open, Level::High) => self.open_high,
            (Level::Low, Level::Open) => self.low_open,
            (Level::High, Level::Open) => self.high_open,
            (_, Level::Open) => self.low_open.max(self.high_open),
            (_, Level::High) => self.rise,
            (_, Level::Low) => self.fall,
            (_, Level::Unknown) => self.rise.min(self.fall),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Does {
    /// Each step makes a further value from the inputs and the steps before.
    Logic {
        steps: Vec<Term>,
        /// Which value each output gives.
        gives: Vec<usize>,
        /// The value that must be high, or the outputs are open.
        enable: Option<usize>,
    },
    /// Inputs: set, clear, clock, then what each bit takes. Outputs: the bits, then the bits the other
    /// way round.
    Flop { takes: Takes, clock: Clock, bits: usize, starts: Level },
    /// Holds its nodes at a level, weakly.
    Pull(Level),
    /// Levels at given times.
    Plays(Plays),
    /// What a formula says.
    Rule(Box<crate::rule::Rule>),
    /// Delays that depend on what changed.
    PinDelays(Box<PinDelays>),
}

/// What the bit of a flip-flop takes at its clock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Takes {
    D,
    /// All J, then all K.
    Jk,
    /// All S, then all R.
    Sr,
    T,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clock {
    Rising,
    Falling,
    Both,
    /// Open as long as it is high.
    High,
    /// Always open.
    Always,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plays {
    pub steps: Vec<(f64, Vec<Level>)>,
    /// From where it begins again after the last step, and how much later each time.
    pub again: Option<(usize, f64)>,
}

/// An expression of levels.
#[derive(Clone, PartialEq, Debug)]
pub enum Term {
    Is(Level),
    /// An input, or behind them a value made before.
    Value(usize),
    Not(Box<Term>),
    And(Vec<Term>),
    Or(Vec<Term>),
    Xor(Vec<Term>),
    /// Whether an input changed no longer ago than this, to high, to low or either way.
    Changed(usize, Option<Level>, f64),
    /// Whether the output goes from one level to another. None stands for any.
    Goes(Option<Level>, Option<Level>),
}

/// How gates see each other's outputs while they calculate.
pub trait Levels {
    fn value(&self, at: usize) -> Level;
    fn changed(&self, _at: usize, _to: Option<Level>, _within: f64) -> bool {
        false
    }
    fn goes(&self, _from: Option<Level>, _to: Option<Level>) -> bool {
        false
    }
}

impl Levels for [Level] {
    fn value(&self, at: usize) -> Level {
        self[at]
    }
}

impl Term {
    pub fn level<L: Levels + ?Sized>(&self, levels: &L) -> Level {
        match self {
            Term::Is(level) => *level,
            Term::Value(at) => match levels.value(*at) {
                Level::Open => Level::Unknown,
                level => level,
            },
            Term::Not(term) => term.level(levels).inverted(),
            Term::And(terms) => {
                terms.iter().fold(Level::High, |all, term| all.and(term.level(levels)))
            }
            Term::Or(terms) => terms.iter().fold(Level::Low, |all, term| all.or(term.level(levels))),
            Term::Xor(terms) => {
                terms.iter().fold(Level::Low, |all, term| all.xor(term.level(levels)))
            }
            Term::Changed(at, to, within) => {
                Level::from_bool(levels.changed(*at, *to, *within))
            }
            Term::Goes(from, to) => Level::from_bool(levels.goes(*from, *to)),
        }
    }

    pub(crate) fn not(self) -> Term {
        match self {
            Term::Not(term) => *term,
            term => Term::Not(Box::new(term)),
        }
    }
}

/// Inputs: what the outputs shall say, then enabling and other nodes to look at.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PinDelays {
    pub steps: Vec<Term>,
    pub pins: Vec<PinDelay>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct PinDelay {
    pub delay: Delay,
    /// The output is open unless this is high.
    pub enable: Option<Term>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Delay {
    Seconds(f64),
    Sum(Vec<Delay>),
    Times(f64, Box<Delay>),
    /// The first case that holds.
    Case(Vec<(Term, Delay)>, Box<Delay>),
}

impl Default for PinDelay {
    fn default() -> PinDelay {
        PinDelay { delay: Delay::Seconds(0.0), enable: None }
    }
}

impl Delay {
    pub fn seconds<L: Levels + ?Sized>(&self, levels: &L) -> f64 {
        match self {
            Delay::Seconds(time) => *time,
            Delay::Sum(all) => all.iter().map(|delay| delay.seconds(levels)).sum(),
            Delay::Times(factor, delay) => factor * delay.seconds(levels),
            Delay::Case(cases, other) => {
                let case = cases.iter().find(|(when, _)| when.level(levels) == Level::High);
                case.map_or(&**other, |(_, delay)| delay).seconds(levels)
            }
        }
    }
}

/// Which of the given delays is used where a model has a shortest, a usual and a longest one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Least,
    Usual,
    Most,
}

impl Pick {
    /// The delay for a shortest, a usual and a longest one of which some may be missing. PSpice takes 0.4
    /// and 1.6 of the usual one for the others.
    pub fn of(self, [least, usual, most]: [Option<f64>; 3]) -> f64 {
        let is_given = |time: &f64| *time >= 0.0;
        let [least, usual, most] =
            [least.filter(is_given), usual.filter(is_given), most.filter(is_given)];
        let middle = usual.or(match (least, most) {
            (Some(least), Some(most)) => Some((least + most) / 2.0),
            (Some(least), None) => Some(least / 0.4),
            (None, most) => most.map(|most| most / 1.6),
        });
        let found = match self {
            Pick::Least => least.or(middle.map(|time| 0.4 * time)),
            Pick::Usual => middle,
            Pick::Most => most.or(middle.map(|time| 1.6 * time)),
        };
        found.unwrap_or(0.0)
    }
}

/// Reads the expressions of `LOGICEXP`, `PINDLY` and `STIM`, which other parts of a netlist don't have.
pub(crate) struct Reader<'a> {
    rest: &'a str,
    /// The names of the inputs and of the values made so far.
    pub names: Vec<String>,
    pub pick: Pick,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str, names: Vec<String>, pick: Pick) -> Reader<'a> {
        Reader { rest: text.trim_start(), names, pick }
    }

    pub fn is_done(&self) -> bool {
        self.rest.is_empty()
    }

    fn takes(&mut self, sign: char) -> bool {
        let found = self.rest.strip_prefix(sign);
        if let Some(rest) = found {
            self.rest = rest.trim_start();
        }
        found.is_some()
    }

    fn expect(&mut self, sign: char) -> Result<(), String> {
        if self.takes(sign) {
            return Ok(());
        }
        let found = self.rest.chars().take(12).collect::<String>();
        Err(format!("expected `{sign}`, found `{found}`"))
    }

    /// The word ahead, without taking it.
    pub fn ahead(&self) -> &'a str {
        let ends = |c: char| c.is_whitespace() || "~&|^(){}=,!'".contains(c);
        &self.rest[..self.rest.find(ends).unwrap_or(self.rest.len())]
    }

    pub fn word(&mut self) -> &'a str {
        let word = self.ahead();
        self.rest = self.rest[word.len()..].trim_start();
        word
    }

    /// Leaves out one sign or one word.
    pub fn skip(&mut self) {
        if self.word().is_empty() {
            let mut rest = self.rest.chars();
            rest.next();
            self.rest = rest.as_str().trim_start();
        }
    }

    fn place(&self, name: &str) -> Result<usize, String> {
        let find = self.names.iter().rposition(|other| other == name);
        find.ok_or_else(|| format!("`{name}` is neither an input nor calculated before"))
    }

    /// `name = { expression }`. The name can be used from then on.
    pub fn assignment(&mut self) -> Result<Term, String> {
        let name = self.word().to_owned();
        self.expect('=')?;
        self.expect('{')?;
        let term = self.any()?;
        self.expect('}')?;
        self.names.push(name);
        Ok(term)
    }

    fn joined(
        &mut self,
        sign: char,
        one: fn(&mut Self) -> Result<Term, String>,
        all: fn(Vec<Term>) -> Term,
    ) -> Result<Term, String> {
        let first = one(self)?;
        let mut terms = vec![first];
        while self.takes(sign) {
            terms.push(one(self)?);
        }
        Ok(if terms.len() == 1 { terms.remove(0) } else { all(terms) })
    }

    fn any(&mut self) -> Result<Term, String> {
        self.joined('|', Self::either, Term::Or)
    }

    fn either(&mut self) -> Result<Term, String> {
        self.joined('^', Self::both, Term::Xor)
    }

    fn both(&mut self) -> Result<Term, String> {
        self.joined('&', Self::one, Term::And)
    }

    fn one(&mut self) -> Result<Term, String> {
        if self.takes('~') {
            return Ok(self.one()?.not());
        }
        if self.takes('(') {
            let term = self.any()?;
            self.expect(')')?;
            return Ok(term);
        }
        if self.takes('\'') {
            return Ok(Term::Is(Level::named(self.word()).unwrap_or_default()));
        }
        let name = self.word();
        if name.is_empty() {
            self.expect('(')?;
        }
        if let Some(to) = name.strip_prefix("changed") {
            self.expect('(')?;
            let input = self.word();
            let at = self.place(input)?;
            let within = if self.takes(',') { self.number()? } else { 0.0 };
            self.expect(')')?;
            let to = match to {
                "_lh" => Some(Level::High),
                "_hl" => Some(Level::Low),
                _ => None,
            };
            return Ok(Term::Changed(at, to, within));
        }
        if let Some(edge) = name.strip_prefix("trn_") {
            let level = |sign: Option<char>| match sign {
                Some('l') => Some(Level::Low),
                Some('h') => Some(Level::High),
                Some('z') => Some(Level::Open),
                _ => None,
            };
            let mut signs = edge.chars();
            return Ok(Term::Goes(level(signs.next()), level(signs.next())));
        }
        if let Some(level) = name.strip_prefix("$d_") {
            return Ok(Term::Is(match level {
                "hi" => Level::High,
                "lo" => Level::Low,
                _ => Level::Unknown,
            }));
        }
        let value = Term::Value(self.place(name)?);
        // Comparisons as in `a != '0`.
        let differs = self.takes('!');
        let is_equal = self.takes('=');
        if differs || is_equal {
            while self.takes('=') {}
            let other = self.one()?;
            let term = Term::Xor(vec![value, other]);
            return Ok(if differs { term } else { term.not() });
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<f64, String> {
        let word = self.word();
        crate::number::word(word).ok_or_else(|| format!("`{word}` is not a number"))
    }

    /// `a b c = { delay }`. Gives the names.
    pub fn delays(&mut self) -> Result<(Vec<&'a str>, Delay), String> {
        let mut names = Vec::new();
        while !self.takes('=') {
            let name = self.word();
            if name.is_empty() && !self.takes(',') {
                self.expect('=')?;
            }
            names.push(name);
        }
        self.expect('{')?;
        let delay = self.delay()?;
        self.expect('}')?;
        Ok((names, delay))
    }

    fn delay(&mut self) -> Result<Delay, String> {
        let mut all = vec![self.delay_part()?];
        while self.takes('+') {
            all.push(self.delay_part()?);
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Delay::Sum(all) })
    }

    fn delay_part(&mut self) -> Result<Delay, String> {
        if self.takes('(') {
            let delay = self.delay()?;
            self.expect(')')?;
            return Ok(delay);
        }
        let word = self.word();
        match word {
            "delay" => {
                self.expect('(')?;
                let mut times = [None; 3];
                for (at, time) in times.iter_mut().enumerate() {
                    if at > 0 {
                        self.takes(',');
                    }
                    *time = Some(self.number()?);
                }
                self.expect(')')?;
                Ok(Delay::Seconds(self.pick.of(times)))
            }
            "case" => {
                self.expect('(')?;
                let mut cases = Vec::new();
                loop {
                    let before = self.rest;
                    if matches!(self.ahead(), "delay" | "case") {
                        let other = self.delay()?;
                        self.takes(',');
                        self.expect(')')?;
                        return Ok(Delay::Case(cases, Box::new(other)));
                    }
                    let when = self.any()?;
                    self.takes(',');
                    cases.push((when, self.delay()?));
                    self.takes(',');
                    if self.takes(')') {
                        // No other case is given.
                        return Ok(Delay::Case(cases, Box::new(Delay::Seconds(0.0))));
                    }
                    if self.rest.len() == before.len() {
                        self.expect(')')?;
                    }
                }
            }
            _ => {
                let number = crate::number::word(word.trim_end_matches('*'))
                    .ok_or_else(|| format!("`{word}` is no delay"))?;
                if word.ends_with('*') || self.takes('*') {
                    return Ok(Delay::Times(number, Box::new(self.delay_part()?)));
                }
                Ok(Delay::Seconds(number))
            }
        }
    }
}

/// What PSpice's `STIM` plays: `0s 0 +10ns 1 repeat 5 times +5ns 0 +5ns 1 endrepeat`.
pub(crate) fn plays(text: &str, width: usize, digits: &str, tick: f64) -> Result<Plays, String> {
    const MOST: usize = 1_000_000;
    let mut plays = Plays::default();
    let mut words = text.split_whitespace().peekable();
    // Places where something is repeated: its place among the words is not known, so the steps are.
    let mut loops: Vec<(String, usize, f64, i64)> = Vec::new();
    let mut now = 0.0;
    let mut value = vec![Level::Unknown; width];
    let again = |plays: &mut Plays, from: usize, start: f64, now: &mut f64, times: i64| {
        let length = *now - start;
        if times < 0 || times as usize * (plays.steps.len() - from) > MOST {
            plays.again = Some((from, length));
            return;
        }
        let round: Vec<_> = plays.steps[from..].to_vec();
        for k in 1..=times {
            let later = |(time, value): &(f64, Vec<Level>)| (time + k as f64 * length, value.clone());
            plays.steps.extend(round.iter().map(later));
        }
        *now += times as f64 * length;
    };
    while let Some(word) = words.next() {
        if plays.again.is_some() {
            break;
        }
        if let Some(name) = word.strip_prefix("label=") {
            loops.push((name.to_owned(), plays.steps.len(), now, 0));
            continue;
        }
        match word {
            "repeat" => {
                let count = words.next().unwrap_or("");
                let times = if count == "forever" { -1 } else { count.parse().unwrap_or(1) };
                words.next_if(|word| *word == "times");
                loops.push((String::new(), plays.steps.len(), now, times));
            }
            "endrepeat" => {
                let (_, from, start, times) = loops.pop().ok_or("`endrepeat` has no `repeat`")?;
                let times = if times < 0 { -1 } else { times - 1 };
                again(&mut plays, from, start, &mut now, times);
            }
            _ => {
                let is_later = word.starts_with('+');
                let (time, unit) = crate::number::number(word.trim_start_matches('+'))
                    .map(|(time, end)| (time, &word.trim_start_matches('+')[..end]))
                    .ok_or_else(|| format!("`{word}` is no time"))?;
                // Without a unit, or with `c`, it counts steps.
                let time = if unit.ends_with('s') { time } else { time * tick };
                now = if is_later { now + time } else { time };
                let what = words.next().ok_or("a value is missing at the end")?;
                match what {
                    "goto" => {
                        let name = words.next().unwrap_or("");
                        let times = words.next().and_then(|n| n.parse().ok()).unwrap_or(-1);
                        words.next_if(|word| *word == "times");
                        let found = loops.iter().rev().find(|(label, ..)| label == name);
                        let (_, from, start, _) =
                            found.ok_or_else(|| format!("there is no label `{name}`"))?;
                        let (from, start) = (*from, *start);
                        again(&mut plays, from, start, &mut now, times);
                        continue;
                    }
                    "incr" | "decr" => {
                        words.next_if(|word| *word == "by");
                        let by: u64 = words.next().and_then(|n| n.parse().ok()).unwrap_or(1);
                        count(&mut value, by, what == "incr");
                    }
                    _ => value = levels(what, width, digits)?,
                }
                plays.steps.push((now, value.clone()));
            }
        }
    }
    Ok(plays)
}

/// Adds to a number whose highest bit comes first.
fn count(value: &mut [Level], by: u64, is_up: bool) {
    if !value.iter().all(|level| level.is_known()) {
        value.fill(Level::Unknown);
        return;
    }
    let old = value.iter().fold(0_u64, |n, level| n << 1 | u64::from(*level == Level::High));
    let new = if is_up { old.wrapping_add(by) } else { old.wrapping_sub(by) };
    for (at, level) in value.iter_mut().rev().enumerate() {
        *level = Level::from_bool(new >> at & 1 == 1);
    }
}

/// Reads `01xz`, or digits of which each stands for as many bits as `digits` says: 1, 3 or 4.
fn levels(word: &str, width: usize, digits: &str) -> Result<Vec<Level>, String> {
    let sizes: Vec<usize> = digits.bytes().map(|b| usize::from(b.saturating_sub(b'0'))).collect();
    let mut levels = Vec::new();
    for (at, sign) in word.chars().enumerate() {
        let bits = sizes.get(at).copied().filter(|bits| *bits > 0).unwrap_or(1);
        match (Level::named(&sign.to_string()), sign.to_digit(16)) {
            (_, Some(digit)) => levels
                .extend((0..bits).rev().map(|bit| Level::from_bool(digit >> bit & 1 == 1))),
            // Rising and falling count as what they come from.
            (level, None) => {
                let level = match sign {
                    'r' => Level::Low,
                    'f' => Level::High,
                    _ => level.ok_or_else(|| format!("`{word}` is no value"))?,
                };
                levels.extend(std::iter::repeat_n(level, bits));
            }
        }
    }
    if levels.len() != width {
        return Err(format!("`{word}` has {} bits instead of {width}", levels.len()));
    }
    Ok(levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_of_levels() {
        let names = ["a", "b", "c/d"].map(str::to_owned).to_vec();
        let mut reader = Reader::new("t = { ~a & b | c/d ^ b } o = {~(t)}", names, Pick::Usual);
        let steps = [reader.assignment().unwrap(), reader.assignment().unwrap()];
        assert!(reader.is_done());
        for bits in 0..8 {
            let [a, b, c] = [bits & 1, bits >> 1 & 1, bits >> 2 & 1].map(|bit| bit == 1);
            let mut levels = [a, b, c].map(Level::from_bool).to_vec();
            for step in &steps {
                levels.push(step.level(levels.as_slice()));
            }
            let t = !a & b | (c ^ b);
            assert_eq!(levels[3..], [Level::from_bool(t), Level::from_bool(!t)]);
        }
    }

    #[test]
    fn delays_by_case() {
        let text = "q r = { case(changed_lh(clk,0) & trn_lh, delay(-1,10ns,20ns), \
                    trn_z$, delay(4n,-1,-1), delay(-1,-1,16ns)) + 1ns }";
        let mut reader = Reader::new(text, vec!["clk".to_owned()], Pick::Usual);
        let (names, delay) = reader.delays().unwrap();
        assert_eq!(names, ["q", "r"]);
        struct Now(bool, Level, Level);
        impl Levels for Now {
            fn value(&self, _: usize) -> Level {
                Level::High
            }
            fn changed(&self, _: usize, _: Option<Level>, _: f64) -> bool {
                self.0
            }
            fn goes(&self, from: Option<Level>, to: Option<Level>) -> bool {
                from.is_none_or(|l| l == self.1) && to.is_none_or(|l| l == self.2)
            }
        }
        let time = |now: Now| (delay.seconds(&now) * 1e10).round() / 10.0;
        assert_eq!(time(Now(true, Level::Low, Level::High)), 11.0);
        assert_eq!(time(Now(false, Level::Open, Level::High)), 11.0);
        assert_eq!(time(Now(false, Level::High, Level::Low)), 11.0);
        assert_eq!(Pick::Most.of([None, Some(10.0), None]), 16.0);
    }

    #[test]
    fn stimuli() {
        let text = "0s 00 label=a +5n 01 +5n 10 +5n goto a 2 times +1u z1 +1s incr by 1";
        let all = plays(text, 2, "11", 1.0).unwrap();
        let times: Vec<f64> = all.steps.iter().map(|step| (step.0 * 1e9).round()).collect();
        assert_eq!(times[..7], [0.0, 5.0, 10.0, 20.0, 25.0, 35.0, 40.0]);
        assert!(all.again.is_none() && all.steps.len() == 9);
        let ever = plays("0s 0 repeat forever +5ns 1 +5ns 0 endrepeat", 1, "1", 1.0).unwrap();
        assert_eq!(ever.again.map(|(from, by)| (from, (by * 1e9).round())), Some((1, 10.0)));
    }
}
