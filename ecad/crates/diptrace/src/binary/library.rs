use super::bytes::{Bytes, Row};
use super::board::SHAPE;
fn pts(b: &mut Bytes, k: &str) -> Option<Vec<Row>> { let n = b.int()?; list(b, n, k) }
fn list(b: &mut Bytes, n: i64, k: &str) -> Option<Vec<Row>> { if !(0..200000).contains(&n) { return None; } (0..n).map(|_| b.row(k)).collect() }
fn count(b: &mut Bytes) -> Option<i64> { b.int().filter(|n| (0..200000).contains(n)) }
fn categories(b: &mut Bytes, log: &mut dyn FnMut(usize, String)) -> Option<()> {
    for _ in 0..count(b)? { let r = b.row("s i")?; for _ in 0..count(b)? { b.row("s i")?; pts(b, "s i")?; } log(b.at, format!("category {r:?}")); }
    let r = pts(b, "s")?; log(b.at, format!("folders {r:?}"));
    Some(())
}
fn category(b: &mut Bytes) -> Option<Vec<Row>> { let mut v = vec![b.row("s i")?]; v.extend(pts(b, "s2 i2")?); Some(v) }
pub fn read(b: &mut Bytes, log: &mut dyn FnMut(usize, String)) -> Option<()> {
    let at = |b: &Bytes| b.at;
    let v = b.int()?;
    b.wide = v >= 21;
    let r = b.row("s2")?; log(at(b), format!("v{v} head {r:?}"));
    categories(b, log)?;
    let n = count(b)?; log(at(b), format!("components {n}"));
    for k in 0..n {
        let m = count(b)?; log(at(b), format!("component {k} {m}"));
        for _ in 0..m {
            let r = b.row("b i s i4 r2 s3 b")?; log(at(b), format!(" part {r:?}"));
            let ic = pts(b, "i2")?; 
            let r = b.row("i b4 i2 r2 b r b i r4 i b r2 i s r4")?; let f = pts(b, "r2")?;
            log(at(b), format!(" pattern {} {r:?} {f:?}", ic.len()));
            for _ in 0..count(b)? {
                let r = b.row("b i r2 s2 r4 i b i b")?; let p = pts(b, "r2")?; let q = b.row(if v >= 26 { "b2 i4 r2" } else { "b6 r2" })?;
                log(at(b), format!("  pad {r:?} {} {q:?}", p.len()));
            }
            for _ in 0..count(b)? { let r = b.row(SHAPE)?; let p = pts(b, "r2")?; log(at(b), format!("  pshape {r:?} {}", p.len())); }
            let h = pts(b, "b r4 b")?; log(at(b), format!("  holes {}", h.len()));
            let h = pts(b, "b2 i10 r7 i b s i r2 b r i2 s")?; log(at(b), format!("  dims {}", h.len()));
            for _ in 0..count(b)? { b.row("b i")?; for _ in 0..3 { pts(b, "i")?; } }
            pts(b, "s2 i")?; let h = b.row("s r9 b2 i2")?; log(at(b), format!("  model {h:?}"));
            let c = category(b)?;  let q = pts(b, "s")?; log(at(b), format!("  category {c:?} {q:?}"));
            let p = pts(b, if v >= 26 { "b i3 r3 s2 b r4 i b s i r3" } else { "b i3 r3 s2 b r4 i b s i r2" })?; log(at(b), format!(" pins {}", p.len()));
            for _ in 0..count(b)? {
                let r = b.row("b i3 c i s2 r")?; let p = pts(b, "r2")?; let q = b.row("b2 r2")?;
                log(at(b), format!("  shape {r:?} {} {q:?}", p.len()));
            }
            for _ in 0..count(b)? { b.row("b i")?; for _ in 0..2 { pts(b, "i")?; } }
            pts(b, "s2 i")?; let r = b.row("i s")?; pts(b, "s")?; b.int()?; let q = pts(b, "b")?; let r2 = b.row("s2")?;  log(at(b), format!("  end {r:?} {} {r2:?}", q.len()));
            let c = category(b)?;  log(at(b), format!("  category {c:?}"));
        }
    }
    log(at(b), format!("END"));
    Some(())
}
pub fn patterns(b: &mut Bytes, log: &mut dyn FnMut(usize, String)) -> Option<()> {
    let at = |b: &Bytes| b.at;
    let v = b.int()?;
    b.wide = v >= 18;
    let r = b.row("i s2")?; log(at(b), format!("v{v} head {r:?}"));
    for _ in 0..count(b)? { let r = b.row("s i")?; for _ in 0..count(b)? { b.row("s i")?; pts(b, "s i")?; } log(b.at, format!("category {r:?}")); }
    for k in 0..r.int(0) {
        let r = b.row("b4 r4 b r b i4 r2 i b r2 i")?; let p = pts(b, "r2")?; log(at(b), format!("pattern {k} {r:?} {}", p.len()));
        let new = v >= 21;
        if new { b.row("r3")?; for _ in 0..count(b)? { b.row("i r6")?; pts(b, "r2")?; } b.row("r4")?; pts(b, "r4")?; pts(b, "r4")?; b.row("i4 r2")?; }
        for _ in 0..count(b)? {
            let r = b.row(if new { "i r2 s2 r4 i b i b" } else { "i r2 b s2 r4 i b i b" })?; let p = pts(b, "r2")?; let q = b.row(if new { "b2 i4 r2 i r4" } else if v == 19 { "b2 i4 r2" } else { "b6 r2" })?;
            if new { for _ in 0..count(b)? { b.row("i r6")?; pts(b, "r2")?; } b.row("r4")?; pts(b, "r4")?; pts(b, "r4")?; }
            log(at(b), format!("  pad {r:?} {} {q:?}", p.len()));
        }
        for _ in 0..count(b)? {
            if new { let r = b.row("i b i s b i r2 i r")?; let p = pts(b, "r2")?; let q = b.row("r i3 r")?; let t = pts(b, "s")?; b.row("b i")?;
                 log(at(b), format!("  pshape {r:?} {} {q:?} {t:?}", p.len())); }
            else { let r = b.row(SHAPE)?; let p = pts(b, "r2")?; log(at(b), format!("  pshape {r:?} {}", p.len())); }
        }
        let h = pts(b, if new { "b r4 b i" } else { "b r4 b" })?; log(at(b), format!("  holes {}", h.len()));
        let h = pts(b, if new { "b2 i10 r7 i b s i r2 b r i2 s i" } else { "b2 i10 r7 i b s i r2 b r i2 s" })?; log(at(b), format!("  dims {}", h.len()));
        let r = b.row("s3 r2")?; log(at(b), format!("  name {r:?}"));
        if new { let r = b.row("b2 i2 s3 b2 s")?; log(at(b), format!("  more {r:?}")); }
        if new { pts(b, "b i r2")?; } else { for _ in 0..count(b)? { b.row("b i")?; for _ in 0..4 { pts(b, "i")?; } } }
        pts(b, "s2 i")?; let h = b.row(if v >= 24 { "s r9 b s b" } else { "s r9 b2" })?; log(at(b), format!("  model {h:?}"));
        let r = b.row(if v >= 22 { "i r3 c i b i s" } else if v == 21 { "i r3 c i2 s" } else { "i2 s" })?; let c = category(b)?; let i = pts(b, "s")?; let q = pts(b, "b")?; log(at(b), format!("  link {r:?} {c:?} {i:?} {}", q.len()));
        if v >= 23 { b.row("b10")?; }
    }
    log(at(b), format!("END"));
    Some(())
}
