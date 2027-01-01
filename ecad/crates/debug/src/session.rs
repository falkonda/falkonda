//! A debugger at a processor, in the language that gdb speaks over a wire: "Remote Serial Protocol" in its manual.
//! Written from that description.

use crate::eyes::Eyes;
use ecad_bench::{Core, Family, Firmware, Halt, Live, Stopped};
use std::collections::BTreeSet;
use std::fmt::Write;

/// The longest thing that a debugger may say at once, in bytes.
const LONGEST: usize = 0x4000;
/// What a stopped program is told to have got: a break, or somebody's wish.
const TRAP: u8 = 5;
const WISH: u8 = 2;

/// A debugger that has joined.
pub(crate) struct Session {
    part: u32,
    heard: Vec<u8>,
    pub out: Vec<u8>,
    /// Each thing is confirmed, until it says that this isn't needed.
    confirms: bool,
    /// It let the program go, and waits for it to stop.
    pub is_running: bool,
    /// The processor that it looks at, of those in the chip.
    core: usize,
    stops: BTreeSet<u32>,
    watched: Vec<(u32, u32)>,
    /// A program that it writes into the flash.
    flash: Vec<(u32, Vec<u8>)>,
    /// The last answer, should it get lost.
    last: Vec<u8>,
    pub is_over: bool,
}

/// What a debugger wants a processor to do.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Runs,
    Steps(u32, u32),
}

impl Session {
    /// The program stands from now on, as at any probe.
    pub fn new(part: u32, live: &mut Live) -> Session {
        live.debug(part, true);
        live.pause();
        if let Some(core) = live.core(part) {
            core.probe_mut().stop_at(Vec::new());
            core.probe_mut().run();
        }
        Session {
            part,
            heard: Vec::new(),
            out: Vec::new(),
            confirms: true,
            is_running: false,
            core: 0,
            stops: BTreeSet::new(),
            watched: Vec::new(),
            flash: Vec::new(),
            last: Vec::new(),
            is_over: false,
        }
    }

    /// Nothing stops the program any more.
    pub fn leave(&mut self, live: &mut Live, eyes: &Eyes) {
        live.debug(self.part, false);
        if !eyes.all.is_empty() {
            live.debug(self.part, true);
        }
        self.is_running = true;
    }

    /// Brings back what a new program has lost.
    fn arm(&self, live: &mut Live) {
        if let Some(core) = live.core(self.part) {
            if !core.probe().is_on || !core.probe().stops().iter().eq(self.stops.iter()) {
                core.probe_mut().is_on = true;
                core.probe_mut().stop_at(self.stops.iter().copied().collect());
            }
            if core.probe().watched() != self.watched {
                core.watch_memory(self.watched.clone());
            }
        }
    }

    /// Tells the debugger if the program stands now.
    pub fn looks(&mut self, live: &mut Live, eyes: &Eyes) {
        self.arm(live);
        if self.is_running && !live.stands().is_empty() {
            self.is_running = false;
            // Why, if it isn't the program of this one.
            for stands in live.stands() {
                if let Stopped::Eye(id) = stands
                    && let Some(own) = eyes.by_id(*id)
                {
                    let text = format!("The board stands still: {}\n", own.text());
                    self.say(&text);
                }
            }
            let answer = self.why(live, WISH);
            self.answer(answer.as_bytes());
        }
    }

    /// Why the program stands, as gdb wants it.
    fn why(&mut self, live: &mut Live, otherwise: u8) -> String {
        let own = live.stands().iter().find_map(|s| match s {
            Stopped::Program { part, core, halt } if *part == self.part => Some((*core, *halt)),
            _ => None,
        });
        let is_eye = live.stands().iter().any(|s| matches!(s, Stopped::Eye(_)));
        if let Some((core, _)) = own {
            self.core = core;
        }
        let signal = if own.is_some() || is_eye { TRAP } else { otherwise };
        let mut out = format!("T{signal:02x}");
        if let Some((_, Halt::Changed(at))) = own {
            let _ = write!(out, "watch:{at:x};");
        }
        let which = self.core;
        let _ = write!(out, "thread:{:x};", which + 1);
        out
    }

    /// Words for the person at the debugger.
    fn say(&mut self, text: &str) {
        let hex: String = text.bytes().map(|b| format!("{b:02x}")).collect();
        self.answer(format!("O{hex}").as_bytes());
    }

    fn answer(&mut self, body: &[u8]) {
        let from = self.out.len();
        self.out.push(b'$');
        for &b in body {
            if matches!(b, b'$' | b'#' | b'}' | b'*') {
                self.out.extend([b'}', b ^ 0x20]);
            } else {
                self.out.push(b);
            }
        }
        let sum = self.out[from + 1..].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        self.out.extend(format!("#{sum:02x}").bytes());
        self.last = self.out[from..].to_vec();
    }

    pub fn hear(&mut self, bytes: &[u8], live: &mut Live, eyes: &mut Eyes) {
        self.heard.extend(bytes);
        while let Some(&first) = self.heard.first() {
            match first {
                b'$' => {
                    let Some(end) = self.heard.iter().position(|b| *b == b'#') else {
                        // Nobody says so much.
                        self.is_over |= self.heard.len() > 4 * LONGEST;
                        return;
                    };
                    if self.heard.len() < end + 3 {
                        return;
                    }
                    let all: Vec<u8> = self.heard.drain(..end + 3).collect();
                    let body = &all[1..end];
                    let sum = body.iter().fold(0u8, |s, b| s.wrapping_add(*b));
                    let is_right = number(&all[end + 1..]) == Some(sum.into());
                    if self.confirms {
                        self.out.push(if is_right { b'+' } else { b'-' });
                    }
                    if is_right || !self.confirms {
                        self.packet(&plain(body), live, eyes);
                    }
                }
                // Control and C: the program should stop.
                3 => {
                    self.heard.remove(0);
                    if self.is_running {
                        live.pause();
                        self.looks(live, eyes);
                    }
                }
                b'-' => {
                    self.heard.remove(0);
                    self.out.extend_from_slice(&self.last.clone());
                }
                _ => drop(self.heard.remove(0)),
            }
        }
    }

    fn packet(&mut self, body: &[u8], live: &mut Live, eyes: &mut Eyes) {
        let text = String::from_utf8_lossy(body).into_owned();
        if let Some(rest) = body.strip_prefix(b"vFlashWrite:") {
            let answer = match rest.iter().position(|b| *b == b':') {
                Some(k) if number(&rest[..k]).is_some() => {
                    self.flash.push((number(&rest[..k]).unwrap_or(0), rest[k + 1..].to_vec()));
                    "OK"
                }
                _ => "E01",
            };
            return self.answer(answer.as_bytes());
        }
        if let Some(rest) = body.strip_prefix(b"X") {
            let split = rest.iter().position(|b| *b == b':');
            let done = split.and_then(|k| {
                let (at, _) = pair(&text[1..=k])?;
                Some(rest.len() == k + 1 || live.core_to_change(self.part)?.poke(self.core, at, &rest[k + 1..]))
            });
            return self.answer(if done == Some(true) { b"OK" } else { b"E0e" });
        }
        if let Some(command) = text.strip_prefix("qRcmd,") {
            let command = bytes(command).map(|b| String::from_utf8_lossy(&b).trim().to_owned());
            let said = command.map_or("This can't be read.".to_owned(), |c| self.command(&c, live, eyes));
            if !said.is_empty() {
                self.say(&format!("{said}\n"));
            }
            return self.answer(b"OK");
        }
        if let Some(answer) = self.asked(&text, live) {
            self.answer(answer.as_bytes());
        }
    }

    /// The answer to everything that is plain text. None while the program runs: that comes when it stands.
    fn asked(&mut self, text: &str, live: &mut Live) -> Option<String> {
        let ok = || Some("OK".to_owned());
        let wrong = || Some("E01".to_owned());
        let Some(family) = live.core(self.part).map(|c| c.family().0) else { return wrong() };
        let count = live.core(self.part).map_or(1, |c| c.count());
        let (first, rest) = (text.chars().next().unwrap_or(' '), text.get(1..).unwrap_or(""));
        match first {
            '?' => return Some(self.why(live, TRAP)),
            'g' => {
                let all = live.core(self.part)?.registers(self.core);
                return Some(all.iter().map(|r| hex(r.value, r.bits)).collect());
            }
            'G' => {
                let Some(new) = bytes(rest) else { return wrong() };
                let core = live.core_to_change(self.part)?;
                let mut from = 0;
                for (k, r) in core.registers(self.core).iter().enumerate() {
                    let size = usize::from(r.bits / 8);
                    let Some(own) = new.get(from..from + size) else { break };
                    let value = own.iter().rev().fold(0, |all, b| all << 8 | u64::from(*b));
                    // The program counter wakes one that sleeps, so it is only written if it is another.
                    if value != r.value {
                        core.set_register(self.core, k, value);
                    }
                    from += size;
                }
                return ok();
            }
            'p' => {
                let which = number(rest.as_bytes())? as usize;
                let all = live.core(self.part)?.registers(self.core);
                return Some(all.get(which).map_or("E01".to_owned(), |r| hex(r.value, r.bits)));
            }
            'P' => {
                let (which, value) = rest.split_once('=')?;
                let (Some(which), Some(value)) = (number(which.as_bytes()), bytes(value)) else { return wrong() };
                let value = value.iter().take(8).rev().fold(0, |all, b| all << 8 | u64::from(*b));
                let core = live.core_to_change(self.part)?;
                if which as usize >= core.registers(self.core).len() {
                    return wrong();
                }
                core.set_register(self.core, which as usize, value);
                return ok();
            }
            'm' => {
                let Some((at, count)) = pair(rest) else { return wrong() };
                let count = count.min(LONGEST as u32 / 2 - 8);
                let core = live.core(self.part)?;
                let all = core.peek(self.core, at, count).or_else(|| {
                    // As much as there is.
                    let most = (1..count).take_while(|k| core.peek(self.core, at.wrapping_add(k - 1), 1).is_some()).last()?;
                    core.peek(self.core, at, most)
                });
                return Some(all.map_or("E0e".to_owned(), |a| a.iter().map(|b| format!("{b:02x}")).collect()));
            }
            'M' => {
                let (place, new) = rest.split_once(':')?;
                let (Some((at, _)), Some(new)) = (pair(place), bytes(new)) else { return wrong() };
                let done = live.core_to_change(self.part)?.poke(self.core, at, &new);
                return if done { ok() } else { Some("E0e".to_owned()) };
            }
            'Z' | 'z' => return Some(self.stop_at(first == 'Z', rest, live)),
            'H' => {
                let who = rest.get(1..).unwrap_or("");
                if let Some(k) = number(who.as_bytes()).filter(|k| (1..=count as u32).contains(k)) {
                    self.core = k as usize - 1;
                }
                return ok();
            }
            'T' => {
                let is_there = number(rest.as_bytes()).is_some_and(|k| (1..=count as u32).contains(&k));
                return if is_there { ok() } else { wrong() };
            }
            'c' | 'C' => return self.go_on(vec![(Act::Runs, None)], live),
            's' | 'S' => return self.go_on(vec![(Act::Steps(0, 0), Some(self.core))], live),
            'D' => {
                self.is_over = true;
                return ok();
            }
            'k' => {
                self.is_over = true;
                return None;
            }
            _ => {}
        }
        if let Some(acts) = text.strip_prefix("vCont;") {
            let Some(acts) = acts.split(';').map(act).collect() else { return wrong() };
            return self.go_on(acts, live);
        }
        if let Some(rest) = text.strip_prefix("qXfer:") {
            let parts: Vec<&str> = rest.split(':').collect();
            let whole = match parts[..] {
                ["features", "read", "target.xml", _] => target(live.core(self.part)?),
                ["memory-map", "read", "", _] => memory(live.flash(self.part)),
                _ => return Some(String::new()),
            };
            let Some((from, count)) = parts.last().and_then(|p| pair(p)) else { return wrong() };
            let from = (from as usize).min(whole.len());
            let to = (from + (count as usize).min(LONGEST - 8)).min(whole.len());
            return Some(format!("{}{}", if to == whole.len() { 'l' } else { 'm' }, &whole[from..to]));
        }
        if text.starts_with("qSupported") {
            let more = match family {
                Family::Avr => "",
                _ => ";qXfer:features:read+",
            };
            return Some(format!("PacketSize={LONGEST:x};QStartNoAckMode+;vContSupported+;qXfer:memory-map:read+{more}"));
        }
        if text.starts_with("qThreadExtraInfo,") {
            let name = live.processors().into_iter().find(|p| p.part == self.part).map_or("", |p| p.name);
            let which = number(text.rsplit(',').next()?.as_bytes()).unwrap_or(1).saturating_sub(1);
            let text = if count > 1 { format!("{name}, processor {which}") } else { name.to_owned() };
            return Some(text.bytes().map(|b| format!("{b:02x}")).collect());
        }
        if text.starts_with("vFlashErase:") {
            return ok();
        }
        match text {
            "QStartNoAckMode" => {
                self.confirms = false;
                ok()
            }
            "vCont?" => Some("vCont;c;C;s;S;r".to_owned()),
            "qAttached" => Some("1".to_owned()),
            "qC" => Some(format!("QC{:x}", self.core + 1)),
            "qfThreadInfo" => {
                let all: Vec<String> = (1..=count).map(|k| format!("{k:x}")).collect();
                Some(format!("m{}", all.join(",")))
            }
            "qsThreadInfo" => Some("l".to_owned()),
            "qSymbol::" => ok(),
            "vFlashDone" => Some(match self.load(family, live) {
                Ok(()) => "OK".to_owned(),
                Err(why) => {
                    self.say(&format!("{why}\n"));
                    "E01".to_owned()
                }
            }),
            // Nothing means that it isn't known here.
            _ => Some(String::new()),
        }
    }

    fn stop_at(&mut self, is_on: bool, text: &str, live: &mut Live) -> String {
        let parts: Vec<&str> = text.split([',', ';']).collect();
        let at = parts.get(1).and_then(|p| number(p.as_bytes()));
        let size = parts.get(2).and_then(|p| number(p.as_bytes()));
        let (Some(at), Some(size)) = (at, size) else { return "E01".to_owned() };
        match parts[0] {
            "0" | "1" => {
                if is_on { self.stops.insert(at) } else { self.stops.remove(&at) };
            }
            "2" => {
                self.watched.retain(|w| *w != (at, size));
                if is_on {
                    self.watched.push((at, size));
                }
            }
            // A place that is only read.
            _ => return String::new(),
        }
        if let Some(core) = live.core(self.part) {
            core.probe_mut().stop_at(self.stops.iter().copied().collect());
            if parts[0] == "2" {
                core.watch_memory(self.watched.clone());
            }
        }
        "OK".to_owned()
    }

    fn go_on(&mut self, acts: Vec<(Act, Option<usize>)>, live: &mut Live) -> Option<String> {
        let own = self.core;
        self.arm(live);
        let core = live.core(self.part)?;
        core.probe_mut().run();
        for k in 0..core.count() {
            let first = acts.iter().find(|a| a.1.is_none_or(|who| who == k));
            // With several processors only the one that is meant makes a step.
            let is_meant = |who: Option<usize>| who.is_some() || k == own;
            if let Some((Act::Steps(from, to), who)) = first
                && is_meant(*who)
            {
                core.step(k, (*from, *to));
                break;
            }
        }
        self.is_running = true;
        None
    }

    /// The program that was written takes the place of the old one, and stands at its begin.
    fn load(&mut self, family: Family, live: &mut Live) -> Result<(), String> {
        let machine = Some(match family {
            Family::Avr => 83,
            Family::Arm { .. } => 40,
            Family::RiscV => 243,
            Family::Xtensa => 94,
        });
        let pieces = std::mem::take(&mut self.flash);
        live.load(self.part, &Firmware { pieces, machine, ..Firmware::default() })?;
        live.restart(self.part)
    }

    /// What somebody types behind `monitor`, and what is said to it.
    fn command(&mut self, text: &str, live: &mut Live, eyes: &mut Eyes) -> String {
        let words: Vec<&str> = text.split_whitespace().collect();
        let said = |r: Result<(), String>| r.err().unwrap_or_default();
        match words[..] {
            // To run is what the debugger itself has to say.
            ["reset"] | ["reset", "halt" | "init" | "run"] => said(live.restart(self.part)),
            ["halt"] => {
                live.pause();
                String::new()
            }
            ["time"] => format!("The board runs since {:.6} s.", live.time()),
            ["stops"] => {
                let all: Vec<String> = eyes.all.iter().map(|w| w.text()).collect();
                if all.is_empty() { "The board stands still at nothing.".to_owned() } else { all.join("\n") }
            }
            ["stop", "off" | "none"] => {
                eyes.take_away(live, None);
                "The board stands still at nothing.".to_owned()
            }
            ["stop", ..] => match eyes.add(live, text[4..].trim()) {
                Ok(own) => format!("The board stands still when {}.", own.text()),
                Err(why) => why,
            },
            ["help"] => "reset            begins the program anew\n\
                         time             says how long the board runs\n\
                         stop LED falls   lets the board stand still then; also: rises, < 3 V, > 3.4 V\n\
                         stops            says at what it stands still\n\
                         stop off         forgets all of that"
                .to_owned(),
            _ => format!("{text:?} is nothing that this board knows. Try: monitor help"),
        }
    }
}

/// `s:1`, `C05`, `r8000044,8000066:1`, `c`
fn act(text: &str) -> Option<(Act, Option<usize>)> {
    let (what, who) = text.split_once(':').map_or((text, None), |(a, b)| (a, Some(b)));
    // Of all is the same as of nobody.
    let who = who.and_then(|w| number(w.as_bytes())).filter(|k| *k > 0).map(|k| k as usize - 1);
    let act = match what.as_bytes().first()? {
        b'c' | b'C' => Act::Runs,
        b's' | b'S' => Act::Steps(0, 0),
        b'r' => pair(&what[1..]).map(|(from, to)| Act::Steps(from, to))?,
        _ => return None,
    };
    Some((act, who))
}

fn number(text: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(text).ok().filter(|t| !t.starts_with('+'))?;
    u32::from_str_radix(text, 16).ok()
}

/// `address,length`
fn pair(text: &str) -> Option<(u32, u32)> {
    let (a, b) = text.trim_end_matches(':').split_once(',')?;
    Some((number(a.as_bytes())?, number(b.as_bytes())?))
}

fn bytes(text: &str) -> Option<Vec<u8>> {
    let own = text.as_bytes();
    if !own.len().is_multiple_of(2) {
        return None;
    }
    own.chunks(2).map(|p| number(p).map(|n| n as u8)).collect()
}

fn hex(value: u64, bits: u8) -> String {
    value.to_le_bytes()[..usize::from(bits / 8)].iter().map(|b| format!("{b:02x}")).collect()
}

/// Some bytes come as `}` and another one.
fn plain(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut all = body.iter();
    while let Some(&b) = all.next() {
        match b {
            b'}' => out.extend(all.next().map(|b| b ^ 0x20)),
            _ => out.push(b),
        }
    }
    out
}

/// What registers there are, as gdb wants it. An AVR it knows by itself.
fn target(core: &Core) -> String {
    let (family, _) = core.family();
    let name = match family {
        Family::Arm { .. } => "arm",
        Family::RiscV => "riscv:rv32",
        _ => "",
    };
    let mut out = format!("<?xml version=\"1.0\"?><!DOCTYPE target SYSTEM \"gdb-target.dtd\"><target version=\"1.0\"><architecture>{name}</architecture>");
    let group = |k: usize| match (family, k) {
        (Family::RiscV, 0..33) => "org.gnu.gdb.riscv.cpu",
        (Family::RiscV, _) => "org.gnu.gdb.riscv.csr",
        (_, 0..17) => "org.gnu.gdb.arm.m-profile",
        (_, 17..23) => "org.gnu.gdb.arm.m-system",
        _ => "org.gnu.gdb.arm.vfp",
    };
    let mut before = "";
    for (k, r) in core.registers(0).iter().enumerate() {
        if group(k) != before {
            if !before.is_empty() {
                out += "</feature>";
            }
            before = group(k);
            let _ = write!(out, "<feature name=\"{before}\">");
        }
        let kind = match r.name {
            "sp" | "msp" | "psp" => " type=\"data_ptr\"",
            "pc" | "lr" | "ra" => " type=\"code_ptr\"",
            _ if r.bits == 64 => " type=\"ieee_double\"",
            _ => "",
        };
        let _ = write!(out, "<reg name=\"{}\" bitsize=\"{}\"{kind}/>", r.name, r.bits);
    }
    out + "</feature></target>"
}

/// Where the flash is, so that `load` writes to it, and that all else may be looked at.
fn memory(flash: Option<(u32, u32)>) -> String {
    let mut out = "<?xml version=\"1.0\"?><!DOCTYPE memory-map PUBLIC \"+//IDN gnu.org//DTD GDB Memory Map V1.0//EN\" \"http://sourceware.org/gdb/gdb-memory-map.dtd\"><memory-map>".to_owned();
    const ALL: u64 = 1 << 32;
    let mut ram = |from: u64, to: u64| {
        if to > from {
            let _ = write!(out, "<memory type=\"ram\" start=\"{from:#x}\" length=\"{:#x}\"/>", to - from);
        }
    };
    match flash {
        None => ram(0, ALL),
        Some((from, size)) => {
            let (from, size) = (u64::from(from), u64::from(size));
            ram(0, from);
            ram(from + size, ALL);
            let _ = write!(out, "<memory type=\"flash\" start=\"{from:#x}\" length=\"{size:#x}\"><property name=\"blocksize\">0x400</property></memory>");
        }
    }
    out + "</memory-map>"
}
