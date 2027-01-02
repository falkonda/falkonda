//! Judges files: `cargo run --release -p app-make --example judge -- [--mill|--mould|--sheet|--print] part.step ...`
use app_make::{Grade, Look, RESINS, Stuff, mill, mould, print, sheet};
use app_engine::{Seen, fine_for};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let (ways, files): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let on = |w: &str| ways.is_empty() || ways.iter().any(|x| x == w);
    for f in files {
        let bytes = match std::fs::read(&f) { Ok(b) => b, Err(e) => { println!("{f}: {e}"); continue } };
        let began = Instant::now();
        let all = if f.ends_with(".ps") {
            let r = kern_script::Runner::new(kern_occt::Occt).run(&String::from_utf8_lossy(&bytes), &kern_script::Options::default());
            if !r.ok() { println!("{f}: {r}"); continue; }
            r.bodies.iter().flat_map(|b| b.1.to_vec()).collect()
        } else { match kern_occt::file::bodies(&kern_script::kernel::Ctx::new(0, kern_script::kernel::Cancel::default()), &bytes) { Ok(l) => l, Err(e) => { println!("{f}: {}", e.message); continue } } };
        println!("\n##### {} ({} bodies, read in {:.1} s)", f.rsplit('/').next().unwrap_or(&f), all.len(), began.elapsed().as_secs_f64());
        let Some(b) = all.iter().max_by(|a, b| a.mass().map_or(0.0, |m| m.volume).total_cmp(&b.mass().map_or(0.0, |m| m.volume))) else { continue };
        let size = b.bounds().unwrap().size();
        let seen = match Seen::new(b, fine_for(size.norm())) { Ok(s) => s, Err(e) => { println!("{}", e.message); continue } };
        let t = Instant::now();
        let mut l = match Look::new(b, &[], &AtomicBool::new(false)) { Ok(Some(l)) => l, Ok(None) => continue, Err(e) => { println!("{e}"); continue } };
        println!("{:.1} x {:.1} x {:.1} mm, {} faces, {} triangles, {} bores, {} inner fillets, thinnest wall {:?}; looked in {:.2} s", size.x, size.y, size.z, l.faces.len(), l.mid.len(), l.bores.len(), l.nooks.len(), l.thin.map(|t| (t.t * 1e4).round() / 1e4), t.elapsed().as_secs_f64());
        let tell = |w: &str, l: &mut Look, f: &dyn Fn(&mut Look) -> Option<app_make::Verdict>| {
            if !on(w) { return; }
            let t = Instant::now();
            let Some(v) = f(l) else { return };
            println!("== {}: {} ({:.2} s)", v.way.name(), v.sum().english(), t.elapsed().as_secs_f64());
            for (a, b) in &v.facts { println!("     {}: {}", a.english(), b.english()); }
            for p in &v.points { println!("   {} {}{}{}", match p.grade { Grade::Bad => "✗", Grade::Warn => "!", Grade::Good => "✓" }, if p.about == app_make::About::Kind { format!("{} ({})", p.say.english(), p.why.english()) } else { p.say.english().to_owned() }, p.at.map_or(String::new(), |p| format!("  @ {:.1} {:.1} {:.1}", p.x, p.y, p.z)), p.fix.as_ref().map_or(String::new(), |f| { let s = format!("{f:?}"); format!("  -> {}", if s.len() > 90 { format!("{}…", s.chars().take(90).collect::<String>()) } else { s }) })); }
        };
        tell("--mill", &mut l, &|l| Some(mill(l, Stuff::Metal)));
        tell("--mould", &mut l, &|l| Some(mould(l, &RESINS[0], None)));
        tell("--sheet", &mut l, &|l| Some(sheet(b, l, None, None)));
        tell("--print", &mut l, &|l| print(l, &seen.mesh, &app_print::PRINTERS[1], &app_print::FILAMENTS[0], &app_print::Settings { hole: 0.2, ..app_print::Settings::default() }.on(&app_print::PRINTERS[1], &app_print::FILAMENTS[0]).sound(), &app_print::Watch::default()));
    }
}
