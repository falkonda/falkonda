//! The text for the machine. Only plain words that every control of its kind knows: straight lines, arcs with their middle, no cycles, no
//! radius for a tool. Numbers always have a point, as some controls read `10` as ten thousandths.
use crate::plan::{Hold, Op, Plan, Side, Zero};
use crate::tools::{Control, Tool, num};
use crate::way::Go;
use ecad_say::{Said, say};

#[derive(Clone, Debug, PartialEq)]
pub struct File { /** Without its ending. */ pub name: String, pub text: String, pub side: usize, /** Which tools it uses, by their numbers in `tools`. */ pub tools: Vec<usize>, /** The line where each step begins, and which step. */ pub steps: Vec<(usize, String)> }

/// All tools that are used, in the order of their first use: number 1 is the first.
pub fn tools(p: &Plan) -> Vec<Tool> { let mut l: Vec<Tool> = vec![]; for s in &p.sides { for o in s.ops.iter().filter(|o| o.on) { if !l.contains(&o.tool) { l.push(o.tool); } } } l }

fn no(v: f64) -> String { let s = num(v, 3); if s.contains('.') { s } else { format!("{s}.") } }
/// Only letters that old controls show, and nothing that ends a remark.
pub fn plain(s: &str) -> String { let s: String = s.chars().map(|c| match c { '×' => 'x', '°' => ' ', 'ä' => 'a', 'ö' => 'o', 'ü' => 'u', 'ß' => 's', 'é' | 'è' => 'e', '(' | ')' | ';' | '%' | '\n' | '\r' => ' ', c if c.is_ascii() && !c.is_ascii_control() => c, _ => '-' }).collect(); s.split_whitespace().collect::<Vec<_>>().join(" ") }

struct Out { steps: Vec<(usize, String)>, c: Control, t: String, last: [f64; 3], feed: f64, word: &'static str }
impl Out {
    fn line(&mut self, s: &str) { self.t.push_str(s); self.t.push('\n'); }
    fn say(&mut self, s: &str) { let s = plain(s); for l in wrap(&s, 60) { let l = if self.c == Control::Siemens { format!("; {l}") } else if self.c == Control::Fanuc || self.c == Control::Haas { format!("({})", l.to_uppercase()) } else { format!("({l})") }; self.line(&l); } }
    fn go(&mut self, w: &'static str, rest: &str) { let s = if self.word == w { rest.trim_start().to_string() } else { format!("{w}{rest}") }; self.word = w; if !s.is_empty() { self.line(&s); } }
    fn moves(&mut self, op: &Op, zero: [f64; 3]) {
        // where it stands is taken from the text, so that nothing adds up
        let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
        for (i, m) in op.moves.iter().enumerate() {
            let to = [0, 1, 2].map(|k| r3(m.to[k] - zero[k]));
            let from = self.last;
            let mut s = String::new();
            for (k, a) in ["X", "Y", "Z"].iter().enumerate() { if to[k] != from[k] || i == 0 && k < 2 { s += &format!(" {a}{}", no(to[k])); } }
            if s.is_empty() { continue; }
            let feed = |o: &mut Self| { let f = m.feed.max(1.0).round(); if f == o.feed { String::new() } else { o.feed = f; format!(" F{}", no(f)) } };
            match m.go {
                Go::Rapid => self.go("G0", &s),
                Go::Line => { let f = feed(self); self.go("G1", &format!("{s}{f}")); }
                Go::Arc { mid, left } => {
                    let c = [mid[0] - zero[0], mid[1] - zero[1]];
                    // the middle as far from both ends as rounding allows: controls refuse an arc that doesn't close
                    let d = [to[0] - from[0], to[1] - from[1]];
                    let l2 = d[0] * d[0] + d[1] * d[1];
                    let c = if l2 > 1e-9 { let h = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0]; let k = ((c[0] - h[0]) * d[0] + (c[1] - h[1]) * d[1]) / l2; [c[0] - d[0] * k, c[1] - d[1] * k] } else { c };
                    let q = [c[0] - from[0], c[1] - from[1]];
                    let e = |v: [f64; 2]| ((v[0].hypot(v[1])) - (to[0] - from[0] - v[0]).hypot(to[1] - from[1] - v[1])).abs();
                    // of the four roundings the one that fits both ends best
                    let f = [0, 1].map(|k| (q[k] * 1000.0).floor() / 1000.0);
                    let best = [[0.0, 0.0], [0.001, 0.0], [0.0, 0.001], [0.001, 0.001]].map(|a| [f[0] + a[0], f[1] + a[1]]).into_iter().min_by(|a, b| (e(*a) + (a[0] - q[0]).hypot(a[1] - q[1]) * 0.2).total_cmp(&(e(*b) + (b[0] - q[0]).hypot(b[1] - q[1]) * 0.2))).unwrap_or(q);
                    // a tiny one is a line
                    if l2.sqrt() < 0.012 { let f = feed(self); self.go("G1", &format!("{s}{f}")); self.last = to; continue; }
                    let mut s = String::new();
                    for (k, a) in ["X", "Y", "Z"].iter().enumerate() { if to[k] != from[k] || k < 2 { s += &format!(" {a}{}", no(to[k])); } }
                    let f = feed(self);
                    let s = format!("{s} I{} J{}{f}", no(best[0]), no(best[1]));
                    self.go(if left { "G3" } else { "G2" }, &s);
                }
            }
            self.last = to;
        }
    }
}
fn wrap(s: &str, most: usize) -> Vec<String> { let mut l = vec![String::new()]; for w in s.split(' ') { let n = l.len() - 1; if !l[n].is_empty() && l[n].len() + 1 + w.len() > most { l.push(w.into()); } else { if !l[n].is_empty() { l[n].push(' '); } l[n].push_str(w); } } l }

/// Where the zero point is, in words.
pub fn zero_say(p: &Plan, i: usize) -> Said {
    let s = &p.sides[i];
    let sheet = p.hold == Hold::Board;
    let xy = match (p.job.zero, i) { (Zero::Middle, _) => say!("X and Y 0 at the middle of the part"), (_, 0) if sheet => say!("X and Y 0 at the front left corner of the plate"), (_, 0) => say!("X and Y 0 at the front left corner of the block"), _ if sheet => say!("X and Y 0 at the back left corner of the plate, the same corner as before"), _ => say!("X and Y 0 at the front left corner of the finished part") };
    let z = if s.zero[2] == s.lo[2] { if sheet { say!("Z 0 at the board under the plate") } else if i > 0 { say!("Z 0 at what the part rests on") } else { say!("Z 0 at what the block rests on") } } else if sheet { say!("Z 0 at the top of the plate") } else { say!("Z 0 at the top of the block") };
    xy.then(z, ", ")
}

/// Every file that the machine needs, in the order they are run.
pub fn write(p: &Plan, name: &str) -> Vec<File> {
    let all = tools(p);
    let c = p.control();
    let mut l = vec![];
    for (i, s) in p.sides.iter().enumerate() {
        let on: Vec<&Op> = s.ops.iter().filter(|o| o.on && !o.moves.is_empty()).collect();
        // the same tool stays in
        let mut groups: Vec<Vec<&Op>> = vec![];
        for o in on { match groups.last_mut() { Some(g) if g[0].tool == o.tool => g.push(o), _ => groups.push(vec![o]) } }
        if groups.is_empty() { continue; }
        let side = if p.sides.len() > 1 { format!(" side {}", i + 1) } else { String::new() };
        let files: Vec<Vec<Vec<&Op>>> = if c.one_each() { groups.into_iter().map(|g| vec![g]).collect() } else { vec![groups] };
        let many = files.len();
        for (k, g) in files.into_iter().enumerate() {
            let of = |o: &Op| all.iter().position(|t| *t == o.tool).unwrap_or(0);
            let used: Vec<usize> = { let mut u: Vec<usize> = g.iter().map(|g| of(g[0])).collect(); u.sort_unstable(); u.dedup(); u };
            let n = if many > 1 { format!("{name}{side} {} {}", k + 1, plain(&g[0][0].tool.name().english().replace('°', ""))) } else { format!("{name}{side}") };
            let (text, steps) = text(p, s, i, name, &all, &g, (k + 1, many));
            l.push(File { name: n, text, side: i, tools: used, steps });
        }
    }
    l
}

fn text(p: &Plan, s: &Side, i: usize, name: &str, all: &[Tool], groups: &[Vec<&Op>], (k, of): (usize, usize)) -> (String, Vec<(usize, String)>) {
    let c = p.control();
    let m = &p.job.machine;
    let mut o = Out { steps: vec![], c, t: String::new(), last: [f64::NAN; 3], feed: 0.0, word: "" };
    let no_of = |t: &Tool| all.iter().position(|q| q == t).map_or(1, |i| i + 1);
    if matches!(c, Control::Fanuc | Control::Haas) { o.line("%"); let n = plain(name).to_uppercase(); o.line(&format!("O{:04} ({})", 1000 + i + 1, n.chars().take(30).collect::<String>().trim())); }
    o.say(&format!("{name}{}{}", if p.sides.len() > 1 { format!(", side {} of {}", i + 1, p.sides.len()) } else { String::new() }, if of > 1 { format!(", file {k} of {of}") } else { String::new() }));
    o.say(&format!("Made by Falkonda for {}", m.name));
    o.say("Try it in the air first, with a hand on the stop button");
    o.say(&format!("Block {} x {} x {} mm, {}", num(s.hi[0] - s.lo[0], 2), num(s.hi[1] - s.lo[1], 2), num(s.hi[2] - s.lo[2], 2), p.job.stuff.name));
    o.say(zero_say(p, i).english());
    for g in groups { let t = &g[0].tool; o.say(&format!("T{} {}, sticks out {} mm", no_of(t), t.name().english(), num(out(s, t), 0))); }
    // how high it goes above the zero point
    let safe = s.safe - s.zero[2];
    match c {
        Control::Grbl => o.line("G21 G17 G90 G94 G54"),
        Control::Mach => { o.line("G21 G17 G90 G94 G54"); o.line("G91.1 G40 G49 G80"); }
        Control::LinuxCnc => { o.line("G21 G17 G90 G94 G54"); o.line("G91.1 G40 G49 G80"); o.line("G64 P0.01 Q0.005"); }
        Control::Fanuc => { o.line("G21 G17 G90 G94"); o.line("G40 G49 G80"); o.line("G91 G28 Z0."); o.line("G90"); }
        Control::Haas => { o.line("G21 G17 G90 G94"); o.line("G40 G49 G80"); o.line("G53 G0 Z0."); }
        Control::Siemens => { o.line("G71 G17 G90 G94"); o.line("G40 G60"); o.line("G54"); o.line("SUPA G0 Z0. D0"); }
    }
    for (n, g) in groups.iter().enumerate() {
        let t = &g[0].tool;
        let turns = format!("S{}", num(g[0].run.turns, 0));
        o.word = "";
        o.feed = 0.0;
        let first = g[0].moves[0].to;
        let at = [first[0] - s.zero[0], first[1] - s.zero[1]];
        let id = no_of(t);
        if n > 0 { match c { Control::Fanuc => { o.line("G91 G28 Z0."); o.line("G90"); } Control::Haas => o.line("G53 G0 Z0."), Control::Siemens => o.line("SUPA G0 Z0. D0"), _ => {} } o.line("M5"); }
        match c {
            // no M6 there: the file begins with the right tool in the spindle
            Control::Grbl => { o.line(&format!("{turns} M3")); o.line(&format!("G0 Z{}", no(safe))); }
            Control::Mach | Control::LinuxCnc => { o.line(&format!("T{id} M6")); o.line(&format!("{turns} M3")); o.line(&format!("G0 G43 H{id} Z{}", no(safe))); }
            Control::Fanuc | Control::Haas => { o.line(&format!("T{id} M6")); o.line(&format!("{turns} M3")); o.line(&format!("G0 G54 X{} Y{}", no(at[0]), no(at[1]))); o.line(&format!("G43 H{id} Z{}", no(safe))); }
            Control::Siemens => { o.line(&format!("T{id}")); o.line("M6"); o.line(&format!("{turns} M3 D1")); o.line(&format!("G0 X{} Y{}", no(at[0]), no(at[1]))); o.line(&format!("G0 Z{}", no(safe))); }
        }
        o.last = [f64::NAN, f64::NAN, (safe * 1000.0).round() / 1000.0];
        for op in g { o.word = ""; o.steps.push((o.t.matches('\n').count(), op.id.clone())); o.say(op.step.name().english()); o.moves(op, s.zero); }
    }
    match c {
        Control::Grbl | Control::Mach | Control::LinuxCnc => { o.line(&format!("G0 Z{}", no(safe))); o.line("M5"); o.line(if c == Control::Grbl { "M2" } else { "M30" }); }
        Control::Fanuc => { o.line("G91 G28 Z0."); o.line("G90 M5"); o.line("M30"); o.line("%"); }
        Control::Haas => { o.line("G53 G0 Z0."); o.line("M5"); o.line("M30"); o.line("%"); }
        Control::Siemens => { o.line("SUPA G0 Z0. D0"); o.line("M5"); o.line("M30"); }
    }
    (o.t, o.steps)
}

/// How far a tool has to stick out of its holder on this side: its edges, and no less than it goes down beside the part.
pub fn out(_: &Side, t: &Tool) -> f64 { (t.flute + 2.0).ceil() }

