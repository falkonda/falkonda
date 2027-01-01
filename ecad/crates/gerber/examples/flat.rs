//! Writes each layer of sets of files twice, for the viewer of another program to compare: as it is, and as the
//! areas that were read from it. `flat OUT PATH...` makes `OUT/NUMBER/LAYER.a` and `.b`, and `OUT/NUMBER/what`

use ecad_geom::Pt;
use std::fmt::Write;
use std::fs;
use std::path::Path;

fn ring(out: &mut String, points: &[Pt]) {
    let Some(last) = points.last() else { return };
    _ = writeln!(out, "G36*\nX{}Y{}D02*", last.x, -last.y);
    points.iter().for_each(|p| _ = writeln!(out, "X{}Y{}D01*", p.x, -p.y));
    *out += "G37*\n";
}

fn main() {
    let mut words = std::env::args().skip(1);
    let out = words.next().expect("a folder");
    for (n, path) in words.enumerate() {
        let sets = match ecad_gerber::open::open(Path::new(&path)) {
            Ok(Some(s)) => s,
            other => {
                println!("{path}: {:?}", other.map(|_| "nothing").map_err(|e| e.to_string()));
                continue;
            }
        };
        let files = if Path::new(&path).is_dir() { None } else { ecad_gerber::pack::unpack("x", fs::read(&path).unwrap()).ok() };
        let own = Path::new(&out).join(n.to_string());
        fs::create_dir_all(&own).unwrap();
        let mut what = format!("{path}\n");
        for (k, sheet) in sets.iter().flat_map(|s| &s.sheets).enumerate() {
            let data = match &files {
                Some(f) => f.iter().find(|f| f.0 == sheet.file).map(|f| f.1.clone()),
                None => fs::read(Path::new(&path).join(&sheet.file)).ok(),
            };
            let Some(data) = data.filter(|_| !sheet.plot.objects.is_empty()) else { continue };
            let mut areas: Vec<_> = sheet.plot.picture().polygons;
            let size = |p: &ecad_poly::Polygon| ecad_geom::Rect::of(p.outline.iter().copied()).size();
            areas.sort_by_key(|p| std::cmp::Reverse(size(p).0 as i128 * size(p).1 as i128));
            let mut text = String::from("%FSLAX46Y46*%\n%MOMM*%\nG01*\n%ADD10C,0.1*%\nD10*\n");
            for p in &areas {
                text += "%LPD*%\n";
                ring(&mut text, &p.outline);
                if !p.holes.is_empty() {
                    text += "%LPC*%\n";
                    p.holes.iter().for_each(|h| ring(&mut text, h));
                }
            }
            text += "M02*\n";
            fs::write(own.join(format!("{k}.a")), data).unwrap();
            fs::write(own.join(format!("{k}.b")), text).unwrap();
            _ = writeln!(what, "{k} {}", sheet.file);
        }
        fs::write(own.join("what"), what).unwrap();
    }
}
