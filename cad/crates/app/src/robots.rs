//! Robots of the simulators: a URDF, SDF or MJCF file opens as an assembly with its joints, and an assembly goes out as one. What the files
//! say is the work of `app-robot`; here is what one sees of it, and the command that does the same without a window.
use crate::app::{App, Ask, Sheet};
use crate::asm::{Asm, Piece};
use crate::foreign::Came;
use crate::kit::*;
use crate::theme::*;
use app_doc::file::Project;
use app_doc::{Assembly, Wear};
use app_mesh::Mesh;
use app_robot::asm::{How, Skin, Touches, into, out};
use app_robot::pack::{beside, main_of};
use app_robot::{Form, Heavy, Robot};
use app_ui::el::{Side, To, col, row};
use ecad_say::{Said, say};
use kern_math::Vec3;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How the files end that can hold one. An XML file can be anything, so it is looked into.
pub const ENDS: [&str; 6] = ["urdf", "sdf", "world", "mjcf", "xml", "xacro"];
pub const FORMS: [(Form, &str, Said); 3] = [(Form::Urdf, "URDF", say!("For ROS, RViz, Isaac Sim and most others")), (Form::Sdf, "SDF", say!("For Gazebo and Drake")), (Form::Mjcf, "MJCF", say!("For MuJoCo, also with loops of joints"))];
const TOUCHES: [(Touches, &str, Said, Said); 5] = [
    (Touches::Simple, "simple", say!("Simple shapes"), say!("Boxes, cylinders and balls where they fit, else a skin. Fast and steady")),
    (Touches::Hull, "hull", say!("A skin around each"), say!("Tight, but every hollow is filled")),
    (Touches::Hulls, "hulls", say!("Several skins"), say!("Hollows stay hollow. Slower")),
    (Touches::Same, "same", say!("The true shape"), say!("Every triangle. Slow, and many simulators shake with it")),
    (Touches::Nothing, "none", say!("Nothing"), say!("Everything goes through everything")),
];
fn touch(t: Touches) -> Said { TOUCHES.iter().find(|q| q.0 == t).map_or(Said::default(), |q| q.2.clone()) }
pub fn form_of(word: &str) -> Option<Form> { match word { "urdf" => Some(Form::Urdf), "sdf" | "world" => Some(Form::Sdf), "xml" | "mjcf" => Some(Form::Mjcf), _ => None } }

// ---- in ----
fn told(r: &Robot) -> Said {
    let moves = r.joints.iter().filter(|j| j.free() > 0).count() + r.loops.len();
    let kg = r.mass();
    let (links, joints) = (say!("{n} link|{n} links", n = r.links.len()), say!("{n} joint that moves|{n} joints that move", n = moves));
    if kg > 0.0 { say!("{links}, {joints}, {}", grams(kg * 1000.0)) } else { say!("{links}, {joints}") }
}
/// A file as a project with one assembly.
fn open(p: &Path) -> Result<(Project, Came), Said> {
    let r = app_robot::read(p)?;
    let c = into(&r)?;
    let notes = r.notes.iter().cloned().chain(c.notes).collect();
    Ok((c.project, Came { name: name_of(p), notes, exact: true, short: say!("{}: {}", r.name, told(&r)), ..Came::default() }))
}
fn name_of(p: &Path) -> String { p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned()) }

// ---- out ----
/// What is chosen for the file, and what comes of it.
pub struct Choice { pub form: Form, pub how: How, asked: Option<(u32, u64, How)>, made: Option<Result<Arc<Robot>, Said>> }
impl Choice { pub fn new(form: &str) -> Self { Self { form: form_of(form).unwrap_or(Form::Urdf), how: How::default(), asked: None, made: None } } pub fn ready(&self) -> bool { matches!(self.made, Some(Ok(_))) } }

/// Everything a robot is made of, taken out of the window so that it can be made beside it.
struct Making { doc: Assembly, name: String, pieces: Vec<(Piece, Wear, String)>, weights: Vec<(u32, Heavy)>, how: How }
impl Making {
    fn of(a: &Asm, name: &str, how: How) -> Self {
        let names = a.placed().into_iter().map(|p| p.name);
        let pieces = a.pieces.iter().filter(|p| !p.is().hide && !a.doc.hidden(p.comp)).zip(names).map(|(p, n)| (p.clone(), a.seen_as(p), n)).collect();
        let weights = a.weights().0.into_iter().map(|(c, w)| (c.number(), Heavy { mass: w.grams / 1e3, middle: w.middle / 1e3, about: { let [xx, yy, zz, xy, yz, xz] = w.about.map(|v| v / 1e9); [xx, yy, zz, xy, xz, yz] } })).collect();
        Self { doc: a.kept(), name: name.into(), pieces, weights, how }
    }
    fn make(self) -> Result<Robot, Said> {
        // equal bodies in equal places of their components share a file
        let mut known: HashMap<(usize, usize, [u64; 12]), Arc<Mesh>> = HashMap::new();
        let mut painted = false;
        let skins: Vec<Skin> = self.pieces.iter().map(|(p, wear, name)| {
            let f = p.is();
            painted |= !f.faces.is_empty();
            let corner = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z].map(|v| p.local.point(v));
            let mut key = [0u64; 12];
            for (k, c) in key.chunks_mut(3).zip(corner) { k.copy_from_slice(&[c.x, c.y, c.z].map(f64::to_bits)); }
            let mesh = known.entry((Arc::as_ptr(&p.form) as usize, p.body, key)).or_insert_with(|| {
                let m = &f.shown.seen.mesh;
                let at: Vec<Vec3> = m.v.iter().map(|v| p.local.point(Vec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2])))).collect();
                let (corners, triangles) = crate::export::join(&at, &m.tri);
                Arc::new(Mesh { corners, triangles })
            }).clone();
            let [r, g, b] = wear.rgb().map(|c| f64::from(c) / 255.0);
            Skin { comp: p.comp.number(), name: name.clone(), color: [r, g, b, 1.0], mesh }
        }).collect();
        let mut r = out(&self.doc, &skins, &self.weights, &self.how)?;
        r.name = self.name;
        if painted { r.notes.push(say!("Each body goes out in one colour, without its painted faces.")); }
        Ok(r)
    }
}

/// What stands beside the ways to export: which simulator, and what comes of it.
pub fn side(a: &App, t: T, asm: &Asm, c: &Choice) -> El {
    let set = |f: fn(&mut Choice, usize), i: usize| act(move |a: &mut App| { if let Some(c) = a.robot_choice() { f(c, i); } a.prepare_robot(); });
    let mut l = col().kid(seg(t, "robot-form", true, FORMS.iter().enumerate().map(|(i, f)| (None, Said::known(f.1), f.0 == c.form, set(|c, i| c.form = FORMS[i].0, i))).collect()));
    l = l.kid(para(FORMS.iter().find(|f| f.0 == c.form).map_or(Said::default(), |f| f.2.clone()), size(14.0), t.ink2).margin(7.0, 0.0, 6.0, 0.0));
    let now = touch(c.how.touches);
    l = l.kid(label(t, say!("What touches"))).kid(select(t, "robot-touch", None, &now, 32.0, |a, k| {
        let is = a.robot_choice().map_or(Touches::Simple, |c| c.how.touches);
        let list = TOUCHES.iter().map(|q| { let to = q.0; let mut e = entry(None, &q.2, act(move |a: &mut App| { if let Some(c) = a.robot_choice() { c.how.touches = to; } a.prepare_robot(); })).on(is == to); e.hint = q.3.clone(); e }).collect();
        a.open_menu(To::Key(k), Side::BelowEnd, list);
    }));
    let (free, motors) = (c.how.free, c.how.motors);
    l = l.kid(switch(t, say!("Free to walk and fall"), free, act(move |a| { if let Some(c) = a.robot_choice() { c.how.free = !free; } a.prepare_robot(); })).min_h(38.0).tip(say!("Free to walk and fall"), "", say!("For what walks, drives or flies. Without it the part on the ground is bolted to the floor, like the foot of an arm")));
    l = l.kid(switch(t, say!("A motor in every joint"), motors, act(move |a| { if let Some(c) = a.robot_choice() { c.how.motors = !motors; } a.prepare_robot(); })).min_h(38.0).tip(say!("A motor in every joint"), "", say!("Strong enough to hold what hangs on it. Motors that the assembly already has go out as they are")));
    l = l.kid(row().h(1.0).fill(t.line2).margin(8.0, 0.0, 8.0, 0.0));
    match &c.made {
        None => l.kid(kv(t, say!("Links"), text_soft(t, say!("Working it out")))),
        Some(Err(e)) => l.kid(note(t, Mood::Bad, e, vec![])),
        Some(Ok(r)) => {
            let moves = r.joints.iter().filter(|j| j.free() > 0).count();
            l = l.kid(kv(t, say!("Links"), value(t, r.links.len().to_string()))).kid(kv(t, say!("Joints that move"), value(t, moves.to_string())));
            if !r.loops.is_empty() { l = l.kid(kv(t, say!("Closed loops"), value(t, r.loops.len().to_string()))); }
            l = l.kid(kv(t, say!("Motors"), value(t, r.motors.len().to_string()))).kid(kv(t, say!("Mass"), value(t, grams(r.mass() * 1000.0))));
            let open = asm.weights().1;
            if open > 0 { l = l.kid(note(t, Mood::Warn, say!("{n} body has no material, so no weight. A simulator needs its weight.|{n} bodies have no material, so no weight. A simulator needs their weight.", n = open), vec![])); }
            if moves == 0 && r.loops.is_empty() { l = l.kid(note(t, Mood::Warn, say!("Nothing can move yet. Join the parts first."), vec![])); }
            if !r.loops.is_empty() && c.form == Form::Urdf { l = l.kid(note(t, Mood::Warn, say!("URDF has no closed loops, they are left open. SDF and MJCF keep them."), vec![])); }
            let _ = a;
            l
        }
    }
}
fn text_soft(t: T, s: Said) -> El { line(s, body(), t.ink3) }

impl App {
    pub fn bring_robot(&mut self, p: PathBuf) {
        let name = name_of(&p);
        let hold = self.long(say!("Opening {name}"));
        self.worker.later(move |_| {
            let r = open(&p);
            move |a: &mut App| match (r, drop(hold)).0 {
                Err(e) => a.tell(&say!("{name} cannot be opened: {e}"), None),
                Ok((q, came)) => { a.take_project(q, None); a.file.touch(a.clock); a.tell_came(came); }
            }
        });
    }
    fn robot_choice(&mut self) -> Option<&mut Choice> { self.export.as_mut().map(|e| &mut e.robot) }
    /// Works out what the file would hold as soon as something else is chosen.
    pub fn prepare_robot(&mut self) {
        self.dirty = true;
        let (Some(w), Some(e)) = (self.work(), &self.export) else { return };
        let Some(a) = &w.asm else { return };
        let now = (w.id, w.no, e.robot.how);
        if e.robot.asked == Some(now) { return; }
        let making = Making::of(a, &w.part.name, e.robot.how);
        if let Some(c) = self.robot_choice() { (c.asked, c.made) = (Some(now), None); }
        self.worker.later(move |_| { let r = making.make().map(Arc::new); move |a: &mut App| if let Some(c) = a.robot_choice() && c.asked == Some(now) { c.made = Some(r); a.dirty = true; } });
    }
    pub fn write_robot(&mut self, p: PathBuf) {
        let Some(Ok(r)) = self.export.as_ref().and_then(|e| e.robot.made.clone()) else { return };
        let form = self.export.as_ref().map_or(Form::Urdf, |e| e.robot.form);
        (self.sheet, self.dirty) = (None, true);
        let hold = self.long(say!("Writing {}", name_of(&p)));
        self.worker.later(move |_| {
            let w = beside(&r, form, &p);
            move |a: &mut App| match (w, drop(hold)).0 {
                Err(e) => a.tell(&say!("The robot could not be written: {e}"), None),
                Ok((main, k)) => {
                    let mut notes = r.notes.clone();
                    for n in k.notes { if !notes.contains(&n) { notes.push(n); } }
                    let q = main.clone();
                    let show = act(move |a| a.show_file(&q));
                    let dir = main.ancestors().find(|d| d.join(main_of(form, &name_of(d))) == main).unwrap_or(&main);
                    let say = say!("The robot is in the folder {}", crate::files::short(dir));
                    // what did not come along has to be read, so it does not go away by itself
                    if notes.is_empty() || a.sheet.is_some() { a.tell(&say, Some((say!("Show it"), show))); }
                    else { a.say = None; a.sheet = Some(Sheet::Ask(Ask { title: say!("The robot is saved"), text: say!("{say}. {}", Said::join(notes, " ")), ways: vec![(say!("Show it"), Look::Plain, show), (say!("Good"), Look::Main, nothing())] })); }
                }
            }
        });
    }
    /// The page for exporting, already at the simulators.
    pub fn open_robot(&mut self) {
        if self.asm().is_none() { self.tell(say!("A robot is an assembly of parts with joints"), Some((say!("New assembly"), act(|a| a.new_assembly(None))))); return; }
        self.set.export = "robot".into();
        self.open_export();
    }
}

// ---- without a window ----
pub const HELP: &str = "Robots for simulators, there and back:
  cad-app robot arm.cad arm.urdf       an assembly for ROS and Isaac Sim, .sdf for Gazebo, .xml for MuJoCo
  cad-app robot arm.urdf arm.cad       a robot as an assembly with working joints
  cad-app robot arm.urdf arm.xml       from one simulator to another
  cad-app robot arm.urdf               only says what is in it

A robot is several files, so it goes into a folder with its name.
  --touch simple     what touches: simple, hull, hulls (hollows stay), same (every triangle) or none
  --free             nothing holds it: it walks, drives or falls
  --no-motors        joints without a motor of their own get none";
pub fn command(words: &[String]) -> Result<(), Said> {
    if words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    let (mut files, mut how) = (vec![], How::default());
    let mut it = words.iter();
    while let Some(w) = it.next() {
        match w.as_str() {
            "--touch" => { let q = it.next().ok_or("--touch wants a word after it")?; how.touches = TOUCHES.iter().find(|t| t.1 == q).ok_or(format!("--touch knows {}", TOUCHES.map(|t| t.1).join(", ")))?.0; }
            "--free" => how.free = true,
            "--no-motors" => how.motors = false,
            _ if w.starts_with("--") => return Err(format!("{w} is not known here.\n\n{HELP}").into()),
            _ => files.push(std::path::absolute(w).unwrap_or_else(|_| w.into())),
        }
    }
    let (from, to) = match &files[..] { [f] => (f, None), [f, t] => (f, Some(t)), _ => return Err(HELP.into()) };
    let end = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let r = if ENDS.contains(&&end(from)[..]) { app_robot::read(from).map_err(|e| say!("{} cannot be opened: {e}", from.display()))? } else { drawn(from, how)? };
    println!("{}", say!("{}: {}, {}", r.name, told(&r), say!("{n} motor|{n} motors", n = r.motors.len())).english());
    let mut notes = r.notes.clone();
    match to {
        None => for j in r.joints.iter().filter(|j| j.free() > 0) {
            let unit = |v: f64| if matches!(j.kind, app_robot::Kind::Slide) { format!("{} mm", fmt(v * 1e3, 1)) } else { format!("{}°", fmt(v.to_degrees(), 1)) };
            let far = match (j.lo, j.hi) { (Some(l), Some(h)) => format!(", {} to {}", unit(l), unit(h)), _ => String::new() };
            println!("  {}: {} on {}{far}", j.name, r.links[j.child].name, r.links[j.parent].name);
        },
        Some(p) if end(p) == crate::files::END => { let c = into(&r)?; notes.extend(c.notes); app_doc::file::replace(p, c.project.write().as_bytes()).map_err(|e| say!("{}: {e}", p.display()))?; println!("{}", p.display()); }
        Some(p) => {
            let form = form_of(&end(p)).ok_or(say!("The second file ends in .urdf, .sdf, .xml or .cad"))?;
            let (main, k) = beside(&r, form, p)?;
            for n in k.notes { if !notes.contains(&n) { notes.push(n); } }
            println!("{}", main.display());
        }
    }
    for n in notes { println!("Note: {}", n.english()); }
    Ok(())
}
/// The robot in a project, or in anything else that opens as an assembly.
fn drawn(file: &Path, how: How) -> Result<Robot, Said> {
    use crate::{front::Front, set, shot};
    let homes = set::Homes::find();
    let mut f = Front::new(set::Settings::find(&homes), homes, Box::new(shot::Pocket::default()))?;
    f.app.only_looks = true;
    f.app.open_path(file.to_path_buf());
    let mut s = shot::Script::new(f, app_draw::Size { w: 1600, h: 940 }, 1.0, app_draw::Power::Thrifty);
    s.rest()?;
    let app = &s.f.app;
    let Some(w) = app.work() else { return Err(app.say.as_ref().map_or(say!("It cannot be opened"), |s| s.text.clone())) };
    let Some(a) = &w.asm else { return Err(say!("{} has no assembly, and a robot is one", file.display())) };
    let open = a.weights().1;
    let mut r = Making::of(a, &w.part.name, how).make()?;
    if open > 0 { r.notes.push(say!("{n} body has no material, so no weight.|{n} bodies have no material, so no weight.", n = open)); }
    Ok(r)
}
