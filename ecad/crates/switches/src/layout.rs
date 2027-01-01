//! The keys of a layout, in units of one key.

use crate::loose::{Value, read as parse};

#[derive(Clone, PartialEq, Debug)]
pub struct Key {
    /// Its middle before it is turned.
    pub middle: [f64; 2],
    pub size: [f64; 2],
    /// Degrees clockwise, and the point around which it is turned.
    pub turn: f64,
    pub about: [f64; 2],
    /// Row and column of the matrix, if the layout says them.
    pub matrix: Option<[u32; 2]>,
    /// What is written on it, or the name of its switch.
    pub label: String,
}

impl Key {
    /// Its middle as it lies.
    pub fn place(&self) -> [f64; 2] {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let d = [self.middle[0] - self.about[0], self.middle[1] - self.about[1]];
        [self.about[0] + d[0] * cos - d[1] * sin, self.about[1] + d[0] * sin + d[1] * cos]
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    pub name: String,
    pub keys: Vec<Key>,
    /// Keys of other choices that the same board offers, such as a split space bar. They were left out.
    pub others: usize,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
    /// The text is damaged.
    Damaged,
    /// It is something, but no layout of keys.
    NoLayout,
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Unread::Damaged => "the file is damaged: a bracket or a quote is missing",
            Unread::NoLayout => "there are no keys in it. Download the JSON of keyboard-layout-editor.com, or take the file of VIA or QMK",
        })
    }
}

impl std::error::Error for Unread {}

pub fn read(text: &str) -> Result<Layout, Unread> {
    let value = parse(text).ok_or(Unread::Damaged)?;
    let mut layout = Layout::default();
    if let Some(Value::Text(name)) = value.get("name").or(value.get("keyboard_name")) {
        layout.name = name.clone();
    }
    if let Some(layouts) = value.get("layouts") {
        if let Some(rows) = layouts.get("keymap").and_then(Value::list) {
            editor(rows, &mut layout);
        } else if let Value::Map(all) = layouts {
            // QMK has one for each way to build the board. The one with most keys leaves no switch without a place.
            let lists = all.iter().filter_map(|(_, l)| l.get("layout")?.list());
            lists.max_by_key(|l| l.len()).iter().for_each(|l| of_qmk(l, &mut layout));
        }
    } else if let Some(rows) = value.list() {
        // One row alone looks like the whole.
        if rows.iter().any(|r| r.list().is_some()) { editor(rows, &mut layout) } else { editor(std::slice::from_ref(&value), &mut layout) }
    }
    if layout.keys.is_empty() { Err(Unread::NoLayout) } else { Ok(layout) }
}

fn pair(text: &str) -> Option<[u32; 2]> {
    let (a, b) = text.split_once(',')?;
    Some([a.trim().parse().ok()?, b.trim().parse().ok()?])
}

/// As keyboard-layout-editor.com writes it: what is said holds for the next key, or for all after it.
fn editor(rows: &[Value], out: &mut Layout) {
    let (mut at, mut about, mut turn) = ([0.0, 0.0], [0.0, 0.0], 0.0);
    let (mut size, mut is_picture) = ([1.0, 1.0], false);
    for row in rows {
        if let Some(Value::Text(name)) = row.get("name") {
            out.name = name.clone();
        }
        let Some(items) = row.list() else { continue };
        for item in items {
            if let Value::Text(words) = item {
                let lines: Vec<&str> = words.split('\n').collect();
                // VIA writes the choice that a key belongs to in the fourth place: which one, and which of its answers.
                let choice = lines.get(3).and_then(|l| pair(l));
                let is_other = choice.is_some_and(|c| c[1] != 0);
                out.others += usize::from(is_other);
                if !is_picture && !is_other {
                    let label = lines.iter().find(|l| !l.trim().is_empty()).map_or("", |l| l.trim());
                    let middle = [at[0] + size[0] / 2.0, at[1] + size[1] / 2.0];
                    let matrix = lines.first().and_then(|l| pair(l));
                    out.keys.push(Key { middle, size, turn, about, matrix, label: label.to_owned() });
                }
                at[0] += size[0];
                (size, is_picture) = ([1.0, 1.0], false);
                continue;
            }
            if let Some(v) = item.number("r") {
                turn = v;
            }
            if let Some(v) = item.number("rx") {
                about[0] = v;
                at = about;
            }
            if let Some(v) = item.number("ry") {
                about[1] = v;
                at = about;
            }
            at[0] += item.number("x").unwrap_or(0.0);
            at[1] += item.number("y").unwrap_or(0.0);
            let wide = |v: f64| v.clamp(0.1, 100.0);
            size[0] = item.number("w").map_or(size[0], wide);
            size[1] = item.number("h").map_or(size[1], wide);
            is_picture |= item.get("d") == Some(&Value::Bool(true));
        }
        at = [about[0], at[1] + 1.0];
    }
}

fn of_qmk(keys: &[Value], out: &mut Layout) {
    for key in keys {
        let (Some(x), Some(y)) = (key.number("x"), key.number("y")) else { continue };
        let size = ["w", "h"].map(|n| key.number(n).unwrap_or(1.0).clamp(0.1, 100.0));
        let about = [key.number("rx").unwrap_or(0.0), key.number("ry").unwrap_or(0.0)];
        let matrix = key.get("matrix").and_then(Value::list).and_then(|m| match m {
            [Value::Number(r), Value::Number(c)] => Some([*r as u32, *c as u32]),
            _ => None,
        });
        let label = match key.get("label") {
            Some(Value::Text(l)) => l.trim().to_owned(),
            _ => String::new(),
        };
        out.keys.push(Key { middle: [x + size[0] / 2.0, y + size[1] / 2.0], size, turn: key.number("r").unwrap_or(0.0), about, matrix, label });
    }
}
