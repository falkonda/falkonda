//! Pictures and films from a PartScript, without a window: [`run`] works a script out and says which files it wants, and
//! [`Job::begin`] makes one of them. The language itself knows nothing of this: the words are those of a host.
use ecad_say::{say};
pub mod cables;
pub mod command;
pub mod joints;
pub mod said;
pub mod same;
pub mod save;
pub mod words;

use app_doc::pic::{Coat, Pic, Skin};
use app_doc::reel::{Eye, Reel, Scene};
use app_doc::Body as Name;
use app_picture::film::{self, Turning};
use app_picture::reel::{Facts, Plan, posed, tuned};
use app_picture::{Picture, Set, Settings, Stuff, Thing};
use kern_math::{Aabb3, Transform, Vec3};
use kern_occt::show::{Fine, Shown, Sits, show};
use kern_occt::{Body, Occt};
use kern_script::{Options, Report, Runner};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
/// The bodies of a script by their numbers.
pub use joints::Built;
pub use said::{Line, said};
pub use words::{Change, Job, Studio, is_word};

/// The letters of films, the same as in the window.
pub const LETTERS: (&[&[u8]], &[&str]) = (&[include_bytes!("../../app/assets/fonts/UbuntuSans.ttf")], &["Ubuntu Sans"]);

/// What came out of a script.
pub struct Ran { pub report: Report<Body>, pub jobs: Vec<Job>, /** Assemblies to keep, each with its file. */ pub saves: Vec<(String, app_doc::Project)>, /** Robots for simulators, each with the file it is asked for as. */ pub robots: Vec<(String, app_robot::Form, app_robot::Robot)>, /** It asked for distances. */ pub checked: bool }

/// Runs a script that may use the words for films and joints. The files are not made yet.
pub fn run(runner: &mut Runner<Occt>, src: &str, opt: &Options) -> Ran { run_beside(runner, src, opt, None) }
/// The same for a script that lies in a folder: pictures for labels are looked for there.
pub fn run_beside(runner: &mut Runner<Occt>, src: &str, opt: &Options, folder: Option<&std::path::Path>) -> Ran {
    use kern_script::Diag;
    let mut s = Studio::new().beside(folder);
    let mut report = runner.run_in(&mut s, src, opt);
    if report.ok() && s.left() { report.warnings.push(Diag::new(0, "no film shows the last scenes").fix("end with film([...],\"part.mp4\")")); }
    let (mut jobs, mut saves, mut robots) = (vec![], vec![], vec![]);
    if report.ok() {
        // what the joints say can only be tried on bodies that are there
        for j in &s.jobs { if let Err(e) = j.moves(&report.given) { report.errors.push(Diag::new(0, format!("{}: {e}", j.file))); } }
        for (c, l) in &s.checks {
            match c.run(l, &report.given) {
                Ok(t) => {
                    report.output.extend(t.lines().into_iter().map(|l| (0, l)));
                    if let Some(n) = c.gap.and_then(|g| t.near.first().filter(|n| n.mm < g).map(|n| (n, g))) { report.errors.push(Diag::new(0, format!("{} and {} come nearer than {} mm", n.0.a, n.0.b, n.1)).fix("give them more room, or let the joint go less far with min= and max=")); }
                }
                Err(e) => report.errors.push(Diag::new(0, e)),
            }
        }
        match cables::lay(&s.joints, &s.beside_cables, &report.given) {
            Ok(l) => for t in l { report.output.push((0, t.line.into())); for w in t.wrong { report.errors.push(Diag::new(0, w).fix(say!("move its ends, lead it with by=[[x,y,z]], or give the joint min= and max="))); } },
            Err(e) => report.errors.push(Diag::new(0, e)),
        }
        for q in &s.saves {
            let mut bad = |e: String| report.errors.push(Diag::new(0, format!("{}: {e}", q.file)));
            if let Some((form, free)) = q.robot { match save::robot(q, &report.given, free) { Ok(r) => robots.push((q.file.clone(), form, r)), Err(e) => bad(e) } continue; }
            match save::project(q, &report.given) { Ok(p) => saves.push((q.file.clone(), p)), Err(e) => bad(e) }
        }
        if report.ok() { jobs = s.jobs; } else { saves.clear(); robots.clear(); }
    }
    Ran { report, jobs, saves, robots, checked: !s.checks.is_empty() || !s.joints.cables.is_empty() }
}

/// What the joints of a film come to.
pub struct Moves { pub stand: Vec<Transform>, pub motion: Arc<app_picture::motion::Motion>, goes: Vec<app_doc::reel::Drive>, goes_for: f64, pic: Pic }

/// A picture or a film that is being made.
pub enum Making { Film(Turning), Picture(app_picture::Render, Pic) }

impl Job {
    /// Its bodies as the renderer takes them, and what is known about them.
    pub fn things(&self, given: &BTreeMap<u32, Arc<Vec<Body>>>) -> Result<(Vec<Thing>, Facts), String> {
        let (mut things, mut all, mut grams) = (vec![], Aabb3::EMPTY, Some(0.0));
        let mut made: Vec<&str> = vec![];
        for (i, g) in self.bodies.iter().enumerate() {
            let called = || g.name.as_deref().unwrap_or("a body").to_string();
            let name = Name { step: i as u32 + 1, piece: 0 };
            let coat = self.pic.bodies.get(&name).copied().unwrap_or_else(|| usual(g.name.as_deref()));
            for b in given.get(&g.id).ok_or_else(|| format!("{} was not built", called()))?.iter() {
                let e = |e: kern_script::kernel::KernelError| format!("{}: {}", called(), e.message);
                let size = b.bounds().map_err(e)?;
                all = all.union(size);
                // as fine as the window shows it
                let s = show(b, Fine { chord: (size.size().norm() / 4000.0).clamp(0.002, 0.2), turn: 0.1, small: 0.0 }).map_err(e)?;
                things.push(thing(&s, name, coat, self.bodies.len() > 1 && usual(g.name.as_deref()).skin == Skin::Steel).ok_or_else(|| format!("{} is empty", called()))?);
                let (what, density) = metal(coat.skin);
                if !made.contains(&what) { made.push(what); }
                grams = match (grams, density) { (Some(g), Some(d)) => Some(g + b.mass().map_err(e)?.volume * d / 1000.0), _ => None };
            }
        }
        if things.is_empty() { return Err("there is nothing in it".into()); }
        let s = all.size();
        // one word for one material; a list of them is no line for a film
        let made = match (&made[..], grams) { ([one], Some(g)) => format!("{one}, {}", weight(g)), ([one], None) => (*one).into(), (_, Some(g)) => weight(g), _ => String::new() };
        Ok((things, Facts { name: self.name.clone(), size: format!("{} × {} × {} mm", short(s.x), short(s.y), short(s.z)), made, bodies: self.bodies.len(), ..Facts::default() }))
    }
    /// How its joints move, and where every body stands before they do. Nothing: it has none.
    pub fn moves(&self, given: &BTreeMap<u32, Arc<Vec<Body>>>) -> Result<Option<Moves>, String> {
        if self.joints.is_empty() { return Ok(None); }
        let m = self.joints.build(&self.bodies, given)?;
        let named = |l: &[app_doc::reel::Drive]| -> Vec<app_doc::reel::Drive> { l.iter().map(|d| app_doc::reel::Drive { joint: m.joints[d.joint as usize].number(), ..*d }).collect() };
        let mut pic = self.pic.clone();
        for s in &mut pic.reel.scenes { s.drives = named(&s.drives); }
        let (goes, goes_for) = self.joints.shows();
        let who: Vec<(Name, app_doc::app_joint::CompId)> = m.comps.iter().enumerate().map(|(i, c)| (Name { step: i as u32 + 1, piece: 0 }, *c)).collect();
        let goes = named(&goes);
        // the scenes of a ready film are known once their facts are
        let scenes = app_picture::reel::scenes(&pic, &Facts { name: self.name.clone(), bodies: self.bodies.len(), goes: goes.clone(), goes_for, ..Facts::default() });
        let motion = app_picture::motion::Motion::new(&m.asm, &who, &scenes);
        if let Some((i, e)) = &motion.trouble { return Err(format!("scene {}: {}", i + 1, e.english())); }
        Ok(Some(Moves { stand: m.comps.iter().map(|c| m.asm.world(*c).transform()).collect(), motion: Arc::new(motion), goes, goes_for, pic }))
    }
    /// Its bodies where they stand at the beginning, and the plan of its film.
    fn plan(&self, given: &Built) -> Result<(Vec<Thing>, Facts, Pic, Arc<app_picture::motion::Motion>), String> {
        let (mut things, mut facts) = self.things(given)?;
        let Some(m) = self.moves(given)? else { return Ok((things, facts, self.pic.clone(), Arc::default())) };
        for t in &mut things { if let Some(n) = t.name { t.place = m.stand[n.step as usize - 1]; } }
        (facts.goes, facts.goes_for) = (m.goes, m.goes_for);
        Ok((things, facts, m.pic, m.motion))
    }
    /// How large it gets, and how many paths of light for each point.
    pub fn size(&self) -> ((u32, u32), u32) { if self.view.is_none() { film::size(&self.pic) } else { (self.pic.points(), self.pic.samples) } }
    /// Starts to make it, at most `most` pictures of a film with at most `samples` paths of light.
    pub fn begin(&self, given: &BTreeMap<u32, Arc<Vec<Body>>>, most: usize, samples: u32) -> Result<Making, String> {
        let (things, facts, own, motion) = self.plan(given)?;
        let (size, light) = self.size();
        let samples = light.min(samples.max(1));
        let Some(view) = self.view else {
            let plan = Plan::moving(&things, &own, &facts, size, motion);
            return Ok(Making::Film(Turning::start(film::Order { things, pic: own, plan, size, samples, most, letters: LETTERS }, || {})));
        };
        let (pic, scene) = still(&own, view);
        let f = Plan::new(&things, &scene, &facts, size).at(0.0);
        let pic = tuned(&pic, &f);
        let mut set = Set::default();
        let scene = set.update(&posed(&things, &f), &pic, f.stand).map_err(|e| e.to_string())?;
        let look = Settings { width: size.0, height: size.1, samples, noise: app_picture::noise(samples), clean: if pic.clean { 1.0 } else { 0.0 }, look: app_picture::studio::look(&pic), ..Settings::default() };
        Ok(Making::Picture(app_picture::render_with(scene, &look, || {}).map_err(|e| e.to_string())?, pic))
    }
}
/// A picture is a film that stands still.
fn still(pic: &Pic, view: Eye) -> (Pic, Pic) {
    let reel = Reel { scenes: vec![Scene { from: view, to: view, ..Scene::default() }], out: false, ..Reel::default() };
    (pic.clone(), Pic { reel, ..pic.clone() })
}

impl Making {
    /// How far it is, 0 to 1, and how long it still takes.
    pub fn far(&self) -> (f32, Option<std::time::Duration>) {
        match self { Making::Film(t) => { let f = t.far(); (f.share, f.left) } Making::Picture(r, _) => { let p = r.progress(); (p.samples as f32 / p.of.max(1) as f32, p.left) } }
    }
    /// The file, once it is ready.
    pub fn file(&self) -> Option<Result<Vec<u8>, String>> {
        match self {
            Making::Film(t) => t.file().map(|r| r.map_err(String::from)),
            Making::Picture(r, pic) => r.is_finished().then(|| r.picture().ok_or_else(|| r.progress().error.map_or("there is no picture".into(), |e| e.to_string())).and_then(|p| png(&p, pic))),
        }
    }
}

/// The picture as a file. Alpha is only in it when something can be seen through it.
pub fn png(p: &Picture, pic: &Pic) -> Result<Vec<u8>, String> {
    let mut px = app_picture::finished(p, pic);
    let clear = pic.see_through();
    if !clear { px = px.chunks_exact(4).flat_map(|q| [q[0], q[1], q[2]]).collect(); }
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, p.width() as u32, p.height() as u32);
    e.set_color(if clear { png::ColorType::Rgba } else { png::ColorType::Rgb });
    e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    e.write_header().and_then(|mut w| w.write_image_data(&px)).map_err(|e| e.to_string())?;
    Ok(out)
}

/// What a body is made of as long as the script says nothing: what holds things together is steel, all else blasted aluminium.
fn usual(name: Option<&str>) -> Coat {
    let n = name.unwrap_or_default().to_lowercase();
    if ["screw", "bolt", "nut", "washer", "pin", "bearing", "spring", "shaft"].iter().any(|w| n.split('_').any(|p| p.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('s') == *w)) { Skin::Steel.into() } else { Skin::Blasted.into() }
}
/// The material in one word, and grams in a cubic centimetre where the surface tells it.
fn metal(s: Skin) -> (&'static str, Option<f64>) {
    match s { Skin::Steel | Skin::Oxide | Skin::Zinc => ("Steel", Some(7.85)), Skin::Iron => ("Cast iron", Some(7.2)), Skin::Bronze => ("Bronze", Some(8.8)), Skin::Titanium => ("Titanium", Some(4.5)), Skin::Glass | Skin::Frosted => ("Glass", Some(2.5)), Skin::Rubber => ("Rubber", None), Skin::Oak => ("Oak", None), Skin::Walnut => ("Walnut", None),
        // these lie on something else
        Skin::Carbon => ("Carbon fibre", Some(1.55)), Skin::Leather => ("Leather", None), Skin::Fabric => ("Fabric", None),
        Skin::Paint | Skin::Powder | Skin::Chrome | Skin::Gold => ("", None), Skin::Brass => ("Brass", Some(8.5)), Skin::Copper => ("Copper", Some(8.96)), s if s.plastic() => ("Plastic", None), _ => ("Aluminium", Some(2.7)) }
}
fn short(v: f64) -> String { let v = (v * 10.0).round() / 10.0; if v >= 100.0 { format!("{v:.0}") } else { format!("{v}") } }
fn weight(g: f64) -> String { if g < 10.0 { format!("{g:.1} g") } else if g < 1000.0 { format!("{g:.0} g") } else { format!("{:.2} kg", g / 1000.0) } }

fn thing(s: &Shown, name: Name, coat: Coat, own: bool) -> Option<Thing> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let v: Vec<[f32; 7]> = (0..s.at.len()).map(|i| { let (p, n) = (s.at[i], s.out[i]); [p.x as f32, p.y as f32, p.z as f32, n.x as f32, n.y as f32, n.z as f32, f32::from_bits(s.face[i])] }).collect();
    let bare = (0..s.faces.len()).filter(|i| s.faces[*i].hollow && bore(s, *i)).map(|i| i as u32).collect();
    Some(Thing { id: NEXT.fetch_add(1, Ordering::Relaxed), shape: app_picture::shape(&v, &s.tri)?, place: Transform::IDENTITY, name: Some(name), stuff: Stuff::Coat(coat), own, skins: Arc::default(), faces: Arc::default(), bare: Arc::new(bare), rough: Arc::new(app_picture::apart::Rough::of(&v, &s.tri)), hide: false })
}
/// The wall of a round hole, all around: a workshop keeps it out of the bath.
fn bore(s: &Shown, i: usize) -> bool {
    let Sits::Cylinder { o, axis, r } = s.faces[i].sits else { return false };
    let same: Vec<bool> = s.faces.iter().map(|f| matches!(f.sits, Sits::Cylinder { o: p, axis: a, r: q } if f.hollow && (r - q).abs() < 1e-4 && a.cross(axis).norm() < 1e-6 && (p - o).cross(axis).norm() < 1e-4)).collect();
    let Some(e) = axis.any_perp() else { return false };
    let side: Vec3 = axis.cross(e);
    let mut all: Vec<f64> = s.at.iter().zip(&s.face).filter(|(_, f)| same[**f as usize]).map(|(p, _)| { let d = *p - o; d.dot(side).atan2(d.dot(e)) }).collect();
    all.sort_by(f64::total_cmp);
    let (Some(a), Some(b)) = (all.first(), all.last()) else { return false };
    all.windows(2).map(|w| w[1] - w[0]).fold(a + std::f64::consts::TAU - b, f64::max) < 0.8
}

impl Job {
    /// Moments of a film, each `size` large: to look at it before it is made. Nothing: moments spread over all scenes.
    pub fn moments(&self, given: &BTreeMap<u32, Arc<Vec<Body>>>, at: &[f64], size: (u32, u32), samples: u32, mut each: impl FnMut(f64, Vec<u8>)) -> Result<(), String> {
        let (things, facts, own, motion) = self.plan(given)?;
        let plan = Plan::moving(&things, &own, &facts, size, motion);
        let spread: Vec<f64> = (0..plan.scenes().len()).flat_map(|i| { let l = plan.scenes()[i].long(); [0.25, 0.75].map(|k| plan.begins(i) + l * k) }).collect();
        let pic = film::on_paper(&self.pic);
        let (mut set, bench) = (Set::default(), app_picture::Bench::default());
        let mut pen = app_picture::letters::Pen::new(LETTERS.0, LETTERS.1);
        for t in if at.is_empty() { &spread } else { at } {
            let f = plan.at(*t);
            (set.turn, set.floor) = (f.turn, f.floor);
            let scene = set.update(&posed(&things, &f), &tuned(&pic, &f), f.stand).map_err(|e| e.to_string())?;
            let look = Settings { width: size.0, height: size.1, samples, noise: 0.0, clean: if pic.clean { 1.0 } else { 0.0 }, look: app_picture::studio::look(&pic), ..Settings::default() };
            let p = bench.render(scene, &look, || {}).map_err(|e| e.to_string())?.wait().map_err(|e| e.to_string())?;
            let mut px = app_picture::finished(&p, &pic);
            film::over(&mut px, (size.0 as usize, size.1 as usize), &f, &[], &mut pen, &pic);
            each(*t, px);
        }
        Ok(())
    }
}
/// Pictures of one size beside each other, `across` in a row.
pub fn sheet(all: &[Vec<u8>], (w, h): (u32, u32), across: usize) -> Result<Vec<u8>, String> {
    let (w, h) = (w as usize, h as usize);
    let across = across.clamp(1, all.len().max(1));
    let (tw, th) = (w * across, h * all.len().div_ceil(across));
    let mut px = vec![255u8; tw * th * 4];
    for (i, p) in all.iter().enumerate() { for y in 0..h { px[((i / across * h + y) * tw + i % across * w) * 4..][..w * 4].copy_from_slice(&p[y * w * 4..][..w * 4]); } }
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, tw as u32, th as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header().and_then(|mut q| q.write_image_data(&px)).map_err(|e| e.to_string())?;
    Ok(out)
}
