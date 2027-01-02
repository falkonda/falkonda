//! Two versions opened, built and compared: what the command and the page have in common. Nothing of the window is here.
use ecad_say::{Said, say};
use app_differ::{At, Change, Did, Kind, Shapes, Solid, compare, shapes, sums, way_words};
use app_doc::assembly::Of;
use app_doc::names::{Body, Face};
use app_doc::steps::{Does, File};
use app_doc::tables::material;
use app_doc::{Assembly, Part, Project, What};
use app_engine::Engine;
use app_engine::shown::Seen;
use kern_math::Transform;
use kern_script::kernel::Cancel;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// One of the two.
#[derive(Clone)]
pub struct Version { pub name: Said, pub project: Arc<Project>, /** Only a shape, from another program: nothing else can be compared. */ pub loose: bool }
impl Version {
    /// A project is called what its file is called, and its only part goes along. So another name of the file is no difference.
    pub fn like(mut self, to: &Project) -> Self { self.project = Arc::new(called(&self.project, &to.name)); self }
    pub fn of(name: impl Into<Said>, project: Project) -> Self { Self { name: name.into(), project: Arc::new(project), loose: false } }
    /// The assembly that shows most, or the first part.
    pub fn main(&self) -> Option<u32> {
        let held = |id: u32| self.project.items.iter().filter_map(|i| i.assembly()).any(|a| a.uses().contains(&id));
        self.project.items.iter().filter(|i| i.assembly().is_some_and(|a| !a.comps.is_empty()) && !held(i.id)).max_by_key(|i| i.assembly().map_or(0, |a| a.comps.len())).or(self.project.items.first()).map(|i| i.id)
    }
}
/// Anything this program can open as a version.
pub fn called(p: &Project, name: &str) -> Project {
    let mut q = p.clone();
    if let [i] = &mut q.items[..] && let What::Part(w) = &mut i.what && w.name == p.name { w.name = name.into(); }
    q.name = name.into();
    q
}
pub fn open(p: &Path) -> Result<Version, Said> {
    let name = p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let stem = p.file_stem().map_or_else(|| name.clone(), |s| s.to_string_lossy().into_owned());
    match end.as_str() {
        "step" | "stp" | "p21" => {
            let b = std::fs::read(p).map_err(|e| say!("{}: {e}", p.display().to_string()))?;
            let data = Arc::new(String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|c| *c as char).collect()));
            let mut q = Part::new(&stem);
            q.add(Does::File(File { name: name.clone(), data, seen: true }));
            let mut project = Project { name: stem, ..Project::default() };
            project.add(What::Part(q));
            Ok(Version { name: Said::name(name), project: Arc::new(project), loose: true })
        }
        e if crate::foreign::other(e).is_some() => Ok(Version::of(Said::name(name), crate::foreign::read_now(p)?)),
        _ => { let t = std::fs::read_to_string(p).map_err(|e| say!("{}: {e}", p.display().to_string()))?; Ok(Version::of(name, Project::read(&t).map_err(|e| say!("{}: {e}", p.display().to_string()))?)) }
    }
}
fn git(at: &Path, words: &[&str]) -> Result<Vec<u8>, Said> {
    let dir = at.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut c = Command::new("git");
    c.arg("-C").arg(dir).args(words);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let o = c.output().map_err(|e| say!("git cannot be started: {e}"))?;
    if o.status.success() { Ok(o.stdout) } else { Err(say!("git says: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("no"))) }
}
/// A commit that changed the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Commit { pub id: String, pub say: String, /** Seconds since 1970. */ pub when: u64 }
/// The newest commits of a file, if it is in a repository.
pub fn commits(p: &Path, most: usize) -> Vec<Commit> {
    let Some(n) = p.file_name().and_then(|n| n.to_str()) else { return vec![] };
    let Ok(o) = git(p, &["log", &format!("-{most}"), "--format=%h%x09%ct%x09%s", "--", n]) else { return vec![] };
    String::from_utf8_lossy(&o).lines().filter_map(|l| { let mut w = l.splitn(3, '\t'); Some(Commit { id: w.next()?.into(), when: w.next()?.parse().ok()?, say: w.next().unwrap_or("").into() }) }).collect()
}
/// The file as a commit, a tag or a branch has it.
pub fn of_git(p: &Path, commit: &str) -> Result<Version, Said> {
    if commit.starts_with('-') { return Err(say!("{commit} is no commit")); }
    let n = p.file_name().and_then(|n| n.to_str()).ok_or(say!("the file has no name"))?;
    let t = git(p, &["show", &format!("{commit}:./{n}")])?;
    Ok(Version::of(say!("commit {commit}"), Project::read(&String::from_utf8_lossy(&t)).map_err(|e| say!("{n} in {commit}: {e}"))?))
}

/// A body where it stands, with the names of its faces.
#[derive(Clone)]
pub struct Piece { pub solid: Solid, pub seen: Arc<Seen>, /** Where what is shown has to stand. */ pub place: Transform, pub faces: Arc<Vec<Face>>, /** Which component it belongs to, in an assembly. */ pub comp: Option<u32>, pub part: u32, pub body: Body }

/// A part or an assembly in both versions.
pub struct Look { pub item: u32, pub name: String, pub old: Vec<Piece>, pub new: Vec<Piece>, pub shapes: Option<Shapes>, /** Why there is no shape to compare. */ pub trouble: Option<Said> }
impl Look {
    /// Size, weight, volume: what it is called, before and after.
    pub fn sums(&self) -> Vec<(Said, Said, Said)> { self.shapes.as_ref().map_or(vec![], |s| sums(&s.before, &s.after)) }
    /// The bodies and faces that a change is about: of the older version, and of the newer one.
    pub fn about(&self, c: &Change, old: &Project, new: &Project) -> [Vec<(usize, usize)>; 2] {
        let all = |l: &[Piece], f: &dyn Fn(&Piece, &Face) -> bool| -> Vec<(usize, usize)> { l.iter().enumerate().flat_map(|(b, p)| (0..p.seen.faces.len()).filter(|i| p.faces.get(*i).is_some_and(|n| f(p, n))).map(move |i| (b, i)).collect::<Vec<_>>()).collect() };
        let both = |f: &dyn Fn(&Piece, &Face) -> bool, g: &dyn Fn(&Piece, &Face) -> bool| [all(&self.old, f), all(&self.new, g)];
        let comp = |ids: [BTreeSet<u32>; 2]| both(&|p, _| p.comp.is_some_and(|c| ids[0].contains(&c)), &|p, _| p.comp.is_some_and(|c| ids[1].contains(&c)));
        match &c.at {
            At::Spot(i) => self.shapes.as_ref().and_then(|s| s.spots.get(*i)).map_or([vec![], vec![]], |s| [s.old.clone(), s.new.clone()]),
            At::Step(id) => {
                // a sketch has no face of its own
                let of = |p: &Project, l: &[Piece]| -> BTreeSet<u32> { let own = l.iter().any(|q| q.faces.iter().any(|f| f.step == *id)); let mut s = BTreeSet::from([*id]); if !own && let Some(q) = part_of(p, c.item) { s.extend(q.users(*id)); } s };
                let (a, b) = (of(old, &self.old), of(new, &self.new));
                both(&|_, f| a.contains(&f.step), &|_, f| b.contains(&f.step))
            }
            At::Param(n) => {
                let uses = |p: &Project| -> BTreeSet<u32> { part_of(p, c.item).map_or(BTreeSet::new(), |p| p.users_of(n).into_iter().collect()) };
                // what is drawn with it shows in the steps that are made of the drawing
                let more = |p: &Project, s: BTreeSet<u32>| -> BTreeSet<u32> { let Some(q) = part_of(p, c.item) else { return s }; s.iter().flat_map(|i| q.users(*i)).chain(s.iter().copied()).collect() };
                let (a, b) = (more(old, uses(old)), more(new, uses(new)));
                both(&|_, f| a.contains(&f.step), &|_, f| b.contains(&f.step))
            }
            At::Body(b) => both(&|p, _| p.body == *b, &|p, _| p.body == *b),
            At::Face(f) => both(&|_, n| n == f, &|_, n| n == f),
            At::Comp(n) => comp([BTreeSet::from([*n]), BTreeSet::from([*n])]),
            At::Joint(n) => {
                let of = |p: &Project| p.item(c.item).and_then(|i| i.assembly()).and_then(|a| a.mech.joints().iter().find(|j| j.id.number() == *n)).map_or(BTreeSet::new(), |j| BTreeSet::from([j.a.on.number(), j.b.on.number()]));
                comp([of(old), of(new)])
            }
            At::Gears(n) => {
                let of = |p: &Project| p.item(c.item).and_then(|i| i.assembly()).and_then(|a| a.gears.get(n)).map_or(BTreeSet::new(), |g| g.comps.iter().copied().collect());
                comp([of(old), of(new)])
            }
            At::Duty(n) => {
                let of = |p: &Project| p.item(c.item).and_then(|i| i.assembly()).and_then(|a| a.duties.get(n)).map_or(BTreeSet::new(), |g| g.on.iter().copied().collect());
                comp([of(old), of(new)])
            }
            At::Many(n) => {
                let of = |p: &Project| p.item(c.item).and_then(|i| i.assembly()).and_then(|a| a.many(*n)).map_or(BTreeSet::new(), |m| m.of.iter().copied().chain(m.copies().map(|c| c.1.number())).collect());
                comp([of(old), of(new)])
            }
            At::Setup(n) => {
                // what is left out of it
                let of = |p: &Project| p.item(c.item).and_then(|i| i.assembly()).and_then(|a| a.setups.iter().find(|s| s.id == *n)).map_or(BTreeSet::new(), |s| s.out.iter().copied().collect());
                comp([of(old), of(new)])
            }
            At::Note(_) => {
                let of = |p: &Project| app_differ::note_on(p, c.item, &c.at).map_or(BTreeSet::new(), |n| BTreeSet::from([n]));
                comp([of(old), of(new)])
            }
            _ => [vec![], vec![]],
        }
    }
}

pub struct Found { pub old: Version, pub new: Version, pub changes: Vec<Change>, pub looks: Vec<Look> }
impl Found {
    pub fn look(&self, item: u32) -> Option<&Look> { self.looks.iter().find(|l| l.item == item) }
}

fn part_of(p: &Project, id: u32) -> Option<&Part> { match &p.item(id)?.what { What::Part(p) => Some(p), _ => None } }
/// Everything an assembly shows: its component, where the part stands, which part and which size, and which body of it alone.
fn stands(p: &Project, a: &Assembly, deep: usize) -> Vec<(u32, Transform, u32, Option<usize>, Option<Body>)> {
    let mut out = vec![];
    for c in a.mech.components() {
        if a.hidden(c.id) { continue; }
        let (own, at) = (a.comp(c.id), a.mech.world(c.id).transform());
        match own.of {
            Of::Part(i) => out.push((c.id.number(), at, i, own.row, own.only)),
            Of::Assembly(i) if deep < 24 => if let Some(b) = p.item(i).and_then(|i| i.assembly()) { out.extend(stands(p, b, deep + 1).into_iter().map(|(_, t, i, r, o)| (c.id.number(), t.then(&at), i, r, o))); },
            _ => {}
        }
    }
    out
}

type Made = BTreeMap<(u32, Option<usize>), Result<Arc<Vec<Piece>>, Said>>;
fn pieces(e: &Engine, p: &Part, id: u32, loose: bool, stop: &Cancel) -> Result<Arc<Vec<Piece>>, Said> {
    let (b, shown) = crate::worker::whole(e, p, stop).ok_or(say!("stopped"))?;
    let _ = b;
    Ok(Arc::new(shown.into_iter().filter(|s| !p.look(s.solid.id).hide).map(|s| {
        let m = material(p.material_of(s.solid.id));
        let look = p.look(s.solid.id);
        Piece { solid: Solid { name: look.name.clone(), body: s.solid.body.clone(), density: (!loose && m.density > 0.0).then_some(m.density) }, seen: s.seen.clone(), place: Transform::IDENTITY, faces: s.solid.faces.clone(), comp: None, part: id, body: s.solid.id }
    }).collect()))
}
/// The bodies of a part or an assembly.
fn built(e: &Engine, v: &Version, item: u32, only: Option<&BTreeSet<u32>>, made: &mut Made, stop: &Cancel) -> Result<Vec<Piece>, Said> {
    let p = &v.project;
    let mut one = |id: u32, row: Option<usize>| -> Result<Arc<Vec<Piece>>, Said> {
        made.entry((id, row)).or_insert_with(|| { let q = part_of(p, id).ok_or(say!("a part is missing"))?; let sized = row.and_then(|r| q.row_no(r)); pieces(e, sized.as_ref().unwrap_or(q), id, v.loose, stop) }).clone()
    };
    let Some(i) = p.item(item) else { return Ok(vec![]) };
    let Some(a) = i.assembly() else { return Ok(one(item, None)?.to_vec()) };
    let cx = kern_script::kernel::Ctx::new(0, stop.clone());
    let mut out = vec![];
    for (comp, at, id, row, body) in stands(p, a, 0) {
        for q in one(id, row)?.iter().filter(|q| body.is_none_or(|b| b == q.body)) {
            let mut q = q.clone();
            (q.comp, q.place) = (Some(comp), at);
            if at != Transform::IDENTITY && only.is_none_or(|o| o.contains(&comp)) {
                let mut same: Vec<(u32, u32)> = q.solid.body.face_tags.iter().chain(&q.solid.body.edge_tags).flatten().map(|f| (*f, *f)).collect();
                same.sort_unstable();
                same.dedup();
                q.solid.body = kern_script::Kernel::transform(&kern_occt::Occt, &cx, &q.solid.body, &at, &same).map_err(|e| e.message)?;
            }
            out.push(q);
        }
    }
    Ok(out)
}

/// Everything that differs. `items`: the part or assembly of each that are held against each other, where one is only a shape.
/// `heard` is told how far it is.
pub fn find(e: &Engine, old: &Version, new: &Version, items: Option<(u32, u32)>, stop: &Cancel, heard: &dyn Fn(usize, usize)) -> Result<Found, Said> {
    let (a, b) = (&old.project, &new.project);
    let (mut from, mut to): (Made, Made) = Default::default();
    let (mut looks, mut changes) = (vec![], vec![]);
    if old.loose || new.loose {
        let (x, y) = match items { Some(p) => p, None => (old.main().ok_or(say!("there is nothing in the first one"))?, new.main().ok_or(say!("there is nothing in the second one"))?) };
        heard(0, 3);
        let mut l = built(e, old, x, None, &mut from, stop)?;
        heard(1, 3);
        let mut m = built(e, new, y, None, &mut to, stop)?;
        heard(2, 3);
        if l.is_empty() || m.is_empty() { return Err(say!("There is nothing solid in {}", if l.is_empty() { &old.name } else { &new.name })); }
        // a shape alone says nothing of its material: it is weighed as the other one is
        let of = |l: &[Piece]| { let d = l[0].solid.density?; l.iter().all(|p| p.solid.density == Some(d)).then_some(d) };
        if old.loose { let d = of(&m); l.iter_mut().for_each(|p| p.solid.density = d); }
        if new.loose { let d = of(&l); m.iter_mut().for_each(|p| p.solid.density = d); }
        let (item, name) = if new.loose { (x, a.item(x)) } else { (y, b.item(y)) };
        let name = name.map_or_else(String::new, |i| i.name().to_string());
        let s = shapes(&solids(&l, None), &solids(&m, None)).map_err(|e| e.message)?;
        changes.extend(spots(&s, item, &name));
        looks.push(Look { item, name, old: l, new: m, shapes: Some(s), trouble: None });
        return Ok(Found { old: old.clone(), new: new.clone(), changes, looks });
    }
    let all = compare(a, b);
    // what may look different: what changed itself, and assemblies with a part in them that did
    let parts: BTreeSet<u32> = all.iter().filter(|c| c.item != 0).map(|c| c.item).collect();
    let mut want: Vec<u32> = parts.iter().copied().collect();
    for i in a.items.iter().chain(&b.items) { if let Some(q) = i.assembly() && !want.contains(&i.id) && stands(a, q, 0).iter().chain(&stands(b, q, 0)).any(|s| parts.contains(&s.2)) { want.push(i.id); } }
    let n = want.len();
    for (k, id) in want.into_iter().enumerate() {
        heard(k, n);
        let name = b.item(id).or(a.item(id)).map_or_else(String::new, |i| i.name().to_string());
        let asm = |p: &Project| p.item(id).and_then(|i| i.assembly()).map(|q| stands(p, q, 0));
        // of an assembly only what is not the same in both has to be held against each other
        let odd: Option<[BTreeSet<u32>; 2]> = match (asm(a), asm(b)) {
            (None, None) => None,
            (x, y) => {
                let (x, y) = (x.unwrap_or_default(), y.unwrap_or_default());
                let twin = |s: &(u32, Transform, u32, Option<usize>, Option<Body>), l: &[(u32, Transform, u32, Option<usize>, Option<Body>)]| l.contains(s) && part_of(a, s.2) == part_of(b, s.2);
                Some([x.iter().filter(|s| !twin(s, &y)).map(|s| s.0).collect(), y.iter().filter(|s| !twin(s, &x)).map(|s| s.0).collect()])
            }
        };
        let (l, m) = (built(e, old, id, odd.as_ref().map(|o| &o[0]), &mut from, stop), built(e, new, id, odd.as_ref().map(|o| &o[1]), &mut to, stop));
        if stop.is_cancelled() { return Err(say!("stopped")); }
        let mut trouble = l.as_ref().err().or(m.as_ref().err()).cloned();
        let (l, m) = (l.unwrap_or_default(), m.unwrap_or_default());
        let mut s = None;
        if trouble.is_none() {
            let (x, y) = (solids(&l, odd.as_ref().map(|o| &o[0])), solids(&m, odd.as_ref().map(|o| &o[1])));
            match shapes(&x, &y) {
                Ok(mut q) => {
                    // what stands elsewhere in an assembly is shown there, and is not laid over where it was
                    if odd.is_some() && q.moved.take().is_some() {
                        let every = |l: &[Solid]| -> Vec<(usize, usize)> { l.iter().enumerate().flat_map(|(b, s)| (0..s.body.faces().map_or(0, |f| f.len())).map(move |f| (b, f))).collect() };
                        q.spots = vec![app_differ::Spot { did: Did::Changed, name: say!("Place"), words: Said::default(), old: every(&x), new: every(&y), reach: kern_math::Aabb3::EMPTY }];
                    }
                    if odd.is_some() { whole(&mut q, &l, &m); back(&mut q, &l, &m, odd.as_ref()); }
                    // in an assembly the components say it
                    if odd.is_none() { changes.extend(spots(&q, id, &name)); }
                    s = Some(q);
                }
                Err(e) => trouble = Some(Said::known(e.message)),
            }
        }
        looks.push(Look { item: id, name, old: l, new: m, shapes: s, trouble });
    }
    heard(n, n);
    let mut l = all;
    l.extend(changes);
    let at = |c: &Change| (b.items.iter().position(|i| i.id == c.item).or_else(|| a.items.iter().position(|i| i.id == c.item).map(|i| i + 10_000)).unwrap_or(0), c.item != 0);
    l.sort_by_key(|c| (at(c).1, at(c).0, c.kind));
    Ok(Found { old: old.clone(), new: new.clone(), changes: l, looks })
}
fn solids(l: &[Piece], only: Option<&BTreeSet<u32>>) -> Vec<Solid> { l.iter().filter(|p| only.is_none_or(|o| p.comp.is_some_and(|c| o.contains(&c)))).map(|p| p.solid.clone()).collect() }
/// The numbers of a whole assembly, of which only a few bodies were compared.
fn whole(s: &mut Shapes, l: &[Piece], m: &[Piece]) {
    let of = |l: &[Piece]| {
        let (mut b, mut v, mut area, mut w) = (kern_math::Aabb3::EMPTY, 0.0, 0.0, Some(0.0));
        for p in l { if let Ok(q) = p.solid.body.mass() { (v, area) = (v + q.volume, area + q.area); w = w.zip(p.solid.density).map(|(w, d)| w + q.volume * d / 1000.0); } for c in &p.seen.mesh.v { b = b.include(p.place.point(kern_math::Vec3::new(f64::from(c[0]), f64::from(c[1]), f64::from(c[2])))); } }
        app_differ::Sums { size: if b.is_empty() { kern_math::Vec3::ZERO } else { b.size() }, volume: v, area, weight: w.filter(|_| !l.is_empty()), bodies: l.len() }
    };
    (s.before, s.after) = (of(l), of(m));
}
/// The numbers of the bodies as they stand in the whole list again.
fn back(s: &mut Shapes, l: &[Piece], m: &[Piece], odd: Option<&[BTreeSet<u32>; 2]>) {
    let Some(o) = odd else { return };
    let of = |l: &[Piece], o: &BTreeSet<u32>| -> Vec<usize> { l.iter().enumerate().filter(|(_, p)| p.comp.is_some_and(|c| o.contains(&c))).map(|p| p.0).collect() };
    let (x, y) = (of(l, &o[0]), of(m, &o[1]));
    for p in &mut s.spots { for f in &mut p.old { f.0 = x[f.0]; } for f in &mut p.new { f.0 = y[f.0]; } }
}
fn spots(s: &Shapes, item: u32, of: &str) -> Vec<Change> {
    let mut l: Vec<Change> = s.moved.iter().map(|t| Change { kind: Kind::Shape, did: Did::Changed, item, of: of.into(), at: At::Spot(usize::MAX), name: say!("Place"), words: say!("{}. Both are laid over each other here", way_words(t, kern_math::Vec3::ZERO).large()), only_looks: false }).collect();
    l.extend(s.spots.iter().enumerate().map(|(i, p)| Change { kind: Kind::Shape, did: p.did, item, of: of.into(), at: At::Spot(i), name: p.name.clone(), words: p.words.clone(), only_looks: false }));
    l
}
/// The folder of the earlier versions of a file, the newest first.
pub fn earlier(homes: &crate::set::Homes, p: &Path) -> Vec<(u64, PathBuf)> {
    let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(homes.versions(p)).into_iter().flatten().flatten().filter_map(|e| { let p = e.path(); Some((p.file_stem()?.to_str()?.parse().ok()?, p)) }).collect();
    v.sort_by_key(|o| std::cmp::Reverse(o.0));
    v
}
