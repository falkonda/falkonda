//! Reads out what lines say to each other: serial ports, I²C and SPI. Nobody has to tell which line is which or how
//! fast it is: only what makes sense as a whole is taken.

use ecad_say::{Said, say, word};
use crate::curve::Curve;
use crate::shape::Shape;

const PACES: [f64; 21] = [
    300.0, 600.0, 1200.0, 2400.0, 4800.0, 9600.0, 14400.0, 19200.0, 28800.0, 31250.0, 38400.0, 57600.0, 74880.0, 115_200.0, 230_400.0, 250_000.0,
    460_800.0, 500_000.0, 921_600.0, 1e6, 2e6,
];
/// How many of the frames may be wrong before it is taken for something else.
const WRONG: f64 = 0.06;
/// Frames that make a serial port, if its name doesn't say it.
const FRAMES: usize = 3;
/// How far an edge may lie beside the pace, in bits. A clock may be off by 3 %.
const BESIDE: f64 = 0.3;
/// Lines that are tried with each other.
const LINES: usize = 40;
/// So many times the usual turn of a clock without an edge is a pause.
const PAUSE: f64 = 3.0;

/// A line as high and low.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Logic {
    pub name: String,
    first: bool,
    edges: Vec<(f64, bool)>,
    end: f64,
}

/// Something that was said at once: a letter, or all between start and stop.
#[derive(Clone, PartialEq, Debug)]
pub struct Word {
    pub from: f64,
    pub to: f64,
    pub text: String,
    /// The letter of a serial port.
    pub byte: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Serial,
    I2c,
    Spi,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Bus {
    pub kind: Kind,
    /// By their places among the lines, in the order that [`Bus::roles`] names them.
    pub lines: Vec<usize>,
    /// `115200 baud, 8 bits, no parity`
    pub says: Said,
    pub words: Vec<Word>,
}

impl Logic {
    /// When it changes, and whether it is high then.
    pub fn edges(&self) -> &[(f64, bool)] {
        &self.edges
    }

    /// A curve is high above the middle of its two heights.
    pub fn of(name: &str, curve: &Curve) -> Logic {
        let (from, to) = curve.span();
        let shape = Shape::of(curve, from, to);
        let first = curve.values.first().is_some_and(|v| f64::from(*v) > (shape.low + shape.high) / 2.0);
        Logic { name: name.to_owned(), first, edges: shape.edges, end: to }
    }

    fn at(&self, t: f64) -> bool {
        match self.edges.partition_point(|e| e.0 <= t) {
            0 => self.first,
            i => self.edges[i - 1].1,
        }
    }

    fn is_called(&self, names: &[&str]) -> bool {
        let own = self.name.to_uppercase();
        names.iter().any(|n| own.contains(n))
    }
}

impl Bus {
    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Serial => word!("Serial port"),
            Kind::I2c => "I²C",
            Kind::Spi => "SPI",
        }
    }

    /// What each of its lines does.
    pub fn roles(&self) -> &'static [&'static str] {
        match self.kind {
            Kind::Serial => &["data"],
            Kind::I2c => &["clock", "data"],
            Kind::Spi => &["clock", "data", "data", "select"],
        }
    }

    /// What it says for a person, with the time: letters of a serial port are put together.
    pub fn told(&self) -> Vec<(f64, String)> {
        if self.kind != Kind::Serial {
            return self.words.iter().map(|w| (w.from, w.text.clone())).collect();
        }
        let mut out: Vec<(f64, Vec<u8>)> = Vec::new();
        let mut last: Option<&Word> = None;
        for w in &self.words {
            let is_new = last.is_none_or(|l| l.byte == Some(b'\n') || w.from - l.to > 20.0 * (w.to - w.from));
            if is_new {
                out.push((w.from, Vec::new()));
            }
            if let Some(line) = out.last_mut() {
                line.1.extend(w.byte);
            }
            last = Some(w);
        }
        let read = |all: Vec<u8>| {
            let is_text = all.iter().filter(|b| (b' '..=b'~').contains(b) || b"\r\n\t".contains(b)).count() * 10 >= all.len() * 9;
            match is_text {
                true => format!("\"{}\"", String::from_utf8_lossy(&all).trim_end().escape_debug()),
                false => hex(&all),
            }
        };
        out.into_iter().map(|(t, all)| (t, read(all))).collect()
    }
}

fn hex(all: &[u8]) -> String {
    all.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Finds all buses among lines.
pub fn find(lines: &[Logic]) -> Vec<Bus> {
    let mut out: Vec<Bus> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    let live: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].edges.len() > 3).take(LINES).collect();
    // Pairs whose names say it come first.
    let mut pairs: Vec<(usize, usize)> = live.iter().flat_map(|a| live.iter().map(move |b| (*a, *b))).filter(|(a, b)| a != b).collect();
    let is_named = |p: &(usize, usize)| lines[p.0].is_called(&["SCL"]) && lines[p.1].is_called(&["SDA"]);
    pairs.sort_by_key(|p| !is_named(p));
    for (a, b) in pairs {
        if used.contains(&a) || used.contains(&b) {
            continue;
        }
        if let Some(bus) = i2c(lines, a, b) {
            used.extend([a, b]);
            out.push(bus);
        }
    }
    for clock in &live {
        if used.contains(clock) {
            continue;
        }
        let others: Vec<usize> = (0..lines.len()).filter(|i| i != clock && !used.contains(i)).collect();
        if let Some(bus) = spi(lines, *clock, &others) {
            used.extend(&bus.lines);
            out.push(bus);
        }
    }
    for i in live {
        if !used.contains(&i) {
            out.extend(serial(lines, i));
        }
    }
    out
}

struct Frames {
    words: Vec<Word>,
    wrong: usize,
}

/// The part of a turn of the clock that data may seem to change before the clock falls.
const HOLDS: f64 = 0.05;

/// Reads letters with so many seconds for a bit. `parity` is what the count of ones has to be, if there is such a bit.
fn frames(line: &Logic, bit: f64, parity: Option<bool>) -> Frames {
    let mut out = Frames { words: Vec::new(), wrong: 0 };
    let long = if parity.is_some() { 10.5 } else { 9.5 };
    let mut free = f64::NEG_INFINITY;
    for (i, (t, is_up)) in line.edges.iter().enumerate() {
        if *is_up || *t < free {
            continue;
        }
        if t + long * bit > line.end {
            break;
        }
        let is_beside = |e: &(f64, bool)| {
            let place = (e.0 - t) / bit;
            // One that rises at once again begins no letter.
            (place - place.round()).abs() > BESIDE || place < 0.5
        };
        let inside = line.edges[i + 1..].iter().take_while(|e| e.0 < t + (long - 0.2) * bit);
        let is_off = inside.clone().any(is_beside);
        let byte = (0..8).fold(0u8, |all, k| all | u8::from(line.at(t + bit * (1.5 + f64::from(k)))) << k);
        let is_even = parity.is_none_or(|odd| ((byte.count_ones() + u32::from(line.at(t + bit * 9.5))) % 2 == 1) == odd);
        let is_right = !is_off && is_even && line.at(t + bit * long) && !line.at(t + 0.5 * bit);
        if is_right {
            out.words.push(Word { from: *t, to: t + (long + 0.5) * bit, text: format!("{byte:02X}"), byte: Some(byte) });
            free = t + (long - 0.2) * bit;
        } else {
            out.wrong += 1;
        }
    }
    out
}

fn serial(lines: &[Logic], at: usize) -> Option<Bus> {
    let line = &lines[at];
    let is_named = line.is_called(&["TX", "RX", "UART", "SERIAL", "TXD", "RXD"]);
    let need = if is_named { 1 } else { FRAMES };
    // Another pace than the usual ones is as short as its shortest pulses.
    let mut pulses: Vec<f64> = line.edges.windows(2).map(|w| w[1].0 - w[0].0).collect();
    pulses.sort_by(f64::total_cmp);
    let own = pulses.get(pulses.len() / 50).map(|p| 1.0 / p).filter(|p| p.is_finite());
    let fits = |pace: f64| {
        let is_good = |f: &Frames| f.words.len() >= need && f.wrong as f64 <= WRONG * (f.words.len() + f.wrong) as f64;
        let all = [(None, say!("no parity")), (Some(false), say!("even parity")), (Some(true), say!("odd parity"))];
        all.into_iter().map(|(p, says)| (frames(line, 1.0 / pace, p), says)).find(|(f, _)| is_good(f))
    };
    // The slowest one that explains every edge.
    let (pace, (found, says)) = PACES.iter().copied().chain(own).find_map(|p| Some((p, fits(p)?)))?;
    // A clock looks like the same letter all the time.
    let first = found.words.first()?.byte;
    if !is_named && found.words.iter().all(|w| w.byte == first) {
        return None;
    }
    let says = say!("{} baud, 8 bits, {says}", pace.round());
    Some(Bus { kind: Kind::Serial, lines: vec![at], says, words: found.words })
}

fn i2c(lines: &[Logic], clock: usize, data: usize) -> Option<Bus> {
    let (scl, sda) = (&lines[clock], &lines[data]);
    // What samples round, or a slow edge delays, may put the data a bit before the falling clock that lets it change.
    // Who begins a message waits far longer than that.
    let mut rounds: Vec<f64> = scl.edges.windows(3).map(|w| w[2].0 - w[0].0).collect();
    let middle = rounds.len() / 2;
    let early = if rounds.is_empty() { 0.0 } else { HOLDS * *rounds.select_nth_unstable_by(middle, f64::total_cmp).1 };
    let mut all: Vec<(f64, bool, bool)> = scl.edges.iter().map(|e| (if e.1 { e.0 } else { e.0 - early }, true, e.1)).chain(sda.edges.iter().map(|e| (e.0, false, e.1))).collect();
    // At the same moment, the clock falls before the data changes, and rises after it.
    let place = |e: &(f64, bool, bool)| match (e.1, e.2) {
        (true, false) => 0,
        (false, _) => 1,
        (true, true) => 2,
    };
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(place(a).cmp(&place(b))));
    let (mut c, mut d) = (scl.first, sda.first);
    let mut words: Vec<Word> = Vec::new();
    let (mut whole, mut torn) = (0, 0);
    let mut open: Option<(f64, Vec<(u8, bool)>, u16, u32)> = None;
    let mut pending: Option<Word> = None;
    let mut turns = Vec::new();
    let mut rose = None;
    for (t, is_clock, is_up) in all {
        if is_clock {
            c = is_up;
            if is_up {
                if let Some(before) = rose {
                    turns.push(t - before);
                }
                rose = Some(t);
                if let Some((_, bytes, bits, count)) = &mut open {
                    *bits = *bits << 1 | u16::from(d);
                    *count += 1;
                    if *count == 9 {
                        bytes.push(((*bits >> 1) as u8, *bits & 1 == 0));
                        (*bits, *count) = (0, 0);
                    }
                }
            }
            continue;
        }
        d = is_up;
        if !c {
            continue;
        }
        // The clock is high, so this is a start or a stop. The clock rose once more for it.
        if let Some((from, bytes, _, count)) = open.take() {
            if count <= 1 && !bytes.is_empty() {
                whole += 1;
                let (first, rest) = (bytes[0], &bytes[1..]);
                let way = if first.0 & 1 == 1 { "read" } else { "write" };
                let mut text = format!("{way} 0x{:02X}", first.0 >> 1);
                if !first.1 {
                    text += ", nobody answers";
                }
                if !rest.is_empty() {
                    let own: Vec<u8> = rest.iter().map(|b| b.0).collect();
                    text += &format!(": {}", hex(&own));
                }
                match &mut pending {
                    Some(word) => (word.text, word.to) = (format!("{}, {text}", word.text), t),
                    None => pending = Some(Word { from, to: t, text, byte: None }),
                }
            } else {
                torn += 1;
            }
        }
        if is_up {
            words.extend(pending.take());
        } else {
            open = Some((t, Vec::new(), 0, 0));
        }
    }
    words.extend(pending);
    if whole == 0 || torn * 5 > whole {
        return None;
    }
    turns.sort_by(f64::total_cmp);
    let says = turns.get(turns.len() / 2).map_or(Said::default(), |t| paced(1.0 / t));
    Some(Bus { kind: Kind::I2c, lines: vec![clock, data], says, words })
}

fn paced(hertz: f64) -> Said {
    match hertz {
        h if h >= 0.9995e6 => Said::measure(format!("{} MHz", crate::why::three(h * 1e-6))),
        h if h >= 999.5 => Said::measure(format!("{} kHz", crate::why::three(h * 1e-3))),
        h => Said::measure(format!("{} Hz", crate::why::three(h))),
    }
}

fn spi(lines: &[Logic], clock: usize, others: &[usize]) -> Option<Bus> {
    let clk = &lines[clock];
    if clk.edges.len() < 16 {
        return None;
    }
    let mut gaps: Vec<f64> = clk.edges.windows(2).map(|w| w[1].0 - w[0].0).collect();
    gaps.sort_by(f64::total_cmp);
    let half = gaps[gaps.len() / 2];
    // Runs of the clock between pauses.
    let mut runs: Vec<Vec<(f64, bool)>> = vec![Vec::new()];
    for e in &clk.edges {
        let is_far = runs.last().and_then(|r| r.last()).is_some_and(|l| e.0 - l.0 > 2.0 * PAUSE * half);
        if is_far {
            runs.push(Vec::new());
        }
        if let Some(run) = runs.last_mut() {
            run.push(*e);
        }
    }
    // One that never pauses is no clock of such a bus. The first and the last run may be cut off.
    if runs.len() < 2 || runs.iter().any(|r| r[0].1 != runs[0][0].1) {
        return None;
    }
    let is_whole = |r: &&Vec<(f64, bool)>| r.len() % 16 == 0;
    if runs.iter().filter(is_whole).count() * 10 < runs.len() * 9 {
        return None;
    }
    // Low for all of each run and high in between.
    let selects = |i: &&usize| {
        let l = &lines[**i];
        let holds = |r: &Vec<(f64, bool)>| !l.at(r[0].0) && !l.at(r[r.len() - 1].0) && {
            let after = l.edges.partition_point(|e| e.0 <= r[0].0);
            l.edges.get(after).is_none_or(|e| e.0 >= r[r.len() - 1].0)
        };
        l.edges.len() > 1 && runs.iter().all(holds)
    };
    let select = others.iter().filter(selects).min_by_key(|i| !lines[**i].is_called(&["CS", "SS", "SEL", "NSS"])).copied();
    // Data changes at one edge of the clock and is read at the other.
    let near = |t: f64| {
        let i = clk.edges.partition_point(|e| e.0 <= t + 0.1 * half);
        i.checked_sub(1).map(|i| clk.edges[i]).filter(|e| t - e.0 < 0.8 * half)
    };
    let within = |t: f64| {
        let after = runs.partition_point(|r| r[0].0 + 0.1 * half < t);
        after.checked_sub(1).is_some_and(|i| t < runs[i][runs[i].len() - 1].0)
    };
    let mut data: Vec<(usize, usize, usize)> = Vec::new();
    for i in others.iter().filter(|i| Some(**i) != select) {
        let own: Vec<f64> = lines[*i].edges.iter().map(|e| e.0).filter(|t| within(*t)).collect();
        let ups = own.iter().filter(|t| near(**t).is_some_and(|e| e.1)).count();
        let downs = own.iter().filter(|t| near(**t).is_some_and(|e| !e.1)).count();
        if own.len() >= 2 && ups.max(downs) * 10 >= own.len() * 9 {
            data.push((*i, ups, downs));
        }
    }
    if data.is_empty() {
        return None;
    }
    let is_out = |i: usize| lines[i].is_called(&["MOSI", "SDO", "COPI", "DOUT", "SDI", "DIN"]);
    data.sort_by_key(|d| (!is_out(d.0), d.0));
    data.truncate(2);
    let at_rise = data.iter().map(|d| d.2).sum::<usize>() >= data.iter().map(|d| d.1).sum::<usize>();
    let read = |run: &Vec<(f64, bool)>| {
        let of = |i: usize| {
            let bits: Vec<bool> = run.iter().filter(|e| e.1 == at_rise).map(|e| lines[i].at(e.0 - 0.05 * half)).collect();
            hex(&bits.chunks_exact(8).map(|c| c.iter().fold(0, |b, v| b << 1 | u8::from(*v))).collect::<Vec<u8>>())
        };
        let text = data.iter().map(|d| format!("{} {}", lines[d.0].name, of(d.0))).collect::<Vec<_>>().join(", ");
        Word { from: run[0].0, to: run[run.len() - 1].0, text, byte: None }
    };
    let words = runs.iter().filter(is_whole).map(read).collect();
    let says = say!("{}, read when the clock {}", paced(0.5 / half), if at_rise { say!("rises") } else { say!("falls") });
    let lines = std::iter::once(clock).chain(data.iter().map(|d| d.0)).chain(select).collect();
    Some(Bus { kind: Kind::Spi, lines, says, words })
}

/// The first words that differ between what was measured and what was simulated: the measured one and the simulated
/// one, if there is one at that time. Both have the same time. How many were compared comes with it.
pub fn differs<'a>(measured: &'a [Word], simulated: &'a [Word], along: (f64, f64)) -> (usize, Option<(Option<&'a Word>, Option<&'a Word>)>) {
    let within = |w: &&Word| w.from >= along.0 && w.to <= along.1;
    let mut own = simulated.iter().filter(within).peekable();
    let mut count = 0;
    for w in measured.iter().filter(within) {
        let half = (w.to - w.from) / 2.0;
        // One that has no partner was not said here.
        if let Some(s) = own.next_if(|s| s.from < w.from - half) {
            return (count, Some((None, Some(s))));
        }
        match own.next_if(|s| s.from <= w.from + half) {
            Some(s) if s.text == w.text => count += 1,
            s => return (count, Some((Some(w), s))),
        }
    }
    (count, own.next().map(|s| (None, Some(s))))
}
