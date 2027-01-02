//! What is written has to be what was drawn: small readers for DXF, PDF and SVG read the files back.
use app_paper::*;
use crate::common::*;
use kern_math::Vec2;
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

/// One thing of a DXF: what it is, its layer, and its numbers by their code. The points of a polyline come with how much they bend.
#[derive(Debug, Default, Clone)]
pub struct Thing { pub kind: String, pub layer: String, pub num: BTreeMap<u32, f64>, pub text: String, pts: Vec<(Vec2, f64)>, closed: bool }
pub struct Dxf { pub layers: Vec<String>, pub lines: Vec<String>, pub vars: BTreeMap<String, String>, pub all: Vec<Thing> }

pub fn dxf(s: &str) -> Dxf {
    let l: Vec<&str> = s.split("\r\n").collect();
    assert!(l.last() == Some(&""), "no end of line at the end");
    assert_eq!((l.len() - 1) % 2, 0, "a code without its value");
    let pairs: Vec<(u32, &str)> = l[..l.len() - 1].chunks(2).map(|c| (c[0].trim().parse().unwrap_or_else(|_| panic!("{} is no code", c[0])), c[1])).collect();
    assert_eq!(pairs.last(), Some(&(0, "EOF")));
    let mut out = Dxf { layers: vec![], lines: vec![], vars: BTreeMap::new(), all: vec![] };
    let (mut section, mut table, mut var) = (String::new(), String::new(), String::new());
    let mut now: Option<Thing> = None;
    let mut vertex = false;
    for (i, (c, v)) in pairs.iter().enumerate() {
        if *c == 2 && pairs[i - 1] == (0, "SECTION") { section = v.to_string(); continue; }
        match section.as_str() {
            "HEADER" => if *c == 9 { var = v.to_string(); } else if *c != 0 { out.vars.entry(var.clone()).or_insert(v.to_string()); },
            "TABLES" => { if *c == 2 && pairs[i - 1] == (0, "TABLE") { table = v.to_string(); } else if *c == 2 { match (table.as_str(), pairs[i - 1]) { ("LAYER", (0, "LAYER")) => out.layers.push(v.to_string()), ("LTYPE", (0, "LTYPE")) => out.lines.push(v.to_string()), _ => {} } } }
            "ENTITIES" => {
                if *c == 0 {
                    vertex = *v == "VERTEX";
                    if vertex { now.as_mut().unwrap().pts.push((v2(0.0, 0.0), 0.0)); continue; }
                    if *v == "SEQEND" { continue; }
                    out.all.extend(now.take());
                    if *v != "ENDSEC" { now = Some(Thing { kind: v.to_string(), ..Thing::default() }); }
                    continue;
                }
                let t = now.as_mut().unwrap();
                match *c {
                    8 => if !vertex && t.layer.is_empty() { t.layer = v.to_string(); },
                    1 => t.text = v.to_string(),
                    6 => {}
                    70 if t.kind == "POLYLINE" => t.closed = *v == "1",
                    _ => { let n: f64 = v.trim().parse().unwrap_or_else(|_| panic!("{v} is no number")); assert!(n.is_finite()); if vertex { let p = t.pts.last_mut().unwrap(); match c { 10 => p.0.x = n, 20 => p.0.y = n, 42 => p.1 = n, _ => {} } } else { t.num.insert(*c, n); } }
                }
            }
            _ => {}
        }
    }
    for t in &out.all { assert!(out.layers.contains(&t.layer), "layer {} is not declared", t.layer); }
    out
}

impl Thing {
    fn p(&self, c: u32) -> Vec2 { v2(self.num[&c], self.num[&(c + 10)]) }
    /// Its line as a trace, or several.
    pub fn traces(&self) -> Vec<Trace> {
        match self.kind.as_str() {
            "LINE" => vec![Trace::line(self.p(10), self.p(11))],
            "CIRCLE" => vec![Trace::circle(self.p(10), self.num[&40])],
            "ARC" => { let (a, b) = (self.num[&50].to_radians(), self.num[&51].to_radians()); vec![Trace::Arc { c: self.p(10), r: self.num[&40], from: a, sweep: (b - a).rem_euclid(TAU) }] }
            "POLYLINE" => {
                let n = self.pts.len();
                (0..if self.closed { n } else { n - 1 }).map(|i| {
                    let ((a, k), (b, _)) = (self.pts[i], self.pts[(i + 1) % n]);
                    if k == 0.0 { return Trace::line(a, b); }
                    let d = b - a;
                    let c = a + d * 0.5 + d.perp() * ((1.0 - k * k) / (4.0 * k));
                    Trace::Arc { c, r: c.dist(a), from: (a - c).y.atan2((a - c).x), sweep: 4.0 * k.atan() }
                }).collect()
            }
            _ => vec![],
        }
    }
}
/// Every place of one lies on the other.
pub fn covers(a: &[Trace], b: &[Trace], tol: f64) -> Option<Vec2> { a.iter().flat_map(|t| (0..=40).map(|i| t.at(i as f64 / 40.0))).find(|p| !b.iter().any(|t| t.nearest(*p).1 <= tol)) }

#[test]
fn a_view_as_dxf_has_the_same_lines() {
    for (name, b) in zoo() {
        let s = Solids::new(std::slice::from_ref(&b));
        for l in [Look::ABOVE, Look::FRONT, Look::iso()] {
            let f = s.view(&l, How::default());
            let d = dxf(&view_dxf(&f, true, true));
            for (kind, layer) in [(Kind::Visible, "VISIBLE"), (Kind::Hidden, "HIDDEN"), (Kind::Thin, "THIN")] {
                let own: Vec<Trace> = f.lines.iter().filter(|i| i.kind == kind).map(|i| i.trace.clone()).collect();
                let read: Vec<Trace> = d.all.iter().filter(|t| t.layer == layer).flat_map(|t| t.traces()).collect();
                // a curve that is only known by points becomes arcs through these points, which bend out a little between them
                let run = |t: &&Trace| matches!(t, Trace::Run(_));
                let pts: Vec<Vec2> = own.iter().filter(run).flat_map(|t| t.points(1.0)).collect();
                assert_eq!(pts.iter().find(|p| !read.iter().any(|t| t.nearest(**p).1 <= 0.003)), None, "{name} {layer}");
                let tol = if pts.is_empty() { 0.006 } else { 0.085 };
                assert_eq!(covers(&own, &read, tol), None, "{name} {layer}");
                assert_eq!(covers(&read, &own, tol), None, "{name} {layer}");
                assert_eq!(covers(&own.iter().filter(|t| !run(t)).cloned().collect::<Vec<_>>(), &read, 0.006), None, "{name} {layer}");
                // what is exact stays exact
                for t in &own { if matches!(t, Trace::Line { .. } | Trace::Arc { .. }) { let [a, b] = t.ends(); assert!(read.iter().any(|r| { let [p, q] = r.ends(); (t.is_closed() && r.is_closed() && (r.len() - t.len()).abs() < 1e-6) || (p.dist(a) < 1e-6 && q.dist(b) < 1e-6) || (p.dist(b) < 1e-6 && q.dist(a) < 1e-6) }), "{name}: {t:?}"); } }
            }
            assert_eq!((d.vars["$ACADVER"].as_str(), d.vars["$INSUNITS"].as_str()), ("AC1009", "4"));
            assert!(d.lines.contains(&"HIDDEN".to_string()));
        }
    }
}

#[test]
fn a_flat_face_is_ready_for_a_laser() {
    let b = plate();
    let s = Solids::new(std::slice::from_ref(&b));
    // the lower side of the plate: outside, the bore, six holes and the slot; pockets do not reach it
    let below = b.faces.iter().enumerate().filter(|(_, f)| matches!(f.sits, Sits::Plane { n, .. } if n.z < -0.9)).map(|f| f.0).next().unwrap();
    let o = s.outline(0, Some(below)).unwrap();
    assert_eq!((o.outside.len(), o.holes.len()), (1, 8));
    let slot = 20.0 * 6.0 + 9.0 * PI;
    let want = 120.0 * 60.0 - (4.0 - PI) * 36.0 - 64.0 * PI - 6.0 * PI * 2.25 * 2.25 - slot;
    near(o.area(), want, 1e-6, "area");
    let d = dxf(&o.dxf());
    assert_eq!(d.layers, ["0", "OUTSIDE", "HOLES"]);
    // the outside in one piece with its four corners as arcs, the round holes as circles, the slot as one closed line
    let kind = |l: &str, k: &str| d.all.iter().filter(|t| t.layer == l && t.kind == k).count();
    assert_eq!((kind("OUTSIDE", "POLYLINE"), kind("HOLES", "CIRCLE"), kind("HOLES", "POLYLINE")), (1, 7, 1));
    let out = d.all.iter().find(|t| t.layer == "OUTSIDE").unwrap();
    assert!(out.closed && out.pts.len() == 8 && out.pts.iter().filter(|p| p.1 != 0.0).count() == 4, "{out:?}");
    let read: Vec<Trace> = d.all.iter().flat_map(|t| t.traces()).collect();
    let own: Vec<Trace> = o.outside.iter().chain(&o.holes).flatten().cloned().collect();
    assert!(covers(&own, &read, 1e-6).is_none() && covers(&read, &own, 1e-6).is_none());
    // the largest face by itself
    assert!(s.outline(0, None).is_ok());
    assert!(s.outline(0, Some(999)).is_err() && s.outline(5, None).is_err());
    let ball = ball(5.0);
    assert!(Solids::new(std::slice::from_ref(&ball)).outline(0, None).is_err());
}

fn sheet_of(b: &Body) -> (Solids, Sheet) {
    let s = Solids::new(std::slice::from_ref(b));
    let mut p = Sheet::propose(&s, &Wish::default());
    p.title.title = "Grüße & <Maß> ⌀5".into();
    (s, p)
}

#[test]
fn a_whole_sheet_as_dxf() {
    let b = plate();
    let (s, p) = sheet_of(&b);
    let d = p.draw(&s);
    let r = dxf(&d.dxf());
    let up = |t: &Trace| t.moved(&Put { o: v2(0.0, d.h), x: 1.0, y: -1.0 });
    let own: Vec<Trace> = d.items.iter().filter(|i| i.layer == Layer::Visible).filter_map(|i| if let Draw::Line { trace, .. } = &i.draw { Some(up(trace)) } else { None }).collect();
    let read: Vec<Trace> = r.all.iter().filter(|t| t.layer == "VISIBLE").flat_map(|t| t.traces()).collect();
    assert!(!own.is_empty() && covers(&own, &read, 0.006).is_none() && covers(&read, &own, 0.006).is_none());
    // the words are words
    let words: Vec<&str> = r.all.iter().filter(|t| t.kind == "TEXT").map(|t| t.text.as_str()).collect();
    for w in ["120", "60", "%%c16, through", "6x %%c4.5, through"] { assert!(words.contains(&w), "{w} is not in {words:?}"); }
    assert!(r.all.iter().any(|t| t.layer == "FRAME") && r.all.iter().any(|t| t.layer == "HATCH") && r.all.iter().any(|t| t.layer == "CENTRE"));
}

// ---- PDF ----

pub struct Pdf { obj: BTreeMap<usize, (String, Vec<u8>)> }
fn find(b: &[u8], what: &[u8], from: usize) -> Option<usize> { b[from..].windows(what.len()).position(|w| w == what).map(|i| i + from) }

pub fn pdf_of(b: &[u8]) -> Pdf {
    assert!(b.starts_with(b"%PDF-1.") && b.ends_with(b"%%EOF\n"));
    let tail = String::from_utf8_lossy(&b[b.len() - 60..]).to_string();
    let start: usize = tail.split("startxref\n").nth(1).unwrap().split('\n').next().unwrap().parse().unwrap();
    let table = String::from_utf8_lossy(&b[start..]).to_string();
    let mut l = table.lines();
    assert_eq!(l.next(), Some("xref"));
    let n: usize = l.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let mut obj = BTreeMap::new();
    for i in 0..n {
        let row = l.next().unwrap();
        assert_eq!(row.len(), 19, "a row of the table has 20 bytes with its end");
        if i == 0 { continue; }
        let at: usize = row[..10].parse().unwrap();
        let head = format!("{i} 0 obj\n");
        assert_eq!(&b[at..at + head.len()], head.as_bytes(), "object {i}");
        let from = at + head.len();
        let end = find(b, b"\nendobj", from).unwrap();
        // a stream is as long as it says
        let (dict, data) = match find(b, b">>\nstream\n", from).filter(|s| *s < end) {
            Some(s) => { let d = String::from_utf8_lossy(&b[from..s + 2]).to_string(); let len: usize = d.split("/Length ").nth(1).unwrap().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap(); let z = s + 10; assert_eq!(&b[z + len..z + len + 10], b"\nendstream"); (d, inflate(&b[z..z + len])) }
            None => (String::from_utf8_lossy(&b[from..end]).to_string(), vec![]),
        };
        obj.insert(i, (dict, data));
    }
    Pdf { obj }
}

/// The three kinds of blocks of deflate, as RFC 1951 tells them.
fn inflate(z: &[u8]) -> Vec<u8> {
    assert_eq!((z[0] & 15, (z[0] as u32 * 256 + z[1] as u32) % 31), (8, 0));
    struct Bits<'a> { b: &'a [u8], at: usize }
    impl Bits<'_> {
        fn one(&mut self) -> u32 { let v = self.b[self.at / 8] >> (self.at % 8) & 1; self.at += 1; v as u32 }
        fn many(&mut self, n: u32) -> u32 { (0..n).map(|i| self.one() << i).sum() }
        fn code(&mut self, t: &(Vec<u32>, Vec<u32>)) -> u32 { let (mut code, mut first, mut index) = (0, 0, 0); for l in 1..16 { code |= self.one(); let n = t.0[l]; if code < first + n { return t.1[(index + code - first) as usize]; } index += n; first = (first + n) << 1; code <<= 1; } panic!("no such code") }
    }
    let table = |l: &[u32]| { let mut n = vec![0u32; 16]; for x in l { n[*x as usize] += 1; } n[0] = 0; let mut s: Vec<u32> = (0..l.len() as u32).filter(|i| l[*i as usize] > 0).collect(); s.sort_by_key(|i| l[*i as usize]); (n, s) };
    const LEN: [(u32, u32); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
    let far = |s: u32| if s < 4 { (s + 1, 0) } else { let e = s / 2 - 1; (((2 + s % 2) << e) + 1, e) };
    let mut b = Bits { b: &z[2..], at: 0 };
    let mut out: Vec<u8> = vec![];
    loop {
        let last = b.one() == 1;
        let kind = b.many(2);
        if kind == 0 { b.at = b.at.div_ceil(8) * 8; let n = b.many(16); b.many(16); for _ in 0..n { let v = b.many(8) as u8; out.push(v); } } else {
            let (lit, dist) = if kind == 1 { let l: Vec<u32> = (0..288).map(|i| match i { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect(); (table(&l), table(&[5; 30])) } else {
                let (h, d, c) = (b.many(5) + 257, b.many(5) + 1, b.many(4) + 4);
                let mut l = vec![0; 19];
                for i in 0..c as usize { l[[16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15][i]] = b.many(3); }
                let t = table(&l);
                let mut l: Vec<u32> = vec![];
                while l.len() < (h + d) as usize { match b.code(&t) { s @ 0..=15 => l.push(s), 16 => { let v = l[l.len() - 1]; for _ in 0..3 + b.many(2) { l.push(v); } } 17 => for _ in 0..3 + b.many(3) { l.push(0); }, _ => for _ in 0..11 + b.many(7) { l.push(0); } } }
                (table(&l[..h as usize]), table(&l[h as usize..]))
            };
            loop { match b.code(&lit) { s @ 0..=255 => out.push(s as u8), 256 => break, s => { let (n, e) = LEN[(s - 257) as usize]; let n = n + b.many(e); let (d, e) = far(b.code(&dist)); let d = (d + b.many(e)) as usize; for _ in 0..n { out.push(out[out.len() - d]); } } } }
        }
        if last { break; }
    }
    // the sum at the end
    let (mut p, mut q) = (1u32, 0u32);
    for v in &out { p = (p + *v as u32) % 65521; q = (q + p) % 65521; }
    let end = 2 + b.at.div_ceil(8);
    assert_eq!(u32::from_be_bytes(z[end..end + 4].try_into().unwrap()), q << 16 | p);
    out
}

/// Runs the page: gives all painted lines with their pens in millimetres from the upper left corner, and the words.
pub fn page(p: &Pdf) -> (Vec2, Vec<(f64, Vec<Vec2>)>, Vec<(Vec2, String)>, usize) {
    let page = p.obj.values().find(|o| o.0.contains("/Type/Page/")).unwrap().0.clone();
    let size: Vec<f64> = page.split("/MediaBox[").nth(1).unwrap().split(']').next().unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
    let body: usize = page.split("/Contents ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    // what every code of every font means
    let mut say: BTreeMap<(usize, u32), String> = BTreeMap::new();
    let res = p.obj.values().find(|o| o.0.starts_with("<</Font<<")).unwrap().0.clone();
    for (i, f) in res.split("/L").skip(1).enumerate() {
        let no: usize = f.split(' ').nth(1).unwrap().parse().unwrap();
        let map: usize = p.obj[&no].0.split("/ToUnicode ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        for l in String::from_utf8_lossy(&p.obj[&map].1).lines().filter(|l| l.starts_with('<') && l.contains("> <") && !l.contains("codespace")) {
            let h: Vec<&str> = l.split(['<', '>', ' ']).filter(|s| !s.is_empty()).collect();
            let units: Vec<u16> = h[1].as_bytes().chunks(4).map(|c| u16::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
            say.insert((i, u32::from_str_radix(h[0], 16).unwrap()), String::from_utf16(&units).unwrap());
        }
    }
    let text = String::from_utf8(p.obj[&body].1.clone()).unwrap();
    let (mut st, mut pen, mut lines, mut words, mut fills): (Vec<String>, f64, Vec<(f64, Vec<Vec2>)>, Vec<(Vec2, String)>, usize) = (vec![], 0.0, vec![], vec![], 0);
    let (mut path, mut font, mut at, mut depth): (Vec<Vec<Vec2>>, usize, Vec2, i32) = (vec![], 0, v2(0.0, 0.0), 0);
    for w in text.split_ascii_whitespace() {
        let n = |st: &Vec<String>, k: usize| st[st.len() - k].parse::<f64>().unwrap();
        match w {
            "q" => depth += 1, "Q" => depth -= 1,
            "cm" => { near(n(&st, 6), 72.0 / 25.4, 1e-4, "scale"); near(n(&st, 3), -72.0 / 25.4, 1e-4, "scale"); near(n(&st, 1), size[3], 1e-3, "origin"); }
            "w" => pen = n(&st, 1),
            "m" => path.push(vec![v2(n(&st, 2), n(&st, 1))]),
            "l" => path.last_mut().unwrap().push(v2(n(&st, 2), n(&st, 1))),
            "c" => { let l = path.last_mut().unwrap(); let (a, b, c, d) = (l[l.len() - 1], v2(n(&st, 6), n(&st, 5)), v2(n(&st, 4), n(&st, 3)), v2(n(&st, 2), n(&st, 1))); for i in 1..=32 { let t = i as f64 / 32.0; let u = 1.0 - t; l.push(a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)); } }
            "S" => lines.extend(path.drain(..).map(|l| (pen, l))),
            "f" | "b" => { fills += path.len(); path.clear(); }
            "Tf" => font = st[st.len() - 2][2..].parse().unwrap(),
            "Tm" => at = v2(n(&st, 2), n(&st, 1)),
            "Tj" => { let h = st[st.len() - 1].trim_matches(['<', '>']).to_string(); words.push((at, (0..h.len() / 2).map(|i| say[&(font, u32::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())].clone()).collect())); }
            "BDC" | "EMC" | "BT" | "ET" | "j" | "J" | "rg" | "RG" | "g" | "G" | "h" => {}
            _ => { st.push(w.into()); continue; }
        }
        st.clear();
    }
    assert_eq!((depth, path.len()), (0, 0));
    (v2(size[2] / 72.0 * 25.4, size[3] / 72.0 * 25.4), lines, words, fills)
}

#[test]
fn a_pdf_has_the_same_lines_and_words() {
    for b in [plate(), drilled()] {
        let (s, p) = sheet_of(&b);
        let d = p.draw(&s);
        let r = pdf_of(&d.pdf());
        let (size, lines, words, fills) = page(&r);
        assert!((size.x - d.w).abs() < 0.01 && (size.y - d.h).abs() < 0.01);
        let runs = |pen: f64| -> Vec<Trace> { lines.iter().filter(|l| (l.0 - pen).abs() < 1e-4).map(|l| Trace::Run(l.1.clone())).collect() };
        for (layer, pen) in [(Layer::Visible, 0.5), (Layer::Hatch, 0.25), (Layer::Centre, 0.25)] {
            let own: Vec<Trace> = d.items.iter().filter(|i| i.layer == layer).flat_map(|i| i.strokes(0.001)).map(Trace::Run).collect();
            assert!(!own.is_empty(), "{layer:?}");
            assert_eq!(covers(&own, &runs(pen), 0.004), None, "{layer:?}");
        }
        let own: Vec<&Text> = d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t) } else { None }).collect();
        assert_eq!(own.len(), words.len());
        for t in own { assert!(words.iter().any(|w| w.1 == t.text && w.0.dist(t.at) < 1e-3), "{t:?}"); }
        assert!(words.iter().any(|w| w.1 == "Grüße & <Maß> ⌀5"));
        assert_eq!(fills, d.items.iter().filter(|i| matches!(i.draw, Draw::Fill { .. })).count());
    }
}

#[test]
fn several_sheets_in_one_pdf() {
    let b = block(30.0, 20.0, 10.0);
    let (s, p) = sheet_of(&b);
    let (one, two) = (p.draw(&s), Drawing { w: 210.0, h: 297.0, ..Drawing::default() });
    let r = pdf_of(&pdf(&[&one, &two, &one]));
    assert_eq!(r.obj.values().filter(|o| o.0.contains("/Type/Page/")).count(), 3);
    assert!(r.obj.values().any(|o| o.0.contains("/Count 3")));
    pdf_of(&pdf(&[]));
}

#[test]
fn a_svg_is_well_formed_and_as_large_as_the_paper() {
    let b = plate();
    let (s, p) = sheet_of(&b);
    let d = p.draw(&s);
    let t = d.svg();
    assert!(t.starts_with("<svg ") && t.contains(&format!("width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\"", d.w, d.h, d.w, d.h)) && t.contains("&lt;Maß&gt;"));
    // every element is closed, in the right order
    let mut open: Vec<&str> = vec![];
    for e in t.split('<').skip(1) {
        let (tag, rest) = e.split_once('>').expect("no end of an element");
        assert!(!rest.contains('>') && !tag.contains("NaN") && !tag.contains("inf"));
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap();
        if tag.starts_with('/') { assert_eq!(open.pop(), Some(name)); } else if !tag.ends_with('/') { open.push(name); }
    }
    assert!(open.is_empty());
    // the bore of 16 mm goes around with two arcs of radius 8
    assert!(t.contains("A8 8 0 0 "));
}
