//! Says what is in a film or a sound of somebody, and writes out one picture of it as a PPM: `look FILE [SECONDS OUT.ppm]`.
fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let d = std::sync::Arc::new(std::fs::read(a.first().ok_or("look FILE [SECONDS OUT.ppm]")?).map_err(|e| e.to_string())?);
    match app_clip::Movie::read(&d) {
        Ok(m) => {
            println!("{:?} {:?} {:.3} s, {} pictures, {} quarter turns, {:?}", m.seen.codec, m.size(), m.long, m.seen.pieces.len(), m.seen.turns, m.seen.colour);
            let mut r = app_clip::Reader::new(d.clone(), &m)?;
            if let [_, t, out] = &a[..] {
                let p = r.at(t.parse().map_err(|_| "no time")?)?;
                let mut o = format!("P6 {} {} 255\n", p.w, p.h).into_bytes();
                o.extend(p.px.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]));
                std::fs::write(out, o).map_err(|e| e.to_string())?;
            } else {
                let t = std::time::Instant::now();
                for i in 0..r.count() { r.picture(i).map_err(|e| format!("picture {i}: {}", e.english()))?; }
                println!("all in {:.2} s, {:.0} a second", t.elapsed().as_secs_f64(), r.count() as f64 / t.elapsed().as_secs_f64());
            }
            if let Some(p) = app_clip::Pcm::of_film(&d, &m) { let p = p?; println!("sound {} Hz, {:.3} s", p.rate, p.secs()); }
        }
        Err(e) => { println!("no film: {}", e.english()); let p = app_clip::Pcm::read(&d)?; println!("sound {} Hz, {:.3} s", p.rate, p.secs()); }
    }
    Ok(())
}
