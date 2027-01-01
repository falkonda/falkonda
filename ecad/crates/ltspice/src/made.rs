//! Models for parts that LTspice calculates in its own way: ideal amplifiers, logic, a timer. They
//! are written for this program and do what LTspice's guide says of its own.

use std::collections::BTreeSet;
use std::fmt::Write;

/// Values by name, `Vhigh=5 Td=10n`, as they follow a part.
pub fn values(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let name = rest[..end].trim_matches([',', ' ']).to_owned();
        let after = rest[end..].trim_start();
        let Some(value) = after.strip_prefix('=').map(str::trim_start) else {
            if !name.is_empty() {
                out.push((name, String::new()));
            }
            rest = if end == 0 { "" } else { after };
            continue;
        };
        let mut depth = 0;
        let end = value.find(|c: char| {
            depth += i32::from(matches!(c, '{' | '(')) - i32::from(matches!(c, '}' | ')'));
            depth <= 0 && (c.is_whitespace() || c == ',')
        });
        let end = end.unwrap_or(value.len());
        out.push((name, value[..end].to_owned()));
        rest = value[end..].trim_start_matches([' ', '\t', ',']);
    }
    out
}

struct Values(Vec<(String, String)>);

impl Values {
    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().rev().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// The value in brackets, or the usual one.
    fn or(&self, name: &str, usual: &str) -> String {
        let own = self.get(name).filter(|v| !v.is_empty()).unwrap_or(usual);
        format!("{{{}}}", own.trim_matches(['{', '}']))
    }
}

/// An amplifier with a limited speed, swing and current. Its pins are +, -, V+, V- and the output.
pub fn amplifier(name: &str, given: &str) -> String {
    let v = Values(values(given));
    let (gain, speed, slew) = (v.or("Avol", "1Meg"), v.or("GBW", "10Meg"), v.or("Slew", "10Meg"));
    let (current, rail, offset, input) = (v.or("Ilimit", "25m"), v.or("Rail", "0"), v.or("Vos", "0"), v.or("Rin", "500Meg"));
    format!(
        "* An operational amplifier: gain, bandwidth, slew rate, swing and current are limited\n\
         .subckt {name} plus minus high low out\n\
         .param avol={gain} gbw={speed} slew={slew} imax={current} rail={rail} vos={offset}\n\
         Rin plus minus {input}\n\
         B1 0 x I=1n*slew*tanh(6.2832*gbw*(V(plus,minus)+vos)/slew)\n\
         C1 x 0 1n\n\
         R1 x 0 {{avol/(6.2832n*gbw)}}\n\
         B2 x 0 I=uramp(V(x)-V(high)+rail)-uramp(V(low)+rail-V(x))\n\
         B3 out 0 I=imax*tanh((V(out)-V(x))/imax)\n\
         .ends\n"
    )
}

/// An amplifier without a supply. Its pins are -, + and the output.
pub fn ideal(name: &str, given: &str) -> String {
    let v = Values(values(given));
    let (gain, speed) = (v.or("Aol", "100K"), v.or("GBW", "10Meg"));
    format!(
        "* An operational amplifier without limits but its bandwidth\n\
         .subckt {name} minus plus out\n\
         .param aol={gain} gbw={speed}\n\
         G1 0 out plus minus {{aol}}\n\
         R1 out 0 1\n\
         C1 out 0 {{1/(6.2832*gbw)}}\n\
         .ends\n"
    )
}

/// The timer 555.
pub fn timer(name: &str) -> String {
    format!(
        "* A timer 555\n\
         .subckt {name} gnd trig out rst cv thrs dis vcc\n\
         R1 vcc cv 5k\nR2 cv half 5k\nR3 half gnd 5k\n\
         * One while the output is high\n\
         B1 0 q I=1m*(max(0.5+0.5*tanh(2k*(V(half)-V(trig))),(0.5+0.5*tanh(20*(V(q)-0.5)))*(0.5+0.5*tanh(2k*(V(cv)-V(thrs)))))*(0.5+0.5*tanh(20*(V(rst,gnd)-0.7)))-V(q))\n\
         C1 q 0 100p\n\
         B2 o 0 V=V(gnd)+0.1+max(0,V(vcc,gnd)-1.6)*(0.5+0.5*tanh(20*(V(q)-0.5)))\nR4 o out 10\n\
         B3 dis gnd I=V(dis,gnd)*(1n+0.1*(0.5-0.5*tanh(20*(V(q)-0.5))))\n\
         .ends\n"
    )
}

/// A part of LTspice's logic. `ends` are the names of those of its pins that are connected, in the
/// order that they have here. `None` for one that is not known.
pub fn logic(name: &str, kind: &str, given: &str, ends: &[String]) -> Option<String> {
    let v = Values(values(given));
    let own: BTreeSet<&str> = ends.iter().map(String::as_str).collect();
    let has = |n: &str| own.contains(n);
    let com = if has("COM") { "COM" } else { "0" };
    let inputs: Vec<&str> = ["A", "B", "C", "D", "E"].into_iter().filter(|n| has(n)).collect();
    let mut out = String::new();
    let pins: Vec<String> = ends.iter().map(|e| pin(e)).collect();
    let _ = writeln!(out, "* {kind} with the values {}", if given.trim().is_empty() { "that LTspice has by itself" } else { given.trim() });
    let _ = writeln!(out, ".subckt {name} {}", pins.join(" "));
    let _ = writeln!(out, ".param hi={} lo={}", v.or("Vhigh", "1"), v.or("Vlow", "0"));
    let _ = writeln!(out, ".param ref={}", v.or("Ref", "(hi+lo)/2"));
    // Whether an input is above the middle.
    let is_high = |n: &str| format!("(0.5+0.5*tanh(50*(V({},{com})-ref)/(hi-lo)))", pin(n));
    let sharp = |node: &str| format!("(0.5+0.5*tanh(20*(V({node})-0.5)))");
    let steady = |node: &str, wanted: &str| format!("B{node} 0 {node} I=1m*({wanted}-V({node}))\nC{node} {node} 0 1p\nR{node} {node} 0 1G\n");
    let all: Vec<String> = inputs.iter().map(|n| is_high(n)).collect();
    let kind = kind.to_ascii_lowercase();
    let state = match kind.as_str() {
        _ if inputs.is_empty() && !matches!(kind.as_str(), "dflop" | "srflop") => return None,
        "and" => format!("Bs s 0 V={}\n", all.join("*")),
        "or" => format!("Bs s 0 V=1-{}\n", all.iter().map(|a| format!("(1-{a})")).collect::<Vec<_>>().join("*")),
        "xor" => {
            let first = all[0].clone();
            let sum = all[1..].iter().fold(first, |a, b| format!("({a}+{b}-2*{a}*{b})"));
            format!("Bs s 0 V={sum}\n")
        }
        "inv" | "buf" | "buf1" => format!("Bs s 0 V={}\n", all[0]),
        "schmtbuf" | "schmtinv" => {
            let input = format!("V({},{com})", pin(inputs[0]));
            let _ = writeln!(out, ".param vt={} vh={}", v.or("Vt", "0.5"), v.or("Vh", "0.1"));
            // The threshold goes down once the output is high.
            steady("s", &format!("(0.5+0.5*tanh(200*({input}-vt+vh*(2*{}-1))/(hi-lo)))", sharp("s")))
        }
        "srflop" => {
            let (set, reset) = (if has("S") { is_high("S") } else { "0".into() }, if has("R") { is_high("R") } else { "0".into() });
            steady("s", &format!("(1-{reset})*max({set},{})", sharp("s")))
        }
        "dflop" => {
            let (d, clock) = (if has("D") { is_high("D") } else { "0".into() }, if has("CLK") { is_high("CLK") } else { "0".into() });
            let first = steady("m", &format!("((1-V(k))*{d}+V(k)*{})", sharp("m")));
            let held = format!("(V(k)*{}+(1-V(k))*{})", sharp("m"), sharp("s"));
            let held = if has("PRE") { format!("max({held},{})", is_high("PRE")) } else { held };
            let held = if has("CLR") { format!("({held}*(1-{}))", is_high("CLR")) } else { held };
            format!("Bk k 0 V={clock}\n{first}{}", steady("s", &held))
        }
        _ => return None,
    };
    out += &state;
    // The delay is that of a resistor and a capacitor up to the middle.
    let delay = v.get("Td").filter(|d| !d.is_empty());
    let node = match delay {
        Some(_) => {
            let _ = writeln!(out, "Bt t0 0 V={}\nRt t0 t 1k\nCt t 0 {{({})/693.15}}", sharp("s"), v.or("Td", "0").trim_matches(['{', '}']));
            "t"
        }
        None => "s",
    };
    let resistance = v.or("Rout", "1");
    for (end, inverted) in [("Q", false), ("~Q", true)] {
        if has(end) {
            let level = if inverted { format!("(1-{})", sharp(node)) } else { sharp(node) };
            let p = pin(end);
            let _ = writeln!(out, "Bo{p} o{p} 0 V=V({com})+lo+(hi-lo)*{level}\nRo{p} o{p} {p} {resistance}");
        }
    }
    Some(out + ".ends\n")
}

/// The name of a pin in the text of a model.
pub fn pin(name: &str) -> String {
    match name {
        "~Q" => "qn".to_owned(),
        name => name.to_ascii_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values() {
        let all = values("Vhigh=5, Td = {a + b} level.2 Rin=(1 + 2)");
        let all: Vec<(&str, &str)> = all.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(all, [("Vhigh", "5"), ("Td", "{a + b}"), ("level.2", ""), ("Rin", "(1 + 2)")]);
        assert!(values("  ").is_empty());
        assert_eq!(values("=1").len(), 1);
    }

    #[test]
    fn logic_has_only_what_is_connected() {
        let ends = ["A", "B", "Q"].map(String::from);
        let text = logic("g", "AND", "Vhigh=5", &ends).unwrap();
        assert!(text.contains(".subckt g a b q\n") && text.contains("hi={5}") && !text.contains("qn"));
        assert!(logic("g", "COUNTER", "", &ends).is_none());
        assert!(logic("g", "DFLOP", "", &ends).is_some());
    }
}
