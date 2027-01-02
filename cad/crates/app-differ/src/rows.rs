//! What is written as lines, one thing in each: sketches, joints, drawings. Each line begins with the number of its thing.
use std::collections::{BTreeMap, BTreeSet};

/// How such a text is written.
pub(crate) struct Style {
    /// The letters before its numbers.
    pub letters: &'static str,
    /// Words that begin something of its own in a line of this letter, in the order in which they are written. What comes before the first is the thing itself.
    pub words: fn(char) -> &'static [&'static str],
}
pub(crate) const SKETCH: Style = Style { letters: "pek", words: |c| match c { 'k' => &["=", "name", "side", "as", "follows", "quiet", "turned"], 'e' => &["help"], _ => &["fixed"] } };
pub(crate) const JOINTS: Style = Style { letters: "cjl", words: |c| match c { 'c' => &["in", "at", "ground", "flexible", "hollow"], 'j' => &["pitch", "on", "flip", "offset", "start", "now", "off"], _ => &["off"] } };
pub(crate) const SHEET: Style = Style { letters: "vst", words: |c| match c { 'v' => &["name", "at", "scale", "hidden", "smooth", "marks", "shade", "numbers", "apart", "flat", "loose", "break", "turned", "half", "through"], _ => &[] } };

/// The words of a line; what stands in quotes is one.
pub(crate) fn tokens(line: &str) -> Vec<&str> {
    let (mut out, mut from, mut quoted, mut skip) = (vec![], None, false, false);
    for (i, c) in line.char_indices() {
        if skip { skip = false; continue; }
        match c {
            '\\' if quoted => skip = true,
            '"' => { quoted = !quoted; from.get_or_insert(i); }
            c if c.is_whitespace() && !quoted => if let Some(a) = from.take() { out.push(&line[a..i]); },
            _ => { from.get_or_insert(i); }
        }
    }
    if let Some(a) = from { out.push(&line[a..]); }
    out
}
pub(crate) fn unquote(t: &str) -> String {
    let (mut out, mut c) = (String::new(), t.trim_matches('"').chars());
    while let Some(k) = c.next() { if k == '\\' { match c.next() { Some('n') => out.push('\n'), Some('r') => out.push('\r'), Some(k) => out.push(k), None => {} } } else { out.push(k); } }
    out
}
/// The number in a word like `e12`.
fn id(t: &str, letters: &str) -> Option<(char, u32)> { let c = t.chars().next().filter(|c| letters.contains(*c))?; t[1..].parse().ok().map(|n| (c, n)) }

/// The same line with other numbers for its things.
pub(crate) fn renamed(line: &str, letters: &str, f: &dyn Fn(char, u32) -> u32) -> String {
    tokens(line).into_iter().map(|t| id(t, letters).map_or_else(|| t.to_string(), |(c, n)| format!("{c}{}", f(c, n)))).collect::<Vec<_>>().join(" ")
}

/// A line in pieces: what it is, and then each thing that is said of it.
pub(crate) type Pieces = Vec<(String, String)>;
pub(crate) fn pieces(line: &str, s: &Style) -> Pieces {
    let t = tokens(line);
    let Some((c, _)) = t.first().and_then(|t| id(t, s.letters)) else { return vec![("".into(), line.into())] };
    let words = (s.words)(c);
    let mut out: Pieces = vec![(String::new(), String::new())];
    let mut met: BTreeMap<&str, usize> = BTreeMap::new();
    for w in t {
        if words.contains(&w) && !out[0].1.is_empty() { let n = met.entry(w).or_default(); out.push((if *n == 0 { w.into() } else { format!("{w} {n}") }, String::new())); *n += 1; }
        let last = &mut out.last_mut().unwrap_or_else(|| unreachable!()).1;
        if !last.is_empty() { last.push(' '); }
        last.push_str(w);
    }
    out
}
fn joined(mut p: Pieces, c: char, s: &Style) -> String {
    let words = (s.words)(c);
    p.sort_by_key(|(k, _)| { let (w, n) = k.split_once(' ').unwrap_or((k, "0")); (if k.is_empty() { 0 } else { words.iter().position(|x| *x == w).map_or(99, |i| i + 1) }, n.parse::<u32>().unwrap_or(0)) });
    p.into_iter().map(|x| x.1).collect::<Vec<_>>().join(" ")
}

/// A text in its lines: the first one, those without a number, and those with one.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rows { pub first: String, pub plain: Vec<String>, pub of: BTreeMap<(usize, u32), String>, pub last: u32 }
impl Rows {
    pub fn read(text: &str, s: &Style) -> Self {
        let mut r = Rows::default();
        for (i, l) in text.lines().enumerate() {
            let l = l.trim();
            if i == 0 { r.first = l.into(); r.last = tokens(l).last().and_then(|t| t.parse().ok()).unwrap_or(0); continue; }
            if l.is_empty() || l == "end" { continue; }
            match tokens(l).first().and_then(|t| id(t, s.letters)) { Some((c, n)) => { r.of.insert((s.letters.find(c).unwrap_or(0), n), l.into()); } None => r.plain.push(l.into()) }
        }
        r
    }
    pub fn points(&self) -> u32 { self.of.keys().filter(|k| k.0 == 0).map(|k| k.1).max().unwrap_or(0) }
    fn write(&self, plain_first: bool) -> String {
        let head = tokens(&self.first);
        let mut out = format!("{} {} last {}\n", head.first().unwrap_or(&""), head.get(1).unwrap_or(&"1"), self.last);
        if plain_first { for l in &self.plain { out.push_str(l); out.push('\n'); } }
        for l in self.of.values() { out.push_str(l); out.push('\n'); }
        if !plain_first { for l in &self.plain { out.push_str(l); out.push('\n'); } }
        out + "end\n"
    }
}

/// Where both changed the same: the thing by its letter and number, what of it, and both texts.
#[derive(Clone, Debug)]
pub(crate) struct Hit { pub thing: Option<(char, u32)>, pub what: String, pub mine: Option<String>, pub theirs: Option<String>, /** It was taken out by one and is needed by the other, so it is there. */ pub needed: bool }

/// Three texts to one. Things that only the others have must have got numbers that are free in `m` before.
pub(crate) fn three(b: &Rows, m: &Rows, t: &Rows, s: &Style, theirs_win: bool) -> (String, Vec<Hit>) {
    let mut hits = vec![];
    let letter = |k: usize| s.letters.chars().nth(k).unwrap_or('?');
    // one thing of both: `None` is gone
    let pick = |hits: &mut Vec<Hit>, thing, what: &str, b: Option<&String>, m: Option<&String>, t: Option<&String>| -> Option<String> {
        if m == t || b == t { return m.cloned(); }
        if b == m { return t.cloned(); }
        hits.push(Hit { thing, what: what.into(), mine: m.cloned(), theirs: t.cloned(), needed: false });
        if theirs_win { t } else { m }.cloned()
    };
    let mut out = Rows { first: if tokens(&t.first).get(1) > tokens(&m.first).get(1) { t.first.clone() } else { m.first.clone() }, last: m.last.max(t.last), ..Rows::default() };
    let all: BTreeSet<&(usize, u32)> = b.of.keys().chain(m.of.keys()).chain(t.of.keys()).collect();
    for k in all {
        let (x, y, z) = (b.of.get(k), m.of.get(k), t.of.get(k));
        let (c, thing) = (letter(k.0), Some((letter(k.0), k.1)));
        let row = match (x, y, z) {
            (Some(x), Some(y), Some(z)) if x != y && x != z && y != z => {
                let (x, y, z) = (pieces(x, s), pieces(y, s), pieces(z, s));
                let get = |p: &Pieces, k: &str| p.iter().find(|q| q.0 == k).map(|q| q.1.clone());
                let mut names: Vec<&String> = x.iter().chain(&y).chain(&z).map(|q| &q.0).collect();
                let mut met = BTreeSet::new();
                names.retain(|n| met.insert(*n));
                let p: Pieces = names.into_iter().filter_map(|n| Some((n.clone(), pick(&mut hits, thing, n, get(&x, n).as_ref(), get(&y, n).as_ref(), get(&z, n).as_ref())?))).collect();
                Some(joined(p, c, s))
            }
            _ => pick(&mut hits, thing, "", x, y, z),
        };
        if let Some(r) = row { out.of.insert(*k, r); }
    }
    // what somebody still needs comes back
    loop {
        let missing: BTreeSet<(usize, u32)> = out.of.iter().flat_map(|(k, l)| tokens(l).into_iter().skip(1).filter_map(|t| id(t, s.letters)).map(|(c, n)| (s.letters.find(c).unwrap_or(0), n)).filter(|q| q != k && q.1 != 0).collect::<Vec<_>>()).filter(|q| !out.of.contains_key(q)).collect();
        let mut back = false;
        for k in missing {
            let Some(r) = m.of.get(&k).or_else(|| t.of.get(&k)) else { continue };
            hits.push(Hit { thing: Some((letter(k.0), k.1)), what: String::new(), mine: m.of.get(&k).cloned(), theirs: t.of.get(&k).cloned(), needed: true });
            out.of.insert(k, r.clone());
            back = true;
        }
        if !back { break; }
    }
    // lines without a number go by their first words
    let name = |l: &String| { let t = tokens(l); let n = match t.first() { Some(&"title") => if t.get(1) == Some(&"field") { 3 } else { 2 }, Some(&"look") => 2, _ => 1 }; t.into_iter().take(n).collect::<Vec<_>>().join(" ") };
    let by = |r: &Rows| -> BTreeMap<String, String> {
        // the same words more than once: in the order in which they come
        let mut n: BTreeMap<String, usize> = BTreeMap::new();
        r.plain.iter().map(|l| { let k = name(l); let i = n.entry(k.clone()).or_default(); *i += 1; (format!("{k}\u{1}{i:04}"), l.clone()) }).collect()
    };
    let (x, y, z) = (by(b), by(m), by(t));
    let mut order: Vec<String> = m.plain.iter().map(&name).chain(t.plain.iter().map(&name)).collect();
    let mut met = BTreeSet::new();
    order.retain(|k| met.insert(k.clone()));
    for o in order {
        let keys: BTreeSet<&String> = x.keys().chain(y.keys()).chain(z.keys()).filter(|k| k.split('\u{1}').next() == Some(&o)).collect();
        for k in keys { out.plain.extend(pick(&mut hits, None, &o, x.get(k), y.get(k), z.get(k))); }
    }
    (out.write(s.letters.starts_with('v')), hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_falls_into_its_pieces() {
        let p = pieces("k5 len e1 = 40.25 sum \"reach/2 + 3\" name \"wi dth\" follows", &SKETCH);
        assert_eq!(p.iter().map(|q| &*q.1).collect::<Vec<_>>(), ["k5 len e1", "= 40.25 sum \"reach/2 + 3\"", "name \"wi dth\"", "follows"]);
        assert_eq!(joined(p.into_iter().rev().collect(), 'k', &SKETCH), "k5 len e1 = 40.25 sum \"reach/2 + 3\" name \"wi dth\" follows");
        let j = "j3 cylinder \"Hinge on\" on c1 0 0 0 z 0 0 1 x 1 0 0 hole 5 on c2 1 0 0 z 0 0 1 x 1 0 0 now 1 from 0 to 2 now 7 held 7 off";
        assert_eq!(pieces(j, &JOINTS).len(), 6);
        assert_eq!(joined(pieces(j, &JOINTS), 'j', &JOINTS), j);
        assert_eq!(renamed("e1 line p1 p2 \"p3\"", "pek", &|c, n| if c == 'p' { n + 10 } else { n }), "e1 line p11 p12 \"p3\"");
        assert_eq!(unquote("\"a \\\"b\\\"\\n\\\\\""), "a \"b\"\n\\");
    }
    #[test]
    fn lines_of_two_people_come_together() {
        let r = |t: &str| Rows::read(t, &SKETCH);
        let b = "sketch 1 last 3\np1 0 0\np2 9 0\ne1 line p1 p2\nk2 level e1\nk3 len e1 = 9\nend\n";
        let m = "sketch 1 last 3\np1 0 0\np2 9 0\ne1 line p1 p2\nk2 level e1\nk3 len e1 = 12\nend\n";
        let t = "sketch 1 last 5\np1 0 0\np2 9 0\ne1 line p1 p2 help\nk3 len e1 = 9 name \"w\"\nk5 fix p1\nend\n";
        let (x, h) = three(&r(b), &r(m), &r(t), &SKETCH, false);
        assert_eq!((&*x, h.len()), ("sketch 1 last 5\np1 0 0\np2 9 0\ne1 line p1 p2 help\nk3 len e1 = 12 name \"w\"\nk5 fix p1\nend\n", 0));
        // one takes a line out that the other one gives a size
        let m = "sketch 1 last 3\np1 0 0\np2 9 0\nend\n";
        let t = "sketch 1 last 4\np1 0 0\np2 9 0\ne1 line p1 p2\nk2 level e1\nk3 len e1 = 9\nk4 upright e1\nend\n";
        let (x, h) = three(&r(b), &r(m), &r(t), &SKETCH, false);
        assert!(x.contains("e1 line p1 p2\n") && x.contains("k4") && !x.contains("k2"), "{x}");
        assert!(h.len() == 1 && h[0].needed && h[0].thing == Some(('e', 1)));
    }
}
