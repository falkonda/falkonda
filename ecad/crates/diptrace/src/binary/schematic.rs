use super::bytes::{Bytes, Row};
use super::board::SHAPE;
fn pts(b: &mut Bytes, k: &str) -> Option<Vec<Row>> { let n = b.int()?; list(b, n, k) }
fn list(b: &mut Bytes, n: i64, k: &str) -> Option<Vec<Row>> { if !(0..200000).contains(&n) { return None; } (0..n).map(|_| b.row(k)).collect() }
pub fn read(b: &mut Bytes, log: &mut dyn FnMut(usize, String)) -> Option<()> {
    let at = |b: &Bytes| b.at;
    let v = b.int()?;
    b.wide = v >= 33;
    let r = b.row("r i3")?; log(at(b), format!("v{v} head {r:?}"));
    let r = pts(b, "s i")?; log(at(b), format!("sheets {r:?}"));
    let r = b.row("i5 b r2 s2 b r2")?; log(at(b), format!("settings {r:?}"));
    let r = pts(b, "s i r2 i")?; log(at(b), format!("classes {r:?}"));
    let n = b.int()?; log(at(b), format!("parts {n}"));
    for k in 0..n {
        let r = b.row("b2 i7 r4 s5 i2 b i2 s2 b i3 r4 s i")?; log(at(b), format!("part {k} {r:?}"));
        let f = pts(b, "s2 i")?;
        let r = b.row("i2 b r s i")?; let spice = pts(b, "s")?; let r3 = b.row("s2 b2")?; log(at(b), format!(" {f:?} {r:?} {} {r3:?}", spice.len()));
        let p = pts(b, "b i4 r3 s2 b2 r4 i b2 s b i r2")?; log(at(b), format!(" pins {}", p.len()));
        let n = b.int()?; if n > 100000 { return None; }
        for _ in 0..n {
            let r = b.row("b i3 c i s2 r")?; let p = pts(b, "r2")?; let q = b.row("b2 r2")?;
            log(at(b), format!("  shape {r:?} {} {q:?}", p.len()));
        }
        let ic = pts(b, "i2")?; let r = b.row("i b4 i2 r2 b r b i r4 i b r2 i")?; let p: Vec<Row> = vec![]; let q = b.row("s r4 b")?; let pf = pts(b, "s2 i")?; let p = pts(b, "r2")?;
        log(at(b), format!(" pattern {r:?} {} {q:?}", p.len()));
        let n = b.int()?; if n > 100000 { return None; }
        for _ in 0..n {
            let r = b.row("b i r2 s2 r4 i b i b")?; let p = pts(b, "r2")?; let q = b.row("b6 r2")?;
            log(at(b), format!("  pad {r:?} {} {q:?}", p.len()));
        }
        let n = b.int()?; if n > 100000 { return None; }
        for _ in 0..n {
            let r = b.row(SHAPE)?; let p = pts(b, "r2")?; log(at(b), format!("  pshape {r:?} {}", p.len()));
        }
        let h = pts(b, "b r4 b")?; log(at(b), format!("  holes {}", h.len()));
        let h = pts(b, "b2 i10 r7 i b s i r2 b r i2 s")?; log(at(b), format!("  dims {}", h.len()));
        let h = b.row("s r9 b2")?; log(at(b), format!("  model {h:?}"));
    }
    let r = pts(b, "b3 r2 i5 s b")?; for r in r { log(at(b), format!("connector {r:?}")); }
    let n = b.int()?; if n > 100000 { return None; }
    for _ in 0..n {
        let r = b.row("b2 i3 c3 i3 r s2 i")?; let p = pts(b, "r2")?; let q = b.row("i2 b2 r2")?;
        log(at(b), format!("shape {r:?} {} {q:?}", p.len()));
    }
    let n = b.int()?; log(at(b), format!("nets {n}")); if n > 100000 { return None; }
    for _ in 0..n {
        let r = b.row("b4 i4 s r2 i b")?; let p = pts(b, "i2")?; log(at(b), format!("net {r:?} {}", p.len()));
        let n = b.int()?; if n > 100000 { return None; }
        for _ in 0..n { let r = b.row("i12 b")?; let p = pts(b, "r2 i")?; let q = b.row("b i b i")?; log(at(b), format!("  wire {r:?} {} {q:?}", p.len())); }
        let r = b.row("b2 c")?; log(at(b), format!(" {r:?}"));
    }
    let n = b.int()?; log(at(b), format!("buses {n}")); if n > 100000 { return None; }
    for _ in 0..n {
        let r = b.row("b2 i5 s")?; let p = pts(b, "i")?; log(at(b), format!("bus {r:?} {}", p.len()));
        let n = b.int()?; if n > 100000 { return None; }
        for _ in 0..n { let r = b.row("i12")?; let p = pts(b, "r2 i")?; let q = b.row("b i")?; log(at(b), format!("  buswire {r:?} {} {q:?}", p.len())); }
        b.row("b")?; pts(b, "i")?;
    }
    let r = pts(b, "b2 i r2")?; log(at(b), format!("groups {}", r.len()));
    let n = b.int()?; if n > 1000 { return None; }
    for _ in 0..n {
        let r = b.row("r6")?; log(at(b), format!("sheet {r:?}"));
        for _ in 0..6 { let r = b.row("s r2 i2")?; let w = list(b, r.int(3) + r.int(4), "r")?; let c = list(b, r.int(3) * r.int(4), "i b4")?; let f = pts(b, "b i3 b3 s2 r4 b r2")?; log(at(b), format!("block {r:?} {} {} {}", w.len(), c.len(), f.len())); }
        let r = b.row("b i3 s i b r2 i2 r2 i")?; log(at(b), format!("zones {r:?}"));
    }
    let n = b.int()?; if n > 1000 { return None; }
    for _ in 0..n { let r = b.row("b2 i6 c r6 s2")?; let c = pts(b, "r")?; let w = pts(b, "r")?; let x = list(b, (c.len() * w.len()) as i64, "b i3 c s2 r4 b r2")?; let q = b.row("b2 r2 b")?; log(at(b), format!("{q:?} table {r:?} {x:?}")); }
    log(at(b), format!("END"));
    Some(())
}
