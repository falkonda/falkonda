//! Files of triangles: STL, OBJ, 3MF and PLY. They come as real solids, whose holes and rounds are found again behind the triangles. As long as
//! the window is open, the card of the step can still change how large they are and whether their faces are round.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use app_doc::stepfile::Said as Told;
use crate::work::Sel;
use app_doc::Does;
use app_mesh::{Kind, Meshes, Opened, UNITS};
use std::path::PathBuf;
use std::sync::Arc;

/// One way to read a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way { pub unit: usize, pub round: bool, /** It stays as it is, only triangles. */ pub net: bool }
/// What a step was made from. It belongs to the data of the step, so it is right again after every undo.
pub struct Seen { data: Arc<String>, from: Arc<Meshes>, pub way: Way, pub is: Opened }
#[derive(Default)]
pub struct Held { seen: Vec<Seen>, /** The newest wish: whatever was asked for before it is not wanted any more. */ wish: u64, pub busy: Option<(u32, Way)> }

fn named(m: &Meshes, d: &Opened) -> Vec<Told> { d.solids.iter().map(|(b, count)| Told { name: m.bodies[*b].name.clone(), color: m.bodies[*b].color.map(app_doc::pic::Wear::Paint), faces: vec![], count: *count, stuff: None }).collect() }
/// With more triangles than this nobody wants a face for each of them, and finding out takes long.
const HEAVY: usize = 200_000;
fn made(m: &Meshes, w: Way) -> Result<Opened, Said> {
    let empty = || say!("there is no shape in it");
    if !w.net { return app_mesh::open(m, UNITS[w.unit].1, w.round).ok_or_else(empty); }
    let d = app_mesh::kept(m, UNITS[w.unit].1).ok_or_else(empty)?;
    Ok(Opened { text: app_doc::steps::MESH.to_string() + &d.text, ..d })
}
/// As a solid, unless that would lose something: then it stays a mesh.
fn first(m: &Meshes) -> Result<(Opened, Way), Said> {
    let way = Way { unit: m.guess(), round: true, net: false };
    if m.bodies.iter().map(|b| b.mesh.triangles.len()).sum::<usize>() <= HEAVY && let Ok(d) = made(m, way) && d.off.is_none() && !d.skin { return Ok((d, way)); }
    let way = Way { net: true, ..way };
    Ok((made(m, way)?, way))
}

impl App {
    /// A file of triangles becomes a step, as a STEP file does.
    pub fn bring_mesh(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let Some(kind) = p.extension().and_then(|e| Kind::of(&e.to_string_lossy())) else { return };
        let hold = self.long(say!("Reading {name}"));
        self.worker.later(move |_| {
            let r = std::fs::read(&p).map_err(|e| Said::from(e.to_string())).and_then(|b| app_mesh::read(kind, &b)).and_then(|m| { let (d, way) = first(&m)?; Ok((d, way, Arc::new(m))) });
            move |a: &mut App| {
                drop(hold);
                match r {
                    Ok((d, way, from)) => {
                        let data = Arc::new(d.text.clone());
                        a.meshes.keep(Seen { data: data.clone(), way, is: Opened { text: String::new(), ..d.clone() }, from: from.clone() });
                        // its card is where the unit can be put right, so it is open at once
                        if let Some((id, step)) = a.lay_file(&name, data, &named(&from, &d)) && a.here == Some(id) { a.pick(Sel::Step(step), false); }
                    }
                    Err(e) => a.tell(&say!("{name} cannot be opened: {e}"), None),
                }
            }
        });
    }
    /// Reads the file of a step in another way.
    pub fn mesh_way(&mut self, step: u32, way: Way) {
        let Some(from) = self.mesh_of(step).filter(|s| s.way != way).map(|s| s.from.clone()) else { self.meshes.wish += 1; self.meshes.busy = None; return };
        let Some(work) = self.here else { return };
        self.meshes.wish += 1;
        self.meshes.busy = Some((step, way));
        let wish = self.meshes.wish;
        let hold = self.long(say!("Making the solid again"));
        self.worker.later(move |_| {
            let r = made(&from, way);
            move |a: &mut App| {
                drop(hold);
                if a.meshes.wish != wish { return; }
                a.meshes.busy = None;
                let d = match r { Ok(d) => d, Err(e) => { a.tell(&say!("That does not work: {e}"), None); return } };
                if a.here != Some(work) { return; }
                let data = Arc::new(d.text.clone());
                let said = named(&from, &d);
                a.meshes.keep(Seen { data: data.clone(), way, is: Opened { text: String::new(), ..d }, from });
                a.edit(|p| { if let Some(Does::File(f)) = p.step_mut(step).map(|s| &mut s.does) { f.data = data; } p.name_solids(step, &said); Ok(()) }).ok();
                if let Some(w) = a.work_mut() { w.own_view = true; }
            }
        });
    }
    /// What a step of the open part was made from, if it was triangles and the window has been open since.
    pub fn mesh_of(&self, step: u32) -> Option<&Seen> { let Does::File(f) = &self.work()?.part.step(step)?.does else { return None }; self.meshes.seen.iter().find(|s| Arc::ptr_eq(&s.data, &f.data)) }
}
impl Held { fn keep(&mut self, s: Seen) { self.seen.push(s); if self.seen.len() > 24 { self.seen.remove(0); } } }

/// The rows on the card of the step.
pub fn rows(t: T, a: &App, step: u32, s: &Seen) -> Vec<El> {
    // what was just clicked shows at once, also while it is still worked out
    let now = a.meshes.busy.filter(|b| b.0 == step).map_or(s.way, |b| b.1);
    let n = |v: usize| wide(v as f64);
    let d = &s.is;
    let units = UNITS.iter().enumerate().map(|(i, (name, _))| (None, Said::known(*name), i == now.unit, act(move |a: &mut App| a.mesh_way(step, Way { unit: i, ..now })))).collect();
    let kinds = [(say!("Solid"), false), (say!("Mesh"), true)].into_iter().map(|(name, n)| (None, name, n == now.net, act(move |a: &mut App| a.mesh_way(step, Way { net: n, ..now })))).collect();
    let faces = [(say!("Round and flat"), true), (say!("Only flat"), false)].into_iter().map(|(name, r)| (None, name, r == now.round, act(move |a: &mut App| a.mesh_way(step, Way { round: r, ..now })))).collect();
    let z = s.from.size() * UNITS[now.unit].1;
    let long = |v: f64| fmt(v, if v < 10.0 { 2 } else { 1 });
    let mut l = vec![kv(t, say!("Size"), value(t, say!("{} × {} × {} mm", long(z.x), long(z.y), long(z.z)))), kv(t, say!("Triangles"), value(t, n(d.triangles)))];
    if !now.net { l.push(kv(t, say!("Faces"), value(t, if d.round > 0 { say!("{}, {} of them round", n(d.faces()), n(d.round)) } else { Said::measure(n(d.faces())) }))); }
    l.extend([line(say!("One unit in the file is"), body(), t.ink2).margin(9.0, 0.0, 4.0, 0.0), seg_words(t, "mesh unit", units), line(say!("It is opened as"), body(), t.ink2).margin(9.0, 0.0, 4.0, 0.0), seg_words(t, "mesh kind", kinds)]);
    if !now.net { l.extend([line(say!("Its faces become"), body(), t.ink2).margin(9.0, 0.0, 4.0, 0.0), seg_words(t, "mesh faces", faces)]); }
    let mut say = vec![];
    if s.from.unit.is_none() && z.x.max(z.y).max(z.z) < 10.0 { say.push(say!("This is very small. The file does not say its unit, and many are in inches.")); }
    if now.round && d.round > 0 { say.push(say!("Holes and fillets were found behind the triangles. They are exact again.")); }
    if d.gaps > 0 { say.push(say!("{n} gap was closed.|{n} gaps were closed.", n = d.gaps)); }
    if d.skin { say.push(say!("It has no inside, so it is a surface. **Thicken** makes a solid of it.")); }
    if d.thin > 0 && !d.skin { say.push(say!("{n} skin was left out, because it has no inside.|{n} skins were left out, because they have no inside.", n = d.thin)); }
    if let Some(o) = d.off { say.push(say!("There were very many triangles, so it was made simpler: by up to {} mm. As a mesh it stays exact.", fmt(o, if o < 0.1 { 3 } else { 2 }))); }
    if now.net { say.push(if d.triangles > HEAVY { say!("It stays as it is, as there are too many triangles for faces. Make it lighter first if you need a solid.") } else { say!("It stays as it is, triangle for triangle. Join, cut, split and move work on it, and so do the tools for meshes.") }); }
    if !say.is_empty() { l.push(marked(Said::join(say, " "), small(), t.ink3, t.ink2).wrap().margin(9.0, 0.0, 0.0, 0.0)); }
    if now.net && let Some(w) = a.work() { for x in w.shown.iter().filter(|x| x.solid.id.step == step) { if let Some(m) = crate::nets::mesh(x) { l.extend(crate::nets::rows(t, a, m).into_iter().skip(1)); } } }
    l
}
