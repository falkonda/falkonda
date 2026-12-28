//! The words that a script has for pictures and films, and what it has said with them so far.
//!
//! `look`, `light`, `ground` and `lens` hold for everything after them, `scene` begins a scene, `animate` and `hide` belong to
//! the scene before them. `film` and `picture` take what was said until then. Nothing is rendered here: a script is run to its
//! end first, so that a mistake in its last line does not come after an hour of work.
use app_doc::Body as Name;
use app_doc::pic::{Coat, Ground, Light, Pic, Size, Skin, Tint};
use app_doc::reel::{Cut, Eye, Move, Pace, Reel, Scene, Style};
use kern_script::world::{Call, Datum, Given, Refusal, Thing, Words, World};
use std::sync::LazyLock;

const SHARED: &str = "
look(what:body|list,surface:str,color:str=) +none
light(name:str,power:num=,turn:num=,up:num=,wide:num=,warm:num=) +none
ground(name:str) +none
lens(mm:num,deep:num=) +none
scene(long:num=,view:str|list=,to:str|list=,title:str=,say:str=,apart:num|list=,turn:num=,start:str=,blur:num|list=,even:bool=) +none
animate(what:body|list,x:num=,y:num=,z:num=,deg:num=,axis:list=,at:list=,start:num=,end:num=) +none
hide(*what:body|list) +none
";
static WORDS: LazyLock<Words> = LazyLock::new(|| Words::new(&[], Box::leak(format!("{SHARED}
film(what:body|list,file:str,style:str=,name:str=,size:str|list=,quality:str=) +none
picture(what:body|list,file:str,view:str|list=,size:str|list=,quality:str=) +none
").into_boxed_str())));
/// In the window the part is there already, and a button makes the file.
static HERE: LazyLock<Words> = LazyLock::new(|| Words::new(&[], Box::leak(format!("{SHARED}
film(what:body|list=,file:str=,style:str=,name:str=,size:str|list=,quality:str=) +none
picture(what:body|list=,file:str=,view:str|list=,size:str|list=,quality:str=) +none
").into_boxed_str())));
/// What the words want, for whoever types them.
pub const HELP: [(&str, &str); 9] = [
    ("look", "b,\"black anodised\"  a surface"), ("light", "\"studio\"  or box, window, evening, own"), ("ground", "\"dark\"  or white, grey, none"), ("lens", "mm, deep=  how much is sharp"),
    ("scene", "seconds, view=, to=, apart=, turn=, title=, say="), ("animate", "b, z=20, deg=90, start=, end="), ("hide", "b  in this scene"), ("film", "style=\"launch\"  a ready video"), ("picture", "view=\"low\""),
];
/// Whether a line uses one of these words.
pub fn is_word(line: &str) -> bool { line.trim_start().split_once('(').is_some_and(|(w, _)| HELP.iter().any(|h| h.0 == w.trim_end())) }

/// The views that have a name: turned, tilted, how near, and how soft it gets behind.
pub const VIEWS: [(&str, [f64; 4]); 9] = [
    ("corner", [-58.0, 24.0, 1.0, 0.0]), ("low", [-52.0, 7.0, 1.0, 0.0]), ("high", [-58.0, 52.0, 1.0, 0.0]), ("front", [-90.0, 6.0, 1.0, 0.0]), ("back", [122.0, 24.0, 1.0, 0.0]),
    ("left", [180.0, 6.0, 1.0, 0.0]), ("right", [0.0, 6.0, 1.0, 0.0]), ("top", [-90.0, 90.0, 1.0, 0.0]), ("near", [-58.0, 20.0, 2.6, 0.5]),
];
pub(crate) const LIGHTS: [(&str, Light); 5] = [("studio", Light::Studio), ("box", Light::Box), ("window", Light::Window), ("evening", Light::Evening), ("own", Light::Own)];
pub(crate) const GROUNDS: [(&str, Ground); 4] = [("white", Ground::White), ("grey", Ground::Grey), ("dark", Ground::Dark), ("none", Ground::None)];
pub(crate) const STARTS: [(&str, Cut); 4] = [("cut", Cut::Hard), ("mix", Cut::Mix), ("fade", Cut::Fade), ("on", Cut::On)];
/// Paths of light for each point. A film gets its size by them, too.
pub(crate) const QUALITIES: [(&str, u32); 3] = [("draft", 64), ("good", 256), ("best", 1024)];

/// A file that a script wants.
#[derive(Clone, Debug)]
pub struct Job {
    pub file: String,
    /// Body `i` is called step `i + 1` in `pic`.
    pub bodies: Vec<Given>,
    pub pic: Pic,
    /// How it is called in the film.
    pub name: String,
    /// A picture is taken from here. Nothing: it is a film.
    pub view: Option<Eye>,
}

/// What a script has said so far.
#[derive(Default)]
pub struct Studio { pic: Pic, /** Whether the script has chosen the light, and the ground. */ lit: [bool; 2], looks: Vec<(Given, Coat)>, scenes: Vec<Shot>, pub jobs: Vec<Job>, /** The words change an open part. */ here: Option<Here> }
/// What was said to an open part.
#[derive(Default)]
struct Here { /** So many scenes were there before. */ old: usize, cast: Option<Vec<Given>>, film: Option<bool>, eye: Option<Eye>, say: String }
/// What a line makes of the pictures and the film of an open part.
#[derive(Clone, Debug, PartialEq)]
pub struct Change { pub pic: Pic, /** A picture from here. */ pub eye: Option<Eye>, /** The scenes are new or different. */ pub scene: bool, pub say: String }
struct Shot { scene: Scene, moves: Vec<(Given, Move)>, hide: Vec<Given> }

type Said<T> = Result<T, Refusal>;
fn no<T>(what: impl Into<String>, fix: impl Into<String>) -> Said<T> { Err((what.into(), fix.into())) }

fn num(c: &mut Call, k: &str) -> Option<f64> { if let Some(Datum::Num(v)) = c.take(k) { Some(v) } else { None } }
fn text(c: &mut Call, k: &str) -> Option<String> { if let Some(Datum::Text(v)) = c.take(k) { Some(v.to_string()) } else { None } }
fn nums(d: &Datum) -> Option<Vec<f64>> { if let Datum::List(l) = d { l.iter().map(|d| if let Datum::Num(v) = d { Some(*v) } else { None }).collect() } else { None } }
fn within(v: f64, k: &str, lo: f64, hi: f64) -> Said<f64> { if v >= lo && v <= hi { Ok(v) } else { no(format!("{k}={v} is not possible"), format!("take {lo} to {hi}")) } }
fn point(c: &mut Call, k: &str) -> Said<Option<[f64; 3]>> {
    let Some(d) = c.take(k) else { return Ok(None) };
    nums(&d).and_then(|l| l.try_into().ok()).map(Some).ok_or((format!("{k} is not a point"), format!("{k}=[x,y,z]")))
}
fn one<T: Copy>(list: &[(&str, T)], what: &str, s: &str) -> Said<T> {
    list.iter().find(|l| l.0.eq_ignore_ascii_case(s)).map(|l| l.1).ok_or_else(|| (format!("there is no {what} \"{s}\""), format!("use {}", list.iter().map(|l| format!("\"{}\"", l.0)).collect::<Vec<_>>().join(", "))))
}
/// All bodies in it, each once.
fn bodies(d: Datum, out: &mut Vec<Given>) {
    match d { Datum::Body(g) => if !out.iter().any(|o| o.id == g.id) { out.push(g); }, Datum::List(l) => l.into_iter().for_each(|d| bodies(d, out)), _ => {} }
}
fn what(c: &mut Call) -> Said<Vec<Given>> {
    let mut l = vec![];
    if let Some(d) = c.take("what") { bodies(d, &mut l); }
    if l.is_empty() { no("there is no body in it", c.usage()) } else { Ok(l) }
}
/// The place of a body among those of a film. One that was changed after it was given is known by its name.
fn place(g: &Given, all: &[Given]) -> Option<usize> { all.iter().position(|a| a.id == g.id).or_else(|| g.name.is_some().then(|| all.iter().position(|a| a.name == g.name)).flatten()) }
fn name(i: usize) -> Name { Name { step: i as u32 + 1, piece: 0 } }

/// A surface by its name, `brushed aluminium` or only `brushed`, and for plastic a colour.
pub fn coat(surface: &str, color: Option<&str>) -> Said<Coat> {
    let plain = |s: &str| s.to_lowercase().replace(['-', '_'], " ").replace("aluminum", "aluminium").replace("anodized", "anodised");
    let (want, tints) = (plain(surface), Tint::ALL.map(|t| (t.called(), t)));
    // `red glossy plastic`: the colour may stand in front
    let (first, rest) = want.split_once(' ').map_or((None, &*want), |(a, b)| Tint::ALL.into_iter().find(|t| t.called() == a).map_or((None, &*want), |t| (Some(t), b)));
    let of = |w: &str| Skin::ALL.into_iter().find(|s| plain(s.says()) == w || plain(s.says()).split(' ').next() == Some(w) || w == "plastic" && *s == Skin::Matte || w == "aluminium" && *s == Skin::Blasted || w == "paint" && *s == Skin::Paint || w == "zinc" && *s == Skin::Zinc || w == "wood" && *s == Skin::Oak);
    let (skin, first) = match (of(&want), of(rest)) { (Some(s), _) => (s, None), (_, Some(s)) if s.tinted() => (s, first), _ => return no(format!("there is no surface \"{surface}\""), format!("use {}", Skin::ALL.map(|s| format!("\"{}\"", s.says())).join(", "))) };
    let tint = match color { Some(c) => Some(one(&tints, "colour", &plain(c))?), None => first };
    if color.is_some() && !skin.tinted() { return no(format!("{} has its own colour", skin.says()), "only plastic and paint take color="); }
    Ok(Coat { skin, tint: tint.unwrap_or(if skin == Skin::Clear { Tint::White } else { Tint::Orange }) })
}
fn eye(d: &Datum, k: &str) -> Said<Eye> {
    let of = |v: [f64; 4]| Eye { turn: v[0], tilt: v[1], zoom: v[2], blur: v[3], look: None };
    if let Datum::Text(s) = d { return one(&VIEWS, "view", s).map(of); }
    let bad = || (format!("{k} is not a view"), format!("{k}=\"corner\" or {k}=[turned,tilted] in degrees, a third number brings it nearer"));
    let l = nums(d).filter(|l| matches!(l.len(), 2 | 3 | 6)).ok_or_else(bad)?;
    let e = of([l[0], within(l[1], "tilted", -89.0, 90.0)?, l.get(2).map_or(Ok(1.0), |z| within(*z, "nearer", 0.2, 40.0))?, 0.0]);
    // three more: what is in the middle
    Ok(Eye { look: l.get(3..6).map(|p| [p[0], p[1], p[2]]), ..e })
}

/// The size and the quality that a line asks for.
fn format(c: &mut Call, pic: &mut Pic) -> Said<()> {
    match c.take("size") {
        None => {}
        Some(Datum::Text(s)) => (pic.size, pic.upright) = one(&[("screen", (Size::Screen, false)), ("phone", (Size::Screen, true)), ("square", (Size::Square, false)), ("a4", (Size::A4, false))], "size", &s)?,
        Some(d) => { let Some([w, h]) = nums(&d).and_then(|l| <[f64; 2]>::try_from(l).ok()) else { return no("size is no size", "size=\"screen\", \"phone\", \"square\", \"a4\" or [width,height]") }; (pic.size, pic.w, pic.h) = (Size::Own, within(w, "width", 16.0, 8192.0)? as u32, within(h, "height", 16.0, 8192.0)? as u32); }
    }
    if let Some(q) = text(c, "quality") { pic.samples = one(&QUALITIES, "quality", &q)?; }
    Ok(())
}

impl Studio {
    pub fn new() -> Self { Self::default() }
    /// There are scenes that no film shows.
    pub fn left(&self) -> bool { !self.scenes.is_empty() }

    /// For an open part: the words change `pic`, and `scenes` are those that its film has now.
    pub fn over(pic: &Pic, scenes: &[Scene]) -> Self {
        let scenes: Vec<Shot> = scenes.iter().map(|s| Shot { scene: s.clone(), moves: vec![], hide: vec![] }).collect();
        Self { pic: pic.clone(), here: Some(Here { old: scenes.len(), ..Here::default() }), scenes, ..Self::default() }
    }
    fn told(&mut self, say: impl FnOnce() -> String) { if let Some(h) = &mut self.here { h.say = say(); } }
    /// What came of it. `holds` are the bodies of each variable, `shown` those that can be seen.
    pub fn change(self, holds: &[(String, Vec<Name>)], shown: &[Name]) -> Said<Change> {
        let Self { mut pic, looks, scenes, here, .. } = self;
        let Here { old, cast, film, eye, say } = here.unwrap_or_default();
        let of = |g: &Given| {
            let n = g.name.as_deref().unwrap_or_default();
            holds.iter().find(|h| h.0 == n).map(|h| h.1.clone()).ok_or_else(|| ("this is not a body of the part as it stands".to_string(), format!("name one of {}", holds.iter().map(|h| &*h.0).collect::<Vec<_>>().join(", "))))
        };
        for (g, coat) in &looks { for b in of(g)? { pic.bodies.insert(b, *coat); } }
        if let Some(l) = cast {
            let l = l.iter().map(of).collect::<Said<Vec<_>>>()?.concat();
            if shown.iter().any(|b| !l.contains(b)) { return no("here every body that can be seen is in it", "hide the others in the part first, or leave the bodies out of the line"); }
        }
        let touched = scenes.len() != old || scenes.iter().any(|s| !s.moves.is_empty() || !s.hide.is_empty());
        if touched {
            let mut l = vec![];
            for s in scenes {
                let mut n = s.scene;
                for (g, m) in &s.moves { n.moves.extend(of(g)?.into_iter().map(|body| Move { body, ..*m })); }
                for g in &s.hide { for b in of(g)? { if !n.hide.contains(&b) { n.hide.push(b); } } }
                l.push(n);
            }
            pic.reel = Reel { style: None, scenes: l, ..pic.reel };
        }
        if touched || film == Some(true) { if pic.film == 0 { pic.film = 6; } } else if film == Some(false) { pic.film = 0; }
        Ok(Change { pic, eye, scene: touched, say })
    }
    /// `film` and `picture` for an open part.
    fn set_up(&mut self, c: &mut Call, film: bool) -> Said<()> {
        let mut cast = vec![];
        if let Some(d) = c.take("what") { bodies(d, &mut cast); }
        if text(c, "name").is_some() { return no("the video takes its name from the part", "give the part another name, or say title= in a scene"); }
        let style = text(c, "style").map(|s| one(&Style::ALL.map(|s| (s.called(), s)), "style", &s)).transpose()?;
        if film && let Some(s) = style.or((self.pic.reel == Reel::default()).then_some(Style::Launch)) {
            self.pic.reel = Reel { style: Some(s), ..Reel::default() };
            if style.is_some() { self.pic.upright = s == Style::Short; }
            // light that nobody has chosen gives way to the one that goes with the film
            if s == Style::Launch && (self.pic.light, self.pic.ground) == (Light::Box, Ground::White) { (self.pic.light, self.pic.ground) = (Light::Studio, Ground::Dark); }
        }
        format(c, &mut self.pic)?;
        let view = c.take("view").map(|d| eye(&d, "view")).transpose()?;
        if let Some(h) = &mut self.here { (h.film, h.eye) = (Some(film), view); if !cast.is_empty() { h.cast = Some(cast); } }
        Ok(())
    }

    fn scene(&mut self, c: &mut Call) -> Said<()> {
        let old = self.scenes.last().map(|s| s.scene.to);
        let long = num(c, "long").map_or(Ok(3.0), |v| within(v, "long", 0.25, 120.0))?;
        let view = c.take("view").map(|d| eye(&d, "view")).transpose()?;
        let to = c.take("to").map(|d| eye(&d, "to")).transpose()?;
        let blur: Option<[f64; 2]> = match c.take("blur") {
            None => None,
            Some(Datum::Num(b)) => Some([b, b]),
            Some(d) => Some(nums(&d).and_then(|l| l.try_into().ok()).ok_or(("blur is one number or two".to_string(), "blur=0.5, or blur=[0,0.5] for the beginning and the end".to_string()))?),
        };
        for b in blur.iter().flatten() { within(*b, "blur", 0.0, 1.0)?; }
        let start = text(c, "start").map(|s| one(&STARTS, "start", &s)).transpose()?;
        let first = self.scenes.is_empty();
        if first && start == Some(Cut::On) { return no("the first scene has nothing to go on from", "leave start= out"); }
        let mut from = view.or(old).unwrap_or_default();
        let mut to = to.unwrap_or(from);
        if let Some(b) = blur { [from.blur, to.blur] = b; }
        // without a view of its own it is the same shot
        let cut = start.unwrap_or(if view.is_none() && !first { Cut::On } else { Cut::Hard });
        let apart = match c.take("apart") {
            None => { let a = self.scenes.last().filter(|_| cut == Cut::On).map_or(0.0, |s| s.scene.apart[1]); [a, a] }
            Some(Datum::Num(b)) => [self.scenes.last().map_or(0.0, |s| s.scene.apart[1]), b],
            Some(d) => nums(&d).and_then(|l| l.try_into().ok()).ok_or(("apart is one number or two".to_string(), "apart=1, or apart=[0,1] for the beginning and the end".to_string()))?,
        };
        for a in apart { within(a, "apart", 0.0, 1.0)?; }
        let turn = num(c, "turn").unwrap_or(0.0);
        let even = if let Some(Datum::Bool(b)) = c.take("even") { b } else { turn != 0.0 };
        let scene = Scene { long, from, to, pace: if even { Pace::Even } else { Pace::Soft }, turn, apart, title: text(c, "title").unwrap_or_default(), say: text(c, "say").unwrap_or_default(), cut, ..Scene::default() };
        let all: f64 = self.scenes.iter().map(|s| s.scene.long).sum::<f64>() + long;
        if all > app_doc::reel::LONGEST { return no("the film gets longer than ten minutes", "make two films"); }
        self.scenes.push(Shot { scene, moves: vec![], hide: vec![] });
        Ok(())
    }
    fn animate(&mut self, c: &mut Call) -> Said<()> {
        let l = what(c)?;
        let Some(s) = self.scenes.last_mut() else { return no("there is no scene yet", "put scene(...) before it") };
        let long = s.scene.long;
        let by = ["x", "y", "z"].map(|k| num(c, k).unwrap_or(0.0));
        let turn = num(c, "deg").unwrap_or(0.0);
        let axis = point(c, "axis")?;
        if turn == 0.0 && by == [0.0; 3] { return no("it goes nowhere", "say how far with x=, y= or z= in mm, or deg="); }
        if axis == Some([0.0; 3]) { return no("the axis has no direction", "axis=Z"); }
        let at = point(c, "at")?;
        let from = num(c, "start").map_or(Ok(0.0), |v| within(v, "start", 0.0, long))?;
        let to = num(c, "end").map_or(Ok(long), |v| within(v, "end", 0.0, long))?;
        if to <= from { return no("it ends before it starts", "end= has to be later than start="); }
        s.moves.extend(l.into_iter().map(|g| (g, Move { body: Name { step: 0, piece: 0 }, from, to, by, turn, axis: axis.unwrap_or([0.0, 0.0, 1.0]), at })));
        Ok(())
    }
    /// What a film and a picture have in common.
    fn job(&mut self, c: &mut Call, end: &str) -> Said<Job> {
        let bodies = what(c)?;
        let file = text(c, "file").unwrap_or_default();
        let plain = !file.contains(['/', '\\']) && file.len() > end.len() + 1;
        if !plain || !file.to_lowercase().ends_with(&format!(".{end}")) { return no(format!("\"{file}\" is not a name for this file"), format!("such as \"part.{end}\", without a folder")); }
        if self.jobs.iter().any(|j| j.file.eq_ignore_ascii_case(&file)) { return no(format!("{file} is made twice"), "give each file its own name"); }
        let mut pic = self.pic.clone();
        format(c, &mut pic)?;
        for (g, coat) in &self.looks { if let Some(i) = place(g, &bodies) { pic.bodies.insert(name(i), *coat); } }
        let name = { let s = file[..file.len() - end.len() - 1].replace(['_', '-'], " "); let mut l = s.chars(); l.next().map(|f| f.to_uppercase().chain(l).collect()).unwrap_or_default() };
        Ok(Job { file, bodies, pic, name, view: None })
    }
    fn film(&mut self, c: &mut Call) -> Said<()> {
        let mut j = self.job(c, "mp4")?;
        if let Some(n) = text(c, "name") { j.name = n; }
        let style = text(c, "style").map(|s| one(&Style::ALL.map(|s| (s.called(), s)), "style", &s)).transpose()?;
        if style.is_some() && !self.scenes.is_empty() { return no("the film has scenes of its own already", "leave style= out, or the scenes"); }
        if style == Some(Style::Short) && j.pic.size == Size::Screen { j.pic.upright = true; }
        let mut scenes = vec![];
        for s in std::mem::take(&mut self.scenes) {
            let of = |g: &Given| place(g, &j.bodies).map(name).ok_or_else(|| (format!("{} moves, but is not in the film", g.name.as_deref().unwrap_or("a body")), "add it to film([...])".to_string()));
            let moves = s.moves.iter().map(|(g, m)| Ok(Move { body: of(g)?, ..*m })).collect::<Said<_>>()?;
            // what is not in the film is hidden anyway
            let hide = s.hide.iter().filter_map(|g| of(g).ok()).collect();
            scenes.push(Scene { moves, hide, ..s.scene });
        }
        // nothing was said: the part as it sells best
        let style = style.or(scenes.is_empty().then_some(Style::Launch));
        j.pic.reel = Reel { style, scenes, ..Reel::default() };
        j.pic.film = 6;
        if style == Some(Style::Launch) && self.lit == [false; 2] { (j.pic.light, j.pic.ground) = (Light::Studio, Ground::Dark); }
        self.jobs.push(j);
        Ok(())
    }
    fn picture(&mut self, c: &mut Call) -> Said<()> {
        let mut j = self.job(c, "png")?;
        j.view = Some(c.take("view").map_or(Ok(Eye::default()), |d| eye(&d, "view"))?);
        self.jobs.push(j);
        Ok(())
    }
}

impl World for Studio {
    fn words(&self) -> &'static Words { if self.here.is_some() { &HERE } else { &WORDS } }
    fn call(&mut self, mut c: Call) -> Result<Datum, Refusal> {
        let word = c.word();
        match word {
            "look" => {
                let (l, surface, color) = (what(&mut c)?, text(&mut c, "surface").unwrap_or_default(), text(&mut c, "color"));
                let coat = coat(&surface, color.as_deref())?;
                let says = if coat.skin.tinted() { format!("{} {}", coat.tint.called(), coat.skin.says()) } else { coat.skin.says().into() };
                self.told(|| format!("{}: {says}", l.iter().map(|g| g.name.as_deref().unwrap_or("it")).collect::<Vec<_>>().join(", ")));
                self.looks.extend(l.into_iter().map(|g| (g, coat)));
            }
            "light" => {
                self.lit[0] = true;
                self.pic.light = one(&LIGHTS, "light", &text(&mut c, "name").unwrap_or_default())?;
                self.pic.power = num(&mut c, "power").map_or(Ok(100.0), |v| within(v, "power", 5.0, 800.0))?;
                let own = ["turn", "up", "wide", "warm"].map(|k| num(&mut c, k));
                if self.pic.light != Light::Own && own.iter().any(Option::is_some) { return no("only your own light can be moved", "light(\"own\",turn=-140,up=48)"); }
                let [turn, up, wide, warm] = own;
                if let Some(v) = turn { self.pic.turn = v; }
                if let Some(v) = up { self.pic.up = within(v, "up", 4.0, 89.0)?; }
                if let Some(v) = wide { self.pic.wide = within(v, "wide", 0.05, 4.0)?; }
                if let Some(v) = warm { self.pic.warm = within(v, "warm", 1500.0, 12000.0)?; }
            }
            "ground" => { self.lit[1] = true; self.pic.ground = one(&GROUNDS, "ground", &text(&mut c, "name").unwrap_or_default())?; }
            "lens" => { self.pic.lens = within(num(&mut c, "mm").unwrap_or(50.0), "mm", 16.0, 300.0)?; self.pic.deep = num(&mut c, "deep").map_or(Ok(0.0), |v| within(v, "deep", 0.1, 10000.0))?; }
            "scene" => self.scene(&mut c)?,
            "animate" => self.animate(&mut c)?,
            "hide" => {
                let mut l = vec![];
                for d in std::mem::take(&mut c.rest) { bodies(d, &mut l); }
                let Some(s) = self.scenes.last_mut() else { return no("there is no scene yet", "put scene(...) before it") };
                s.hide.extend(l);
            }
            "film" | "picture" if self.here.is_some() => self.set_up(&mut c, word == "film")?,
            "film" => self.film(&mut c)?,
            _ => self.picture(&mut c)?,
        }
        let n = self.scenes.len();
        if word != "look" {
            self.told(|| match word {
                "light" => "The light is set".into(), "ground" => "The ground is set".into(), "lens" => "The lens is set".into(),
                "scene" => format!("Scene {n} is there"), "animate" => format!("It moves in scene {n}"), "hide" => format!("Hidden in scene {n}"),
                "film" => "The video is set. Save video makes the file".into(), _ => "The picture is set. Save picture makes the file".into(),
            });
        }
        Ok(Datum::None)
    }
    fn show(&mut self, _: Thing, _: bool) -> String { String::new() }
}
