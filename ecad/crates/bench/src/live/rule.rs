//! Logic chips told by formulas, for those that fit none of the usual kinds. A formula names pins by
//! their numbers, and what the chip remembers by letters:
//!
//! ```text
//! 12:1&2             pin 12 is high while 1 and 2 are
//! 4,1,13:[5,3]+[6,2] pins 4, 1 and 13 are the sum of two numbers, the lowest bit first
//! 7:a?!1             tri-state: only while 1 is low
//! o7:a               open: pulls down, or lets go
//! a@14:a+#1          a takes a new value as 14 rises, from what was there before
//! a@@15:#0           a is that as long as 15 is high
//! ```
//!
//! `#5` is the number five, `%x` the bit of that number, `/x` how many bits a number has, `$x` the
//! segments of a digit. `!` turns a yes into a no, `~` turns all bits. Tightest first: these signs, `*`,
//! `+ - << >>`, `== < >`, `&`, `^`, `|`.

use super::logic::{DIGITS, Out, Pin, Unit};
use super::ports::Drive;

/// A chip as formulas, over its inputs in the order of the unit.
#[derive(PartialEq, Eq, Debug, Default)]
pub struct Rule {
    /// Letter, clock, value.
    clocked: Vec<(usize, Sum, Sum)>,
    /// Letter, while, value.
    held: Vec<(usize, Sum, Sum)>,
    outputs: Vec<Output>,
}

#[derive(PartialEq, Eq, Debug)]
struct Output {
    pins: usize,
    value: Sum,
    enable: Option<Sum>,
    is_open: bool,
}

/// How many letters there are.
pub const LETTERS: usize = 8;

#[derive(PartialEq, Eq, Debug, Clone)]
enum Sum {
    Number(u32),
    Input(usize),
    Letter(usize),
    /// Several bits as a number, the lowest one first.
    Bits(Vec<Sum>),
    One(u8, Box<Sum>),
    Two(u8, Box<[Sum; 2]>),
}

impl Sum {
    fn value(&self, now: &[bool], letters: &[u32; LETTERS]) -> u32 {
        match self {
            Sum::Number(n) => *n,
            Sum::Input(i) => u32::from(now[*i]),
            Sum::Letter(i) => letters[*i],
            Sum::Bits(bits) => {
                let bits = bits.iter().enumerate();
                bits.map(|(i, b)| (b.value(now, letters) & 1) << i).sum()
            }
            Sum::One(sign, of) => {
                let v = of.value(now, letters);
                match sign {
                    b'!' => u32::from(v == 0),
                    b'~' => !v,
                    b'%' => 1u32.checked_shl(v).unwrap_or(0),
                    b'/' => u32::BITS - v.leading_zeros(),
                    _ => DIGITS.get(v as usize).map_or(0, |d| u32::from(*d)),
                }
            }
            Sum::Two(sign, of) => {
                let (a, b) = (of[0].value(now, letters), of[1].value(now, letters));
                match sign {
                    b'|' => a | b,
                    b'^' => a ^ b,
                    b'&' => a & b,
                    b'=' => u32::from(a == b),
                    b'<' => u32::from(a < b),
                    b'>' => u32::from(a > b),
                    b'+' => a.wrapping_add(b),
                    b'-' => a.wrapping_sub(b),
                    b'l' => a.checked_shl(b).unwrap_or(0),
                    b'r' => a.checked_shr(b).unwrap_or(0),
                    _ => a.wrapping_mul(b),
                }
            }
        }
    }
}

/// Reads a formula, and finds out which pins it looks at.
struct Reader<'a> {
    rest: &'a str,
    inputs: &'a mut Vec<Pin>,
}

/// Signs between two values, the loosest first, and how each is told inside.
const SIGNS: [&[(&str, u8)]; 6] = [
    &[("|", b'|')],
    &[("^", b'^')],
    &[("&", b'&')],
    &[("==", b'='), ("<", b'<'), (">", b'>')],
    &[("+", b'+'), ("-", b'-'), ("<<", b'l'), (">>", b'r')],
    &[("*", b'*')],
];

impl Reader<'_> {
    fn take(&mut self, sign: &str) -> bool {
        let is_there = self.rest.starts_with(sign);
        // `<` isn't the first half of `<<`.
        let is_half = matches!(sign, "<" | ">") && self.rest[1..].starts_with(sign);
        if is_there && !is_half {
            self.rest = &self.rest[sign.len()..];
        }
        is_there && !is_half
    }

    fn number(&mut self) -> Option<u32> {
        let digits = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        let (number, rest) = self.rest.split_at(digits);
        self.rest = rest;
        number.parse().ok()
    }

    fn sum(&mut self, level: usize) -> Option<Sum> {
        let Some(signs) = SIGNS.get(level) else { return self.one() };
        let mut all = self.sum(level + 1)?;
        while !self.rest.is_empty() {
            let Some(sign) = signs.iter().find(|s| self.take(s.0)) else { break };
            all = Sum::Two(sign.1, Box::new([all, self.sum(level + 1)?]));
        }
        Some(all)
    }

    fn one(&mut self) -> Option<Sum> {
        let first = self.rest.bytes().next()?;
        if first.is_ascii_digit() {
            let pin = Pin::Number(self.number()?);
            let at = self.inputs.iter().position(|p| *p == pin).unwrap_or(self.inputs.len());
            if at == self.inputs.len() {
                self.inputs.push(pin);
            }
            return Some(Sum::Input(at));
        }
        self.rest = &self.rest[1..];
        Some(match first {
            b'#' => Sum::Number(self.number()?),
            b'a'..=b'h' => Sum::Letter(usize::from(first - b'a')),
            b'!' | b'~' | b'%' | b'/' | b'$' => Sum::One(first, Box::new(self.one()?)),
            b'(' => {
                let inner = self.sum(0)?;
                self.take(")").then_some(inner)?
            }
            b'[' => {
                let mut bits = vec![self.sum(0)?];
                while self.take(",") {
                    bits.push(self.sum(0)?);
                }
                self.take("]").then_some(Sum::Bits(bits))?
            }
            _ => return None,
        })
    }

    fn whole(&mut self, text: &str) -> Option<Sum> {
        let mut inner = Reader { rest: text, inputs: self.inputs };
        let sum = inner.sum(0)?;
        inner.rest.is_empty().then_some(sum)
    }
}

impl Rule {
    /// The rule, its inputs and its outputs.
    pub(super) fn read<'a>(
        words: impl Iterator<Item = &'a str>,
    ) -> Option<(Rule, Vec<Pin>, Vec<Out>)> {
        let (mut rule, mut inputs, mut outputs) = (Rule::default(), Vec::new(), Vec::new());
        let mut reader = Reader { rest: "", inputs: &mut inputs };
        for word in words {
            let (what, value) = word.split_once(':')?;
            if let Some((letter, when)) = what.split_once('@') {
                let letter = usize::from(letter.bytes().next()?.checked_sub(b'a')?);
                let held = when.strip_prefix('@');
                let one =
                    (letter, reader.whole(held.unwrap_or(when))?, reader.whole(value)?);
                if held.is_some() { &mut rule.held } else { &mut rule.clocked }.push(one);
                continue;
            }
            let (value, enable) = match value.split_once('?') {
                Some((value, enable)) => (value, Some(reader.whole(enable)?)),
                None => (value, None),
            };
            let is_open = what.starts_with('o');
            let pins = what.trim_start_matches('o').split(',');
            let before = outputs.len();
            for pin in pins {
                outputs.push(Out::Pin(Pin::Number(pin.parse().ok()?)));
            }
            let pins = outputs.len() - before;
            rule.outputs.push(Output { pins, value: reader.whole(value)?, enable, is_open });
        }
        Some((rule, inputs, outputs))
    }

    /// What comes out, with the inputs as they were before. Nothing rises when it is new.
    pub(super) fn react(
        &self,
        now: &[bool],
        last: Option<&[bool]>,
        letters: &mut [u32; LETTERS],
    ) -> Vec<Drive> {
        if let Some(last) = last {
            let before = *letters;
            for (letter, clock, value) in &self.clocked {
                if clock.value(now, &before) != 0 && clock.value(last, &before) == 0 {
                    letters[*letter] = value.value(last, &before);
                }
            }
        }
        for (letter, when, value) in &self.held {
            if when.value(now, letters) != 0 {
                letters[*letter] = value.value(now, letters);
            }
        }
        let mut all = Vec::new();
        for output in &self.outputs {
            let is_on = output.enable.as_ref().is_none_or(|e| e.value(now, letters) != 0);
            let value = output.value.value(now, letters);
            all.extend((0..output.pins).map(|i| match value >> i & 1 == 1 {
                _ if !is_on => Drive::Off,
                true if output.is_open => Drive::Off,
                is_high => Drive::of(is_high),
            }));
        }
        all
    }
}

/// A unit out of a rule. It lives as long as the program, as the table does.
pub(super) fn unit<'a>(words: impl Iterator<Item = &'a str>, is_steady: bool) -> Option<Unit> {
    let (rule, inputs, outputs) = Rule::read(words)?;
    let does = super::logic::Does::Rule(Box::leak(Box::new(rule)));
    Some(Unit { does, inputs, outputs, is_steady, is_open: false })
}
