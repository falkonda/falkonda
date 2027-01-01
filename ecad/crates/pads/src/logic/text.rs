//! Reads schematics that PADS Logic exports as text (`.txt`), also those of other programs.

use ecad_say::word;
use super::design::*;
use ecad_geom::{Pt, pt};
use ecad_import::letters;

/// The sections that a file can have. Other lines that begin with a star are texts.
const SECTIONS: [&str; 19] = [
    "SCH",
    "CAM",
    "MISC",
    "FIELDS",
    "SHT",
    "SHEETS",
    "CAE",
    "TEXT",
    "LINES",
    "CAEDECAL",
    "PARTTYPE",
    "PART",
    "BUSSES",
    "OFFPAGE REFS",
    "TIEDOTS",
    "CONNECTION",
    "SIGNAL",
    "NETNAMES",
    "END",
];

/// Counts in a file are not trusted beyond this.
const MOST: usize = 100_000;

/// Whether a file that begins like this is a schematic as text.
pub fn is_schematic(head: &[u8]) -> bool {
    let head = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    let start = head.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(0);
    [&b"*PADS-LOGIC"[..], b"*PADS-POWERLOGIC"].iter().any(|s| head[start..].starts_with(s))
}

fn section(line: &str) -> Option<&str> {
    let name = line.strip_prefix('*')?.split_once('*')?.0;
    SECTIONS.contains(&name).then_some(name)
}

/// The text of a file. Its first line can name the code page of its letters.
pub(super) fn decoded(data: &[u8]) -> String {
    let head = data.split(|b| *b == b'\n').next().unwrap_or_default();
    let head = String::from_utf8_lossy(head).to_uppercase();
    let page = head.split_once("-CP").map_or("", |h| h.1);
    let page: String = page.chars().take_while(char::is_ascii_digit).collect();
    let label = match page.as_str() {
        "932" => "shift_jis".to_owned(),
        "936" => "gbk".to_owned(),
        "949" => "euc-kr".to_owned(),
        "950" => "big5".to_owned(),
        _ => format!("windows-{page}"),
    };
    match encoding_rs::Encoding::for_label(label.as_bytes()) {
        Some(e) if std::str::from_utf8(data).is_err() => e.decode(data).0.into_owned(),
        _ => letters::decoded(data),
    }
}

fn number(word: &str) -> Option<i32> {
    word.parse::<f64>().ok().filter(|n| n.abs() < 1e8).map(|n| n.round() as i32)
}

/// What a font is called: `"Bold Arial"`, or without quotes in files of other programs.
fn font(words: &str) -> Font {
    let words = words.trim().trim_matches('"');
    let mut out = Font::default();
    let mut rest = words;
    while let Some((first, after)) = rest.split_once(' ') {
        match first {
            "Regular" | "Default" | "Underline" => {}
            "Bold" => out.bold = true,
            "Italic" => out.italic = true,
            _ => break,
        }
        rest = after;
    }
    if rest != "Font" {
        rest.trim_matches(['<', '>']).clone_into(&mut out.name);
    }
    out
}

/// The numbers that a line begins with, and what comes after them.
fn split(line: &str) -> (Vec<i32>, &str) {
    let mut out = Vec::new();
    let mut rest = line.trim_start();
    loop {
        let word = rest.split_whitespace().next().unwrap_or_default();
        let Some(n) = number(word) else { return (out, rest.trim_end()) };
        out.push(n);
        rest = rest[word.len()..].trim_start();
    }
}

fn look(n: &[i32], rest: &str) -> Look {
    Look {
        at: pt(n[0], n[1]),
        angle: angle(n[2]),
        hold: Hold(n[3].clamp(0, 255) as u8),
        height: n[4],
        line: n[5],
        font: font(rest),
    }
}

/// Some versions write tenths of a degree.
fn angle(n: i32) -> i32 {
    if n >= 900 { n / 10 } else { n }.rem_euclid(360)
}

pub(super) struct Reader {
    lines: Vec<String>,
    at: usize,
    /// Drawings say what fonts they use for pins.
    pub(super) design: Design,
}

pub fn read(data: &[u8]) -> Option<Design> {
    if !is_schematic(data) {
        return None;
    }
    let mut r = Reader::new(data);
    let head = r.next()?;
    let version = head.trim_start_matches(['\u{feff}', '*']).split('*').next().unwrap_or_default();
    let version = version.split('-').find(|w| {
        w.strip_prefix('V').is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()))
    });
    r.design.version = version.unwrap_or_default().to_owned();
    while r.at < r.lines.len() {
        let line = r.lines[r.at].trim().to_owned();
        r.at += 1;
        let words = || line.split_once('*').and_then(|l| l.1.split_once('*')).map_or("", |l| l.1);
        match section(&line) {
            Some("SCH") => r.settings(),
            Some("FIELDS") => r.design.fields = r.values(MOST),
            Some("SHT") => {
                let name = words().split_whitespace().nth(1).unwrap_or_default();
                let name = if name.starts_with("$$$") { "" } else { name };
                r.design.sheets.push(Sheet { name: name.to_owned(), ..Sheet::default() });
            }
            Some("TEXT") => {
                let texts = r.texts(MOST);
                r.sheet().texts.extend(texts);
            }
            Some("LINES") => r.items(),
            Some("CAEDECAL") => r.drawings(),
            Some("PARTTYPE") => r.types(),
            Some("PART") => r.parts(),
            Some("BUSSES") => r.buses(),
            Some("OFFPAGE REFS") => r.links(),
            Some("TIEDOTS") => r.dots(),
            Some("SIGNAL") => r.net(words()),
            Some("NETNAMES") => r.names(),
            Some("END") => break,
            _ => {}
        }
    }
    r.sheet();
    super::mend::mend(&mut r.design);
    Some(r.design)
}

impl Reader {
    pub(super) fn new(data: &[u8]) -> Reader {
        let text = decoded(data);
        let lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned());
        Reader { lines: lines.collect(), at: 0, design: Design::default() }
    }

    /// The sheet that is being read. Some files leave out that they have one.
    fn sheet(&mut self) -> &mut Sheet {
        if self.design.sheets.is_empty() {
            self.design.sheets.push(Sheet::default());
        }
        self.design.sheets.last_mut().expect("there is one")
    }

    /// The next line of this section that says something, which stays the next one.
    fn peek(&mut self) -> Option<&str> {
        while self.lines.get(self.at).is_some_and(|l| {
            let l = l.trim();
            l.is_empty() || l.starts_with("*REMARK*")
        }) {
            self.at += 1;
        }
        self.lines.get(self.at).map(|l| l.trim()).filter(|l| section(l).is_none())
    }

    /// Words such as `A1 A2 A3`, over several lines, until there are so many.
    pub(super) fn words(&mut self, count: usize) -> Vec<String> {
        let mut out = Vec::new();
        while out.len() < count
            && let Some(line) = self.next()
        {
            out.extend(line.split_whitespace().map(str::to_owned));
        }
        out
    }

    pub(super) fn next(&mut self) -> Option<String> {
        let line = self.peek()?.to_owned();
        self.at += 1;
        Some(line)
    }

    /// The next line as it is, which can be empty: what a text says.
    fn raw(&mut self) -> String {
        let line = self.lines.get(self.at).cloned().unwrap_or_default();
        if section(&line).is_some() {
            return String::new();
        }
        self.at += 1;
        line
    }

    /// The next line if it begins with at least so many numbers.
    fn numbers(&mut self, least: usize) -> Option<(Vec<i32>, String)> {
        let (n, rest) = split(self.peek()?);
        let rest = rest.to_owned();
        (n.len() >= least).then(|| {
            self.at += 1;
            (n, rest)
        })
    }

    fn settings(&mut self) {
        while let Some(line) = self.next() {
            let value = |key: &str| line.strip_prefix(key).map(|v| v.trim().to_owned());
            if let Some(v) = value("SHEET SIZE") {
                self.design.paper = v;
            } else if let Some(v) = value("BORDER NAME") {
                self.design.border = v;
            }
        }
    }

    /// Lines such as `"Name" value`.
    fn values(&mut self, most: usize) -> Vec<(String, String)> {
        let mut out = Vec::new();
        while out.len() < most
            && let Some(line) = self.peek().and_then(|l| l.strip_prefix('"'))
            && let Some((name, value)) = line.split_once('"')
        {
            let mut own = (name.to_owned(), value.trim().to_owned());
            self.at += 1;
            // Other programs write values of several lines.
            while most < MOST
                && let Some(more) = self.lines.get(self.at).map(|l| l.trim())
                && !(more.is_empty() || more.starts_with('"'))
                && section(more).is_none()
                && split(more).0.len() < 5
            {
                own.1 += "\n";
                own.1 += more;
                self.at += 1;
            }
            out.push(own);
        }
        out
    }

    /// `x y angle hold height line field font`, then the text.
    fn texts(&mut self, most: usize) -> Vec<Text> {
        let mut out = Vec::new();
        while out.len() < most
            && let Some((n, rest)) = self.numbers(6)
        {
            let look = look(&n, &rest);
            let is_field = n.get(6).is_some_and(|f| f & 1 == 1);
            out.push(Text { look, is_field, text: self.raw() });
        }
        out
    }

    /// `x y angle hold height line flags font`, then the name of the value. Those of drawings have
    /// no flags.
    fn labels(&mut self, most: usize) -> Vec<Label> {
        let mut out = Vec::new();
        while out.len() < most
            && let Some((n, rest)) = self.numbers(6)
        {
            let look = look(&n, &rest);
            let hidden = n.get(6).is_some_and(|f| f & 8 == 8);
            out.push(Label { look, hidden, name: self.raw().trim().to_owned() });
        }
        out
    }

    fn points(&mut self, most: usize) -> Vec<Pt> {
        let mut out = Vec::new();
        while out.len() < most
            && let Some((n, _)) = self.numbers(2)
        {
            out.push(pt(n[0], n[1]));
        }
        out
    }

    fn pieces(&mut self, most: usize) -> Vec<Piece> {
        let mut out = Vec::new();
        while out.len() < most
            && let Some(line) = self.peek()
        {
            let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
            let kind = match name {
                "OPEN" | "COPOPN" => PieceKind::Open,
                "CLOSED" => PieceKind::Closed,
                "CIRCLE" => PieceKind::Circle,
                "COPCLS" => PieceKind::Filled,
                "COPCIR" => PieceKind::FilledCircle,
                _ => break,
            };
            let (n, _) = split(rest);
            let count = n.first().map_or(0, |n| *n.max(&0) as usize);
            let width = n.get(1).copied().unwrap_or_default();
            let style = n.get(3).copied().unwrap_or(-1);
            self.at += 1;
            let mut corners = Vec::new();
            while corners.len() < count
                && let Some((n, _)) = self.numbers(2)
            {
                let arc = (n.len() >= 8).then(|| Arc {
                    begin: n[2],
                    sweep: n[3],
                    square: (pt(n[4], n[5]), pt(n[6], n[7])),
                });
                corners.push(Corner { at: pt(n[0], n[1]), arc: arc.filter(|a| a.sweep != 0) });
            }
            out.push(Piece { kind, width, style, corners });
        }
        out
    }

    /// `name LINES x y pieces texts`.
    fn items(&mut self) {
        while let Some(line) = self.next() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let n: Vec<i32> = words.iter().skip(2).map_while(|w| number(w)).collect();
            if n.len() < 3 {
                self.design.skip(word!("drawings"));
                continue;
            }
            let pieces = self.pieces(n[2].max(0) as usize);
            let texts = self.texts(n.get(3).map_or(0, |n| *n.max(&0) as usize));
            let name = words[0].to_owned();
            self.sheet().items.push(Item { name, at: pt(n[0], n[1]), pieces, texts });
        }
    }

    /// Two lines with the fonts of numbers and names. Old versions do not have them.
    fn fonts(&mut self) {
        for _ in 0..2 {
            if self.peek().is_some_and(|l| split(l).0.is_empty()) {
                self.at += 1;
            }
        }
    }

    fn timestamp(&mut self) {
        if self.peek().is_some_and(|l| l.starts_with("TIMESTAMP")) {
            self.at += 1;
        }
    }

    /// `name x y`, height and line of numbers and of names, then how many labels, pieces, texts and
    /// pins there are, and what is hidden.
    pub(super) fn drawings(&mut self) {
        while let Some(line) = self.next() {
            let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
            let (n, _) = split(rest);
            if n.len() < 10 {
                self.design.skip(word!("drawings of symbols"));
                continue;
            }
            let count = |i: usize| n[i].max(0) as usize;
            self.timestamp();
            // A pin drawing can have no labels and pieces at all.
            self.fonts();
            let mut out = Drawing {
                name: name.to_owned(),
                number_size: (n[2], n[3]),
                name_size: (n[4], n[5]),
                hidden: n.get(10).copied().unwrap_or_default(),
                labels: self.labels(count(6)),
                pieces: self.pieces(count(7)),
                texts: self.texts(count(8)),
                pins: Vec::new(),
            };
            while out.pins.len() < count(9)
                && let Some(line) = self.peek().and_then(|l| l.strip_prefix('T'))
            {
                let (n, drawing) = split(line);
                if n.len() < 12 {
                    break;
                }
                let mut pin = Terminal {
                    // Libraries go up to 6, see `library::drawings`.
                    stand: Stand { at: pt(n[0], n[1]), angle: angle(n[2]), mirror: n[3] as u8 & 7 },
                    number: spot(&n[4..]),
                    name: spot(&n[8..]),
                    drawing: drawing.to_owned(),
                    ..Terminal::default()
                };
                self.at += 1;
                if let Some(line) = self.peek().and_then(|l| l.strip_prefix('P')) {
                    let (n, _) = split(line);
                    if n.len() >= 8 {
                        (pin.values, pin.net) = (spot(&n), spot(&n[4..]));
                        pin.flags = n.get(8).copied().unwrap_or_default();
                    }
                    self.at += 1;
                }
                out.pins.push(pin);
            }
            self.design.drawings.entry(out.name.clone()).or_insert(out);
        }
    }

    /// `name family`, then how many gates, pins with a net and values it has, and flags.
    fn types(&mut self) {
        while let Some(line) = self.next() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let n: Vec<i32> = words.iter().skip(2).map_while(|w| number(w)).collect();
            if n.len() < 3 {
                self.design.skip(word!("types of parts"));
                continue;
            }
            let mut out = Type {
                name: words[0].to_owned(),
                family: words[1].to_owned(),
                role: usual_role(words[0]),
                ..Type::default()
            };
            self.type_body(&mut out);
            self.design.types.entry(out.name.clone()).or_insert(out);
        }
    }

    pub(super) fn type_body(&mut self, out: &mut Type) {
        self.timestamp();
        out.values = self.values(MOST);
        while let Some(line) = self.peek() {
            let line = line.to_owned();
            if let Some(gate) = line.strip_prefix("G:") {
                self.at += 1;
                out.gates.push(self.old_gate(gate));
                continue;
            }
            let mut words = line.split_whitespace();
            let key = words.next().unwrap_or_default();
            let n: Vec<i32> = words.clone().map_while(number).collect();
            let count = |i: usize| n.get(i).map_or(0, |n| *n.max(&0) as usize);
            match key {
                "GATE" => {
                    self.at += 1;
                    let mut gate =
                        Gate { swap: n.get(2).copied().unwrap_or_default(), ..Gate::default() };
                    for _ in 0..count(0) {
                        let Some(drawing) = self.next() else { break };
                        gate.variants.push(Variant { drawing, ..Variant::default() });
                    }
                    for _ in 0..count(1) {
                        let Some(line) = self.next() else { break };
                        let mut w = line.split_whitespace();
                        let mut word = || w.next().unwrap_or_default().to_owned();
                        gate.pins.push(GatePin {
                            number: word(),
                            swap: number(&word()).unwrap_or_default(),
                            kind: word().chars().next().unwrap_or('U'),
                            name: word(),
                        });
                    }
                    out.gates.push(gate);
                }
                "CONN" | "OFF" | "GND" | "PWR" if !n.is_empty() => {
                    self.at += 1;
                    out.role = match key {
                        "CONN" => Role::Connector,
                        "OFF" => Role::Link,
                        "GND" => Role::Ground,
                        _ => Role::Power,
                    };
                    let mut gate = Gate::default();
                    for _ in 0..count(0) {
                        let Some(line) = self.next() else { break };
                        let mut w = line.split_whitespace();
                        gate.variants.push(Variant {
                            drawing: w.next().unwrap_or_default().to_owned(),
                            kind: w.next().and_then(|k| k.chars().next()),
                            net: w.next().unwrap_or_default().to_owned(),
                        });
                    }
                    for _ in 0..count(1) {
                        let Some(line) = self.next() else { break };
                        let mut w = line.split_whitespace();
                        gate.pins.push(GatePin {
                            number: w.next().unwrap_or_default().to_owned(),
                            swap: w.next().and_then(number).unwrap_or_default(),
                            kind: 'U',
                            name: String::new(),
                        });
                    }
                    out.gates.push(gate);
                }
                "SIGPIN" => {
                    self.at += 1;
                    let first = words.next().unwrap_or_default();
                    let net = words.next().unwrap_or_default();
                    // Old versions write `number.width.net`.
                    let mut old = first.splitn(3, '.');
                    let pin = match (old.next(), old.nth(1)) {
                        (Some(pin), Some(net)) => (pin.to_owned(), net.to_owned()),
                        _ => (first.to_owned(), net.to_owned()),
                    };
                    out.signals.push(pin);
                }
                k if k.contains(',') => {
                    // Other programs let a pin stand for several pads, and list them once for each.
                    for pads in line.split_whitespace().filter(|w| w.contains(',')) {
                        let pin = (pads.replace(',', ""), pads.to_owned());
                        if !out.pads.contains(&pin) {
                            out.pads.push(pin);
                        }
                    }
                    self.at += 1;
                }
                _ => break,
            }
        }
        self.old_signs(out);
    }

    /// `G:drawing:other 0 pins`, then `number.swap.kind.name` for each pin.
    fn old_gate(&mut self, line: &str) -> Gate {
        let (names, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let (n, _) = split(rest);
        let variants = names.split(':').map(str::to_owned);
        let mut out = Gate {
            variants: variants.map(|drawing| Variant { drawing, ..Variant::default() }).collect(),
            swap: n.first().copied().unwrap_or_default(),
            pins: Vec::new(),
        };
        let count = n.get(1).map_or(0, |n| *n.max(&0) as usize);
        while out.pins.len() < count
            && let Some(line) = self.next()
        {
            for pin in line.split_whitespace() {
                let mut w = pin.splitn(4, '.');
                let mut word = || w.next().unwrap_or_default().to_owned();
                out.pins.push(GatePin {
                    number: word(),
                    swap: number(&word()).unwrap_or_default(),
                    kind: word().chars().next().unwrap_or('U'),
                    name: word(),
                });
            }
        }
        out
    }

    /// Signs of old versions are gates of their type. Here they are its drawings.
    fn old_signs(&self, out: &mut Type) {
        if !matches!(out.role, Role::Link | Role::Ground | Role::Power)
            || !out.gates.iter().all(|g| g.pins.len() == 1)
        {
            return;
        }
        let nets = std::mem::take(&mut out.signals);
        let mut one = Gate::default();
        for g in std::mem::take(&mut out.gates) {
            let pin = &g.pins[0];
            let net = nets.iter().find(|n| n.0 == pin.number).map_or("", |n| &n.1);
            one.variants.extend(g.variants.first().map(|v| Variant {
                drawing: v.drawing.clone(),
                kind: Some(pin.kind),
                net: net.to_owned(),
            }));
        }
        out.gates = vec![one];
    }

    fn parts(&mut self) {
        while let Some(line) = self.next() {
            let mut words = line.split_whitespace();
            let (name, kind) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
            let n: Vec<i32> = words.map_while(number).collect();
            if n.len() < 11 {
                self.design.skip(word!("parts"));
                continue;
            }
            self.fonts();
            let part = Part {
                name: name.to_owned(),
                kind: kind.to_owned(),
                stand: Stand { at: pt(n[0], n[1]), angle: angle(n[2]), mirror: n[3] as u8 & 3 },
                number_size: (n[4], n[5]),
                name_size: (n[6], n[7]),
                labels: self.labels(n[8].max(0) as usize),
                values: self.values(n[9].max(0) as usize),
                variant: n.get(12).map_or(0, |n| *n.max(&0) as usize),
                hidden: n.get(13).copied().unwrap_or_default(),
            };
            // Where the numbers of its pins are, if they were moved.
            for _ in 0..n[10] {
                if self.numbers(5).is_none() {
                    break;
                }
            }
            self.sheet().parts.push(part);
        }
    }

    fn buses(&mut self) {
        while let Some(line) = self.next() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [key, name, count] = words[..] else {
                self.design.skip(word!("buses"));
                continue;
            };
            let Some(count) = number(count).filter(|c| *c >= 2) else {
                self.design.skip(word!("buses"));
                continue;
            };
            let bus = Bus {
                key: key.to_owned(),
                name: name.to_owned(),
                corners: self.points(count as usize),
            };
            if bus.corners.len() != count as usize {
                self.design.skip(word!("buses"));
            }
            if bus.corners.len() > 1 {
                self.sheet().buses.push(bus);
            }
        }
    }

    /// `key net type x y angle mirror drawing`.
    fn links(&mut self) {
        while let Some(line) = self.next() {
            let mut words = line.split_whitespace();
            let mut word = || words.next().unwrap_or_default().to_owned();
            let (key, net, kind) = (word(), word(), word());
            let n: Vec<i32> = words.map_while(number).collect();
            if n.len() < 4 {
                self.design.skip(word!("signs of nets"));
                continue;
            }
            let kind = match kind.as_str() {
                "@TERM" => LinkKind::End,
                k if k.starts_with("@@@B") => LinkKind::Bus(kind),
                _ => LinkKind::Sign(kind, n.get(4).map_or(0, |n| *n.max(&0) as usize)),
            };
            let stand = Stand { at: pt(n[0], n[1]), angle: angle(n[2]), mirror: n[3] as u8 & 3 };
            self.sheet().links.push(Link { key, net, stand, kind });
        }
    }

    fn dots(&mut self) {
        while let Some(line) = self.next() {
            let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
            match split(rest).0[..] {
                [x, y, ..] => self.sheet().dots.push((key.to_owned(), pt(x, y))),
                _ => self.design.skip(word!("dots on wires")),
            }
        }
    }

    /// `name flags members`, then its ways. A bus with a name of its own has names of nets instead.
    fn net(&mut self, head: &str) {
        let mut words = head.split_whitespace();
        let name = words.next().unwrap_or_default().to_owned();
        let flags = words.next().and_then(number).unwrap_or_default();
        let members = self.values(MOST);
        if !members.is_empty() {
            let members = members.into_iter().map(|m| m.0).collect();
            self.design.groups.insert(name, members);
            return;
        }
        let mut net = Net { made_up: flags & 64 == 64, name, ways: Vec::new() };
        while let Some(line) = self.next() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let count = words.get(2).and_then(|w| number(w)).unwrap_or_default();
            if words.len() < 3 || count < 1 {
                self.design.skip(word!("wires"));
                continue;
            }
            let ends = [words[0].to_owned(), words[1].to_owned()];
            net.ways.push(Way { ends, corners: self.points(count as usize) });
        }
        self.sheet().nets.push(net);
    }

    /// `net beside x y angle hold ? ? ? ? ? line height font`.
    fn names(&mut self) {
        while let Some(line) = self.next() {
            let mut words = line.splitn(3, char::is_whitespace);
            let net = words.next().unwrap_or_default().to_owned();
            let rest = line[net.len()..].trim_start();
            let (beside, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let (n, own) = split(rest);
            if n.len() < 4 {
                self.design.skip(word!("names of nets"));
                continue;
            }
            let size = |i: usize| n.get(i).copied().unwrap_or_default();
            let look = Look {
                at: pt(n[0], n[1]),
                angle: angle(n[2]),
                hold: Hold(n[3].clamp(0, 255) as u8),
                height: size(10),
                line: size(9),
                font: font(own),
            };
            self.sheet().names.push(NetName { net, beside: beside.to_owned(), look });
        }
    }
}

fn spot(n: &[i32]) -> Spot {
    Spot { at: pt(n[0], n[1]), angle: angle(n[2]), hold: Hold(n[3].clamp(0, 255) as u8) }
}

/// The signs of nets have types with these names in every design.
pub(crate) fn usual_role(name: &str) -> Role {
    match name {
        "$OSR_SYMS" => Role::Link,
        "$GND_SYMS" => Role::Ground,
        "$PWR_SYMS" => Role::Power,
        _ => Role::Part,
    }
}
