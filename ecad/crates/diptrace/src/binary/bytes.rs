//! The smallest pieces of a file: numbers, texts and flags, one after the other without names.

/// What stands for zero in whole numbers and in lengths.
const ZERO: i64 = 1_000_000;
const REAL_ZERO: i64 = 1_000_000_000;

/// Longer texts are a sign of being in the wrong place.
const LONGEST: usize = 1 << 20;

/// More things in a list are one too.
const MOST: i64 = 1_000_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Flag(bool),
    Int(i64),
    /// In the smallest unit, 1/30000 mm for lengths.
    Real(i64),
    Text(String),
    Color(u32),
}

pub struct Bytes<'a> {
    pub data: &'a [u8],
    pub at: usize,
    /// Texts have two bytes for each letter.
    pub wide: bool,
}

impl<'a> Bytes<'a> {
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(bytes)
    }

    fn number(&mut self, n: usize) -> Option<i64> {
        Some(self.take(n)?.iter().fold(0, |sum, b| sum << 8 | i64::from(*b)))
    }

    pub fn flag(&mut self) -> Option<bool> {
        match self.take(1)?[0] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    pub fn int(&mut self) -> Option<i64> {
        Some(self.number(3)? - ZERO)
    }

    pub fn real(&mut self) -> Option<i64> {
        Some(self.number(4)? - REAL_ZERO)
    }

    pub fn text(&mut self) -> Option<String> {
        let count = if self.wide { self.number(2)? } else { self.int()? };
        let count = usize::try_from(count).ok().filter(|c| *c < LONGEST)?;
        if self.wide {
            let bytes = self.take(2 * count)?;
            let units: Vec<u16> =
                bytes.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            return Some(String::from_utf16_lossy(&units));
        }
        let bytes = self.take(count)?;
        Some(encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned())
    }

    /// `count` things one after the other.
    pub fn list<T>(
        &mut self,
        count: i64,
        mut read: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        if !(0..MOST).contains(&count) {
            return None;
        }
        (0..count).map(|_| read(self)).collect()
    }

    /// As [`Bytes::list`], with the number in front of it.
    pub fn many<T>(&mut self, read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.int()?;
        self.list(count, read)
    }

    pub fn rows(&mut self, kinds: &str) -> Option<Vec<Row>> {
        self.many(|b| b.row(kinds))
    }

    /// Several values. Each letter of `kinds` is one: `b` a flag, `i` a whole number, `r` a
    /// length, `s` a text, `c` a color. A number behind a letter says how many of them.
    pub fn row(&mut self, kinds: &str) -> Option<Row> {
        let mut row = Vec::new();
        let mut kinds = kinds.bytes().filter(|b| *b != b' ').peekable();
        while let Some(kind) = kinds.next() {
            let mut count = 0;
            while let Some(d) = kinds.next_if(u8::is_ascii_digit) {
                count = 10 * count + usize::from(d - b'0');
            }
            for _ in 0..count.max(1) {
                row.push(match kind {
                    b'b' => Value::Flag(self.flag()?),
                    b'k' => Value::Int(self.number(1)?),
                    b'i' => Value::Int(self.int()?),
                    b'r' => Value::Real(self.real()?),
                    b's' => Value::Text(self.text()?),
                    b'c' => Value::Color(self.number(3)? as u32),
                    _ => unreachable!("no such kind of value"),
                });
            }
        }
        Some(Row(row))
    }
}

/// Values by their place.
#[derive(Clone, Default)]
pub struct Row(pub Vec<Value>);

impl Row {
    pub fn flag(&self, i: usize) -> bool {
        matches!(self.0.get(i), Some(Value::Flag(true)))
    }

    pub fn int(&self, i: usize) -> i64 {
        match self.0.get(i) {
            Some(Value::Int(v) | Value::Real(v)) => *v,
            _ => 0,
        }
    }

    pub fn text(&self, i: usize) -> &str {
        match self.0.get(i) {
            Some(Value::Text(t)) => t,
            _ => "",
        }
    }
}

impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{self}]")
    }
}

impl std::fmt::Display for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, v) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            match v {
                Value::Flag(b) => f.write_str(if *b { "T" } else { "-" })?,
                Value::Int(v) => write!(f, "{v}")?,
                Value::Real(v) => write!(f, "{v}r")?,
                Value::Text(t) => write!(f, "{t:?}")?,
                Value::Color(c) => write!(f, "#{c:06x}")?,
            }
        }
        Ok(())
    }
}
