//! Texts. A board has the lines of its letters, so ours are made as large.

use super::flags;
use super::tree::Item;
use ecad_geom::{Angle, HAlign, Nm, Pt, Rect, VAlign, pt};
use ecad_import::board::{Layer, Text};
use std::collections::HashMap;

const MIL: Nm = 25_400;

/// The lines of the letters, and how far it is to the next one.
#[derive(Default)]
pub struct Font {
    letters: HashMap<char, Letter>,
}

#[derive(Clone, Default)]
struct Letter {
    lines: Vec<(Pt, Pt)>,
    wide: Nm,
    pen: Nm,
}

/// A letter is a number or stands between quotes.
fn letter(text: &str) -> Option<char> {
    if let Some(n) = text.strip_prefix("0x") {
        return u8::from_str_radix(n, 16).ok().map(ecad_import::letters::windows_letter);
    }
    let mut c = text.chars();
    match (c.next(), c.next()) {
        (Some(c), None) => Some(c),
        _ => text.parse::<u8>().ok().map(ecad_import::letters::windows_letter),
    }
}

impl Font {
    pub fn read(root: &[Item]) -> Font {
        let mut letters = HashMap::new();
        for s in root.iter().filter(|i| i.is("Symbol")) {
            let Some(c) = letter(s.text(0)) else { continue };
            let lines: Vec<(Pt, Pt)> = s.all("SymbolLine").map(|l| (pt(l.length(0), l.length(1)), pt(l.length(2), l.length(3)))).collect();
            let right = lines.iter().map(|l| l.0.x.max(l.1.x)).max().unwrap_or(0);
            let pen = s.all("SymbolLine").map(|l| l.length(4)).max().unwrap_or(0);
            letters.insert(c, Letter { wide: right + s.length(1), lines, pen });
        }
        Font { letters }
    }

    /// The box around the lines of a text and their width, for a size of 100 percent.
    fn room(&self, text: &str) -> (Rect, Nm) {
        let (mut at, mut line, mut pen) = (0, 0, 0);
        let mut points = Vec::new();
        for c in text.chars() {
            if c == '\n' {
                (at, line) = (0, line + 50 * MIL);
                continue;
            }
            // The usual letters are 30 mil wide and stand 10 mil below their place.
            let usual = Letter { lines: vec![(pt(0, 10 * MIL), pt(24 * MIL, 50 * MIL))], wide: 36 * MIL, pen: 8 * MIL };
            let gap = Letter { wide: 30 * MIL, ..Letter::default() };
            let l = self.letters.get(&c).unwrap_or(if c == ' ' { &gap } else { &usual });
            points.extend(l.lines.iter().flat_map(|(a, b)| [*a, *b]).map(|p| p + pt(at, line)));
            at += l.wide;
            pen = pen.max(l.pen);
        }
        (Rect::of(points), pen)
    }

    /// `turn` counts quarters to the left, `scale` is in percent.
    pub fn text(&self, words: &str, at: Pt, turn: f64, scale: f64, layer: Layer, is_below: bool) -> Text {
        let scale = if scale > 0.0 { scale / 100.0 } else { 1.0 };
        let size = |v: Nm| (f64::from(v) * scale).round() as Nm;
        let (room, pen) = self.room(words);
        let high = size(40 * MIL).max(10_000);
        let mut out = Text {
            // What is below is turned over from top to bottom, which is its mirror and half a turn.
            angle: Angle((if is_below { 180.0 - turn * 90.0 } else { turn * 90.0 }).rem_euclid(360.0)),
            size: pt(high, high),
            thickness: Some(size(pen.max(MIL)).clamp(2_500, (high / 4).max(2_500))),
            mirror: is_below,
            h_align: HAlign::Left,
            v_align: VAlign::Top,
            ..Text::new(ecad_import::letters::plain(words), at, layer)
        };
        let room = Rect::of([room.min, room.max].map(|p| pt(size(p.x), size(p.y))));
        let room = if is_below { Rect::of([room.min, room.max].map(|p| pt(-p.x, p.y))) } else { room };
        out.fit(room);
        out
    }

    /// A text of the board: `Text[X Y Direction Scale "String" Flags]`, without the scale in old files.
    pub fn of(&self, t: &Item, layer: Layer) -> Text {
        let is_old = t.words.len() == 5;
        let (scale, words, at) = if is_old { (100.0, t.text(3), 4) } else { (t.number(3), t.text(4), 5) };
        let is_below = flags::of(t, at).is_below || matches!(layer, Layer::B_CU | Layer::B_SILK);
        self.text(words, pt(t.length(0), t.length(1)), t.number(2), scale, layer, is_below)
    }
}
