//! Damages robots in many ways and reads, moves and writes them: nothing may crash or hang. `broken 200 robots/*.urdf`
use app_robot::{Form, pack::pack, read};
use rayon::prelude::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n: u64 = a[0].parse().unwrap();
    std::panic::set_hook(Box::new(|_| {}));
    let bad: usize = a[1..].par_iter().enumerate().map(|(f, p)| {
        let p = std::path::Path::new(p);
        let Ok(t) = std::fs::read(p) else { return 0 };
        let mut s = 77 + f as u64;
        let mut next = |m: usize| { s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (s >> 33) as usize % m.max(1) };
        let to = p.with_file_name(format!("broken_{f}.{}", p.extension().unwrap().to_string_lossy()));
        let mut bad = 0;
        for k in 0..n {
            let mut b = t.clone();
            for _ in 0..=next(3) {
                let i = next(b.len());
                match next(6) {
                    0 => b.truncate(i),
                    1 => if let Some(c) = b.get_mut(i) { *c = b"0-e.\"<>/ 9z"[next(11)]; },
                    // a number becomes another
                    2 | 3 => if let Some(j) = b[i..].iter().position(u8::is_ascii_digit) { let e = b[i + j..].iter().position(|c| !c.is_ascii_digit()).unwrap_or(0); b.splice(i + j..i + j + e, ["0", "-1", "1e300", "nan", "inf", "1e-300", "7"][next(7)].bytes()); },
                    // a name becomes the one beside it
                    4 => { let e = (i + 1 + next(300)).min(b.len()); let w = b[i..e].to_vec(); let j = next(b.len()); b.splice(j..j, w); }
                    _ => { let e = (i + next(400)).min(b.len()); b.drain(i..e); }
                }
                if b.is_empty() { break; }
            }
            let _ = std::fs::write(&to, &b);
            let t0 = std::time::Instant::now();
            let r = catch_unwind(AssertUnwindSafe(|| if let Ok(r) = read(&to) {
                let mut q = r.zero(); r.along(&mut q); r.places(&q);
                for f in [Form::Urdf, Form::Sdf, Form::Mjcf] { pack(&r, f); }
                let _ = app_robot::asm::into(&r);
            }));
            if r.is_err() || t0.elapsed().as_secs() > 20 { bad += 1; let keep = std::env::temp_dir().join(format!("bad_{f}_{k}_{}", p.file_name().unwrap().to_string_lossy())); let _ = std::fs::write(&keep, &b); println!("{} {} of {}", keep.display(), r.err().map_or("slow".into(), |e| e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| (*s).into())).unwrap_or_default()), p.display()); }
        }
        let _ = std::fs::remove_file(&to);
        bad
    }).sum();
    println!("{bad} bad");
}
