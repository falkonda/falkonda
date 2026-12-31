//! Numbers as people write them: `20`, `reach/2`, `1in + 3`, `sqrt(2)*wall`, `3/8 in`.
use std::collections::BTreeSet;

/// Millimetres in a unit; degrees are what angles are kept in.
const UNITS: [(&str, f64); 6] = [("mm", 1.0), ("cm", 10.0), ("m", 1000.0), ("in", 25.4), ("ft", 304.8), ("deg", 1.0)];
const FUNCTIONS: [&str; 20] = ["sqrt", "abs", "min", "max", "round", "floor", "ceil", "sin", "cos", "tan", "asin", "acos", "atan", "hypot", "exp", "ln", "log", "sinh", "cosh", "tanh"];
/// How many of them the script language has as well: the first ones.
const SCRIPTED: usize = 14;

/// Works out a sum. `names` gives the value of a parameter. Errors are whole sentences without a full stop.
pub fn evaluate(text: &str, names: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
    let mut p = Parser { s: clean(text), i: 0, names, deep: 0 };
    let v = p.sum()?;
    p.space();
    if p.i < p.s.len() { return Err(format!("Did not expect \"{}\"", p.s[p.i..].iter().take(6).collect::<String>())); }
    if !v.is_finite() { return Err("That is not a number".into()); }
    Ok(v)
}

/// The parameters a sum uses.
pub fn names_in(text: &str) -> BTreeSet<String> { words(text).into_iter().map(|(a, b, s)| s[a..b].iter().collect()).collect() }

/// The same sum with a parameter called something else.
pub fn rename(text: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut all = vec![];
    for (a, b, s) in words(text) {
        all = s;
        if all[a..b].iter().collect::<String>() == from { out.extend(&all[last..a]); out.push_str(to); last = b; }
    }
    if last == 0 && out.is_empty() { return text.into(); }
    out.extend(&all[last..]);
    out
}

/// A number and nothing else, such as `12.5` or `3 mm`.
pub fn plain(text: &str) -> bool { names_in(text).is_empty() && !text.trim().trim_start_matches('-').contains(['+', '-', '*', '/', '^', '(']) }

/// A sum keeps its names; only its loose end changes: `thick - 4` moved by -1 is `thick - 5`.
pub fn shift(text: &str, by: f64) -> String {
    let t = text.trim();
    if names_in(t).is_empty() { if let Ok(v) = evaluate(t, &|_| None) { return number(v + by); } }
    let cut = t.rfind(['+', '-']).filter(|i| *i > 0 && t[*i + 1..].trim().parse::<f64>().is_ok() && !t[..*i].trim_end().ends_with(['+', '-', '*', '/', '^', '(', ';']) && t[..*i].matches('(').count() == t[..*i].matches(')').count());
    let (base, off) = match cut { Some(i) => (t[..i].trim_end(), t[i + 1..].trim().parse::<f64>().unwrap_or(0.0) * if t[i..].starts_with('-') { -1.0 } else { 1.0 }), None => (t, 0.0) };
    let off = round4(off + by);
    if off == 0.0 { base.into() } else { format!("{base} {} {}", if off < 0.0 { '-' } else { '+' }, number(off.abs())) }
}

pub fn round4(v: f64) -> f64 { (v * 1e4).round() / 1e4 + 0.0 }
/// How a number is written down: at most four digits after the point.
pub fn number(v: f64) -> String { format!("{}", round4(v)) }

/// Whether something may be the name of a parameter; the error says why not.
pub fn good_name(n: &str) -> Result<(), String> {
    let mut c = n.chars();
    match c.next() { None => return Err("Give it a name".into()), Some(c) if !(c.is_alphabetic() || c == '_') => return Err("A name begins with a letter".into()), _ => {} }
    if !c.all(|c| c.is_alphanumeric() || c == '_') { return Err("A name has only letters, digits and _".into()); }
    if n == "pi" || FUNCTIONS.contains(&n) || UNITS.iter().any(|u| u.0 == n) { return Err(format!("\"{n}\" already means something in a sum")); }
    Ok(())
}

/// The same sum in the words of the script language, and how firmly it holds together: 3 stands on its own, 2 is a power or
/// has a sign, 1 is a product, 0 a sum. `name` says what a parameter is called there. `None` if it is no sum.
pub fn code(text: &str, name: &dyn Fn(&str) -> String) -> Option<(String, u8)> {
    let mut p = Writer { s: clean(text), i: 0, name, deep: 0 };
    let v = p.sum()?;
    p.space();
    (p.i == p.s.len()).then_some(v)
}
/// A sum of the script language as it is written in a part.
pub fn from_code(text: &str) -> String { text.trim().replace("**", "^").replace(',', ";") }

/// Reads a sum like [`Parser`], but writes it down again instead of working it out.
struct Writer<'a> { s: Vec<char>, i: usize, name: &'a dyn Fn(&str) -> String, deep: usize }
impl Writer<'_> {
    fn space(&mut self) { while self.s.get(self.i) == Some(&' ') { self.i += 1; } }
    fn eat(&mut self, c: char) -> bool { self.space(); let hit = self.s.get(self.i) == Some(&c); if hit { self.i += 1; } hit }
    fn word(&mut self) -> String { self.space(); self.s[self.i.min(self.s.len())..].iter().take_while(|c| letter(**c)).collect() }
    fn digits(&mut self) -> String { let t: String = self.s[self.i.min(self.s.len())..].iter().take_while(|c| c.is_ascii_digit() || **c == '.').collect(); self.i += t.len(); t }
    fn hold((t, k): (String, u8), least: u8) -> String { if k < least { format!("({t})") } else { t } }
    /// Takes the unit that follows, if one does.
    fn unit(&mut self) -> Option<&'static str> { let w = self.word(); let u = UNITS.iter().find(|u| u.0 == w)?.0; self.i += u.len(); Some(u) }
    fn sized(&mut self, v: (String, u8)) -> (String, u8) {
        let digits = v.0.chars().all(|c| c.is_ascii_digit() || c == '.');
        match self.unit() {
            None | Some("mm" | "deg") => v,
            Some(u @ ("cm" | "in")) if digits => (v.0 + u, 3),
            Some(u) => (format!("{}*{}", Self::hold(v, 1), match u { "cm" => "10", "in" => "25.4", "ft" => "304.8", _ => "1000" }), 1),
        }
    }
    fn atom(&mut self) -> Option<(String, u8)> {
        self.space();
        if self.deep > 200 { return None; }
        self.deep += 1;
        let v = self.atom_here();
        self.deep -= 1;
        v
    }
    fn atom_here(&mut self) -> Option<(String, u8)> {
        if self.eat('(') { let v = self.sum()?; if !self.eat(')') { return None; } return Some(self.sized(v)); }
        if self.eat('-') { let v = self.power()?; return Some((format!("-{}", Self::hold(v, 2)), 2)); }
        if self.eat('+') { return self.power(); }
        let n = self.digits();
        if !n.is_empty() {
            // a fraction with a unit is one number
            let old = self.i;
            if self.eat('/') { self.space(); let d = self.digits(); if !d.is_empty() && let Some(u) = self.unit() { return Some((match u { "mm" | "deg" => format!("{n}/{d}"), "cm" | "in" => format!("{n}/{d}*1{u}"), "ft" => format!("{n}/{d}*304.8"), _ => format!("{n}/{d}*1000") }, 1)); } }
            self.i = old;
            return Some(self.sized((n, 3)));
        }
        let w = self.word();
        if w.is_empty() { return None; }
        self.i += w.chars().count();
        if self.eat('(') {
            if !FUNCTIONS[..SCRIPTED].contains(&&*w) { return None; }
            let mut a = vec![self.sum()?.0];
            while self.eat(';') { a.push(self.sum()?.0); }
            return self.eat(')').then(|| (format!("{w}({})", a.join(",")), 3));
        }
        Some((if w == "pi" { w } else { (self.name)(&w) }, 3))
    }
    fn power(&mut self) -> Option<(String, u8)> { let v = self.atom()?; if self.eat('^') { let e = self.power()?; Some((format!("{}**{}", Self::hold(v, 3), Self::hold(e, 2)), 2)) } else { Some(v) } }
    fn product(&mut self) -> Option<(String, u8)> {
        let mut v = self.power()?;
        loop { let c = if self.eat('*') { '*' } else if self.eat('/') { '/' } else { return Some(v) }; let r = self.power()?; v = (format!("{}{c}{}", Self::hold(v, 1), Self::hold(r, 2)), 1); }
    }
    fn sum(&mut self) -> Option<(String, u8)> {
        let mut v = self.product()?;
        loop { let c = if self.eat('+') { '+' } else if self.eat('-') { '-' } else { return Some(v) }; let r = self.product()?; v = (format!("{}{c}{}", v.0, Self::hold(r, 1)), 0); }
    }
}

fn clean(t: &str) -> Vec<char> { t.chars().flat_map(|c| match c { ',' => vec!['.'], '"' | '″' => vec!['i', 'n'], '°' => vec!['d', 'e', 'g'], '×' | '·' => vec!['*'], '÷' => vec!['/'], '−' | '–' => vec!['-'], c if c.is_whitespace() => vec![' '], c => vec![c] }).collect() }

/// Every word that stands for a parameter: from, to, and the letters.
fn words(text: &str) -> Vec<(usize, usize, Vec<char>)> {
    let s: Vec<char> = text.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < s.len() {
        if s[i].is_ascii_digit() || s[i] == '.' {
            while i < s.len() && (s[i].is_ascii_digit() || s[i] == '.' || s[i] == ',') { i += 1; }
            // the unit behind a number is not a name
            let mut j = i;
            while j < s.len() && s[j] == ' ' { j += 1; }
            let k = (j..s.len()).find(|k| !letter(s[*k])).unwrap_or(s.len());
            if UNITS.iter().any(|u| u.0 == s[j..k].iter().collect::<String>()) { i = k; }
        } else if s[i].is_alphabetic() || s[i] == '_' {
            let k = (i..s.len()).find(|k| !letter(s[*k])).unwrap_or(s.len());
            let w: String = s[i..k].iter().collect();
            let call = s[k..].iter().find(|c| **c != ' ') == Some(&'(');
            let unit = UNITS.iter().any(|u| u.0 == w) && out_of_bracket(&s[..i]);
            if w != "pi" && !unit && !(call && FUNCTIONS.contains(&w.as_str())) { out.push((i, k, s.clone())); }
            i = k;
        } else { i += 1; }
    }
    out
}
fn letter(c: char) -> bool { c.is_alphanumeric() || c == '_' }
/// `(a + b) mm`: a unit behind a closing bracket.
fn out_of_bracket(s: &[char]) -> bool { s.iter().rev().find(|c| **c != ' ') == Some(&')') }

struct Parser<'a> { s: Vec<char>, i: usize, names: &'a dyn Fn(&str) -> Option<f64>, deep: u32 }

impl Parser<'_> {
    fn space(&mut self) { while self.s.get(self.i) == Some(&' ') { self.i += 1; } }
    fn eat(&mut self, c: char) -> bool { self.space(); if self.s.get(self.i) == Some(&c) { self.i += 1; true } else { false } }
    fn word(&self, at: usize) -> String { self.s[at.min(self.s.len())..].iter().take_while(|c| letter(**c)).collect() }
    fn unit(&mut self, v: f64) -> f64 {
        let old = self.i;
        self.space();
        let w = self.word(self.i);
        match UNITS.iter().find(|u| u.0 == w) { Some(u) => { self.i += w.chars().count(); v * u.1 } None => { self.i = old; v } }
    }
    fn digits(&mut self) -> Option<f64> {
        let t: String = self.s[self.i.min(self.s.len())..].iter().take_while(|c| c.is_ascii_digit() || **c == '.').collect();
        let v = t.parse().ok()?;
        self.i += t.len();
        Some(v)
    }
    fn atom(&mut self) -> Result<f64, String> {
        self.space();
        self.deep += 1;
        if self.deep > 200 { return Err("The sum has too many brackets".into()); }
        let v = self.atom_here();
        self.deep -= 1;
        v
    }
    fn atom_here(&mut self) -> Result<f64, String> {
        if self.eat('(') { let v = self.sum()?; if !self.eat(')') { return Err("A bracket is still open".into()); } return Ok(self.unit(v)); }
        if self.eat('-') { return Ok(-self.power()?); }
        if self.eat('+') { return self.power(); }
        if let Some(v) = self.digits() {
            // a fraction with a unit is one number: 3/8 in
            let old = self.i;
            if self.eat('/') { self.space(); if let Some(d) = self.digits() && d != 0.0 { let u = self.unit(1.0); if u != 1.0 || self.s[..self.i].ends_with(&['m', 'm']) { return Ok(v / d * u); } } self.i = old; }
            return Ok(self.unit(v));
        }
        let w = self.word(self.i);
        if w.is_empty() { return Err(match self.s.get(self.i) { None => "The sum is not finished".into(), Some(c) => format!("Did not expect \"{c}\"") }); }
        self.i += w.chars().count();
        if self.eat('(') {
            let mut a = vec![self.sum()?];
            while self.eat(';') { a.push(self.sum()?); }
            if !self.eat(')') { return Err("A bracket is still open".into()); }
            return call(&w, &a);
        }
        if w == "pi" { return Ok(std::f64::consts::PI); }
        (self.names)(&w).ok_or_else(|| format!("No parameter is called {w}"))
    }
    fn power(&mut self) -> Result<f64, String> { let v = self.atom()?; if self.eat('^') { Ok(v.powf(self.power()?)) } else { Ok(v) } }
    fn product(&mut self) -> Result<f64, String> {
        let mut v = self.power()?;
        loop {
            if self.eat('*') { v *= self.power()?; } else if self.eat('/') { let d = self.power()?; if d == 0.0 { return Err("Cannot divide by zero".into()); } v /= d; } else { return Ok(v); }
        }
    }
    fn sum(&mut self) -> Result<f64, String> { let mut v = self.product()?; loop { if self.eat('+') { v += self.product()?; } else if self.eat('-') { v -= self.product()?; } else { return Ok(v); } } }
}

fn call(f: &str, a: &[f64]) -> Result<f64, String> {
    let one = |g: fn(f64) -> f64| if a.len() == 1 { Ok(g(a[0])) } else { Err(format!("{f} takes one number")) };
    match f {
        "sqrt" => if a[0] < 0.0 { Err("There is no root of a number below zero".into()) } else { one(f64::sqrt) },
        "abs" => one(f64::abs), "round" => one(f64::round), "floor" => one(f64::floor), "ceil" => one(f64::ceil),
        "sin" => one(|x| x.to_radians().sin()), "cos" => one(|x| x.to_radians().cos()), "tan" => one(|x| x.to_radians().tan()),
        "asin" => one(|x| x.asin().to_degrees()), "acos" => one(|x| x.acos().to_degrees()), "atan" => one(|x| x.atan().to_degrees()),
        "exp" => one(f64::exp), "sinh" => one(f64::sinh), "cosh" => one(f64::cosh), "tanh" => one(f64::tanh),
        "ln" | "log" => if a[0] <= 0.0 { Err(format!("{f} needs a number above zero")) } else { one(if f == "ln" { f64::ln } else { f64::log10 }) },
        "min" => Ok(a.iter().copied().fold(f64::INFINITY, f64::min)), "max" => Ok(a.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        "hypot" => Ok(a.iter().map(|x| x * x).sum::<f64>().sqrt()),
        _ => Err(format!("There is no function called {f}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn val(t: &str) -> Result<f64, String> { evaluate(t, &|n| match n { "reach" => Some(150.0), "wall" => Some(5.0), "മതിൽ" => Some(7.0), _ => None }) }

    #[test]
    fn sums_come_out_right() {
        for (t, v) in [("20", 20.0), ("reach/2", 75.0), ("1in + 3", 28.4), ("3/8 in", 9.525), ("2^3^2", 512.0), ("-2^2", -4.0), ("(reach + 10) / wall", 32.0), ("sin(30)*10", 5.0), ("max(1;2;wall)", 5.0), ("1,5 cm", 15.0), ("90°", 90.0), ("2×wall − 1", 9.0), ("1/2", 0.5), ("5 mm / 2", 2.5), ("(1+1)cm", 20.0), ("atan(1)", 45.0), ("ln(exp(2))", 2.0), ("log(1000)", 3.0), ("cosh(0) + tanh(0) - sinh(0)", 1.0)] {
            let g = val(t);
            assert!(g.as_ref().is_ok_and(|g| (g - v).abs() < 1e-9), "{t}: {g:?}");
        }
    }

    #[test]
    fn mistakes_are_sentences() {
        for (t, m) in [("", "The sum is not finished"), ("3 +", "The sum is not finished"), ("(3", "A bracket is still open"), ("foo", "No parameter is called foo"), ("bar(3)", "There is no function called bar"), ("1/0", "Cannot divide by zero"), ("3 4", "Did not expect \"4\""), ("sqrt(-1)", "There is no root of a number below zero")] { assert_eq!(val(t).unwrap_err(), m, "{t}"); }
        assert!(val(&"(".repeat(5000)).is_err());
    }

    #[test]
    fn names_are_found_and_changed() {
        assert_eq!(names_in("reach/2 + 3 in + sin(wall) + (a+b) mm").into_iter().collect::<Vec<_>>(), ["a", "b", "reach", "wall"]);
        assert_eq!(rename("reach/2 + reach2 - reach", "reach", "arm"), "arm/2 + reach2 - arm");
        assert_eq!(rename("2*3", "x", "y"), "2*3");
        assert!(plain("12.5 mm") && plain("-3") && !plain("reach") && !plain("3+4"));
        assert!(good_name("wall_2").is_ok() && good_name("2a").is_err() && good_name("sin").is_err() && good_name("mm").is_err() && good_name("a b").is_err());
    }

    #[test]
    fn sums_are_said_in_the_script_language() {
        let say = |t: &str| code(t, &|n| if n == "top" { "top_".into() } else { n.into() });
        for (t, c, k) in [("20", "20", 3), ("reach / 2", "reach/2", 1), ("reach - 4", "reach-4", 0), ("(a + b) * 2", "(a+b)*2", 1), ("a - (b - c)", "a-(b-c)", 0), ("a - (b * c)", "a-b*c", 0), ("2^3^2", "2**3**2", 2), ("(2^3)^2", "(2**3)**2", 2), ("-2^2", "-2**2", 2),
            ("1in + 3", "1in+3", 0), ("3/8 in", "3/8*1in", 1), ("2 cm", "2cm", 3), ("20 mm", "20", 3), ("(a+b) cm", "(a+b)*10", 1), ("2 m", "2*1000", 1), ("max(1;2;top)", "max(1,2,top_)", 3), ("sqrt(2)*pi", "sqrt(2)*pi", 1), ("12,5", "12.5", 3), ("a/(b*c)", "a/(b*c)", 1), ("2*-a", "2*-a", 1)] {
            assert_eq!(say(t), Some((c.to_string(), k)), "{t}");
        }
        for t in ["", "3 +", "(3", "bar(2)", "3 4"] { assert_eq!(say(t), None, "{t}"); }
        assert_eq!(from_code("max(a,2)**2"), "max(a;2)^2");
    }

    #[test]
    fn a_pull_changes_only_the_loose_end() {
        assert_eq!(shift("thick - 4", -1.0), "thick - 5");
        assert_eq!(shift("thick - 4", 4.0), "thick");
        assert_eq!(shift("thick", 2.5), "thick + 2.5");
        assert_eq!(shift("20", 0.5), "20.5");
        assert_eq!(shift("thick*(2+3)", 1.0), "thick*(2+3) + 1");
        assert_eq!(shift("1in", 1.0), "26.4");
        assert_eq!(number(0.1 + 0.2), "0.3");
    }
}
