//! DXF files of any version, as text or binary.
use crate::shape::{Place, Shape, bulged, round};
use crate::{Drawing, Line, MOST, Words};
use app_sketch::Point2;
use kern_math::{Vec2, Vec3};
use std::borrow::Cow;
use std::collections::HashMap;
use std::f64::consts::TAU;

type Pair<'a> = (i32, Cow<'a, str>);
/// One thing of the file: its kind and the values after it.
struct Item<'a> { kind: Cow<'a, str>, codes: Vec<Pair<'a>> }

fn number(s: &str) -> Option<f64> { s.trim().parse().ok().filter(|x: &f64| x.is_finite()) }
impl Item<'_> {
    fn text(&self, code: i32) -> Option<&str> { self.codes.iter().find(|c| c.0 == code).map(|c| c.1.as_ref()) }
    fn num(&self, code: i32, other: f64) -> f64 { self.text(code).and_then(number).unwrap_or(other) }
    fn flag(&self, code: i32) -> i32 { self.num(code, 0.0) as i32 }
    fn all(&self, code: i32) -> Vec<f64> { self.codes.iter().filter(|c| c.0 == code).filter_map(|c| number(&c.1)).collect() }
    fn point(&self, code: i32) -> Point2 { Point2::new(self.num(code, 0.0), self.num(code + 10, 0.0)) }
    fn points(&self, code: i32) -> Vec<Point2> { self.all(code).into_iter().zip(self.all(code + 10)).map(|(x, y)| Point2::new(x, y)).collect() }
}

/// Layers whose lines only guide others: dashed, hidden, centre lines.
fn guides(kind: &str) -> bool { let k = kind.to_ascii_uppercase(); ["DASH", "HIDDEN", "CENTER", "PHANTOM", "DOT", "DIVIDE", "BORDER", "ACAD_ISO"].iter().any(|w| k.contains(w)) && k != "ACAD_ISO01W100" }

struct Layer { name: String, on: bool, help: bool, width: Option<f64> }
/// Where things are put, and what those in a block take over from it.
#[derive(Clone, Copy)]
struct Here<'a> { at: Place, /** For things of a block on layer 0. */ layer: Option<&'a str>, /** And for those with the kind of line of the block. */ help: bool, deep: u32 }
struct Reader { out: Drawing, layers: HashMap<String, Layer>, steps: usize, /** Words are wanted too. */ paper: bool }
/// Thickness in hundredths of a millimetre; what is less than nought means something else.
fn thick(i: &Item<'_>) -> Option<f64> { i.text(370).and_then(number).filter(|w| *w >= 0.0).map(|w| w / 100.0) }

const EMPTY: &str = "There is nothing drawn in it";
type Blocks<'a> = HashMap<String, (Point2, Vec<Item<'a>>)>;

pub fn read(bytes: &[u8], paper: bool) -> Result<Drawing, String> {
    let text;
    let pairs = if bytes.starts_with(b"AutoCAD Binary DXF\r\n\x1a\0") { binary(&bytes[22..]) } else {
        if bytes.starts_with(b"AC10") { return Err("This is a DWG file with another name. Save it as DXF in the program it comes from".into()); }
        text = String::from_utf8_lossy(bytes);
        let mut l = text.trim_start_matches('\u{feff}').lines();
        let mut v = vec![];
        while let (Some(c), Some(t)) = (l.next(), l.next()) { let Ok(c) = c.trim().parse() else { if v.is_empty() { return Err("It is no DXF file".into()); } break }; v.push((c, Cow::Borrowed(t.trim()))); }
        v
    };
    let mut items: Vec<Item<'_>> = vec![Item { kind: "".into(), codes: vec![] }];
    for (c, t) in pairs { if c == 0 { items.push(Item { kind: t, codes: vec![] }); } else if let Some(i) = items.last_mut() { i.codes.push((c, t)); } }
    if !items.iter().any(|i| i.kind == "SECTION") { return Err("It is no DXF file".into()); }

    let (mut section, mut block) = (String::new(), None::<String>);
    let mut r = Reader { out: Drawing::default(), layers: HashMap::new(), steps: 2_000_000, paper };
    let (mut blocks, mut main): (Blocks<'_>, Vec<Item<'_>>) = (HashMap::new(), vec![]);
    let mut inches = None;
    for i in items {
        match (i.kind.as_ref(), section.as_str()) {
            ("SECTION", _) => {
                section = i.text(2).unwrap_or("").to_string();
                if section == "HEADER" {
                    let value = |name: &str| { let k = i.codes.iter().position(|c| c.0 == 9 && c.1 == name)?; number(&i.codes.get(k + 1)?.1) };
                    // what one unit is, in mm: the numbers of the format
                    r.out.unit = match value("$INSUNITS").unwrap_or(0.0) as i32 { 1 => Some(25.4), 2 => Some(304.8), 4 => Some(1.0), 5 => Some(10.0), 6 => Some(1000.0), 7 => Some(1e6), 8 => Some(25.4e-6), 9 => Some(0.0254), 10 => Some(914.4), 13 => Some(1e-3), 14 => Some(100.0), 21 => Some(1200.0 / 3937.0 * 1000.0), _ => None };
                    inches = value("$MEASUREMENT").map(|m| m == 0.0);
                }
            }
            ("ENDSEC", _) => section.clear(),
            ("LAYER", "TABLES") => if let Some(n) = i.text(2) { r.layers.insert(n.to_uppercase(), Layer { name: words(n), on: i.num(62, 7.0) >= 0.0 && i.flag(70) & 1 == 0, help: i.text(6).is_some_and(guides), width: thick(&i) }); },
            ("BLOCK", "BLOCKS") => { let n = i.text(2).unwrap_or("").to_uppercase(); blocks.insert(n.clone(), (i.point(10), vec![])); block = Some(n); }
            ("ENDBLK", _) => block = None,
            (_, "BLOCKS") => if let Some(b) = block.as_ref().and_then(|b| blocks.get_mut(b)) { b.1.push(i); },
            (_, "ENTITIES") => main.push(i),
            _ => {}
        }
    }
    // the file does not say its unit, but whether it was drawn in inches
    r.out.inches = r.out.unit.is_none() && inches == Some(true);
    // the paper holds only frames and views of the drawing, unless there is nothing else
    let on = |i: &Item<'_>| i.flag(67) == 1;
    if paper { if main.iter().any(|i| on(i) && i.kind != "VIEWPORT") { main.retain(on); } } else if !main.iter().all(on) { main.retain(|i| !on(i)); }
    r.items(&main, &blocks, Here { at: Place::HERE, layer: None, help: false, deep: 16 });
    if r.steps == 0 || r.out.lines.len() > MOST { return Err(format!("It has more than {MOST} lines. Save only the part that you need")); }
    if r.out.lines.is_empty() && r.out.left.is_empty() { return Err(EMPTY.into()); }
    Ok(r.out)
}

/// Letters that the format writes as `\U+00E4` or `%%c`.
fn words(s: &str) -> String {
    let mut o = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("\\U+") {
        o.push_str(&rest[..i]);
        let c = rest.get(i + 3..i + 7).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match c { Some(c) => { o.push(c); rest = &rest[i + 7..]; } None => { o.push_str("\\U+"); rest = &rest[i + 3..]; } }
    }
    o + rest
}

/// The lines of a text without what says how it looks: `{\fArial|b0;ACME} \H2x;Ltd.\PMill` is `ACME Ltd.` and `Mill`.
fn plain(s: &str) -> Vec<String> {
    let s = words(s);
    let mut out = vec![String::new()];
    let mut l = s.chars().peekable();
    // brackets that only hold together what looks alike begin with how it looks; all others are meant
    let mut held = vec![];
    while let Some(c) = l.next() {
        let o = out.last_mut().expect("one line is always there");
        match c {
            '%' if l.peek() == Some(&'%') => {
                l.next();
                match l.next().map(|c| c.to_ascii_lowercase()) { Some('c') => o.push('⌀'), Some('d') => o.push('°'), Some('p') => o.push('±'), Some('%') => o.push('%'), Some('u' | 'o' | 'k') => {}, Some(k) => { o.push_str("%%"); o.push(k); } None => o.push_str("%%") }
            }
            '\\' => match l.next() {
                Some('P' | 'N' | 'X') => out.push(String::new()),
                Some('~') => o.push(' '),
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') => {}
                Some('S') => for c in l.by_ref() { if c == ';' { break; } o.push(if matches!(c, '^' | '#') { '/' } else { c }); },
                Some('f' | 'F' | 'H' | 'W' | 'Q' | 'T' | 'C' | 'c' | 'A' | 'p') => for c in l.by_ref() { if c == ';' { break; } },
                Some(c) => o.push(c),
                None => o.push('\\'),
            },
            '{' => { let look = l.peek() == Some(&'\\'); held.push(look); if !look { o.push(c); } }
            '}' => if held.pop() != Some(true) { o.push(c); },
            _ => o.push(c),
        }
    }
    out
}

/// The pairs of a binary file, with numbers as text.
fn binary(b: &[u8]) -> Vec<Pair<'_>> {
    let mut out: Vec<Pair<'_>> = vec![];
    let mut at = 0;
    // before 1992 a code had one byte; the first one is always 0, for SECTION
    let wide = b.get(1) == Some(&0);
    let take = |at: &mut usize, n: usize| { let s = b.get(*at..at.checked_add(n)?)?; *at += n; Some(s) };
    let mut one = || -> Option<Pair<'_>> {
        let code = if wide { i32::from(i16::from_le_bytes(take(&mut at, 2)?.try_into().ok()?)) } else { match take(&mut at, 1)?[0] { 255 => i32::from(i16::from_le_bytes(take(&mut at, 2)?.try_into().ok()?)), c => i32::from(c) } };
        let t = match code {
            10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => f64::from_le_bytes(take(&mut at, 8)?.try_into().ok()?).to_string().into(),
            60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => i16::from_le_bytes(take(&mut at, 2)?.try_into().ok()?).to_string().into(),
            90..=99 | 420..=429 | 440..=459 | 1071 => i32::from_le_bytes(take(&mut at, 4)?.try_into().ok()?).to_string().into(),
            160..=169 => i64::from_le_bytes(take(&mut at, 8)?.try_into().ok()?).to_string().into(),
            290..=299 => take(&mut at, 1)?[0].to_string().into(),
            310..=319 | 1004 => { let n = take(&mut at, 1)?[0]; take(&mut at, n.into())?; "".into() }
            _ => { let n = b.get(at..)?.iter().position(|c| *c == 0)?; let s = take(&mut at, n)?; at += 1; String::from_utf8_lossy(s) }
        };
        Some((code, t))
    };
    while let Some(p) = one() { out.push(p); }
    out
}

/// Where the plane of a thing lies, seen from above: files give flat things in axes of their own, which follow from the way they are pulled.
fn plane(e: &Item<'_>) -> Place {
    let n = Vec3::new(e.num(210, 0.0), e.num(220, 0.0), e.num(230, 1.0));
    let Some(n) = n.normalized() else { return Place::HERE };
    if n.z > 1.0 - 1e-12 { return Place::HERE; }
    let x = if n.x.abs() < 1.0 / 64.0 && n.y.abs() < 1.0 / 64.0 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) }.cross(n).normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let (y, high) = (n.cross(x), n * e.num(30, e.num(38, 0.0)));
    let near = |v: f64| if v.abs() < 1e-14 { 0.0 } else { v };
    Place { x: Vec2::new(near(x.x), near(x.y)), y: Vec2::new(near(y.x), near(y.y)), o: Vec2::new(near(high.x), near(high.y)) }
}

impl Reader {
    fn items(&mut self, items: &[Item<'_>], blocks: &Blocks<'_>, h: Here<'_>) {
        let mut i = 0;
        while i < items.len() {
            if self.steps == 0 || self.out.lines.len() > MOST { self.steps = 0; return; }
            self.steps -= 1;
            let e = &items[i];
            i += 1;
            // the corners of an old polyline follow it as things of their own
            let from = i;
            if e.kind == "POLYLINE" { while i < items.len() && items[i].kind == "VERTEX" { i += 1; } }
            let corners = &items[from..i];
            // what is filled into the fields of a block follows it
            let filled = i;
            if e.kind == "INSERT" { while i < items.len() && items[i].kind == "ATTRIB" { i += 1; } }
            let filled = &items[filled..i];
            // invisible ones, and what only closes a row
            if e.flag(60) == 1 || matches!(e.kind.as_ref(), "SEQEND" | "ATTRIB" | "VIEWPORT" | "ACAD_PROXY_OBJECT" | "ACAD_PROXY_ENTITY" | "") { continue; }
            if self.paper && matches!(e.kind.as_ref(), "TEXT" | "MTEXT" | "ATTDEF") { self.words(e, &h.at); continue; }
            let own = e.text(8).unwrap_or("0");
            let layer = if own == "0" { h.layer.unwrap_or(own) } else { own };
            let info = self.layers.get(&layer.to_uppercase());
            let width = thick(e).or_else(|| info.and_then(|l| l.width));
            let help = match e.text(6) { None | Some("BYLAYER" | "ByLayer") => info.is_some_and(|l| l.help), Some("BYBLOCK" | "ByBlock") => h.help, Some(k) => guides(k) };
            if e.kind == "INSERT" {
                let Some((base, inner)) = e.text(2).and_then(|n| blocks.get(&n.to_uppercase())) else { self.out.skip("block without its content"); continue };
                if h.deep == 0 { self.out.skip("block inside too many others"); continue; }
                let at = h.at.after(&plane(e));
                let (s, c) = e.num(50, 0.0).to_radians().sin_cos();
                let (x, y, o) = (Vec2::new(c, s), Vec2::new(-s, c), e.point(10));
                let (nx, ny) = (e.num(70, 1.0).clamp(1.0, 1e4) as usize, e.num(71, 1.0).clamp(1.0, 1e4) as usize);
                let (sx, sy) = (e.num(41, 1.0), e.num(42, 1.0));
                for k in 0..nx * ny {
                    if self.steps == 0 { return; }
                    let o = o + x * ((k % nx) as f64 * e.num(44, 0.0)) + y * ((k / nx) as f64 * e.num(45, 0.0));
                    let put = Place { x: x * sx, y: y * sy, o: o - x * (sx * base.x) - y * (sy * base.y) };
                    let from = self.out.words.len();
                    self.items(inner, blocks, Here { at: at.after(&put), layer: Some(layer), help, deep: h.deep - 1 });
                    for w in &mut self.out.words[from..] { if let Some(f) = filled.iter().find(|f| w.tag.is_some() && f.text(2) == w.tag.as_deref()) { w.text = plain(f.text(1).unwrap_or("")).join(" "); } }
                }
                continue;
            }
            // these two are always given in the axes of the drawing, and an ellipse and a spline too
            let at = if matches!(e.kind.as_ref(), "LINE" | "ELLIPSE" | "SPLINE" | "POINT") { h.at } else { h.at.after(&plane(e)) };
            let Some(l) = self.shapes(e, corners, &at) else { continue };
            let (name, on) = info_of(&self.layers, layer);
            let layer = self.out.layer(&name);
            self.out.layers[layer].shown = on;
            self.out.lines.extend(l.into_iter().filter(Shape::is_finite).map(|shape| Line { shape, layer, help, width }));
        }
    }

    fn words(&mut self, e: &Item<'_>, at: &Place) {
        let long = e.kind == "MTEXT";
        let h = e.num(40, 2.5);
        // where it is held: how far to the right, and how far up of its height
        let (side, up, from) = if long {
            let k = (e.num(71, 1.0).clamp(1.0, 9.0) as usize) - 1;
            ((k % 3) as f64 / 2.0, 1.0 - (k / 3) as f64 / 2.0, e.point(10))
        } else {
            let (x, y) = (e.flag(72), e.flag(if e.kind == "ATTDEF" { 74 } else { 73 }).max(e.flag(73)));
            let other = x != 0 || y != 0;
            let (side, y, from) = match x { 1 => (0.5, y, 11), 2 => (1.0, y, 11), 4 => (0.5, 2, 11), 3 | 5 => (0.0, y, 10), _ => (0.0, y, if other { 11 } else { 10 }) };
            (side, match y { 2 => 0.5, 3 => 1.0, _ => 0.0 }, e.point(from))
        };
        let turn = if long && e.text(11).is_some() { let d = e.point(11); d.y.atan2(d.x) } else { e.num(50, 0.0).to_radians() };
        let at = if long { *at } else { at.after(&plane(e)) };
        let (x, y) = (at.way(Vec2::new(turn.cos(), turn.sin())), at.way(Vec2::new(-turn.sin(), turn.cos())));
        let t: String = e.codes.iter().filter(|c| c.0 == 3 && long).chain(e.codes.iter().filter(|c| c.0 == 1)).map(|c| c.1.as_ref()).collect();
        let lines = if long { plain(&t) } else { vec![plain(&t).join(" ")] };
        let step = h * 5.0 / 3.0 * e.num(44, 1.0);
        let whole = h + step * (lines.len() as f64 - 1.0);
        let room = if long { e.num(41, 0.0) } else if matches!(e.flag(72), 3 | 5) { e.point(10).dist(e.point(11)) } else { 0.0 };
        let tag = (e.kind == "ATTDEF").then(|| e.text(2).unwrap_or("").to_string());
        for (i, text) in lines.into_iter().enumerate() {
            if text.trim().is_empty() && tag.is_none() { continue; }
            let down = up * whole - (whole - h - step * i as f64);
            let at = at.at(from) - y * down;
            let w = Words { text: text.trim().into(), tag: tag.clone(), at, side, h: h * y.norm(), turn: x.y.atan2(x.x), room: room * x.norm() };
            if at.is_finite() && w.h > 0.0 && w.h.is_finite() && w.turn.is_finite() { self.out.words.push(w); }
        }
    }

    /// None for what a sketch cannot take.
    fn shapes(&mut self, e: &Item<'_>, corners: &[Item<'_>], at: &Place) -> Option<Vec<Shape>> {
        let one = |s: Option<Shape>| Some(s.into_iter().collect());
        match e.kind.as_ref() {
            "LINE" => { let (a, b) = (e.point(10), e.point(11)); one((a != b).then(|| Shape::Line { a: at.at(a), b: at.at(b) })) }
            "CIRCLE" => one(round(at.at(e.point(10)), at.x * e.num(40, 0.0), at.y * e.num(40, 0.0), 0.0, TAU)),
            "ARC" => {
                let (r, a) = (e.num(40, 0.0), e.num(50, 0.0).to_radians());
                let turn = match (e.num(51, 360.0).to_radians() - a).rem_euclid(TAU) { t if t < 1e-9 => TAU, t => t };
                one(round(at.at(e.point(10)), at.x * r, at.y * r, a, a + turn))
            }
            "ELLIPSE" => {
                let u = e.point(11);
                let v = u.perp() * (e.num(40, 1.0) * if e.num(230, 1.0) < 0.0 { -1.0 } else { 1.0 });
                let from = e.num(41, 0.0);
                let turn = match (e.num(42, TAU) - from).rem_euclid(TAU) { t if t < 1e-9 || TAU - t < 1e-6 => TAU, t => t };
                one(round(at.at(e.point(10)), at.way(u), at.way(v), from, from + turn))
            }
            "LWPOLYLINE" | "POLYLINE" => {
                let flags = e.flag(70);
                let mut p: Vec<(Point2, f64)> = vec![];
                if e.kind == "POLYLINE" {
                    if flags & (16 | 64) != 0 { self.out.skip("mesh"); return None; }
                    // 16 marks the points that pull a curve, beside the points on it
                    p = corners.iter().filter(|v| v.flag(70) & 16 == 0).map(|v| (v.point(10), v.num(42, 0.0))).collect();
                } else {
                    for (c, v) in &e.codes {
                        let Some(v) = number(v) else { continue };
                        match (c, p.last_mut()) { (10, _) => p.push((Point2::new(v, 0.0), 0.0)), (20, Some(l)) => l.0.y = v, (42, Some(l)) => l.1 = v, _ => {} }
                    }
                }
                let n = p.len();
                if n < 2 { return None; }
                Some((0..if flags & 1 != 0 { n } else { n - 1 }).filter_map(|i| bulged(p[i].0, p[(i + 1) % n].0, p[i].1, at)).collect())
            }
            "SPLINE" => { let s = spline(e).and_then(|s| s.moved(at)); if s.is_none() { self.out.skip("damaged curve"); } Some(vec![crate::fit::plain(s?)]) }
            "POINT" => None,
            // corners in the order 1, 2, 4, 3
            "SOLID" | "TRACE" => {
                let mut p = vec![e.point(10), e.point(11)];
                if e.text(13).is_some() && e.point(13) != e.point(12) { p.push(e.point(13)); }
                p.push(e.point(12));
                Some((0..p.len()).filter(|i| p[*i] != p[(i + 1) % p.len()]).map(|i| Shape::Line { a: at.at(p[i]), b: at.at(p[(i + 1) % p.len()]) }).collect())
            }
            k => {
                self.out.skip(match k { "TEXT" | "MTEXT" | "RTEXT" | "ARCALIGNEDTEXT" => "text", "HATCH" | "MPOLYGON" => "hatch", "DIMENSION" | "ARC_DIMENSION" | "LARGE_RADIAL_DIMENSION" | "TOLERANCE" => "size", "LEADER" | "MULTILEADER" | "MLEADER" => "note with an arrow", "IMAGE" | "WIPEOUT" | "OLE2FRAME" => "picture", "3DFACE" | "MESH" => "mesh", "3DSOLID" | "BODY" | "REGION" | "SURFACE" | "EXTRUDEDSURFACE" | "REVOLVEDSURFACE" | "LOFTEDSURFACE" | "SWEPTSURFACE" | "PLANESURFACE" | "NURBSURFACE" => "solid", "XLINE" | "RAY" => "endless line", "MLINE" => "double line", "ACAD_TABLE" => "table", _ => "thing of an unknown kind" });
                None
            }
        }
    }
}
fn info_of(l: &HashMap<String, Layer>, name: &str) -> (String, bool) { l.get(&name.to_uppercase()).map_or_else(|| (words(name), true), |l| (l.name.clone(), l.on)) }

/// A spline by its poles, weights and knots, or only by the points it goes through.
fn spline(e: &Item<'_>) -> Option<Shape> {
    let (p, mut k, d) = (e.points(10), e.all(40), e.num(71, 3.0) as usize);
    if p.is_empty() {
        let mut q = e.points(11);
        q.dedup_by(|a, b| a.dist(*b) < 1e-9);
        let closed = e.flag(70) & 1 != 0 || q.len() > 3 && q[0].dist(q[q.len() - 1]) < 1e-9;
        if closed && q.len() > 3 && q[0].dist(q[q.len() - 1]) < 1e-9 { q.pop(); }
        return (q.len() >= if closed { 3 } else { 2 }).then_some(Shape::Through { pts: q, closed });
    }
    if !(1..=25).contains(&d) || p.len() <= d || k.len() != p.len() + d + 1 || k.windows(2).any(|k| k[0] > k[1]) { return None; }
    let mut w = e.all(41);
    if w.len() != p.len() || w.iter().any(|w| !(*w > 0.0)) { w = vec![1.0; p.len()]; }
    let (mut p, mut w) = (p, w);
    clamp(d, &mut k, &mut p, &mut w);
    if !(k[p.len()] > k[d]) { return None; }
    if w.iter().all(|x| (x - w[0]).abs() < 1e-12 * w[0]) { w.clear(); }
    Some(Shape::Spline { degree: d, knots: k, poles: p, weights: w })
}

/// Brings a spline whose knots run on beyond its ends, as closed ones do, to one that begins and ends at its first and last pole. The curve
/// stays the same: knots are put in, and what lies outside goes.
fn clamp(d: usize, k: &mut Vec<f64>, p: &mut Vec<Point2>, w: &mut Vec<f64>) {
    let mut q: Vec<[f64; 3]> = p.iter().zip(w.iter()).map(|(p, w)| [p.x * w, p.y * w, *w]).collect();
    for end in [false, true] {
        if end { flip(k, &mut q); }
        let t = k[d];
        if k[0] < t || k[1..=d].iter().any(|x| *x < t) {
            let mut have = k.iter().filter(|x| **x == t).count();
            while have < d + 1 {
                // Boehm's way to put in a knot
                let i = k.iter().rposition(|x| *x <= t).unwrap_or(d).min(q.len() - 1).max(d);
                let mut n = Vec::with_capacity(q.len() + 1);
                for j in 0..=q.len() {
                    n.push(if j + d <= i { q[j] } else if j > i { q[j - 1] } else {
                        let (a, b) = (k[j], k[j + d]);
                        let f = if b > a { ((t - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 };
                        [0, 1, 2].map(|c| q[j - 1][c] * (1.0 - f) + q[j][c] * f)
                    });
                }
                q = n;
                k.insert(i + 1, t);
                have += 1;
            }
            // the first of the knots at the beginning is the new start
            let from = k.iter().rposition(|x| *x <= t).map_or(0, |i| i - d);
            k.drain(..from);
            q.drain(..from);
        }
        if end { flip(k, &mut q); }
    }
    *w = q.iter().map(|q| q[2]).collect();
    *p = q.iter().map(|q| Point2::new(q[0] / q[2], q[1] / q[2])).collect();
}
fn flip(k: &mut [f64], q: &mut [[f64; 3]]) { for x in k.iter_mut() { *x = -*x; } k.reverse(); q.reverse(); }
