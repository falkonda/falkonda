//! Files of triangles: STL, OBJ, 3MF and PLY. They come as real solids, whose holes and rounds are found again behind the triangles. As long as
//! the window is open, the card of the step can still change how large they are and whether their faces are round.
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use app_doc::stepfile::Said;
use crate::work::Sel;
use app_doc::Does;
use app_mesh::{Kind, Meshes, Opened, UNITS};
use std::path::PathBuf;
use std::sync::Arc;

/// One way to read a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way { pub unit: usize, pub round: bool }
/// What a step was made from. It belongs to the data of the step, so it is right again after every undo.
pub struct Seen { data: Arc<String>, from: Arc<Meshes>, pub way: Way, pub is: Opened }
#[derive(Default)]
pub struct Held { seen: Vec<Seen>, /** The newest wish: whatever was asked for before it is not wanted any more. */ wish: u64, pub busy: Option<(u32, Way)> }

fn named(m: &Meshes, d: &Opened) -> Vec<Said> { d.solids.iter().map(|(b, count)| Said { name: m.bodies[*b].name.clone(), color: m.bodies[*b].color.map(app_doc::pic::Wear::Paint), faces: vec![], count: *count, stuff: None }).collect() }
fn made(m: &Meshes, w: Way) -> Result<Opened, String> { app_mesh::open(m, UNITS[w.unit].1, w.round).ok_or_else(|| "there is no shape in it".to_string()) }

impl App {
    /// A file of triangles becomes a step, as a STEP file does.
    pub fn bring_mesh(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let Some(kind) = p.extension().and_then(|e| Kind::of(&e.to_string_lossy())) else { return };
        let hold = self.long(format!("Making a solid of {name}"));
        self.worker.later(move |_| {
            let r = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| app_mesh::read(kind, &b)).and_then(|m| { let way = Way { unit: m.guess(), round: true }; Ok((made(&m, way)?, way, Arc::new(m))) });
            move |a: &mut App| {
                drop(hold);
                match r {
                    Ok((d, way, from)) => {
                        let data = Arc::new(d.text.clone());
                        a.meshes.keep(Seen { data: data.clone(), way, is: Opened { text: String::new(), ..d.clone() }, from: from.clone() });
                        // its card is where the unit can be put right, so it is open at once
                        if let Some((id, step)) = a.lay_file(&name, data, &named(&from, &d)) && a.here == Some(id) { a.pick(Sel::Step(step), false); }
                    }
                    Err(e) => a.tell(&format!("{name} cannot be opened: {e}"), None),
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
        let hold = self.long("Making the solid again".into());
        self.worker.later(move |_| {
            let r = made(&from, way);
            move |a: &mut App| {
                drop(hold);
                if a.meshes.wish != wish { return; }
                a.meshes.busy = None;
                let d = match r { Ok(d) => d, Err(e) => { a.tell(&format!("That does not work: {e}"), None); return } };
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
    let many = |v: usize, one: &str, more: &str| if v == 1 { format!("1 {one}") } else { format!("{} {more}", n(v)) };
    let d = &s.is;
    let units = UNITS.iter().enumerate().map(|(i, (name, _))| (None, (*name).to_string(), i == now.unit, act(move |a: &mut App| a.mesh_way(step, Way { unit: i, ..now })))).collect();
    let faces = [("Round and flat", true), ("Only flat", false)].into_iter().map(|(name, r)| (None, name.to_string(), r == now.round, act(move |a: &mut App| a.mesh_way(step, Way { round: r, ..now })))).collect();
    let z = s.from.size() * UNITS[now.unit].1;
    let long = |v: f64| fmt(v, if v < 10.0 { 2 } else { 1 });
    let mut l = vec![kv(t, "Size", value(t, format!("{} × {} × {} mm", long(z.x), long(z.y), long(z.z)))), kv(t, "Triangles", value(t, n(d.triangles))), kv(t, "Faces", value(t, if d.round > 0 { format!("{}, {} of them round", n(d.faces()), n(d.round)) } else { n(d.faces()) })),
        line("One unit in the file is", body(), t.ink2).margin(9.0, 0.0, 4.0, 0.0), seg_words(t, "mesh unit", units), line("Its faces become", body(), t.ink2).margin(9.0, 0.0, 4.0, 0.0), seg_words(t, "mesh faces", faces)];
    let mut say = vec![];
    if s.from.unit.is_none() && z.x.max(z.y).max(z.z) < 10.0 { say.push("This is very small. The file does not say its unit, and many are in inches.".to_string()); }
    if now.round && d.round > 0 { say.push("Holes and fillets were found behind the triangles. They are exact again.".to_string()); }
    if d.gaps > 0 { say.push(format!("{} closed.", many(d.gaps, "gap was", "gaps were"))); }
    if d.skin { say.push("It has no inside, so it is a surface. **Thicken** makes a solid of it.".to_string()); }
    if d.thin > 0 && !d.skin { say.push(format!("{} left out, because it has no inside.", many(d.thin, "skin was", "skins were")).replace("were left out, because it has", "were left out, because they have")); }
    if let Some(o) = d.off { say.push(format!("There were very many triangles, so it was made simpler: by up to {} mm.", fmt(o, if o < 0.1 { 3 } else { 2 }))); }
    if !say.is_empty() { l.push(marked(&say.join(" "), small(), t.ink3, t.ink2).wrap().margin(9.0, 0.0, 0.0, 0.0)); }
    l
}
