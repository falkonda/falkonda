//! Slices models with ours and with PrusaSlicer, with the same settings, and reads both files back with the same reader:
//! `cargo run --release -p app-print --example against -- FOLDER [tree or auto] [name …]`. Models are STL, OBJ or OFF; `name@60` in `sizes.txt` of the
//! folder makes one 60 mm long. Needs `prusa-slicer` in the path. Files go to FOLDER/out.
use app_print::back::{Air, Read, air, read};
use app_print::{Corner, Prop, Settings, Shape, Watch, filament, gcode, laid, printer, slice, AS_DRAWN};
use std::path::Path;

fn load(f: &Path) -> Option<(Vec<[f32; 3]>, Vec<[u32; 3]>)> {
    let b = std::fs::read(f).ok()?;
    let (mut p, mut t): (Vec<[f32; 3]>, Vec<[u32; 3]>) = (vec![], vec![]);
    let fan = |t: &mut Vec<[u32; 3]>, l: &[u32]| for i in 1..l.len().saturating_sub(1) { t.push([l[0], l[i], l[i + 1]]); };
    match f.extension()?.to_str()?.to_lowercase().as_str() {
        "stl" => {
            let n = b.get(80..84).map_or(0, |n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize);
            if b.len() == 84 + 50 * n { for q in b[84..].as_chunks::<50>().0 { for c in q[12..48].as_chunks::<12>().0 { p.push([0, 4, 8].map(|i| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]))); } } }
            else { for l in String::from_utf8_lossy(&b).lines() { let mut w = l.split_whitespace(); if w.next() == Some("vertex") { let v: Vec<f32> = w.filter_map(|v| v.parse().ok()).collect(); if v.len() == 3 { p.push([v[0], v[1], v[2]]); } } } }
            t = (0..p.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        }
        "obj" => for l in String::from_utf8_lossy(&b).lines() {
            let mut w = l.split_whitespace();
            match w.next() { Some("v") => { let v: Vec<f32> = w.take(3).filter_map(|v| v.parse().ok()).collect(); p.push([v[0], v[1], v[2]]); } Some("f") => { let l: Vec<u32> = w.filter_map(|v| v.split('/').next()?.parse::<u32>().ok()).map(|v| v - 1).collect(); fan(&mut t, &l); } _ => {} }
        },
        "off" => {
            let s = String::from_utf8_lossy(&b);
            let mut w = s.lines().map(|l| l.split('#').next().unwrap_or("")).flat_map(str::split_whitespace).filter(|v| !v.ends_with("OFF"));
            let mut next = || w.next().and_then(|v| v.parse::<f64>().ok());
            let (n, m, _) = (next()? as usize, next()? as usize, next()?);
            for _ in 0..n { p.push([next()? as f32, next()? as f32, next()? as f32]); }
            for _ in 0..m { let k = next()? as usize; let l: Vec<u32> = (0..k).map(|_| next().map(|v| v as u32)).collect::<Option<_>>()?; fan(&mut t, &l); }
        }
        _ => return None,
    }
    Some((p, t))
}
fn stl(p: &[[f32; 3]], t: &[[u32; 3]]) -> Vec<u8> {
    let mut o = vec![0u8; 80];
    o.extend((t.len() as u32).to_le_bytes());
    for q in t { o.extend([0u8; 12]); for i in q { for v in p[*i as usize] { o.extend(v.to_le_bytes()); } } o.extend([0u8; 2]); }
    o
}
/// The same numbers for the other program, in its words.
fn ini(o: &Settings, tree: bool) -> String {
    let (s, mut l) = (&o.speed, String::new());
    let mut put = |k: &str, v: String| l += &format!("{k} = {v}\n");
    for (k, v) in [("layer_height", o.layer), ("first_layer_height", o.first), ("max_print_height", o.plate[2]), ("retract_length", o.pull), ("retract_speed", o.pull_speed), ("filament_density", o.rho), ("filament_max_volumetric_speed", o.flow), ("travel_speed", s.travel),
        ("perimeter_speed", s.inner), ("external_perimeter_speed", s.outer), ("infill_speed", s.infill), ("solid_infill_speed", s.solid), ("top_solid_infill_speed", s.solid), ("support_material_speed", s.support), ("bridge_speed", s.bridge), ("first_layer_speed", s.first), ("slowdown_below_layer_time", o.least), ("elefant_foot_compensation", o.foot)] { put(k, v.to_string()); }
    for k in ["extrusion_width", "first_layer_extrusion_width", "perimeter_extrusion_width", "external_perimeter_extrusion_width", "infill_extrusion_width", "solid_infill_extrusion_width", "top_infill_extrusion_width"] { put(k, o.width.to_string()); }
    for (k, v) in [("perimeters", o.walls), ("top_solid_layers", o.top), ("bottom_solid_layers", o.bottom)] { put(k, v.to_string()); }
    for k in ["default_acceleration", "perimeter_acceleration", "external_perimeter_acceleration", "infill_acceleration", "solid_infill_acceleration", "top_solid_infill_acceleration", "bridge_acceleration", "travel_acceleration"] { put(k, o.accel.to_string()); }
    put("fill_density", format!("{}%", o.infill * 100.0));
    for (k, v) in [("first_layer_acceleration", "1000"), ("fill_pattern", "gyroid"), ("top_fill_pattern", "rectilinear"), ("bottom_fill_pattern", "rectilinear"), ("top_solid_min_thickness", "0"), ("bottom_solid_min_thickness", "0"), ("solid_infill_below_area", "0"), ("skirts", "0"), ("brim_type", "no_brim"), ("support_material_auto", "1"), ("support_material_contact_distance", "0.2"), ("dont_support_bridges", "1"),
        ("gcode_flavor", "marlin2"), ("machine_limits_usage", "ignore"), ("use_relative_e_distances", "1"), ("nozzle_diameter", "0.4"), ("max_layer_height", "0.3"), ("filament_diameter", "1.75"), ("temperature", "245"), ("bed_temperature", "75"), ("min_print_speed", "8"), ("cooling", "1"), ("start_gcode", "G90"), ("end_gcode", ""), ("before_layer_gcode", ""), ("layer_gcode", "G92 E0"), ("small_perimeter_speed", "100%"), ("gap_fill_speed", "100"), ("support_material_interface_speed", "100%"), ("gcode_comments", "0"), ("gcode_resolution", "0.0125"), ("extrusion_multiplier", "1")] { put(k, v.into()); }
    put("support_material", u8::from(o.support).to_string());
    put("support_material_threshold", o.angle.to_string());
    put("support_material_style", if tree { "organic" } else { "grid" }.into());
    put("bed_shape", format!("0x0,{x}x0,{x}x{y},0x{y}", x = o.plate[0], y = o.plate[1]));
    l
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().map(Path::new) else { println!("Which folder?"); return };
    let tree = args.iter().any(|a| a == "tree");
    let only: Vec<&String> = args[1..].iter().filter(|a| *a != "tree" && *a != "auto").collect();
    let out = dir.join("out");
    let _ = std::fs::create_dir_all(&out);
    let (m, f) = (printer("mk4s"), filament("petg"));
    let o = Settings { support: true, prop: if tree { Prop::Trees } else if args.iter().any(|a| a == "auto") { Prop::Auto } else { Prop::Pillars }, ..Settings::default() }.on(m, f);
    let conf = out.join("same.ini");
    let _ = std::fs::write(&conf, ini(&o, tree));
    let sizes: Vec<(String, f64)> = std::fs::read_to_string(dir.join("sizes.txt")).unwrap_or_default().split_whitespace().filter_map(|l| { let (n, v) = l.split_once('@')?; Some((n.to_owned(), v.parse().ok()?)) }).collect();
    let mut all: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| ["stl", "obj", "off"].contains(&e.to_string_lossy().to_lowercase().as_str()))).collect();
    all.sort();
    println!("| Model | min | theirs | g | theirs | of it support | theirs | walls in the air, mm | theirs | bridged | theirs | support in the air, mm | theirs | ms |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut sum = [0.0f64; 12];
    for file in all {
        let n = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if !only.is_empty() && !only.contains(&&n) { continue; }
        let Some((mut p, t)) = load(&file) else { println!("| {n} | cannot be read |"); continue };
        if let Some((_, want)) = sizes.iter().find(|s| s.0 == n) { let long = (0..3).map(|k| { let v = p.iter().map(|q| q[k]); v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min) }).fold(0.0, f32::max); let s = *want as f32 / long; for q in &mut p { for v in q { *v *= s; } } }
        let shape = Shape { points: &p, tri: &t };
        let place = laid(shape, &AS_DRAWN, 0.0, &o);
        let began = std::time::Instant::now();
        let Some(mine) = slice(shape, Some(&place), &o, &Watch::default()) else { continue };
        if std::env::var("KINDS").is_ok() { let mut m: std::collections::BTreeMap<String, (usize, f64)> = Default::default(); for l in &mine.layers { for w in l.steps.windows(2) { let (a, b) = (w[0].run.end(), w[1].run.start()); let d = f64::from((a[0] - b[0]).hypot(a[1] - b[1])); let e = m.entry(format!("{:?} to {:?}", w[0].run.kind, w[1].run.kind)).or_default(); e.0 += 1; e.1 += d / 1e3; } } let c: Vec<usize> = mine.layers.iter().step_by(12).map(|l| l.steps.iter().filter(|s| s.run.kind == app_print::Kind::Support).count()).collect(); println!("  way support runs {c:?}"); for (k, v) in m { println!("  way {k}: {} times, {:.1} m", v.0, v.1); } }
        let ms = began.elapsed().as_secs_f64() * 1e3;
        let text = gcode(&mine, m, f, &n, "the comparison");
        let _ = std::fs::write(out.join(format!("{n}.ours.gcode")), &text);
        let (src, dst) = (out.join(format!("{n}.stl")), out.join(format!("{n}.theirs{}.gcode", if tree { ".tree" } else { "" })));
        if !dst.exists() {
            let _ = std::fs::write(&src, stl(&p, &t));
            let _ = std::process::Command::new("prusa-slicer").args(["--export-gcode", "--load"]).arg(&conf).arg("--center").arg(format!("{},{}", o.plate[0] / 2.0, o.plate[1] / 2.0)).arg("-o").arg(&dst).arg(&src).output();
        }
        let back = |s: &str| -> (Read, Air) { let r = read(s, o.accel, Corner::Jump(8.0), true); let a = air(&r); (r, a) };
        let a = back(&text);
        let g = |r: &Read, k: &str| r.by.iter().filter(|q| q.0.contains(k)).map(|q| q.1[1]).sum::<f64>() * o.rho / 1000.0;
        // without what is laid before the print begins
        let all = |r: &Read| (r.vol * o.rho / 1000.0 - g(r, "Custom"), (r.time - r.by.get("Custom").map_or(0.0, |c| c[2])) / 60.0);
        let row = |(r, v): &(Read, Air)| { let (g1, t) = all(r); [t, g1, g(r, "Support"), v.loose, v.bridged, v.prop] };
        // what they make does not change, so it is read only once
        let known = dst.with_extension("numbers");
        let old: Option<[f64; 6]> = std::fs::read_to_string(&known).ok().filter(|_| std::env::var("KINDS").is_err() && std::env::var("AIR").is_err()).and_then(|s| s.split_whitespace().map(|v| v.parse().ok()).collect::<Option<Vec<f64>>>()?.try_into().ok());
        let y = match old { Some(v) => v, None => {
            let Ok(theirs) = std::fs::read_to_string(&dst) else { println!("| {n} | they give nothing |"); continue };
            let b = back(&theirs);
            if std::env::var("KINDS").is_ok() { for (w, r) in [("ours", &a), ("theirs", &b)] { println!("  {w}: {:?}", r.1); for (k, v) in &r.0.by { println!("    {k}: {:.2} m, {:.2} g, {:.1} min", v[0] / 1e3, v[1] * o.rho / 1e3, v[2] / 60.0); } } }
            let v = row(&b);
            let _ = std::fs::write(&known, v.map(|v| v.to_string()).join(" "));
            v
        } };
        let x = row(&a);
        println!("| {n} | {:.0} | {:.0} | {:.2} | {:.2} | {:.2} | {:.2} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {ms:.0} |", x[0], y[0], x[1], y[1], x[2], y[2], x[3], y[3], x[4], y[4], x[5], y[5]);
        for (k, (a, b)) in x.iter().zip(y).enumerate() { sum[2 * k] += a; sum[2 * k + 1] += b; }
    }
    let t: Vec<String> = sum.iter().map(|v| format!("{v:.1}")).collect();
    println!("| all | {} | |", t.join(" | "));
}
