//! Pictures and films from a PartScript, without a window: [`run`] works a script out and says which files it wants, and
//! [`Job::begin`] makes one of them. The language itself knows nothing of this: the words are those of a host.
pub mod command;
pub mod said;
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
pub use said::{Line, said};
pub use words::{Change, Job, Studio, is_word};

/// The letters of films, the same as in the window.
pub const LETTERS: (&[&[u8]], &[&str]) = (&[include_bytes!("../../app/assets/fonts/UbuntuSans.ttf")], &["Ubuntu Sans"]);

/// What came out of a script.
pub struct Ran { pub report: Report<Body>, pub jobs: Vec<Job> }

/// Runs a script that may use the words for films. The files are not made yet.
pub fn run(runner: &mut Runner<Occt>, src: &str, opt: &Options) -> Ran {
    let mut s = Studio::new();
    let mut report = runner.run_in(&mut s, src, opt);
    if report.ok() && s.left() { report.warnings.push(kern_script::Diag::new(0, "no film shows the last scenes").fix("end with film([...],\"part.mp4\")")); }
    let jobs = if report.ok() { s.jobs } else { vec![] };
    Ran { report, jobs }
}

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
                let s = show(b, Fine { chord: (size.size().norm() / 4000.0).clamp(0.002, 0.2), turn: 0.1 }).map_err(e)?;
                things.push(thing(&s, name, coat).ok_or_else(|| format!("{} is empty", called()))?);
                let (what, density) = metal(coat.skin);
                if !made.contains(&what) { made.push(what); }
                grams = match (grams, density) { (Some(g), Some(d)) => Some(g + b.mass().map_err(e)?.volume * d / 1000.0), _ => None };
            }
        }
        if things.is_empty() { return Err("there is nothing in it".into()); }
        let s = all.size();
        // one word for one material; a list of them is no line for a film
        let made = match (&made[..], grams) { ([one], Some(g)) => format!("{one}, {}", weight(g)), ([one], None) => (*one).into(), (_, Some(g)) => weight(g), _ => String::new() };
        Ok((things, Facts { name: self.name.clone(), size: format!("{} × {} × {} mm", short(s.x), short(s.y), short(s.z)), made, bodies: self.bodies.len() }))
    }
    /// How large it gets, and how many paths of light for each point.
    pub fn size(&self) -> ((u32, u32), u32) { if self.view.is_none() { film::size(&self.pic) } else { (self.pic.points(), self.pic.samples) } }
    /// Starts to make it, at most `most` pictures of a film with at most `samples` paths of light.
    pub fn begin(&self, given: &BTreeMap<u32, Arc<Vec<Body>>>, most: usize, samples: u32) -> Result<Making, String> {
        let (things, facts) = self.things(given)?;
        let (size, light) = self.size();
        let samples = light.min(samples.max(1));
        let Some(view) = self.view else {
            let plan = Plan::new(&things, &self.pic, &facts, size);
            return Ok(Making::Film(Turning::start(film::Order { things, pic: self.pic.clone(), plan, size, samples, most, letters: LETTERS }, || {})));
        };
        let (pic, scene) = still(&self.pic, view);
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
            Making::Film(t) => t.file(),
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
        Skin::Paint | Skin::Powder | Skin::Chrome | Skin::Gold => ("", None), Skin::Brass => ("Brass", Some(8.5)), Skin::Copper => ("Copper", Some(8.96)), s if s.plastic() => ("Plastic", None), _ => ("Aluminium", Some(2.7)) }
}
fn short(v: f64) -> String { let v = (v * 10.0).round() / 10.0; if v >= 100.0 { format!("{v:.0}") } else { format!("{v}") } }
fn weight(g: f64) -> String { if g < 10.0 { format!("{g:.1} g") } else if g < 1000.0 { format!("{g:.0} g") } else { format!("{:.2} kg", g / 1000.0) } }

fn thing(s: &Shown, name: Name, coat: Coat) -> Option<Thing> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let v: Vec<[f32; 7]> = (0..s.at.len()).map(|i| { let (p, n) = (s.at[i], s.out[i]); [p.x as f32, p.y as f32, p.z as f32, n.x as f32, n.y as f32, n.z as f32, f32::from_bits(s.face[i])] }).collect();
    let bare = (0..s.faces.len()).filter(|i| s.faces[*i].hollow && bore(s, *i)).map(|i| i as u32).collect();
    Some(Thing { id: NEXT.fetch_add(1, Ordering::Relaxed), shape: app_picture::shape(&v, &s.tri)?, place: Transform::IDENTITY, name: Some(name), stuff: Stuff::Coat(coat), faces: Arc::default(), bare: Arc::new(bare), rough: Arc::new(app_picture::apart::Rough::of(&v, &s.tri)), hide: false })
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
        let (things, facts) = self.things(given)?;
        let plan = Plan::new(&things, &self.pic, &facts, size);
        let spread: Vec<f64> = (0..plan.scenes().len()).flat_map(|i| { let l = plan.scenes()[i].long(); [0.25, 0.75].map(|k| plan.begins(i) + l * k) }).collect();
        let pic = film::on_paper(&self.pic);
        let (mut set, bench) = (Set::default(), app_picture::Bench::default());
        let mut pen = app_picture::letters::Pen::new(LETTERS.0, LETTERS.1);
        for t in if at.is_empty() { &spread } else { at } {
            let f = plan.at(*t);
            set.turn = f.turn;
            let scene = set.update(&posed(&things, &f), &tuned(&pic, &f), f.stand).map_err(|e| e.to_string())?;
            let look = Settings { width: size.0, height: size.1, samples, noise: 0.0, clean: if pic.clean { 1.0 } else { 0.0 }, look: app_picture::studio::look(&pic), ..Settings::default() };
            let p = bench.render(scene, &look, || {}).map_err(|e| e.to_string())?.wait().map_err(|e| e.to_string())?;
            let mut px = app_picture::finished(&p, &pic);
            film::over(&mut px, (size.0 as usize, size.1 as usize), &f, &[], &mut pen, pic.ground);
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
