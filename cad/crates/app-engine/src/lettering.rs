//! Texts in a sketch: letters as closed shapes, in a row from a point or along a line or a curve.
use ecad_say::{Said, say};
use crate::letters::{self, LINE, Letter};
use crate::shape::{Shape, extent};
use app_doc::steps::{Lettering, Num, Stand};
use app_doc::{Part, Values};
use app_sketch::{Entity, EntityId, Piece, Point2, Region, Regions, Sketch, area, within};
use kern_math::Vec2;

/// The lines of letters have numbers from here on, so that they never meet those of what is drawn. They stay below [`app_sketch::Flank::MOST`],
/// as the sides of a wall along them have numbers too. In them stand the text (10 bits), the letter (9) and its line (8).
const FIRST: u32 = 1 << 27;
/// Whether a line belongs to a text of its sketch.
pub fn is_letter(line: u32) -> bool { (FIRST..FIRST << 1).contains(&line) }
/// The text a line belongs to.
pub fn text_of(line: u32) -> Option<u32> { is_letter(line).then(|| (line - FIRST) >> 17) }

/// The number that stands for all letters of a text together, however many they are.
pub fn whole(text: u32) -> u32 { FIRST | text << 17 | 0x1_FFFF }
/// The closed areas of a drawing with its texts. What is inside of the letters of one text belongs together.
pub fn regions<'a>(sk: &Sketch, texts: impl IntoIterator<Item = (u32, &'a [Letter])>) -> Regions {
    let texts: Vec<(u32, Vec<&Shape>)> = texts.into_iter().map(|(id, l)| (id, l.iter().flat_map(|l| &l.shapes).collect())).collect();
    let mut r = sk.regions_with(&texts.iter().flat_map(|t| &t.1).flat_map(|q| q.all()).cloned().collect::<Vec<_>>());
    if texts.is_empty() { return r; }
    let spots: Vec<Point2> = r.list.iter().map(Region::point_inside).collect();
    for (id, l) in texts {
        let mut on: Vec<usize> = l.into_iter().flat_map(|q| {
            let (lo, hi) = extent(std::slice::from_ref(q));
            let has = move |p: Point2| p.x > lo.x && p.x < hi.x && p.y > lo.y && p.y < hi.y && within(q.outer.iter().map(|k| &k.1), p) && !q.holes.iter().any(|h| within(h.iter().map(|k| &k.1), p));
            spots.iter().enumerate().filter(move |s| has(*s.1)).map(|s| s.0).collect::<Vec<_>>()
        }).collect();
        on.sort_unstable();
        on.dedup();
        r.sets.push((whole(id), on));
    }
    r
}

/// A text with its words and numbers worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Want { pub of: Lettering, pub words: String, pub tall: f64, pub lift: f64, pub shift: f64, pub gap: f64, pub turn: f64 }

impl Want {
    pub fn new(part: &Part, v: &Values, t: &Lettering) -> Result<Self, Said> {
        let n = |n: &Num| v.num(n);
        Ok(Self { words: part.say(v, &t.words)?, tall: n(&t.tall)?, lift: n(&t.lift)?, shift: n(&t.shift)?, gap: n(&t.gap)?, turn: n(&t.turn)?, of: t.clone() })
    }
    /// All that makes it what it is, for the store.
    pub fn key(&self) -> String { let Self { of, words, tall, lift, shift, gap, turn } = self; format!("{} {} {:?} {:?} {} {} {tall} {lift} {shift} {gap} {turn} {words}", of.id, of.on, of.stroke, of.stand, of.back, of.mirrored) }
}

/// What a text goes along.
enum Way {
    Point(Point2, Vec2),
    /// `zero` is where on it the text begins, has its middle or ends, seen the way the text runs.
    Line { piece: Piece, len: f64, zero: f64, back: bool },
}

impl Way {
    fn of(sk: &Sketch, w: &Want) -> Result<Self, Said> {
        let gone = || say!("What the text stands on is gone");
        let id = EntityId::new(w.of.on);
        if let Some(Entity::Dot { p }) = sk.entity(id) { let (s, c) = w.turn.to_radians().sin_cos(); return Ok(Self::Point(sk.point(p).ok_or_else(gone)?, Vec2::new(c, s))); }
        let piece = sk.piece(id).ok_or_else(gone)?;
        let len = piece.length();
        if len < 1e-6 { return Err(say!("The line of the text has no length")); }
        let zero = if piece.start().dist(piece.end()) < 1e-9 { upright(&piece, len, w.of.back) } else { match w.of.stand { Stand::Left => 0.0, Stand::Middle => len / 2.0, Stand::Right => len } };
        Ok(Self::Line { piece, len, zero, back: w.of.back })
    }
    /// The place and the direction this far from where it is measured from. An open line goes on straight at its ends.
    fn at(&self, s: f64) -> (Point2, Vec2) {
        match self {
            Self::Point(p, d) => (*p + *d * s, *d),
            Self::Line { piece, len, zero, back } => {
                let s = zero + s;
                let s = if *back { len - s } else { s };
                let s = if piece.start().dist(piece.end()) < 1e-9 { s.rem_euclid(*len) } else { s };
                let over = if s < 0.0 { s } else { (s - len).max(0.0) };
                let (p, d) = piece.at(piece.after(s - over));
                (p + d * over, if *back { -d } else { d })
            }
        }
    }
    /// How long it is all the way round. An open one ends nowhere.
    fn round(&self) -> Option<f64> { match self { Self::Line { piece, len, .. } if piece.start().dist(piece.end()) < 1e-9 => Some(*len), _ => None } }
}

/// How far along a closed line a text stands upright: at its top where it runs clockwise, else at its bottom.
fn upright(p: &Piece, len: f64, back: bool) -> f64 {
    let clockwise = (area([p].into_iter()) < 0.0) != back;
    let high = |t: f64| p.at(t).0.y * if clockwise { 1.0 } else { -1.0 };
    let n = 256;
    let best = (0..n).map(|i| i as f64 / n as f64).fold(0.0, |b, t| if high(t) > high(b) + 1e-9 * len { t } else { b });
    let (mut lo, mut hi) = (best - 1.0 / n as f64, best + 1.0 / n as f64);
    let round = |t: f64| t.rem_euclid(1.0);
    // where it is highest it runs level: this place is found much more exactly than the height itself
    let rise = |t: f64| p.at(round(t)).1.y * if clockwise { 1.0 } else { -1.0 };
    let level = rise(lo) > 0.0 && rise(hi) < 0.0;
    for _ in 0..80 { if level { let m = (lo + hi) / 2.0; if rise(m) > 0.0 { lo = m; } else { hi = m; } continue; } let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0); if high(round(a)) > high(round(b)) { hi = b; } else { lo = a; } }
    let t = round((lo + hi) / 2.0);
    let s = travelled(p, t, len);
    if back { len - s } else { s }
}
/// How long a piece is up to `t`.
pub fn travelled(p: &Piece, t: f64, len: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, len);
    for _ in 0..60 { let m = (lo + hi) / 2.0; if p.after(m) < t { lo = m; } else { hi = m; } }
    (lo + hi) / 2.0
}

/// The same seen in a mirror: `x` goes the other way.
fn mirrored(q: &Shape) -> Shape {
    let row = |r: &Vec<(u32, Piece)>| r.iter().map(|(n, p)| (*n, match p.moved(1.0, |p| Point2::new(-p.x, p.y)) { Piece::Arc { a, b, c, r, left, full } => Piece::Arc { a, b, c, r, left: !left, full }, p => p })).collect();
    Shape { outer: row(&q.outer), holes: q.holes.iter().map(row).collect() }
}

/// The letters of a text in their places. Each stands straight, square to the line at its own middle.
pub fn set(sk: &Sketch, w: &Want) -> Result<Vec<Letter>, Said> {
    if !(w.tall > 1e-3) { return Err(say!("The letters need a height")); }
    if w.of.id >= 1024 { return Err(say!("There are too many texts in this sketch")); }
    let way = Way::of(sk, w)?;
    // laid out on a straight line first, with the foot of the first line at zero
    let up = -letters::base(w.words.lines().count(), 0, w.tall);
    let flat = letters::set(&w.words, w.tall, &w.of.stroke, &Stand::Left, Point2::new(0.0, up), 0.0)?;
    let mut rows: Vec<Vec<Letter>> = vec![];
    for l in flat { match rows.last_mut() { Some(r) if r[0].row() == l.row() => r.push(l), _ => rows.push(vec![l]) } }
    let (mut out, mut count) = (vec![], 0);
    for mut row in rows {
        let wide = row.iter().map(|l| extent(&l.shapes).1.x).fold(0.0, f64::max) + w.gap * (row.len() - 1) as f64;
        if let Some(len) = way.round() && wide > len { return Err(say!("The text is longer than its line. Up to {:.1} mm high it fits", (w.tall * len / wide * 10.0).floor() / 10.0)); }
        let begin = match w.of.stand { Stand::Left => 0.0, Stand::Middle => -wide / 2.0, Stand::Right => -wide };
        let down = LINE * w.tall * row[0].row() as f64;
        for (i, l) in row.iter_mut().enumerate() {
            let (lo, hi) = extent(&l.shapes);
            let mid = (lo.x + hi.x) / 2.0;
            let s = begin + mid + w.gap * i as f64;
            let (p, d) = way.at(w.shift + if w.of.mirrored { 2.0 * begin + wide - s } else { s });
            let foot = Point2::new(mid, -down);
            let to = |q: Point2| { let q = q - foot; p + d * q.x + d.perp() * (q.y + w.lift - down) };
            let first = FIRST | w.of.id << 17 | count << 8;
            count += 1;
            l.mid = to(l.mid);
            l.shapes = l.shapes.iter().map(|q| {
                let q = if w.of.mirrored { mirrored(&q.moved(1.0, |p| Point2::new(p.x - mid, p.y))).moved(1.0, |p| to(Point2::new(p.x + mid, p.y))) } else { q.moved(1.0, to) };
                let row = |r: Vec<(u32, Piece)>| r.into_iter().map(|(n, p)| (first | n, p)).collect();
                Shape { outer: row(q.outer), holes: q.holes.into_iter().map(row).collect() }
            }).collect();
        }
        out.extend(row);
    }
    Ok(out)
}
