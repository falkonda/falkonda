//! Tries files of all kinds: `cargo run --release -p app-mesh --example meshes -- <files>`. Says what became of each and how long it took.
use app_mesh::{Kind, Mesh, read, solid};
use kern_occt::Occt;
use kern_script::{Kernel, kernel::Ctx};
use std::time::Instant;

fn volume(m: &Mesh) -> f64 { m.triangles.iter().map(|t| { let [a, b, c] = t.map(|c| m.corners[c as usize]); a.dot(b.cross(c)) / 6.0 }).sum() }

fn main() {
    for path in std::env::args().skip(1) {
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let Some(kind) = Kind::of(path.trim_end_matches("_ascii").rsplit('.').next().unwrap_or("")) else { continue };
        let Ok(bytes) = std::fs::read(&path) else { println!("{name}: can't be read"); continue };
        let t = Instant::now();
        let mut m = match read(kind, &bytes) { Ok(m) => m, Err(e) => { println!("{name}: {e:?}"); continue } };
        let open = t.elapsed().as_secs_f64();
        for b in m.bodies.iter_mut().take(6) {
            // parts in metres or inches are brought to a usual size, as a person does by choosing the unit
            let far = b.mesh.corners.iter().map(|c| c.norm()).fold(0.0, f64::max);
            let by = if far < 1.0 { 1000.0 } else if far < 12.0 { 25.4 } else { 1.0 };
            for c in &mut b.mesh.corners { *c = *c * by; }
            let t = Instant::now();
            let made = solid(&b.mesh, true);
            let time = t.elapsed().as_secs_f64();
            let Some(d) = made else { println!("{name}: {} {} triangles, NOTHING, {time:.1} s", b.name, b.mesh.triangles.len()); continue };
            let is = match kern_occt::file::read(&Ctx::new(0, Default::default()), d.text.as_bytes(), &|_, _| {}).map(|l| l.pieces.into_iter().map(|p| p.body).collect::<Vec<_>>()) {
                Ok(l) => format!("{} solids, {} skins, {:.3} against {:.3}, {:?}", l.iter().filter(|b| !b.sheet).count(), l.iter().filter(|b| b.sheet).count(), l.iter().filter_map(|b| Some(b.mass().ok()?.volume)).sum::<f64>(), volume(&b.mesh), l.iter().flat_map(|b| Occt.check(b).unwrap_or_default()).take(3).collect::<Vec<_>>()),
                Err(e) => format!("REFUSED {e:?}"),
            };
            println!("{name}: {} {} triangles, {} faces, {} round, {} gaps, off {:?}, {is}, read {open:.1} s, made {time:.1} s", b.name, b.mesh.triangles.len(), d.faces, d.round, d.gaps, d.off);
        }
    }
}
