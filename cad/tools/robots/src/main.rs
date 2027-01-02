//! Holds the robots of `app-robot` against MuJoCo: `robots folder`, where the folder comes from its example `poses`.
//! `robots stand file.xml [0.5]` lets one stand for three seconds, or turns its first motor there.
//!
//! Of each robot MuJoCo reads the file it came from, if that is one of MuJoCo, and the file we made of it. Then every joint is put where we
//! had it, and every link has to be where we said.
#![allow(unsafe_code)]
use mujoco_rs::prelude::*;
use mujoco_rs::mujoco_c::_mjtObjBase as MjtObjBase;
use std::collections::HashMap;
use std::path::Path;

fn reals(s: &str) -> Vec<f64> { s.split_whitespace().filter_map(|v| v.parse().ok()).collect() }

/// A URDF without its shapes, which MuJoCo could not find or read, and with all links kept.
fn bare(file: &Path) -> Option<(std::path::PathBuf, bool)> {
    let mut t = String::from_utf8_lossy(&std::fs::read(file).ok()?).into_owned();
    // what is in comments is no shape
    for (a, b) in [("<!--", "-->"), ("<visual", "</visual>"), ("<collision", "</collision>")] { let mut o = String::new(); let mut r = &t[..]; while let Some(i) = r.find(a) { let Some(e) = r[i..].find(b) else { break }; o += &r[..i]; r = &r[i + e + b.len()..]; } o += r; t = o; }
    let i = t.rfind("</robot>")?;
    t.insert_str(i, "<mujoco><compiler fusestatic=\"false\" balanceinertia=\"true\" boundmass=\"1e-6\" boundinertia=\"1e-12\"/></mujoco>");
    let to = std::env::temp_dir().join("robots_bare.urdf");
    std::fs::write(&to, &t).ok()?;
    // some robots have links that turn as nothing can, and MuJoCo reads them only without their weights
    let light = MjModel::from_xml(&to).is_err();
    if light { let mut o = String::new(); let mut r = &t[..]; while let Some(i) = r.find("<inertial") { let Some(e) = r[i..].find("</inertial>") else { break }; o += &r[..i]; o += "<inertial><mass value=\"0.001\"/><inertia ixx=\"1e-6\" iyy=\"1e-6\" izz=\"1e-6\" ixy=\"0\" ixz=\"0\" iyz=\"0\"/></inertial>"; r = &r[i + e + 11..]; } o += r; std::fs::write(&to, o).ok()?; }
    Some((to, light))
}
fn held(file: &Path, poses: &str, own: bool) -> Result<(bool, String), String> {
    let m = MjModel::from_xml(file).map_err(|e| format!("{e}").replace('\n', " "))?;
    let mut d = m.make_data();
    let f = m.ffi();
    let id = |t, n: &str| m.name_to_id(t, n);
    // SAFETY: MuJoCo gives as many numbers as it says
    let (mass, about, adr, kind) = unsafe { (std::slice::from_raw_parts(f.body_mass, f.nbody as usize), std::slice::from_raw_parts(f.body_inertia, 3 * f.nbody as usize), std::slice::from_raw_parts(f.jnt_qposadr, f.njnt as usize), std::slice::from_raw_parts(f.jnt_type, f.njnt as usize)) };
    let joints = kind.iter().filter(|k| **k as i32 != 0).count();
    let (mut far, mut turned, mut heavy, mut inertia, mut lost, mut seen, mut ours, mut all) = (0f64, 0f64, 0f64, 0f64, 0, 0, std::collections::HashSet::new(), 0.0);
    let mut worst = String::new();
    let mut motor = 0f64;
    let mut at: HashMap<String, Option<usize>> = HashMap::new();
    for l in poses.lines() {
        let w: Vec<&str> = l.split('\t').collect();
        match w[..] {
            ["link", n, kg, i] => {
                let Some(b) = id(MjtObjBase::mjOBJ_BODY, n) else { continue };
                let kg: f64 = kg.parse().unwrap_or(0.0);
                all += kg;
                let e = (mass[b] - kg).abs();
                // a link without weight has a tenth of a gram there
                if e > heavy { heavy = e; }
                if e > 2e-4 { worst += &format!(" [{n}: {} kg, we {kg}]", mass[b]); }
                let mut i = reals(i);
                i.sort_by(f64::total_cmp);
                let mut o = about[3 * b..3 * b + 3].to_vec();
                o.sort_by(f64::total_cmp);
                if i.len() == 3 { for (a, b) in i.iter().zip(&o) { let e = (a - b).abs() / i[2].max(1e-9); if e > 1e-3 && e > inertia && own { worst += &format!(" [{n}: {o:?}, we {i:?}]"); } inertia = inertia.max(e); } }
            }
            ["motor", n, v] => {
                let Some(a) = id(MjtObjBase::mjOBJ_ACTUATOR, n) else { continue };
                // SAFETY: ten numbers for each motor, and six for its gear
                let (kind, by) = unsafe { (*f.actuator_biastype.add(a) as i32, *f.actuator_trntype.add(a) as i32) };
                let (p, b, gear) = unsafe { (-*f.actuator_biasprm.add(10 * a + 1), *f.actuator_biasprm.add(10 * a + 2), *f.actuator_gear.add(6 * a)) };
                let v = reals(v);
                // without a bias it only pushes, and a rope has gears of its own
                if kind == 0 { continue; }
                let e = (if p == 0.0 { 0.0 } else { (p / v[0] - 1.0).abs() }).max((-b - v[1]).abs() / v[1].max(1e-3)).max(if by == 0 { (gear - v[2]).abs() } else { 0.0 });
                if e > 1e-6 && e > motor { worst += &format!(" [{n}: {p} {} {gear}, we {v:?}]", -b); }
                motor = motor.max(e);
            }
            ["pose"] => {}
            ["q", n, v] => match id(MjtObjBase::mjOBJ_JOINT, n) {
                Some(j) => { ours.insert(j); let a = adr[j] as usize; for (k, v) in reals(v).into_iter().enumerate() { d.qpos_mut()[a + k] = v; } }
                None => lost += 1,
            },
            ["at", n, v] => {
                let b = *at.entry(n.into()).or_insert_with(|| if n == "world" { Some(0) } else { id(MjtObjBase::mjOBJ_BODY, n) });
                let Some(b) = b else { continue };
                if seen == 0 || ours.is_empty() { d.kinematics(); }
                seen += 1;
                let v = reals(v);
                let (p, q) = (d.xpos()[b], d.xquat()[b]);
                let e = ((p[0] - v[0]).powi(2) + (p[1] - v[1]).powi(2) + (p[2] - v[2]).powi(2)).sqrt();
                if e > 1e-5 && e > far { worst = format!(" [{n}]"); }
                far = far.max(e);
                turned = turned.max(1.0 - (0..4).map(|k| q[k] * v[3 + k]).sum::<f64>().abs());
            }
            _ => {}
        }
        // all joints are set as soon as the first link comes
        if l.starts_with("q\t") { ours.insert(usize::MAX); seen = 0; }
    }
    let moving = ours.iter().filter(|j| **j != usize::MAX).count();
    let ok = far < 1e-5 && turned < 1e-9 && heavy < 2e-4 && lost == 0 && moving == joints && (inertia < 2e-3 || !own) && motor < 1e-6;
    Ok((ok, format!("{joints} joints (we {moving}), {all:.4} kg, places off by {:.1e} mm, turns by {turned:.0e}, weight {heavy:.0e} kg, inertia {inertia:.0e}{}{worst}", far * 1000.0, if lost > 0 { format!(", {lost} joints not there") } else { String::new() })))
}

/// Lets a robot stand for three seconds with its motors told to stay, and says how far each joint then is from where it was drawn.
/// `push` tells the first motor to go there instead.
fn stand(file: &Path, push: Option<f64>) -> Result<String, String> {
    let m = MjModel::from_xml(file).map_err(|e| format!("{e}"))?;
    let mut d = m.make_data();
    let start = d.qpos().to_vec();
    if let Some(v) = push { d.ctrl_mut()[0] = v; }
    let mut most = 0i32;
    for _ in 0..(3.0 / m.opt().timestep) as usize { d.step(); most = most.max(d.ffi().ncon); if d.qpos().iter().any(|q| !q.is_finite()) { return Err("it flies apart".into()); } }
    let q: Vec<String> = d.qpos().iter().zip(&start).map(|(a, b)| format!("{:.5}", a - b)).collect();
    Ok(format!("{} motors, {most} touches, moved by {}", d.ctrl().len(), q.join(" ")))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let [w, file, rest @ ..] = &a[..] && w == "stand" { println!("{}", stand(Path::new(file), rest.first().and_then(|v| v.parse().ok())).unwrap_or_else(|e| format!("NO  {e}"))); return; }
    let dir = std::env::args().nth(1).expect("a folder");
    let mut dirs: Vec<_> = std::fs::read_dir(dir).expect("a folder").flatten().map(|d| d.path()).collect();
    dirs.sort();
    let (mut good, mut count) = (0, 0);
    for d in dirs {
        let (Ok(n), Ok(p)) = (std::fs::read_to_string(d.join("names")), std::fs::read_to_string(d.join("poses"))) else { continue };
        let n: Vec<&str> = n.lines().collect();
        let from = Path::new(n[0]);
        let bare = if from.extension().is_some_and(|e| e == "urdf") { bare(from) } else { None };
        for (f, own) in [(bare.as_ref().map(|b| b.0.as_path()).or(Some(from).filter(|f| f.extension().is_some_and(|e| e == "xml"))), true), (n.last().map(Path::new), false)] {
            let Some(f) = f else { continue };
            count += 1;
            let what = format!("{} {}", d.file_name().unwrap_or_default().to_string_lossy(), if own { "read " } else { "made " });
            let light = own && bare.as_ref().is_some_and(|b| b.1);
            let p = if light { p.lines().filter(|l| !l.starts_with("link")).map(|l| format!("{l}\n")).collect() } else { p.clone() };
            match held(f, &p, own) { Ok((ok, s)) => { good += usize::from(ok); println!("{} {what} {}: {s}", if ok { "ok " } else { "BAD" }, n[0].rsplit('/').next().unwrap_or("")); } Err(e) => println!("NO  {what} {}: {}", n[0].rsplit('/').next().unwrap_or(""), &e[..e.len().min(260)]) }
        }
    }
    println!("{good} of {count} are as MuJoCo has them");
}
