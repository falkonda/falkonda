use super::bytes::{Bytes, Row};
pub const SHAPE: &str = "i r6 b i s s b i r2 i2 r";
fn pts(b: &mut Bytes, k: &str) -> Option<Vec<Row>> { let n = b.int()?; list(b, n, k) }
fn list(b: &mut Bytes, n: i64, k: &str) -> Option<Vec<Row>> { if !(0..200000).contains(&n) { return None; } (0..n).map(|_| b.row(k)).collect() }
pub fn read(b: &mut Bytes, log: &mut dyn FnMut(usize, String)) -> Option<()> {
    let at = |b: &Bytes| b.at;
    let v = b.int()?;
    b.wide = v >= 39;
    let r = b.row("r i2 s b r4")?; log(at(b), format!("v{v} head {r:?}"));
    let r = pts(b, "r2 b")?; log(at(b), format!("outline {}", r.len()));
    let r = b.row("b i2 r2 b r4 b3")?; log(at(b), format!("view {r:?}"));
    let r = pts(b, "b i c s i3 r b")?; log(at(b), format!("layers {r:?}"));
    let r = b.row("i6 s r2 b r2 b5 s2 b i2")?; log(at(b), format!("settings {r:?}"));
    let r = pts(b, "s b r2 i2")?; log(at(b), format!("vias {r:?}"));
    let n = b.int()?;
    for _ in 0..n {
        let r = b.row("s i b4")?;
        let p = pts(b, "r25")?;
        let q = b.row("r2")?;
        let a = pts(b, "i")?;
        let c = b.row("b4 i2 r3 i2")?;
        log(at(b), format!("class {r:?} {p:?} {q:?} {a:?} {c:?}"));
    }
    let r = b.row("b i")?; log(at(b), format!("? {r:?}"));
    let n = b.int()?; log(at(b), format!("components {n}"));
    for k in 0..n {
        let r = b.row("b2 i7 b i4 r4 b i b i r2 b2")?;
        let fields = pts(b, "s2 i")?;
        let r2 = b.row("i2 r b s i")?;
        let p = pts(b, "r2")?;
        let r3 = b.row("b4 r4 b r b2 i2 s r6 i2 s4")?;
        log(at(b), format!("component {k} {r:?} {} {r2:?} {} {r3:?}", fields.len(), p.len()));
        let m = b.int()?;
        for _ in 0..m {
            let a = b.row("b i2 r2 s2 r4 i b i b")?;
            let p = pts(b, "r2")?;
            let c = b.row("b i2")?; let s = pts(b, "i3 r")?; let c2 = b.row("b5 r2 b")?;
            log(at(b), format!("  pad {a:?} {} {c:?} {s:?} {c2:?}", p.len()));
        }
        let m = b.int()?;
        for _ in 0..m {
            let a = b.row(SHAPE)?;
            let p = pts(b, "r2")?;
            log(at(b), format!("  shape {a:?} {}", p.len()));
        }
        let q = 0;
        let h = pts(b, "b r4 b")?;
        let d = pts(b, "b2 i10 r7 i b s i r2 b r i2 s")?;
        let m = b.row("s r9 b2")?;
        log(at(b), format!("  end {q:?} holes {} dims {} model {m:?}", h.len(), d.len()));
    }
    let r = pts(b, "b r4 i4 b")?; log(at(b), format!("ratlines {}", r.len()));
    let n = b.int()?; log(at(b), format!("nets {n}"));
    for k in 0..n {
        let r = b.row("b2 i5 r2 s r2 b8 i")?;
        let p = pts(b, "i2")?; log(at(b), format!("net {k} {r:?} pads {}", p.len()));
        let m = b.int()?;
        for _ in 0..m {
            let r = b.row("i6 k2 b3 i2")?;
            let p = pts(b, "r2 i2 r2 b i b i r i2 b")?;
            log(at(b), format!("  trace {r:?} {p:?}"));
        }
    }
    let n = b.int()?; log(at(b), format!("shapes {n}"));
    for _ in 0..n {
        let r = b.row("b2 i b i6 c3 r")?; let p = pts(b, "r2")?; let q = b.row("s2 b i b r2 i b")?;
        log(at(b), format!("shape {r:?} {} {q:?}", p.len()));
    }
    let r = pts(b, "b3 i r2")?; log(at(b), format!("groups {}", r.len()));
    let r = b.row("r6")?; log(at(b), format!("sheet {r:?}"));
    for _ in 0..6 { let r = b.row("s r2 i2")?; let w = list(b, r.int(3) + r.int(4), "r")?; let c = list(b, r.int(3) * r.int(4), "i b4")?; let f = pts(b, "b i3 b3 s2 r4 b r2")?; log(at(b), format!("block {r:?} {} {} {}", w.len(), c.len(), f.len())); }
    let r = b.row("b i3 s i b r3 i")?; log(at(b), format!("zones {r:?}"));
    let n = b.int()?; log(at(b), format!("pours {n}"));
    for _ in 0..n {
        let r = b.row("b3 r3 i3")?; let p = pts(b, "r2")?; let q = pts(b, "r4 i")?;
        let m = b.int()?; let mut z = Vec::new(); if !(0..100000).contains(&m) { return None; } for _ in 0..m { let p = pts(b, "r2")?; let h = b.int()?; z.push((p.len(), h)); }
        log(at(b), format!("regions {z:?}"));
        let t = b.row("i2 r2")?; let s = pts(b, "r5 i")?; log(at(b), format!("spokes {} {t:?}", s.len())); let t = b.row("b4 r b3 i b2 i r b2 i")?; log(at(b), format!("tail {t:?}"));
        log(at(b), format!("pour {r:?} {} {}", p.len(), q.len()));
    }
    log(at(b), format!("END"));
    Some(())
}
