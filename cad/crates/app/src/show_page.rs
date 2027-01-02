//! A page for the browser: one file for somebody who doesn't have this program. Only what is shown goes into it, and only under the names
//! one allows. What the page can do lies in `app-page`; here a design becomes what it holds.
use ecad_say::{code, plain, word};
use crate::asm::Asm;
use crate::cases::Looks;
use crate::work::Work;
use app_doc::Wear;
use app_doc::app_joint::CompId;
use app_doc::tables::material;
use app_page::pack::{Edge, Face, Form, Group, Kind, Look, Model, Note, On, Pose, Stand, folded, rows};
use kern_math::{Transform, Vec3};
use kern_occt::Body;
use kern_occt::show::{Fine, Sits, show};
use kern_script::kernel::EdgeKind;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What goes into a page, besides what is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish { /** Exact shapes, which can be measured. Otherwise they are rounded, and no sizes are in the file. */ pub exact: bool, /** Names and materials. */ pub names: bool, /** What was pinned to it. */ pub notes: bool }

/// What something looks like: a body of the design, or a circuit board as it is drawn.
enum Seen { Solid(Body), Drawn(Arc<Looks>) }
/// One thing where it stands.
struct Item { name: String, stuff: String, grams: f64, seen: Seen, place: Transform, /** Which body of the stage it is. */ body: usize, /** Which part, counted one by one. */ nth: usize, comp: Option<u32>, group: Option<u32>, look: Look, skins: Vec<(usize, Look)>, apart: Vec3 }
/// Everything of a design that a page needs, taken out of the window so that the page can be made beside it.
pub struct Load { /** Bodies that a drawn board stands for, and which part they are of. */ boxes: Vec<(usize, usize)>, /** How many parts there are. */ count: u32, wish: Wish, title: String, items: Vec<Item>, groups: Vec<Group>, joints: String, poses: Vec<Pose>, notes: Vec<(String, usize, Vec3, Vec3)>, yaw: f64, pitch: f64, size: f64 }

/// As the stage of the window shows it.
fn look(w: Option<Wear>, stuff: &str) -> Look {
    let under = crate::work::surface(stuff);
    // without a look of its own it has that of its material, which the stage shows a little differently from the same coat
    let s = w.map_or(under, |w| crate::wear::on_stage(w, under));
    Look { color: s.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8), metal: s.metal, rough: s.rough, clear: w.unwrap_or_else(|| material(stuff).look).clear() }
}
fn stuff(id: &str, w: Option<Wear>) -> String { if crate::picture::chosen(id) { material(id).finished(w) } else { String::new() } }

impl Load {
    /// `names` are those of the parts of the project, for what stands in an assembly inside of this one.
    pub fn new(w: &mut Work, wish: Wish, names: &HashMap<u32, String>) -> Self {
        let size = w.bounds().size().norm();
        let (yaw, pitch) = (w.scene.cam.yaw, w.scene.cam.pitch);
        let title = if wish.names { w.part.name.clone() } else { String::new() };
        let mut l = Self { boxes: vec![], count: 0, wish, title, items: vec![], groups: vec![], joints: String::new(), poses: vec![], notes: vec![], yaw, pitch, size };
        // where the notes are is asked while everything stands in its place
        let pinned: Vec<_> = if wish.notes { w.remarks().iter().filter_map(|r| { let f = w.remark_at(r)?; let back = w.scene.items[f.body].place.inverse(); Some((r.words.clone(), f.body, back.point(f.at), back.direction(f.out))) }).collect() } else { vec![] };
        // rounded, a board is the plain boxes it is made of
        let boards = if wish.exact { w.circuits_seen() } else { vec![] };
        if let Some(a) = &mut w.asm { a.plan_apart(); l.assembly(a, &boards, names); } else { l.part(w, &boards); }
        // one on a plug of a board is on the board that is drawn
        for (words, body, at, out) in pinned {
            let Some(k) = l.items.iter().position(|t| t.body == body).or_else(|| { let c = l.boxes.iter().find(|b| b.0 == body)?.1; l.items.iter().position(|t| matches!(t.seen, Seen::Drawn(_)) && t.nth == c) }) else { continue };
            l.notes.push((words, k, at, out));
        }
        if !wish.names { for (i, t) in l.items.iter_mut().enumerate() { t.name = plain!("Part {}", i + 1); t.stuff.clear(); t.grams = 0.0; } }
        l
    }
    fn part(&mut self, w: &Work, boards: &[(u32, u32, Arc<Looks>)]) {
        let (all, which): (Vec<_>, Vec<usize>) = w.shown.iter().enumerate().filter(|(_, s)| !w.part.look(s.solid.id).hide).map(|(i, s)| (s, i)).unzip();
        let ways = crate::asm::apart::loose(&all.iter().map(|s| s.seen.mesh.bounds).collect::<Vec<_>>());
        let mut board = 0.0;
        for ((s, apart), body) in all.iter().zip(ways).zip(which) {
            let (id, m) = (s.solid.id, w.part.material_of(s.solid.id));
            let grams = if s.solid.body.sheet || !material(m).known() { 0.0 } else { s.solid.body.mass().map_or(0.0, |q| material(m).grams(q.volume)) };
            let skins = crate::wear::faces_of(&w.part, &s.solid).into_iter().map(|(f, q)| (f as usize, look(Some(q), m))).collect();
            // the drawn board stands for the plate and everything on it
            let real = boards.iter().find(|b| b.0 == w.id && b.1 == id.step);
            if real.is_some() && id.piece > 0 { board += grams; self.boxes.push((body, 0)); continue; }
            let seen = real.map_or_else(|| Seen::Solid(s.solid.body.clone()), |b| Seen::Drawn(b.2.clone()));
            self.items.push(Item { name: if all.len() == 1 || real.is_some() { w.part.name.clone() } else { w.body_name(id).into() }, stuff: stuff(m, w.part.look(id).wear()), grams, seen, place: Transform::IDENTITY, body, nth: 0, comp: None, group: None, look: look(w.part.look(id).wear(), m), skins, apart });
        }
        if board > 0.0 && let Some(t) = self.items.iter_mut().find(|t| matches!(t.seen, Seen::Drawn(_))) { t.grams += board; }
        if self.wish.exact { for (l, place) in w.cased() { self.items.push(Item { name: code("Board").into(), stuff: String::new(), grams: 0.0, seen: Seen::Drawn(l), place, body: usize::MAX, nth: usize::MAX, comp: None, group: None, look: look(Some(Wear::Paint([26, 82, 56])), ""), skins: vec![], apart: Vec3::ZERO }); } }
    }
    fn assembly(&mut self, a: &Asm, boards: &[(u32, u32, Arc<Looks>)], names: &HashMap<u32, String>) {
        let doc = &a.doc;
        let seen = |c: CompId| !doc.hidden(c);
        // the groups that hold something one sees, whoever holds another first
        let mut of: HashMap<CompId, u32> = HashMap::new();
        fn group(of: &mut HashMap<CompId, u32>, groups: &mut Vec<Group>, m: &app_doc::app_joint::Assembly, c: CompId) -> Option<u32> {
            if let Some(g) = of.get(&c) { return Some(*g); }
            let q = m.component(c)?;
            let up = q.holder.and_then(|h| group(of, groups, m, h));
            groups.push(Group { name: q.name.clone(), up });
            of.insert(c, groups.len() as u32 - 1);
            Some(groups.len() as u32 - 1)
        }
        let number: HashMap<CompId, u32> = doc.mech.components().iter().enumerate().map(|(i, c)| (c.id, i as u32)).collect();
        // one part after the other, each with all its bodies, also where several stand in one component that is an assembly itself
        let mut nth: Vec<usize> = Vec::with_capacity(a.pieces.len());
        for (i, p) in a.pieces.iter().enumerate() { nth.push(if i == 0 { 0 } else { let q = &a.pieces[i - 1]; nth[i - 1] + usize::from(!(q.comp == p.comp && q.which == p.which && q.local == p.local && q.body < p.body)) }); }
        let all = || a.pieces.iter().enumerate().filter(|(_, p)| !p.is().hide && seen(p.comp));
        // the drawn board stands for the plate and everything on it
        let real = |p: &crate::asm::Piece| { let id = p.is().shown.solid.id; boards.iter().find(|b| b.0 == p.which.0 && b.1 == id.step).map(|b| (&b.2, id.piece)) };
        let drawn: HashSet<usize> = all().filter(|(_, p)| real(p).is_some_and(|r| r.1 == 0)).map(|(i, _)| nth[i]).collect();
        let mut more: HashMap<usize, f64> = HashMap::new();
        let mut bodies: HashMap<CompId, usize> = HashMap::new();
        for (i, p) in all() { *bodies.entry(p.comp).or_default() += usize::from(!(real(p).is_some_and(|b| b.1 > 0) && drawn.contains(&nth[i]))); }
        let mut own: HashMap<usize, usize> = HashMap::new();
        for (i, _) in all() { *own.entry(nth[i]).or_default() += 1; }
        self.count = (own.len() + a.cable_bodies().0.len()) as u32;
        let mut said: HashMap<(CompId, String), u32> = HashMap::new();
        for (i, p) in all() {
            let f = p.is();
            let board = real(p).filter(|_| drawn.contains(&nth[i]));
            if board.is_some_and(|b| b.1 > 0) { *more.entry(nth[i]).or_default() += f.grams; self.boxes.push((i, nth[i])); continue; }
            let holder = doc.mech.component(p.comp).and_then(|c| c.holder);
            // several bodies of a part lie together in the list
            let many = bodies[&p.comp] > 1;
            let group = if self.wish.names { if many { Some(p.comp) } else { holder }.and_then(|h| group(&mut of, &mut self.groups, &doc.mech, h)) } else { None };
            let name = if !p.looks.is_empty() && many {
                // in an assembly inside of this one: the name of the part, and a number if there are several
                let of = names.get(&p.which.0).cloned().unwrap_or_default();
                let n = if own[&nth[i]] == 1 || board.is_some() { of } else if f.name.is_empty() { plain!("{of}, body {}", p.body + 1) } else { format!("{of}, {}", f.name.english()) };
                let k = said.entry((p.comp, n.clone())).or_default();
                *k += 1;
                if *k > 1 { format!("{n} {k}") } else { n }
            } else if !many || board.is_some() { a.name(p.comp).into() } else if f.name.is_empty() { plain!("Body {}", p.body + 1) } else { f.name.english().to_string() };
            self.items.push(Item { name, stuff: stuff(&f.material, a.worn(p).0), grams: if f.open() || f.shown.solid.body.sheet { 0.0 } else { f.grams }, seen: board.map_or_else(|| Seen::Solid(f.shown.solid.body.clone()), |b| Seen::Drawn(b.0.clone())), place: p.local, body: i, nth: nth[i], comp: number.get(&p.comp).copied(), group, look: look(a.worn(p).0, &f.material), skins: f.faces.iter().map(|(k, w)| (*k as usize, look(Some(*w), &f.material))).collect(), apart: a.ways.get(i).copied().unwrap_or(Vec3::ZERO) });
        }
        for t in &mut self.items { if matches!(t.seen, Seen::Drawn(_)) { t.grams += more.get(&t.nth).copied().unwrap_or(0.0); } }
        // cables lie where they lie now
        for c in a.cable_bodies().0.iter() { self.items.push(Item { name: c.name.clone(), stuff: String::new(), grams: 0.0, seen: Seen::Solid(c.body.clone()), place: Transform::IDENTITY, body: usize::MAX, nth: usize::MAX, comp: None, group: None, look: look(Some(Wear::Paint(c.color)), ""), skins: vec![], apart: Vec3::ZERO }); }
        // the joints tell how everything moves, but not what somebody has hidden
        let mut m = doc.mech.clone();
        for c in doc.mech.components() { if !self.wish.names { m.rename(c.id, plain!("Part {}", c.id.number())).ok(); } else if !seen(c.id) { m.rename(c.id, code("Hidden").to_string()).ok(); } }
        for j in doc.mech.joints() { if !self.wish.names || !seen(j.a.on) || !seen(j.b.on) { m.edit(j.id, |j| j.name.clear()).ok(); } }
        for l in doc.mech.links() { m.name_link(l.id, "").ok(); }
        m.open(None).ok();
        self.joints = m.to_text();
        let joint: HashMap<u32, u32> = doc.mech.joints().iter().enumerate().map(|(i, j)| (j.id.number(), i as u32)).collect();
        self.poses = doc.poses.iter().enumerate().map(|(i, p)| Pose { name: if self.wish.names { p.name.clone() } else { plain!("Position {}", i + 1) }, secs: p.secs, at: p.at.iter().filter_map(|((j, k), v)| Some((*joint.get(j)?, *k, *v))).collect() }).collect();
    }
    /// So far a rounded shape is off at most, in mm.
    pub fn off(size: f64) -> f64 { let v = (size / 400.0).max(0.1); let step = 10f64.powf(v.log10().floor()); (v / step).ceil() * step }

    /// Works out the triangles. That takes a while, so it is done beside the window.
    pub fn model(self) -> Result<Model, String> {
        if self.items.is_empty() { return Err(word!("there is nothing in it that could be shown").into()); }
        let mut m = Model { title: self.title, exact: self.wish.exact, count: self.count, groups: self.groups, joints: self.joints, poses: self.poses, yaw: self.yaw, pitch: self.pitch, ..Model::default() };
        // copies of a shape are in the file once, also those that another program turned and moved before
        let mut kinds: Vec<(&Body, Option<Transform>, &[(usize, Look)])> = vec![];
        let mut sights: Vec<&Arc<Looks>> = vec![];
        let mut had: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut looks: Vec<Look> = vec![];
        let mut drawn: Vec<(usize, usize)> = vec![];
        let mut no = |l: Look| looks.iter().position(|q| *q == l).unwrap_or_else(|| { looks.push(l); looks.len() - 1 }) as u32;
        for t in &self.items {
            let own_body = match &t.seen {
                Seen::Solid(b) => b,
                Seen::Drawn(l) => { let k = sights.iter().position(|q| Arc::ptr_eq(q, l)).unwrap_or_else(|| { sights.push(l); sights.len() - 1 }); drawn.push((m.stands.len(), k)); m.stands.push(Stand { name: t.name.clone(), stuff: t.stuff.clone(), grams: t.grams, form: 0, look: no(t.look), group: t.group, comp: t.comp, place: rows(&t.place), apart: t.apart }); continue; }
            };
            let (body, at) = own_body.kin().map_or((own_body, Transform::IDENTITY), |(k, at)| (k, *at));
            let whole = at.then(&t.place);
            // what is mirrored or has another size is a shape of its own
            let firm = |t: &Transform| (t.scale() - 1.0).abs() < 1e-12 && !t.is_mirrored();
            let (body, whole, own) = if firm(&whole) { (body, whole, None) } else if firm(&t.place) { (own_body, t.place, None) } else { (own_body, Transform::IDENTITY, Some(t.place)) };
            let l = had.entry(body.shape.tshape_addr()).or_default();
            let found = l.iter().find_map(|k| { let q = &kinds[*k]; if q.1 != own || q.2 != &t.skins[..] { return None; } if q.0.id() == body.id() { return Some((*k, Transform::IDENTITY)); } kern_occt::show::apart(q.0, body).filter(|t| firm(t)).map(|t| (*k, t)) });
            let (form, whole) = if let Some((k, more)) = found { (k, more.then(&whole)) } else { kinds.push((body, own, &t.skins)); l.push(kinds.len() - 1); (kinds.len() - 1, whole) };
            m.stands.push(Stand { name: t.name.clone(), stuff: t.stuff.clone(), grams: t.grams, form: form as u32, look: no(t.look), group: t.group, comp: t.comp, place: rows(&whole), apart: t.apart });
        }
        let faces: Vec<Vec<(usize, u32)>> = kinds.iter().map(|k| k.2.iter().map(|(f, l)| (*f, no(*l))).collect()).collect();
        let (exact, off) = (self.wish.exact, Self::off(self.size));
        m.forms = kinds.par_iter().zip(&faces).map(|(k, f)| form(k.0, k.1, f, exact, off)).collect::<Result<_, _>>()?;
        // a place is counted in the shape, which may be a copy that lies elsewhere
        m.notes = self.notes.iter().filter_map(|(text, k, at, out)| { let s = &m.stands[*k]; let t = self.items[*k].place.then(&app_page::pack::placed(&s.place)?.inverse()); Some(Note { text: text.clone(), stand: *k as u32, at: t.point(*at), out: t.direction(*out) }) }).collect();
        // circuit boards come after the bodies, each colour of them with its own look
        for (s, k) in drawn { m.stands[s].form = (m.forms.len() + k) as u32; }
        let colors: Vec<Vec<u32>> = sights.iter().map(|l| l.iter().map(|(_, q)| no(Look { color: q.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8), metal: q.metal, rough: q.rough, clear: false })).collect()).collect();
        m.forms.extend(sights.par_iter().zip(&colors).map(|(l, c)| sight(l, c)).collect::<Vec<_>>());
        m.looks = looks;
        if m.forms.iter().all(|f| f.faces.iter().all(|f| f.tri.is_empty())) { return Err(word!("there is nothing in it that could be shown").into()); }
        Ok(m)
    }
}

impl crate::app::App {
    /// What the parts of the project are called, by number.
    pub fn names_of_parts(&self) -> HashMap<u32, String> { self.works.iter().map(|w| (w.id, w.part.name.clone())).collect() }
}

fn form(b: &Body, own: Option<Transform>, skins: &[(usize, u32)], exact: bool, off: f64) -> Result<Form, String> {
    let size = b.reach().size().norm();
    let (chord, turn) = if exact { ((size * 4e-4).clamp(0.005, 0.2), 0.25) } else { (off / 2.0, 0.6) };
    let s = show(b, Fine { chord, turn, small: 0.0 }).map_err(|e| e.message)?;
    let by = own.unwrap_or(Transform::IDENTITY);
    let (mirror, scale) = (by.is_mirrored(), by.scale());
    // a fine grid that every number of a computer can hold exactly
    let want = if exact { chord / 32.0 } else { chord };
    let grid = 2f64.powf(want.log2().floor());
    let on = |p: Vec3| { let p = by.point(p); [p.x, p.y, p.z].map(|v| (v / grid).round().clamp(-2e9, 2e9) as i32) };
    // corners that faces share are one place, so that they cannot be rounded to two
    let (places, to) = crate::export::same(&s.at);
    let places: Vec<[i32; 3]> = places.into_iter().map(on).collect();
    let info = if exact { b.faces().ok() } else { None };
    let mut faces: Vec<Face> = s.faces.iter().enumerate().map(|(i, f)| Face {
        on: if exact && own.is_none() { match f.sits { Sits::Plane { o, n } => On::Flat { o, n }, Sits::Cylinder { o, axis, r } => On::Cylinder { o, axis, r }, Sits::Cone { tip, axis, half } => On::Cone { tip, axis, half }, Sits::Sphere { o, r } => On::Ball { o, r }, Sits::Torus { o, axis, major, minor } => On::Ring { o, axis, major, minor }, _ => On::Free } } else { On::Free },
        hollow: f.hollow, area: info.and_then(|l| l.get(i)).map_or(0.0, |q| q.area * scale * scale), look: skins.iter().find(|q| q.0 == i).map(|q| q.1), at: vec![], out: vec![], tri: vec![],
    }).collect();
    let mut local = vec![u32::MAX; s.at.len()];
    for t in &s.tri {
        let Some(f) = faces.get_mut(s.face[t[0] as usize] as usize) else { continue };
        let p = t.map(|i| places[to[i as usize] as usize]);
        if p[0] == p[1] || p[1] == p[2] || p[2] == p[0] { continue; }
        let mut c = t.map(|i| { let l = &mut local[i as usize]; if *l == u32::MAX { *l = f.at.len() as u32; f.at.push(places[to[i as usize] as usize]); f.out.push(folded(by.direction(s.out[i as usize]))); } *l });
        if mirror { c.swap(1, 2); }
        f.tri.push(c);
    }
    let info = if exact { b.edges().ok() } else { None };
    let edges = s.edges.iter().enumerate().filter_map(|(i, e)| {
        let mut at: Vec<[i32; 3]> = e.pts.iter().map(|p| on(*p)).collect();
        at.dedup();
        if at.len() < 2 { return None; }
        let q = info.and_then(|l| l.get(i));
        let kind = match q.map(|q| &q.kind) { Some(EdgeKind::Line { .. }) => Kind::Line, Some(EdgeKind::Circle { center, axis, r }) if own.is_none() => Kind::Circle { o: *center, axis: *axis, r: *r }, _ => Kind::Free };
        Some(Edge { kind, len: q.map_or(0.0, |q| q.len * scale), sharp: e.sharp, at })
    }).collect();
    Ok(Form { grid, open: b.sheet, faces, edges })
}

/// A circuit board as it is drawn. It has no faces of its own, so what hangs together smoothly is one.
fn sight(l: &Looks, colors: &[u32]) -> Form {
    // finer than any copper is thick
    let grid = 1.0 / 512.0;
    let (mut faces, mut edges) = (vec![], vec![]);
    for ((m, _), look) in l.iter().zip(colors) {
        let mut had: HashMap<([i32; 3], [i16; 2]), u32> = HashMap::new();
        let mut corners = vec![];
        let to: Vec<u32> = m.v.iter().map(|c| { let q = ([c[0], c[1], c[2]].map(|v| (f64::from(v) / grid).round() as i32), folded(Vec3::new(c[3].into(), c[4].into(), c[5].into()))); *had.entry(q).or_insert_with(|| { corners.push(q); corners.len() as u32 - 1 }) }).collect();
        let mut up: Vec<u32> = (0..corners.len() as u32).collect();
        fn top(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { let n = up[up[i as usize] as usize]; up[i as usize] = n; i = n; } i }
        let tri: Vec<[u32; 3]> = m.tri.iter().map(|t| t.map(|i| to[i as usize])).filter(|t| { let p = t.map(|i| corners[i as usize].0); p[0] != p[1] && p[1] != p[2] && p[2] != p[0] }).collect();
        for t in &tri { let a = top(&mut up, t[0]); for i in [t[1], t[2]] { let b = top(&mut up, i); up[b as usize] = a; } }
        let (mut of, first) = (HashMap::new(), faces.len());
        let mut local = vec![u32::MAX; corners.len()];
        for t in &tri {
            let k = *of.entry(top(&mut up, t[0])).or_insert_with(|| { faces.push(Face { on: On::Free, hollow: false, area: 0.0, look: Some(*look), at: vec![], out: vec![], tri: vec![] }); faces.len() - 1 });
            let f = &mut faces[k];
            let c = t.map(|i| { let n = &mut local[i as usize]; if *n == u32::MAX { *n = f.at.len() as u32; f.at.push(corners[i as usize].0); f.out.push(corners[i as usize].1); } *n });
            f.tri.push(c);
        }
        for f in &mut faces[first..] {
            let p = |i: u32| { let q = f.at[i as usize]; Vec3::new(q[0].into(), q[1].into(), q[2].into()) * grid };
            let wide = f.tri.iter().map(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]))).collect::<Vec<_>>();
            if f.out.iter().all(|o| *o == f.out[0]) && let Some(n) = wide.iter().fold(Vec3::ZERO, |a, b| a + *b).normalized() { f.on = On::Flat { o: p(0), n }; f.area = wide.iter().map(|w| w.norm() / 2.0).sum(); }
        }
        edges.extend(m.edges.iter().filter_map(|e| { let mut at: Vec<[i32; 3]> = e.pts.iter().map(|p| [p.x, p.y, p.z].map(|v| (v / grid).round() as i32)).collect(); at.dedup(); (at.len() > 1).then(|| Edge { kind: if at.len() == 2 { Kind::Line } else { Kind::Free }, len: at.windows(2).map(|w| { let d = [0, 1, 2].map(|k| f64::from(w[1][k] - w[0][k]) * grid); (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() }).sum(), sharp: e.sharp, at }) }));
    }
    Form { grid, open: true, faces, edges }
}

const HELP: &str = code("Makes one file that shows a design in any browser, on a phone too, without network: turn, cut open, measure, pull apart, move.
What is hidden in the file stays out of it. The file is not changed here.

  page product.cad --html product.html

  --rounded          the shape is rounded, and nothing in the page can be measured
  --no-names         without the names and materials of the parts
  --no-notes         without the notes that are pinned to it
  --of NAME          which part or assembly, if there are several in the file. Without it, the largest assembly or the first part");

/// `page product.cad --html product.html`, for scripts and for computers without a screen.
pub fn command(words: &[String]) -> Result<(), String> {
    use crate::{front::Front, set, shot};
    if words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    let (mut file, mut which, mut out, mut wish) = (None, None, None, Wish { exact: true, names: true, notes: true });
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut want = |what: &str| it.next().filter(|n| !n.starts_with("--")).cloned().ok_or(plain!("{w} wants {what} after it"));
        match w.as_str() {
            "--html" => out = Some(std::path::PathBuf::from(want(code("a file"))?)),
            "--of" => which = Some(want(code("its name"))?),
            "--rounded" => wish.exact = false,
            "--no-notes" => wish.notes = false,
            "--no-names" => wish.names = false,
            _ if file.is_none() && !w.starts_with("--") => file = Some(std::path::absolute(w).unwrap_or_else(|_| w.into())),
            _ => return Err(plain!("{w} is not known here.\n\n{HELP}")),
        }
    }
    let (Some(file), Some(out)) = (file, out) else { return Err(HELP.into()) };
    let homes = set::Homes::find();
    let mut f = Front::new(set::Settings::find(&homes), homes, Box::new(shot::Pocket::default()))?;
    f.app.only_looks = true;
    f.app.open_path(file.clone());
    let mut s = shot::Script::new(f, app_draw::Size { w: 1600, h: 940 }, 1.0, app_draw::Power::Thrifty);
    s.rest()?;
    let app = &mut s.f.app;
    let all: Vec<(u32, usize, String)> = app.works.iter().filter(|w| !w.spare).map(|w| (w.id, w.asm.as_ref().map_or(0, |a| a.doc.mech.components().len()), w.part.name.clone())).collect();
    let most = all.iter().map(|w| w.1).max().unwrap_or(0);
    let id = match &which { Some(n) => all.iter().find(|w| w.2 == *n), None => all.iter().find(|w| w.1 == most) }.ok_or_else(|| which.as_ref().map_or_else(|| plain!("There is nothing in {}", file.display()), |n| plain!("There is no {n} in {}", file.display())))?.0;
    app.go(Some(id));
    s.rest()?;
    let names = s.f.app.names_of_parts();
    let w = s.f.app.work_mut().ok_or(code("It could not be opened"))?;
    let m = Load::new(w, wish, &names).model()?;
    let b = app_page::html::page(&m, Some(&app_page::poster::png(&m)));
    app_doc::file::replace(&out, b.as_bytes()).map_err(|e| plain!("{}: {}", out.display(), e.english()))?;
    println!("{} {}, {:.2} MB, in {}", m.parts(), if m.parts() == 1 { "part" } else { "parts" }, b.len() as f64 / 1e6, out.display());
    Ok(())
}
