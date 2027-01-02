//! Where the files of a robot lie, and which files are written for one.
use ecad_say::{Said, say};
use crate::{Form, Robot, Shape};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The file that is meant by a name in a robot. ROS names the package it lies in, and nobody has told where that is: it is looked for in the
/// folders above. What is not found comes back as it most probably would be.
pub fn find(name: &str, base: &Path) -> PathBuf {
    let name = name.trim().replace('\\', "/");
    let name = name.replace("%20", " ");
    if let Some(p) = name.strip_prefix("file://") {
        let p = p.strip_prefix("localhost").unwrap_or(p);
        // file:///C:/robots
        let p = if p.as_bytes().get(2) == Some(&b':') { &p[1..] } else { p };
        return if Path::new(p).is_absolute() { p.into() } else { base.join(p) };
    }
    let ros = ["package://", "model://"].iter().find_map(|p| name.strip_prefix(p));
    let Some(rest) = ros.or_else(|| name.strip_prefix("$(find ").and_then(|r| r.split_once(')').map(|_| r))) else { return base.join(&name) };
    let rest = rest.replacen(')', "", 1);
    let inside = rest.split_once('/').map_or("", |r| r.1);
    let mut roots: Vec<PathBuf> = std::path::absolute(base).unwrap_or_else(|_| base.into()).ancestors().map(Path::to_path_buf).collect();
    for v in ["ROS_PACKAGE_PATH", "AMENT_PREFIX_PATH", "GZ_SIM_RESOURCE_PATH", "GAZEBO_MODEL_PATH"] { if let Some(p) = std::env::var_os(v) { roots.extend(std::env::split_paths(&p).flat_map(|p| [p.join("share"), p])); } }
    // the package may lie in one of these folders, or be one of them under another name
    let there = roots.iter().map(|r| r.join(&rest)).chain(roots.iter().map(|r| r.join(inside))).find(|p| p.is_file());
    there.unwrap_or_else(|| base.join(inside))
}

/// A robot as a folder: the paths in it, and what is in each file.
#[derive(Default)]
pub struct Pack { pub files: Vec<(String, Vec<u8>)>, /** The file that is opened. */ pub main: String, /** What is not in there, in sentences. */ pub notes: Vec<Said> }
impl Pack {
    pub fn save(&self, dir: &Path) -> Result<PathBuf, Said> {
        for (n, b) in &self.files { let p = dir.join(n); if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?; } std::fs::write(&p, b).map_err(|e| format!("{}: {e}", p.display()))?; }
        Ok(dir.join(&self.main))
    }
}
/// A name that every simulator takes: small letters, digits and `_`, a letter first.
pub fn plain(s: &str) -> String {
    let mut o = String::new();
    for c in s.trim().chars() { if c.is_ascii_alphanumeric() { o.push(c.to_ascii_lowercase()); } else if !o.is_empty() && !o.ends_with('_') { o.push('_'); } }
    let o = o.trim_end_matches('_').to_string();
    if o.starts_with(|c: char| c.is_ascii_alphabetic()) { o } else if o.is_empty() { "robot".into() } else { format!("robot_{o}") }
}
/// More triangles than this MuJoCo takes from no STL file.
const STL_MOST: usize = 200_000;

/// Everything a simulator needs, the meshes too. What it could not read of them becomes STL, piece by piece where one has several colours.
pub fn pack(r: &Robot, form: Form) -> Pack {
    let name = plain(&r.name);
    let mut r = Robot { name: name.clone(), ..r.clone() };
    let mut out = Pack::default();
    // what became of each file: names in the folder and colours
    let mut done: HashMap<(PathBuf, bool), Option<Vec<(PathBuf, Option<[f64; 4]>)>>> = HashMap::new();
    let mut flat: HashMap<PathBuf, bool> = HashMap::new();
    for i in 0..r.links.len() {
        for look in [true, false] {
            let list = std::mem::take(if look { &mut r.links[i].looks } else { &mut r.links[i].hits });
            let mut new = vec![];
            for p in list {
                let Shape::Mesh { file, scale } = &p.shape else { new.push(p); continue };
                // colours are only worth something where something is seen, and where it has none of its own
                let apart = look && p.color.is_none();
                let key = (file.clone(), apart);
                if !done.contains_key(&key) { let v = one(&r, form, file, apart, &mut out); done.insert(key.clone(), v); }
                let Some(v) = &done[&key] else { continue };
                if !look && form == Form::Mjcf {
                    let flat = *flat.entry(file.clone()).or_insert_with(|| crate::skin::load(&r, file).is_ok_and(|m| crate::skin::hull(&crate::skin::one(&m, [1.0; 3]).corners).is_none()));
                    if flat { out.notes.push(say!("{} is flat, and MuJoCo lets nothing flat touch anything. It is only seen.", file.file_name().unwrap_or_default().to_string_lossy())); r.links[i].looks.extend(v.iter().map(|(f, c)| crate::Piece { shape: Shape::Mesh { file: f.clone(), scale: *scale }, color: p.color.or(*c), grip: None, ..p.clone() })); continue; }
                }
                for (k, (f, c)) in v.iter().enumerate() {
                    let name = if v.len() > 1 && !p.name.is_empty() { format!("{}_{}", p.name, k + 1) } else { p.name.clone() };
                    new.push(crate::Piece { shape: Shape::Mesh { file: f.clone(), scale: *scale }, color: p.color.or(*c), name, ..p.clone() });
                }
            }
            if look { r.links[i].looks = new; } else { r.links[i].hits = new; }
        }
    }
    let rel = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let mut put = |n: String, t: String| out.files.push((n, t.into_bytes()));
    let (main, notes) = match form {
        Form::Urdf => {
            let (t, notes) = crate::urdf::write(&r, &|p| format!("package://{name}/{}", rel(p)));
            put(format!("urdf/{name}.urdf"), t);
            put("package.xml".into(), format!("<?xml version=\"1.0\"?>\n<package format=\"3\">\n  <name>{name}</name>\n  <version>1.0.0</version>\n  <description>The robot {name}</description>\n  <maintainer email=\"nobody@example.com\">Nobody yet</maintainer>\n  <license>Proprietary</license>\n  <buildtool_depend>ament_cmake</buildtool_depend>\n  <exec_depend>robot_state_publisher</exec_depend>\n  <exec_depend>joint_state_publisher_gui</exec_depend>\n  <exec_depend>rviz2</exec_depend>\n  <export>\n    <build_type>ament_cmake</build_type>\n  </export>\n</package>\n"));
            put("CMakeLists.txt".into(), format!("cmake_minimum_required(VERSION 3.8)\nproject({name})\nfind_package(ament_cmake REQUIRED)\ninstall(DIRECTORY urdf launch{} DESTINATION share/${{PROJECT_NAME}})\nament_package()\n", if done.is_empty() { "" } else { " meshes" }));
            put("launch/show.launch.xml".into(), format!("<launch>\n  <node pkg=\"robot_state_publisher\" exec=\"robot_state_publisher\">\n    <param name=\"robot_description\" value=\"$(command 'cat $(find-pkg-share {name})/urdf/{name}.urdf')\" type=\"str\"/>\n  </node>\n  <node pkg=\"joint_state_publisher_gui\" exec=\"joint_state_publisher_gui\"/>\n  <node pkg=\"rviz2\" exec=\"rviz2\"/>\n</launch>\n"));
            (format!("urdf/{name}.urdf"), notes)
        }
        Form::Sdf => {
            let (t, notes) = crate::sdf::write(&r, &rel);
            let version = t.split("version=\"").nth(2).and_then(|t| t.split('"').next()).unwrap_or("1.9").to_string();
            put("model.sdf".into(), t);
            put("model.config".into(), format!("<?xml version=\"1.0\"?>\n<model>\n  <name>{name}</name>\n  <version>1.0</version>\n  <sdf version=\"{version}\">model.sdf</sdf>\n  <description>The robot {name}</description>\n</model>\n"));
            ("model.sdf".into(), notes)
        }
        Form::Mjcf => {
            let (t, notes) = crate::mjcf::write(&r, &rel);
            put(format!("{name}.xml"), t);
            put("scene.xml".into(), format!("<mujoco model=\"{name} scene\">\n  <include file=\"{name}.xml\"/>\n  <statistic center=\"0 0 0.3\" extent=\"1\"/>\n  <visual>\n    <headlight diffuse=\"0.6 0.6 0.6\" ambient=\"0.3 0.3 0.3\" specular=\"0 0 0\"/>\n    <global azimuth=\"120\" elevation=\"-20\"/>\n  </visual>\n  <asset>\n    <texture type=\"skybox\" builtin=\"gradient\" rgb1=\"0.3 0.5 0.7\" rgb2=\"0 0 0\" width=\"512\" height=\"3072\"/>\n    <texture type=\"2d\" name=\"ground\" builtin=\"checker\" mark=\"edge\" rgb1=\"0.2 0.3 0.4\" rgb2=\"0.1 0.2 0.3\" markrgb=\"0.8 0.8 0.8\" width=\"300\" height=\"300\"/>\n    <material name=\"ground\" texture=\"ground\" texuniform=\"true\" texrepeat=\"5 5\" reflectance=\"0.2\"/>\n  </asset>\n  <worldbody>\n    <light pos=\"0 0 3\" dir=\"0 0 -1\" directional=\"true\"/>\n    <geom name=\"ground\" size=\"0 0 0.05\" type=\"plane\" material=\"ground\"/>\n  </worldbody>\n</mujoco>\n"));
            (format!("{name}.xml"), notes)
        }
    };
    out.main = main;
    out.notes.extend(notes);
    out
}
/// Whether every corner in an OBJ file is said in the same way, and is there. MuJoCo refuses others.
fn tidy(b: &[u8]) -> bool {
    let (mut n, mut how) = ([0i64; 3], None);
    for l in String::from_utf8_lossy(b).lines() {
        let mut w = l.split_whitespace();
        match w.next() {
            Some("v") => n[0] += 1, Some("vt") => n[1] += 1, Some("vn") => n[2] += 1,
            Some("f") => for c in w {
                let i: Vec<Option<i64>> = c.split('/').map(|i| i.parse().ok()).collect();
                let kind = [i.len() > 1 && i[1].is_some(), i.len() > 2 && i[2].is_some()];
                if *how.get_or_insert(kind) != kind || i.iter().zip(n).any(|(i, n)| i.is_some_and(|i| i == 0 || i > n || -i > n)) { return false; }
            },
            _ => {}
        }
    }
    true
}
/// Puts one file of triangles into the folder, as it is or as others.
fn one(r: &Robot, form: Form, file: &Path, apart: bool, out: &mut Pack) -> Option<Vec<(PathBuf, Option<[f64; 4]>)>> {
    let lost = |out: &mut Pack, e: Said| { out.notes.push(say!("{} is left out: {e}.", file.file_name().unwrap_or_default().to_string_lossy())); None };
    let b = match r.bytes(file) { Ok(b) => b, Err(e) => return lost(out, e) };
    let end = file.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let stem = plain(&file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let put = |out: &mut Pack, stem: &str, end: &str, b: Vec<u8>| -> PathBuf {
        let n = crate::free(stem, |n| out.files.iter().any(|f| f.0 == format!("meshes/{n}.{end}")));
        let n = format!("meshes/{n}.{end}");
        out.files.push((n.clone(), b));
        n.into()
    };
    let binary = b.len() >= 84 && b.len() == 84 + 50 * u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize;
    let few = (if form == Form::Mjcf { 2 } else { 0 }..=STL_MOST).contains(&(b.len().saturating_sub(84) / 50));
    let takes = match (form, end.as_str()) { (Form::Mjcf, "stl") => binary && few, (Form::Mjcf, "obj") => tidy(&b), (Form::Mjcf, "msh") => true, (Form::Mjcf, _) => false, (_, "stl" | "obj" | "dae") => true, _ => false };
    if takes {
        // files that it names itself: colours and pictures. They keep their names, as they are looked for beside it
        if form != Form::Mjcf {
            let t = String::from_utf8_lossy(&b);
            let near = file.parent().unwrap_or(Path::new(""));
            let mut more: Vec<String> = vec![];
            if end == "obj" {
                more.extend(t.lines().filter_map(|l| l.trim().strip_prefix("mtllib ")).map(|s| s.trim().to_string()));
                for m in more.clone() { if let Ok(m) = std::fs::read(near.join(&m)) { more.extend(String::from_utf8_lossy(&m).lines().filter(|l| l.trim_start().starts_with("map_")).filter_map(|l| l.split_whitespace().last().map(String::from))); } }
            } else if end == "dae" { more.extend(t.split("<init_from>").skip(1).filter_map(|s| s.split('<').next()).map(|s| s.trim().trim_start_matches("file://").to_string()).filter(|s| s.contains('.'))); }
            for m in more {
                // never outside of the folder
                let safe = Path::new(&m).components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir));
                let n = format!("meshes/{m}");
                if safe && !out.files.iter().any(|f| f.0 == n) && let Ok(b) = std::fs::read(near.join(&m)) { out.files.push((n, b)); }
            }
        }
        return Some(vec![(put(out, &stem, &end, b), None)]);
    }
    let m = match crate::skin::load(r, file) { Ok(m) => m, Err(e) => return lost(out, e) };
    // bodies of one colour are one file
    let mut parts: Vec<(Option<[u8; 3]>, app_mesh::Meshes)> = vec![];
    for b in m.bodies { let c = b.color.filter(|_| apart); match parts.iter_mut().find(|p| p.0 == c) { Some(p) => p.1.bodies.push(b), None => parts.push((c, app_mesh::Meshes { bodies: vec![b], unit: None })) } }
    let mut v = vec![];
    for (c, p) in parts {
        let whole = crate::skin::one(&p, [1.0; 3]);
        let color = c.map(|c| { let [r, g, b] = c.map(|v| f64::from(v) / 255.0); [r, g, b, 1.0] });
        for (i, t) in whole.triangles.chunks(STL_MOST).enumerate() {
            let n = if whole.triangles.len() > STL_MOST { format!("{stem}_{}", i + 1) } else { stem.clone() };
            let (mut corners, mut t) = (whole.corners.clone(), t.to_vec());
            // MuJoCo takes nothing with fewer than four corners: one triangle alone becomes two
            if form == Form::Mjcf && let [[a, b, c]] = t[..] { let n = corners.len() as u32; let (p, q) = (corners[a as usize], corners[c as usize]); corners.push((p + q) * 0.5); t = vec![[a, b, n], [n, b, c]]; }
            v.push((put(out, &n, "stl", crate::skin::stl(&app_mesh::Mesh { corners: corners, triangles: t }, 1.0)), color));
        }
    }
    Some(v)
}

/// The file to open, in the folder of the robot `name`.
pub fn main_of(f: Form, name: &str) -> String { match f { Form::Urdf => format!("urdf/{name}.urdf"), Form::Sdf => "model.sdf".into(), Form::Mjcf => format!("{name}.xml") } }
/// Writes a robot into a folder where the file `p` would be, both called alike, as the simulators find its files only in a folder with its own name.
/// One with the same robot from before is written again, and nothing else is ever touched. Gives the file to open.
pub fn beside(r: &Robot, form: Form, p: &Path) -> Result<(PathBuf, Pack), Said> {
    let dir = p.parent().unwrap_or(Path::new(""));
    let name = plain(&p.file_stem().unwrap_or_default().to_string_lossy());
    let takes = |n: &str| { let d = dir.join(n); !d.exists() || d.join(main_of(form, n)).is_file() || std::fs::read_dir(&d).is_ok_and(|mut l| l.next().is_none()) };
    let name = (1..).map(|i| if i == 1 { name.clone() } else { format!("{name}_{i}") }).find(|n| takes(n)).unwrap_or(name);
    let k = pack(&Robot { name: name.clone(), ..r.clone() }, form);
    let main = k.save(&dir.join(&name))?;
    Ok((main, k))
}
