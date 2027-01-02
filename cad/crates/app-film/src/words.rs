//! The words that a script has for pictures and films, and what it has said with them so far.
//!
//! `look`, `light`, `ground` and `lens` hold for everything after them, `scene` begins a scene, `animate` and `hide` belong to
//! the scene before them. `film` and `picture` take what was said until then. Nothing is rendered here: a script is run to its
//! end first, so that a mistake in its last line does not come after an hour of work.
use ecad_say::{Said, say, word};
use app_doc::Body as Name;
use app_doc::pic::{Art, Coat, Ground, Ink, Label, Lamp, Light, Pic, Size, Skin, Tint};
use app_picture::looks::Look;
use app_doc::reel::{Come, Cut, Drive, Eye, Move, Pace, Place, Reel, Scene, Show, Style, Voice};
use kern_script::world::{Call, Datum, Refusal, Thing, Words, World};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use crate::cables::Lay;
use app_doc::cables::{COLORS, Cable, Sort, Stop, Wire};
use crate::joints::{Check, Join, Joints, KINDS, Rate, TIES, Tie};
use app_doc::app_joint::Kind;
pub use kern_script::world::Given;

const SHARED: &str = "
look(what:body|list,surface:str,color:str=) +none
label(what:body|list,file:str,side:str|list=,wide:num=,turn:num=,at:list=,finish:str=) +none
ready_look(name:str,turn:num=) +none
light(name:str,power:num=,turn:num=,up:num=,wide:num=,warm:num=,tall:num=,fill:num=,color:str=) +none
lamp(turn:num,up:num,power:num=,wide:num=,warm:num=,tall:num=,color:str=) +none
ground(name:str,shine:num=) +none
lens(mm:num,deep:num=) +none
music(file:str,loud:num=) +none
scene(long:num=,view:str|list=,to:str|list=,title:str=,say:str=,apart:num|list=,turn:num=,start:str=,blur:num|list=,even:bool=,come:str=,place:str=) +none
clip(file:str,at:num=,long:num=,speed:num=,whole:bool=,near:num|list=,loud:num=,start:str=,title:str=,say:str=,come:str=,place:str=) +none
voice(file:str,start:num=,loud:num=) +none
hide(*what:body|list) +none
";
static WORDS: LazyLock<Words> = LazyLock::new(|| Words::new(&[("joint", "a joint")], Box::leak(format!("{SHARED}
animate(what:body|list|joint,x:num=,y:num=,z:num=,deg:num=,axis:list=,at:list=,start:num=,end:num=,to:num|list=) +none
join(a:body|list,b:body|list,kind:str=,at:list=,axis:list=,min:num=,max:num=,pitch:num=,name:str=) +joint
hold(*what:body|list) +none
couple(a:joint,b:joint,ratio:num|str=) +none
drive(j:joint,to:num|list) +none
clearance(j:joint,to:num|list=,gap:num=,steps:num=,what:body|list=) +none
cable(a:body,at:list,b:body,end:list,out:list=,back:list=,by:list=,kind:str=,d:num=,wires:num=,bend:num=,gap:num=,long:num=,wall:num=,what:body|list=,name:str=) +none
stackup(a:body,at:list,b:body,end:list,min:num=,max:num=,out:num=,name:str=) +none
assembly(what:body|list,file:str,name:str=) +none
robot(what:body|list,file:str,name:str=,free:bool=) +none
film(what:body|list,file:str,style:str=,name:str=,size:str|list=,quality:str=) +none
picture(what:body|list,file:str,view:str|list=,size:str|list=,quality:str=) +none
").into_boxed_str())));
/// In the window the part is there already, and a button makes the file.
static HERE: LazyLock<Words> = LazyLock::new(|| Words::new(&[], Box::leak(format!("{SHARED}
animate(what:body|list,x:num=,y:num=,z:num=,deg:num=,axis:list=,at:list=,start:num=,end:num=) +none
film(what:body|list=,file:str=,style:str=,name:str=,size:str|list=,quality:str=) +none
picture(what:body|list=,file:str=,view:str|list=,size:str|list=,quality:str=) +none
").into_boxed_str())));
/// What the words want, for whoever types them: the word, what can stand behind it, and what that is.
pub fn help() -> [(&'static str, &'static str, Said); 15] {
    [
        ("ready_look", "\"Rose\"", say!("light, ground and lens in one, such as {}", "Showroom, Black glass, Clean room")),
        ("look", "b,\"black anodised\"", say!("a surface")), ("label", "b,\"logo.png\",\"top\", wide=20", say!("your logo on it")), ("light", "\"studio\"", say!("or {}", "box, window, evening, own, three lamps")), ("lamp", "turn=30, up=25, power=80", say!("one more beside your own")), ("ground", "\"dark\"", say!("or {}, a colour such as {} or {}", "white, grey, none", "sand", "\"#c25a30\", shine=60")), ("lens", "mm, deep=", say!("how much is sharp")),
        ("scene", "", say!("seconds, {}", say!("view=, to=, apart=, turn=, title=, say=, come=\"type\""))), ("clip", word!("\"tour.mp4\", at=2, long=5, speed=2"), say!("a film or a photo of yours")), ("voice", word!("\"words.wav\", start=0.5"), say!("spoken in this scene")), ("animate", "b, z=20, deg=90, start=, end=", Said::default()), ("hide", "b", say!("in this scene")), ("music", "\"song.mp3\", loud=80", say!("your music under the film")), ("film", "style=\"launch\"", say!("a ready video")), ("picture", "view=\"low\"", Said::default()),
    ]
}

/// Whether a line uses one of these words.
pub fn is_word(line: &str) -> bool { line.trim_start().split_once('(').is_some_and(|(w, _)| help().iter().any(|h| h.0 == w.trim_end())) }

/// The views that have a name: turned, tilted, how near, and how soft it gets behind.
pub const VIEWS: [(&str, [f64; 4]); 9] = [
    ("corner", [-58.0, 24.0, 1.0, 0.0]), ("low", [-52.0, 7.0, 1.0, 0.0]), ("high", [-58.0, 52.0, 1.0, 0.0]), ("front", [-90.0, 6.0, 1.0, 0.0]), ("back", [122.0, 24.0, 1.0, 0.0]),
    ("left", [180.0, 6.0, 1.0, 0.0]), ("right", [0.0, 6.0, 1.0, 0.0]), ("top", [-90.0, 90.0, 1.0, 0.0]), ("near", [-58.0, 20.0, 2.6, 0.5]),
];
pub(crate) const LIGHTS: [(&str, Light); 5] = [("studio", Light::Studio), ("box", Light::Box), ("window", Light::Window), ("evening", Light::Evening), ("own", Light::Own)];
pub(crate) const GROUNDS: [(&str, Ground); 4] = [("white", Ground::White), ("grey", Ground::Grey), ("dark", Ground::Dark), ("none", Ground::None)];
pub(crate) const SIDES: [(&str, [f64; 3]); 6] = [("top", [0.0, 0.0, 1.0]), ("bottom", [0.0, 0.0, -1.0]), ("front", [0.0, -1.0, 0.0]), ("back", [0.0, 1.0, 0.0]), ("left", [-1.0, 0.0, 0.0]), ("right", [1.0, 0.0, 0.0])];
pub(crate) const INKS: [(&str, Ink); 3] = [("print", Ink::Print), ("glossy", Ink::Gloss), ("foil", Ink::Foil)];
pub(crate) const STARTS: [(&str, Cut); 4] = [("cut", Cut::Hard), ("mix", Cut::Mix), ("fade", Cut::Fade), ("on", Cut::On)];
pub(crate) const COMES: [(&str, Come); 5] = [("fade", Come::Rise), ("words", Come::Each), ("type", Come::Type), ("slide", Come::Slide), ("grow", Come::Grow)];
pub(crate) const PLACES: [(&str, Place); 4] = [("below", Place::Low), ("middle", Place::Middle), ("above", Place::High), ("subtitle", Place::Under)];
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
    /// In the scenes a joint is called by its place in this list.
    pub joints: Joints,
}

/// An assembly that a script wants kept as a project of the app.
#[derive(Clone, Debug)]
pub struct Save { pub file: String, pub name: String, pub bodies: Vec<Given>, /** Body `i` is called step `i + 1` in it. */ pub pic: Pic, pub joints: Joints, /** For a simulator, instead of a project: the kind of file, and whether nothing holds it. */ pub robot: Option<(app_robot::Form, bool)> }
/// What a script has said so far.
#[derive(Default)]
pub struct Studio { /** What else a cable has to keep away from. */ pub(crate) beside_cables: Vec<Given>, pic: Pic, /** Whether the script has chosen the light, and the ground. */ lit: [bool; 2], looks: Vec<(Given, Coat)>, labels: Vec<(Given, Label)>, /** Where the pictures of labels lie. */ folder: Option<PathBuf>, scenes: Vec<Shot>, pub(crate) joints: Joints, pub jobs: Vec<Job>, pub saves: Vec<Save>, /** Distances that are wanted, and between which bodies. */ pub checks: Vec<(Check, Vec<Given>)>, /** The words change an open part. */ here: Option<Here>, /** What was wrong with the last word, so that it can be said in every language: the script itself only keeps the English. */ pub wrong: Option<Wrong> }
/// What was said to an open part.
#[derive(Default)]
struct Here { /** So many scenes were there before. */ old: usize, cast: Option<Vec<Given>>, film: Option<bool>, eye: Option<Eye>, say: Said }
/// What a line makes of the pictures and the film of an open part.
#[derive(Clone, Debug, PartialEq)]
pub struct Change { pub pic: Pic, /** A picture from here. */ pub eye: Option<Eye>, /** The scenes are new or different. */ pub scene: bool, pub say: Said }
struct Shot { scene: Scene, moves: Vec<(Given, Move)>, hide: Vec<Given>, /** How long it takes was not said: a voice makes it longer. */ free: bool }

/// What is wrong, and what to do about it.
pub type Wrong = (Said, Said);
type Done<T> = Result<T, Wrong>;
fn no<T>(what: impl Into<Said>, fix: impl Into<Said>) -> Done<T> { Err(bad(what, fix)) }
fn bad(what: impl Into<Said>, fix: impl Into<Said>) -> Wrong { (what.into(), fix.into()) }

fn num(c: &mut Call, k: &str) -> Option<f64> { if let Some(Datum::Num(v)) = c.take(k) { Some(v) } else { None } }
fn text(c: &mut Call, k: &str) -> Option<String> { if let Some(Datum::Text(v)) = c.take(k) { Some(v.to_string()) } else { None } }
fn nums(d: &Datum) -> Option<Vec<f64>> { if let Datum::List(l) = d { l.iter().map(|d| if let Datum::Num(v) = d { Some(*v) } else { None }).collect() } else { None } }
fn within(v: f64, k: &str, lo: f64, hi: f64) -> Done<f64> { if v >= lo && v <= hi { Ok(v) } else { no(say!("{k}={v} is not possible"), say!("take {lo} to {hi}")) } }
fn point(c: &mut Call, k: &str) -> Done<Option<[f64; 3]>> {
    let Some(d) = c.take(k) else { return Ok(None) };
    nums(&d).and_then(|l| l.try_into().ok()).map(Some).ok_or(bad(say!("{k} is not a point"), ecad_say::plain!("{k}=[x,y,z]")))
}
fn one<T: Copy>(list: &[(&str, T)], lacks: impl Fn(&str) -> Said, s: &str) -> Done<T> {
    list.iter().find(|l| l.0.eq_ignore_ascii_case(s)).map(|l| l.1).ok_or_else(|| (lacks(s), say!("use {}", names(list))))
}
fn names<T>(list: &[(&str, T)]) -> String { list.iter().map(|l| format!("\"{}\"", l.0)).collect::<Vec<_>>().join(", ") }
/// How a word is used.
fn usage(c: &Call) -> Said { let u = c.usage(); let (u, of) = u.strip_prefix("usage: ").map_or((&*u, false), |u| (u, true)); if of { say!("usage: {}", u) } else { Said::name(u.to_string()) } }
/// A lamp with what was said about it.
fn lamp(l: Lamp, [turn, up, wide, warm, tall]: [Option<f64>; 5]) -> Done<Lamp> {
    let or = |v: Option<f64>, was: f64, k: &str, lo: f64, hi: f64| v.map_or(Ok(was), |v| within(v, k, lo, hi));
    Ok(Lamp { turn: turn.unwrap_or(l.turn), up: or(up, l.up, "up", 4.0, 89.0)?, wide: or(wide, l.wide, "wide", 0.05, 4.0)?, warm: or(warm, l.warm, "warm", 1500.0, 12000.0)?, tall: or(tall, l.tall, "tall", 0.05, 20.0)?, ..l })
}
fn tone(c: &mut Call) -> Done<Option<[f64; 3]>> {
    let Some(s) = text(c, "color") else { return Ok(None) };
    app_picture::looks::color(&s).map(Some).ok_or_else(|| (say!("there is no color \"{s}\""), say!("use \"#ff7a1e\", or {}", colors())))
}
fn colors() -> String { app_picture::looks::PAINTS.iter().chain(&app_picture::looks::GLOWS).map(|p| format!("\"{}\"", p.0)).collect::<Vec<_>>().join(", ") }
/// When a movement begins and ends in its scene.
fn span(c: &mut Call, long: f64) -> Done<(f64, f64)> {
    let from = num(c, "start").map_or(Ok(0.0), |v| within(v, "start", 0.0, long))?;
    let to = num(c, "end").map_or(Ok(long), |v| within(v, "end", 0.0, long))?;
    if to <= from { no(say!("it ends before it starts"), say!("end= has to be later than start=")) } else { Ok((from, to)) }
}
/// All bodies in it, each once.
fn bodies(d: Datum, out: &mut Vec<Given>) {
    match d { Datum::Body(g) => if !out.iter().any(|o| o.id == g.id) { out.push(g); }, Datum::List(l) => l.into_iter().for_each(|d| bodies(d, out)), _ => {} }
}
fn what(c: &mut Call) -> Done<Vec<Given>> {
    let mut l = vec![];
    if let Some(d) = c.take("what") { bodies(d, &mut l); }
    if l.is_empty() { no(say!("there is no body in it"), usage(c)) } else { Ok(l) }
}
/// The place of a body among those of a film. One that was changed after it was given is known by its name.
pub fn place(g: &Given, all: &[Given]) -> Option<usize> { all.iter().position(|a| a.id == g.id).or_else(|| g.name.is_some().then(|| all.iter().position(|a| a.name == g.name)).flatten()) }
pub fn name(i: usize) -> Name { Name { step: i as u32 + 1, piece: 0 } }

/// A surface by its name, `brushed aluminium` or only `brushed`, and for plastic a colour.
pub fn coat(surface: &str, color: Option<&str>) -> Done<Coat> {
    let plain = |s: &str| s.to_lowercase().replace(['-', '_'], " ").replace("aluminum", "aluminium").replace("anodized", "anodised");
    let (want, tints) = (plain(surface), Tint::ALL.map(|t| (t.called(), t)));
    // `red glossy plastic`: the colour may stand in front
    let (first, rest) = want.split_once(' ').map_or((None, &*want), |(a, b)| Tint::ALL.into_iter().find(|t| t.called() == a).map_or((None, &*want), |t| (Some(t), b)));
    let of = |w: &str| Skin::ALL.into_iter().find(|s| plain(s.says()) == w || plain(s.says()).split(' ').next() == Some(w) || w == "plastic" && *s == Skin::Matte || w == "aluminium" && *s == Skin::Blasted || w == "paint" && *s == Skin::Paint || w == "zinc" && *s == Skin::Zinc || w == "wood" && *s == Skin::Oak);
    let (skin, first) = match (of(&want), of(rest)) { (Some(s), _) => (s, None), (_, Some(s)) if s.tinted() => (s, first), _ => return no(say!("there is no surface \"{surface}\""), say!("use {}", Skin::ALL.map(|s| format!("\"{}\"", s.says())).join(", "))) };
    let tint = match color { Some(c) => Some(one(&tints, |s| say!("there is no colour \"{s}\""), &plain(c))?), None => first };
    if color.is_some() && !skin.tinted() { return no(say!("{} has its own colour", Said::known(skin.says())), say!("only plastic, paint, leather and fabric take color=")); }
    Ok(Coat { skin, tint: tint.unwrap_or(match skin { Skin::Clear => Tint::White, Skin::Fabric => Tint::Grey, _ => Tint::Orange }) })
}
fn eye(d: &Datum, k: &str) -> Done<Eye> {
    let of = |v: [f64; 4]| Eye { turn: v[0], tilt: v[1], zoom: v[2], blur: v[3], look: None };
    if let Datum::Text(s) = d { return one(&VIEWS, |s| say!("there is no view \"{s}\""), s).map(of); }
    let wrong = || (say!("{k} is not a view"), say!("{k}=\"corner\" or {k}=[turned,tilted] in degrees, a third number brings it nearer"));
    let l = nums(d).filter(|l| matches!(l.len(), 2 | 3 | 6)).ok_or_else(wrong)?;
    let e = of([l[0], within(l[1], "tilted", -89.0, 90.0)?, l.get(2).map_or(Ok(1.0), |z| within(*z, "nearer", 0.2, 40.0))?, 0.0]);
    // three more: what is in the middle
    Ok(Eye { look: l.get(3..6).map(|p| [p[0], p[1], p[2]]), ..e })
}

/// The size and the quality that a line asks for.
fn format(c: &mut Call, pic: &mut Pic) -> Done<()> {
    match c.take("size") {
        None => {}
        Some(Datum::Text(s)) => (pic.size, pic.upright) = one(&[("screen", (Size::Screen, false)), ("phone", (Size::Screen, true)), ("square", (Size::Square, false)), ("a4", (Size::A4, false))], |s| say!("there is no size \"{s}\""), &s)?,
        Some(d) => { let Some([w, h]) = nums(&d).and_then(|l| <[f64; 2]>::try_from(l).ok()) else { return no(say!("size is no size"), say!("size=\"screen\", \"phone\", \"square\", \"a4\" or [width,height]")) }; (pic.size, pic.w, pic.h) = (Size::Own, within(w, "width", 16.0, 8192.0)? as u32, within(h, "height", 16.0, 8192.0)? as u32); }
    }
    if let Some(q) = text(c, "quality") { pic.samples = one(&QUALITIES, |s| say!("there is no quality \"{s}\""), &q)?; }
    Ok(())
}

impl Studio {
    pub fn new() -> Self { Self::default() }
    /// The folder with the pictures for labels.
    pub fn beside(self, folder: Option<&Path>) -> Self { Self { folder: folder.map(Path::to_path_buf), ..self } }
    fn art(&self, file: &str) -> Done<Arc<Art>> {
        // one that is there already need not be read again, nor lie in the folder still
        if let Some(l) = self.pic.labels.iter().chain(self.labels.iter().map(|l| &l.1)).find(|l| l.art.name == file) { return Ok(l.art.clone()); }
        if file.is_empty() || file.contains(['/', '\\']) || file == ".." { return no(say!("\"{file}\" is not a name of a picture"), say!("such as \"logo.png\", in the folder of the script")); }
        let Some(d) = &self.folder else { return no(say!("the project has no folder yet to look for it"), say!("save it first, or click Add a logo")) };
        let at = d.join(file);
        if !at.is_file() { return no(say!("there is no {file} in {}", d.display()), say!("put the picture beside the script")); }
        app_picture::label::read(&at).map(Arc::new).map_err(|e| (say!("{file} cannot be used: {e}"), say!("take a PNG or a JPG")))
    }
    fn music(&mut self, c: &mut Call) -> Done<()> {
        let file = text(c, "file").unwrap_or_default();
        self.pic.loud = num(c, "loud").map_or(Ok(80.0), |v| within(v, "loud", 0.0, 100.0))?;
        if self.pic.music.as_ref().is_some_and(|m| m.name == file) { return Ok(()); }
        if file.is_empty() || file.contains(['/', '\\']) || file == ".." { return no(say!("\"{file}\" is not a name of a file"), say!("such as \"song.mp3\", in the folder of the script")); }
        let Some(d) = &self.folder else { return no(say!("the project has no folder yet to look for it"), say!("save it first, or click Add your music")) };
        let at = d.join(&file);
        if !at.is_file() { return no(say!("there is no {file} in {}", d.display()), say!("put the music beside the script")); }
        self.pic.music = Some(Arc::new(app_picture::sound::read(&at).map_err(|e| (say!("{file} cannot be used: {e}"), say!("take an MP3, a WAV or an M4A")))?));
        Ok(())
    }
    /// Where a file of this name lies, beside the script.
    fn beside_it(&self, file: &str, such: &str) -> Done<PathBuf> {
        if file.is_empty() || file.contains(['/', '\\']) || file == ".." { return no(say!("\"{file}\" is not a name of a file"), say!("such as \"{such}\", in the folder of the script")); }
        let Some(d) = &self.folder else { return no(say!("the project has no folder yet to look for it"), say!("save it first, or add it on the page")) };
        let at = d.join(file);
        if at.is_file() { Ok(at) } else { no(say!("there is no {file} in {}", d.display()), say!("put it beside the script")) }
    }
    /// Words of a scene: what they say, how they come and where they stand.
    fn written(c: &mut Call, s: &mut Scene) -> Done<()> {
        (s.title, s.say) = (text(c, "title").unwrap_or_default(), text(c, "say").unwrap_or_default());
        if let Some(w) = text(c, "come") { s.come = one(&COMES, |s| say!("there is no way for words \"{s}\""), &w)?; }
        if let Some(w) = text(c, "place") { s.place = one(&PLACES, |s| say!("there is no place for words \"{s}\""), &w)?; }
        Ok(())
    }
    fn push(&mut self, scene: Scene, free: bool) -> Done<()> {
        let all: f64 = self.scenes.iter().map(|s| s.scene.long).sum::<f64>() + scene.long;
        if all > app_doc::reel::LONGEST { return no(say!("the film gets longer than ten minutes"), say!("make two films")); }
        self.scenes.push(Shot { scene, moves: vec![], hide: vec![], free });
        Ok(())
    }
    /// A film or a picture of one's own is a scene.
    fn clip(&mut self, c: &mut Call) -> Done<()> {
        let file = text(c, "file").unwrap_or_default();
        if self.pic.reel.clip(&file).is_none() {
            let at = self.beside_it(&file, "tour.mp4")?;
            let clip = app_picture::clip::read(&at, &|_| true).map_err(|e| (say!("{file} cannot be used: {e}"), say!("take an MP4, a MOV, a PNG or a JPG")))?;
            self.pic.reel.take_clip(clip);
        }
        let ms = self.pic.reel.clip(&file).map_or(0, |c| c.ms);
        let own = f64::from(ms) / 1000.0;
        let from = num(c, "at").map_or(Ok(0.0), |v| if ms == 0 { no(say!("a picture has no beginning"), say!("leave at= out")) } else { within(v, "at", 0.0, (own - 0.25).max(0.0)) })?;
        let speed = num(c, "speed").map_or(Ok(1.0), |v| if ms == 0 { no(say!("a picture has no speed"), say!("near=[1,1.15] brings it nearer")) } else { within(v, "speed", 0.1, 20.0) })?;
        let long = num(c, "long").map(|v| within(v, "long", 0.25, 120.0)).transpose()?;
        let near = match c.take("near") { None => [1.0; 2], Some(Datum::Num(v)) => [v, v], Some(d) => nums(&d).and_then(|l| l.try_into().ok()).ok_or((say!("near is one number or two"), say!("near=1.2, or near=[1,1.15] for the beginning and the end")))? };
        for v in near { within(v, "near", 0.1, 20.0)?; }
        let cut = text(c, "start").map_or(Ok(Cut::Hard), |s| one(&STARTS, |s| say!("there is no start \"{s}\""), &s))?;
        if cut == Cut::On { return no(say!("a clip cannot go on from the part"), say!("start=\"mix\", \"fade\" or \"cut\"")); }
        let whole = matches!(c.take("whole"), Some(Datum::Bool(true)));
        let loud = num(c, "loud").map_or(Ok(100.0), |v| within(v, "loud", 0.0, 200.0))?;
        let last = self.scenes.last().map(|s| s.scene.to).unwrap_or_default();
        let mut scene = Scene { long: long.unwrap_or(if ms == 0 { 4.0 } else { (((own - from) / speed * 100.0).floor() / 100.0).clamp(0.25, 120.0) }), from: last, to: last, pace: Pace::Even, cut, show: Some(Show { clip: file, from, speed, loud, whole, near }), ..Scene::default() };
        Self::written(c, &mut scene)?;
        self.push(scene, long.is_none() && ms == 0)
    }
    /// Something spoken belongs to the scene before it.
    fn voice(&mut self, c: &mut Call) -> Done<()> {
        let file = text(c, "file").unwrap_or_default();
        let at = num(c, "start").map_or(Ok(0.2), |v| within(v, "start", 0.0, 120.0))?;
        let loud = num(c, "loud").map_or(Ok(100.0), |v| within(v, "loud", 0.0, 200.0))?;
        if self.scenes.is_empty() { return no("there is no scene yet", "put scene(...) before it"); }
        if self.pic.reel.voice(&file).is_none() {
            let p = self.beside_it(&file, "words.wav")?;
            self.pic.reel.take_voice(app_picture::sound::read(&p).map_err(|e| (say!("{file} cannot be used: {e}"), say!("take an MP3, a WAV or an M4A")))?);
        }
        let ends = at + self.pic.reel.voice(&file).map_or(0.0, |v| f64::from(v.ms) / 1000.0) + 0.6;
        if let Some(s) = self.scenes.last_mut() {
            s.scene.voice = Some(Voice { sound: file, at, loud });
            if s.free { s.scene.long = s.scene.long.max((ends * 10.0).ceil() / 10.0).min(120.0); }
        }
        Ok(())
    }
    fn label(&mut self, c: &mut Call) -> Done<()> {
        let l = what(c)?;
        let art = self.art(&text(c, "file").unwrap_or_default())?;
        let front = match c.take("side") {
            None => [0.0, 0.0, 1.0],
            Some(Datum::Text(s)) => one(&SIDES, |s| say!("there is no side \"{s}\""), &s)?,
            Some(d) => nums(&d).and_then(|l| <[f64; 3]>::try_from(l).ok()).filter(|v| *v != [0.0; 3]).ok_or((say!("side is no direction"), say!("side=\"top\", or side=[x,y,z]")))?,
        };
        let wide = num(c, "wide").map_or(Ok(0.0), |v| within(v, "wide", 0.1, 10000.0))?;
        let ink = text(c, "finish").map_or(Ok(Ink::Print), |s| one(&INKS, |s| say!("there is no finish \"{s}\""), &s))?;
        let new = Label { art, front, wide, ink, turn: num(c, "turn").unwrap_or(0.0), at: point(c, "at")?, ..Label::default() };
        self.labels.extend(l.into_iter().map(|g| (g, new.clone())));
        Ok(())
    }
    /// There are scenes that no film shows.
    pub fn left(&self) -> bool { !self.scenes.is_empty() }

    /// For an open part: the words change `pic`, and `scenes` are those that its film has now.
    pub fn over(pic: &Pic, scenes: &[Scene]) -> Self {
        let scenes: Vec<Shot> = scenes.iter().map(|s| Shot { scene: s.clone(), moves: vec![], hide: vec![], free: false }).collect();
        Self { pic: pic.clone(), here: Some(Here { old: scenes.len(), ..Here::default() }), scenes, ..Self::default() }
    }
    fn told(&mut self, say: impl FnOnce() -> Said) { if let Some(h) = &mut self.here { h.say = say(); } }
    /// What came of it. `holds` are the bodies of each variable, `shown` those that can be seen.
    pub fn change(self, holds: &[(String, Vec<Name>)], shown: &[Name]) -> Done<Change> {
        let Self { mut pic, looks, labels, scenes, here, .. } = self;
        let Here { old, cast, film, eye, say } = here.unwrap_or_default();
        let of = |g: &Given| {
            let n = g.name.as_deref().unwrap_or_default();
            holds.iter().find(|h| h.0 == n).map(|h| h.1.clone()).ok_or_else(|| (say!("this is not a body of the part as it stands"), say!("name one of {}", holds.iter().map(|h| &*h.0).collect::<Vec<_>>().join(", "))))
        };
        for (g, coat) in &looks { for b in of(g)? { pic.bodies.insert(b, *coat); } }
        for (g, l) in &labels { for body in of(g)? { pic.labels.push(Label { body, ..l.clone() }); } }
        if let Some(l) = cast {
            let l = l.iter().map(of).collect::<Done<Vec<_>>>()?.concat();
            if shown.iter().any(|b| !l.contains(b)) { return no(say!("here every body that can be seen is in it"), say!("hide the others in the part first, or leave the bodies out of the line")); }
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
            pic.reel.tidy();
        }
        if touched || film == Some(true) { if pic.film == 0 { pic.film = 6; } } else if film == Some(false) { pic.film = 0; }
        Ok(Change { pic, eye, scene: touched, say })
    }
    /// `film` and `picture` for an open part.
    fn set_up(&mut self, c: &mut Call, film: bool) -> Done<()> {
        let mut cast = vec![];
        if let Some(d) = c.take("what") { bodies(d, &mut cast); }
        if text(c, "name").is_some() { return no(say!("the video takes its name from the part"), say!("give the part another name, or say title= in a scene")); }
        let style = text(c, "style").map(|s| one(&Style::ALL.map(|s| (s.called(), s)), |s| say!("there is no style \"{s}\""), &s)).transpose()?;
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

    fn scene(&mut self, c: &mut Call) -> Done<()> {
        let old = self.scenes.last().map(|s| s.scene.to);
        let said = num(c, "long");
        let long = said.map_or(Ok(3.0), |v| within(v, "long", 0.25, 120.0))?;
        let view = c.take("view").map(|d| eye(&d, "view")).transpose()?;
        let to = c.take("to").map(|d| eye(&d, "to")).transpose()?;
        let blur: Option<[f64; 2]> = match c.take("blur") {
            None => None,
            Some(Datum::Num(b)) => Some([b, b]),
            Some(d) => Some(nums(&d).and_then(|l| l.try_into().ok()).ok_or((say!("blur is one number or two"), say!("blur=0.5, or blur=[0,0.5] for the beginning and the end")))?),
        };
        for b in blur.iter().flatten() { within(*b, "blur", 0.0, 1.0)?; }
        let start = text(c, "start").map(|s| one(&STARTS, |s| say!("there is no start \"{s}\""), &s)).transpose()?;
        let first = self.scenes.is_empty();
        if first && start == Some(Cut::On) { return no(say!("the first scene has nothing to go on from"), say!("leave start= out")); }
        let mut from = view.or(old).unwrap_or_default();
        let mut to = to.unwrap_or(from);
        if let Some(b) = blur { [from.blur, to.blur] = b; }
        // without a view of its own it is the same shot
        let cut = start.unwrap_or(if view.is_none() && !first { Cut::On } else { Cut::Hard });
        let apart = match c.take("apart") {
            None => { let a = self.scenes.last().filter(|_| cut == Cut::On).map_or(0.0, |s| s.scene.apart[1]); [a, a] }
            Some(Datum::Num(b)) => [self.scenes.last().map_or(0.0, |s| s.scene.apart[1]), b],
            Some(d) => nums(&d).and_then(|l| l.try_into().ok()).ok_or((say!("apart is one number or two"), say!("apart=1, or apart=[0,1] for the beginning and the end")))?,
        };
        for a in apart { within(a, "apart", 0.0, 1.0)?; }
        let turn = num(c, "turn").unwrap_or(0.0);
        let even = if let Some(Datum::Bool(b)) = c.take("even") { b } else { turn != 0.0 };
        let mut scene = Scene { long, from, to, pace: if even { Pace::Even } else { Pace::Soft }, turn, apart, cut, ..Scene::default() };
        Self::written(c, &mut scene)?;
        self.push(scene, said.is_none())
    }
    fn animate(&mut self, c: &mut Call) -> Done<()> {
        // a joint goes somewhere, and takes along what hangs on it
        if let Some(d) = c.take("what") { if let Datum::Thing(_) = d { return self.animate_joint(d, c); } let k = c; return self.animate_bodies(d, k); }
        no(say!("there is no body in it"), usage(c))
    }
    fn animate_joint(&mut self, d: Datum, c: &mut Call) -> Done<()> {
        let j = self.joint(Some(d))?;
        for k in ["x", "y", "z", "deg"] { if c.take(k).is_some() { return no("a joint knows its way", "animate(j,to=90)"); } }
        for k in ["axis", "at"] { if c.take(k).is_some() { return no("a joint has its axis from join", "animate(j,to=90)"); } }
        let to = c.take("to").ok_or(bad("where does it go?", "animate(j,to=90)")).and_then(|d| self.goal(j, d))?;
        let Some(s) = self.scenes.last_mut() else { return no("there is no scene yet", "put scene(...) before it") };
        let (from, until) = span(c, s.scene.long)?;
        s.scene.drives.extend(to.iter().enumerate().map(|(k, to)| Drive { joint: j as u32, value: k as u32, to: *to, from, until }));
        Ok(())
    }
    fn animate_bodies(&mut self, d: Datum, c: &mut Call) -> Done<()> {
        let mut l = vec![];
        bodies(d, &mut l);
        if l.is_empty() { return no(say!("there is no body in it"), usage(c)); }
        if c.take("to").is_some() { return no(say!("to= is for joints"), say!("say how far with x=, y= or z= in mm, or deg=")); }
        let Some(s) = self.scenes.last_mut() else { return no(say!("there is no scene yet"), say!("put scene(...) before it")) };
        let long = s.scene.long;
        let by = ["x", "y", "z"].map(|k| num(c, k).unwrap_or(0.0));
        let turn = num(c, "deg").unwrap_or(0.0);
        let axis = point(c, "axis")?;
        if turn == 0.0 && by == [0.0; 3] { return no(say!("it goes nowhere"), say!("say how far with x=, y= or z= in mm, or deg=")); }
        if axis == Some([0.0; 3]) { return no(say!("the axis has no direction"), "axis=Z"); }
        let at = point(c, "at")?;
        let (from, to) = span(c, long)?;
        s.moves.extend(l.into_iter().map(|g| (g, Move { body: Name { step: 0, piece: 0 }, from, to, by, turn, axis: axis.unwrap_or([0.0, 0.0, 1.0]), at })));
        Ok(())
    }
    /// What a film and a picture have in common.
    /// `ends` are the endings its file may have, with `|` between them.
    fn job(&mut self, c: &mut Call, ends: &str) -> Done<Job> {
        let bodies = what(c)?;
        let file = text(c, "file").unwrap_or_default();
        let end = ends.split('|').find(|e| file.to_lowercase().ends_with(&format!(".{e}"))).unwrap_or(ends.split('|').next().unwrap_or_default());
        let plain = !file.contains(['/', '\\']) && file.len() > end.len() + 1;
        if !plain || !file.to_lowercase().ends_with(&format!(".{end}")) { return no(format!("\"{file}\" is not a name for this file"), format!("such as \"part.{end}\", without a folder")); }
        if self.jobs.iter().map(|j| &j.file).chain(self.saves.iter().map(|s| &s.file)).any(|f| f.eq_ignore_ascii_case(&file)) { return no(format!("{file} is made twice"), "give each file its own name"); }
        let mut pic = self.pic.clone();
        format(c, &mut pic)?;
        for (g, coat) in &self.looks { if let Some(i) = place(g, &bodies) { pic.bodies.insert(name(i), *coat); } }
        for (g, l) in &self.labels { if let Some(i) = place(g, &bodies) { pic.labels.push(Label { body: name(i), ..l.clone() }); } }
        let name = { let s = file[..file.len() - end.len() - 1].replace(['_', '-'], " "); let mut l = s.chars(); l.next().map(|f| f.to_uppercase().chain(l).collect()).unwrap_or_default() };
        Ok(Job { file, bodies, pic, name, view: None, joints: self.joints.clone() })
    }
    // ---- joints ----
    fn joint(&self, d: Option<Datum>) -> Done<usize> {
        match d { Some(Datum::Thing(t)) if (t.id as usize) < self.joints.list.len() => Ok(t.id as usize), _ => no("this is not a joint", "j=join(arm,base,\"turns\")") }
    }
    fn join(&mut self, c: &mut Call) -> Done<Datum> {
        let side = |c: &mut Call, k: &str| { let mut l = vec![]; if let Some(d) = c.take(k) { bodies(d, &mut l); } if l.is_empty() { no("there is no body in it", usage(c)) } else { Ok(l) } };
        let (a, b) = (side(c, "a")?, side(c, "b")?);
        if let Some(g) = a.iter().find(|g| b.iter().any(|h| h.id == g.id)) { return no(format!("{} is on both sides", g.name.as_deref().unwrap_or("a body")), "join(what_moves,what_stays,\"turns\")"); }
        let mut kind = text(c, "kind").map_or(Ok(Kind::Rigid), |s| one(&KINDS, |s| ecad_say::plain!("there is no joint \"{s}\"").into(), &s))?;
        let pitch = num(c, "pitch");
        if let Kind::Screw { pitch: p } = &mut kind { *p = pitch.ok_or(bad("a screw needs its pitch", "pitch=0.7, for each turn in mm"))?; if *p == 0.0 { return no("the pitch is 0", "pitch=0.7, for each turn in mm"); } } else if pitch.is_some() { return no("only a screw has a pitch", "leave pitch= out, or kind \"screw\""); }
        let (at, axis) = (point(c, "at")?, point(c, "axis")?);
        if axis == Some([0.0; 3]) { return no("the axis has no direction", "axis=Z"); }
        let (lo, hi) = (num(c, "min"), num(c, "max"));
        if kind == Kind::Rigid && (lo.is_some() || hi.is_some() || axis.is_some()) { return no("a fixed joint does not move", "say how it moves: \"turns\", \"slides\", \"ball\", ..."); }
        if lo.is_some_and(|v| v > 0.0) || hi.is_some_and(|v| v < 0.0) { return no("as the bodies stand is 0, and that has to be allowed", "min= at most 0, max= at least 0"); }
        let called = |l: &[Given]| l[0].name.as_deref().unwrap_or("a body").to_string();
        let name = text(c, "name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("{} on {}", called(&a), called(&b)));
        self.joints.list.push(Join { a, b, kind, at, axis, lo, hi, name });
        Ok(Datum::Thing(Thing { kind: 0, id: self.joints.list.len() as u64 - 1 }))
    }
    /// The numbers that a joint goes to: one, or all that it has.
    fn goal(&self, j: usize, d: Datum) -> Done<Vec<f64>> {
        let q = &self.joints.list[j];
        let l = match d { Datum::Num(v) => vec![v], d => nums(&d).unwrap_or_default() };
        let most = q.kind.free();
        if most == 0 { return no(format!("{} is fixed", q.name), "give it a kind that moves"); }
        if l.is_empty() || l.len() > most { return no(format!("{} has {most} number{}", q.name, if most == 1 { "" } else { "s" }), if most == 1 { "to=45".to_string() } else { format!("to={}, in this order: {}", ["", "45", "[5,45]", "[5,5,45]"][most], q.kind.values().iter().map(|v| v.1).collect::<Vec<_>>().join(", ")) }); }
        if let Some((v, lo, hi)) = l.first().map(|v| (*v, q.lo, q.hi)) { if lo.is_some_and(|l| v < l) || hi.is_some_and(|h| v > h) { return no(format!("{} only goes from {} to {}", q.name, lo.map_or("anywhere".into(), |v| v.to_string()), hi.map_or("anywhere".into(), |v| v.to_string())), "stay within min= and max= of the joint"); } }
        if let Some(k) = self.joints.links.iter().find(|k| k.b == j) { return no(format!("{} follows {}", q.name, self.joints.list[k.a].name), "move that one"); }
        Ok(l)
    }
    fn clearance(&mut self, c: &mut Call) -> Done<()> {
        let j = { let d = c.take("j"); self.joint(d)? };
        let to = c.take("to").map(|d| self.goal(j, d)).transpose()?.unwrap_or_default();
        if to.is_empty() && self.joints.list[j].kind.free() == 0 { return no(format!("{} is fixed", self.joints.list[j].name), "give it a kind that moves"); }
        let gap = num(c, "gap").map(|v| within(v, "gap", 0.0, 20.0)).transpose()?;
        let steps = num(c, "steps").map_or(Ok(60.0), |v| within(v, "steps", 2.0, 2000.0))?.round() as usize;
        let mut l = vec![];
        if let Some(d) = c.take("what") { bodies(d, &mut l); } else { for g in self.joints.list.iter().flat_map(|j| j.a.iter().chain(&j.b)).chain(&self.joints.held) { if place(g, &l).is_none() { l.push(g.clone()); } } }
        self.checks.push((Check { joint: j, to, gap, steps, joints: self.joints.clone() }, l));
        Ok(())
    }
    fn cable(&mut self, c: &mut Call) -> Done<()> {
        let one_body = |c: &mut Call, k: &str| { let mut l = vec![]; if let Some(d) = c.take(k) { bodies(d, &mut l); } if l.len() == 1 { Ok(l.remove(0)) } else { no(say!("{k} has to be one body"), c.usage()) } };
        let ends = [one_body(c, "a")?, one_body(c, "b")?];
        let there = |c: &mut Call, k: &str| point(c, k)?.ok_or_else(|| (say!("where is {k}?"), say!("{k}=[x,y,z], a place on its body")));
        let (at, end) = (there(c, "at")?, there(c, "end")?);
        let way = |c: &mut Call, k: &str| -> Done<Option<[f64; 3]>> { let v = point(c, k)?; if v == Some([0.0; 3]) { return no(say!("{k} has no direction"), say!("{k}=Z, the way out of the plug")); } Ok(v.map(|v| { let n = v.iter().map(|x| x * x).sum::<f64>().sqrt(); v.map(|x| x / n) })) };
        let (out, back) = (way(c, "out")?, way(c, "back")?);
        let mut by = vec![];
        if let Some(d) = c.take("by") {
            let Datum::List(l) = d else { return no(say!("by= wants places"), "by=[[x,y,z],[x,y,z]]") };
            for d in &l { let Some([x, y, z]) = nums(d).and_then(|l| <[f64; 3]>::try_from(l).ok()) else { return no(say!("by= wants places"), "by=[[x,y,z],[x,y,z]]") }; by.push([x, y, z]); }
        }
        let sort = text(c, "kind").map_or(Ok(Sort::Cable), |s| one(&[("cable", 0), ("bundle", 1), ("hose", 2), ("pipe", 3)], |s| say!("there is no kind \"{s}\""), &s).map(|i: usize| [Sort::Cable, Sort::Bundle, Sort::Hose, Sort::Pipe][i].clone()))?;
        let mut more = |k: &str, lo: f64, hi: f64| num(c, k).map(|v| within(v, k, lo, hi)).transpose();
        let (d, wires, bend, gap, long, wall) = (more("d", 0.2, 500.0)?, more("wires", 1.0, 200.0)?, more("bend", 0.1, 5000.0)?, more("gap", 0.0, 100.0)?, more("long", 1.0, 1e5)?, more("wall", 0.05, 100.0)?);
        if wires.is_some() && !sort.wired() { return no(say!("only a cable or a bundle has wires"), say!("leave wires= out")); }
        let n = self.joints.cables.len() + 1;
        let name = text(c, "name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| if n == 1 { sort.name().into() } else { format!("{} {n}", sort.name()) });
        if let Some(d) = c.take("what") { bodies(d, &mut self.beside_cables); }
        let mut stops = vec![Stop { id: 1, on: 0, at, way: out, ..Stop::default() }];
        for (i, p) in by.into_iter().enumerate() { stops.push(Stop { id: i as u32 + 3, on: 0, at: p, ..Stop::default() }); }
        stops.push(Stop { id: 2, on: 1, at: end, way: back, ..Stop::default() });
        let wires = (0..wires.unwrap_or(0.0).round() as usize).map(|i| Wire { name: format!("{}", i + 1), color: COLORS[i % (COLORS.len() - 1)].0.into(), ..Wire::default() }).collect();
        let d = d.or((!sort.wired()).then_some(6.0));
        self.joints.cables.push(Lay { cable: Cable { name, stops, wires, d, bend, long, gap: gap.unwrap_or(1.0), wall: wall.unwrap_or(1.0), sort, ..Cable::default() }, ends });
        Ok(())
    }
    /// A gap that is watched: a place on a face of each body, and what may be between them.
    fn stackup(&mut self, c: &mut Call) -> Done<()> {
        let one_body = |c: &mut Call, k: &str| { let mut l = vec![]; if let Some(d) = c.take(k) { bodies(d, &mut l); } if l.len() == 1 { Ok(l.remove(0)) } else { no(say!("{k} has to be one body"), c.usage()) } };
        let ends = [one_body(c, "a")?, one_body(c, "b")?];
        let there = |c: &mut Call, k: &str| point(c, k)?.ok_or_else(|| (say!("where is {k}?"), say!("{k}=[x,y,z], a place in the middle of a face of its body")));
        let at = [there(c, "at")?, there(c, "end")?];
        let mut more = |k: &str, lo: f64, hi: f64| num(c, k).map(|v| within(v, k, lo, hi)).transpose();
        let (min, max, out) = (more("min", -1e5, 1e5)?, more("max", -1e5, 1e5)?, more("out", 0.0, 999.0)?);
        if min.zip(max).is_some_and(|(l, h)| l > h) { return no(say!("min= is more than max="), say!("say the smaller one in min=")); }
        let called = |g: &Given| g.name.clone().unwrap_or_else(|| "Part".into());
        let name = text(c, "name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("{} to {}", called(&ends[0]), called(&ends[1])));
        self.joints.gaps.push(crate::joints::Watch { name, ends, at, min, max, out: out.filter(|o| *o > 0.0) });
        Ok(())
    }
    fn assembly(&mut self, c: &mut Call) -> Done<()> {
        let j = self.job(c, "cad")?;
        self.saves.push(Save { name: text(c, "name").unwrap_or(j.name), file: j.file, bodies: j.bodies, pic: j.pic, joints: j.joints, robot: None });
        Ok(())
    }
    fn robot(&mut self, c: &mut Call) -> Done<()> {
        let free = matches!(c.take("free"), Some(Datum::Bool(true)));
        let j = self.job(c, "urdf|sdf|xml")?;
        // the ending says for which simulator
        let form = match j.file.to_lowercase().rsplit('.').next() { Some("sdf") => app_robot::Form::Sdf, Some("xml") => app_robot::Form::Mjcf, _ => app_robot::Form::Urdf };
        self.saves.push(Save { name: text(c, "name").unwrap_or(j.name), file: j.file, bodies: j.bodies, pic: j.pic, joints: j.joints, robot: Some((form, free)) });
        Ok(())
    }

    fn film(&mut self, c: &mut Call) -> Done<()> {
        let mut j = self.job(c, "mp4")?;
        if let Some(n) = text(c, "name") { j.name = n; }
        let style = text(c, "style").map(|s| one(&Style::ALL.map(|s| (s.called(), s)), |s| say!("there is no style \"{s}\""), &s)).transpose()?;
        if style.is_some() && !self.scenes.is_empty() { return no("the film has scenes of its own already", "leave style= out, or the scenes"); }
        if style == Some(Style::Short) && j.pic.size == Size::Screen { j.pic.upright = true; }
        let mut scenes = vec![];
        for s in std::mem::take(&mut self.scenes) {
            let of = |g: &Given| place(g, &j.bodies).map(name).ok_or_else(|| bad(format!("{} moves, but is not in the film", g.name.as_deref().unwrap_or("a body")), "add it to film([...])"));
            let moves = s.moves.iter().map(|(g, m)| Ok(Move { body: of(g)?, ..*m })).collect::<Done<_>>()?;
            // what is not in the film is hidden anyway
            let hide = s.hide.iter().filter_map(|g| of(g).ok()).collect();
            scenes.push(Scene { moves, hide, ..s.scene });
        }
        // nothing was said: the part as it sells best
        let style = style.or(scenes.is_empty().then_some(Style::Launch));
        j.pic.reel = Reel { style, scenes, clips: j.pic.reel.clips, voices: j.pic.reel.voices, ..Reel::default() };
        j.pic.reel.tidy();
        j.pic.film = 6;
        if style == Some(Style::Launch) && self.lit == [false; 2] { (j.pic.light, j.pic.ground) = (Light::Studio, Ground::Dark); }
        self.jobs.push(j);
        Ok(())
    }
    fn picture(&mut self, c: &mut Call) -> Done<()> {
        let mut j = self.job(c, "png")?;
        j.view = Some(c.take("view").map_or(Ok(Eye::default()), |d| eye(&d, "view"))?);
        self.jobs.push(j);
        Ok(())
    }
}

impl World for Studio {
    fn words(&self) -> &'static Words { if self.here.is_some() { &HERE } else { &WORDS } }
    fn call(&mut self, c: Call) -> Result<Datum, Refusal> {
        self.obey(c).map_err(|(what, fix)| { let plain = (what.english().into(), fix.english().into()); self.wrong = Some((what, fix)); plain })
    }
    fn show(&mut self, t: Thing, _: bool) -> String { self.joints.list.get(t.id as usize).map_or(String::new(), |j| j.name.clone()) }
}
impl Studio {
    fn obey(&mut self, mut c: Call) -> Done<Datum> {
        let word = c.word();
        match word {
            "look" => {
                let (l, surface, color) = (what(&mut c)?, text(&mut c, "surface").unwrap_or_default(), text(&mut c, "color"));
                let coat = coat(&surface, color.as_deref())?;
                let (who, skin) = (l.iter().map(|g| g.name.as_deref().map_or(say!("it"), |n| Said::name(n.to_string()))).collect::<Vec<_>>(), Said::known(coat.skin.says()));
                let says = if coat.skin.tinted() { say!("{} {skin}", Said::known(coat.tint.called())) } else { skin };
                self.told(|| Said::join(who, ", ").then(says, ": "));
                self.looks.extend(l.into_iter().map(|g| (g, coat)));
            }
            "ready_look" => {
                let s = text(&mut c, "name").unwrap_or_default();
                let l = Look::named(&s).ok_or_else(|| {
                    // those that sound alike come first
                    let near: Vec<_> = Look::all().filter(|l| !s.trim().is_empty() && format!("{} {}", l.2.name, l.2.also).to_lowercase().contains(&s.trim().to_lowercase())).map(|l| format!("\"{}\"", l.2.name)).collect();
                    (say!("there is no ready look \"{s}\""), say!("use {}", if near.is_empty() { Look::all().map(|l| format!("\"{}\"", l.2.name)).collect::<Vec<_>>().join(", ") } else { near.join(", ") }))
                })?;
                let turn = num(&mut c, "turn").map_or(Ok(Look::YAW), |v| within(v, "turn", -360.0, 360.0))?;
                self.lit = [true; 2];
                l.put(&mut self.pic, 1.0, turn);
                // how large the part is nobody knows yet: what gets soft is said with `lens`
                self.pic.deep = 0.0;
            }
            "light" => {
                self.lit[0] = true;
                // the lamps of `Pic::SETUPS` can be called by name, and moved after that like all of one's own
                let list: Vec<(&str, (Light, usize))> = LIGHTS.iter().map(|l| (l.0, (l.1, 0))).chain(Pic::SETUPS.iter().enumerate().map(|(i, s)| (*s, (Light::Own, i)))).collect();
                let (light, setup) = one(&list, |s| say!("there is no light \"{s}\""), &text(&mut c, "name").unwrap_or_default())?;
                if light == Light::Own { let (turn, up, wide, warm) = (self.pic.turn, self.pic.up, self.pic.wide, self.pic.warm); self.pic.set_up(setup); if setup == 0 { (self.pic.turn, self.pic.up, self.pic.wide, self.pic.warm) = (turn, up, wide, warm); } }
                self.pic.light = light;
                self.pic.power = num(&mut c, "power").map_or(Ok(100.0), |v| within(v, "power", 5.0, 800.0))?;
                let own = ["turn", "up", "wide", "warm", "tall", "fill"].map(|k| num(&mut c, k));
                let tone = tone(&mut c)?;
                if self.pic.light != Light::Own && (tone.is_some() || own.iter().any(Option::is_some)) { return no(say!("only your own light can be moved"), "light(\"own\",turn=-140,up=48)"); }
                let [turn, up, wide, warm, tall, fill] = own;
                let l = lamp(self.pic.lamp(0), [turn, up, wide, warm, tall])?;
                self.pic.alter_lamp(0, |k| *k = Lamp { tone, ..l });
                if let Some(v) = fill { self.pic.fill = within(v, "fill", 0.0, 100.0)?; }
            }
            "label" => self.label(&mut c)?,
            "music" => self.music(&mut c)?,
            "lamp" => {
                if self.pic.light != Light::Own { return no(say!("another lamp stands only beside your own light"), say!("light(\"own\") before it")); }
                if self.pic.lamp_count() >= Pic::LAMPS { return no(say!("there are {} lamps already", Pic::LAMPS), say!("make one of them wider or stronger")); }
                let mut l = lamp(Lamp::default(), ["turn", "up", "wide", "warm", "tall"].map(|k| num(&mut c, k)))?;
                if let Some(v) = num(&mut c, "power") { l.power = within(v, "power", 1.0, 1000.0)?; }
                l.tone = tone(&mut c)?;
                self.pic.lamps.push(l);
            }
            "ground" => {
                self.lit[1] = true;
                let s = text(&mut c, "name").unwrap_or_default();
                self.pic.ground = match app_picture::looks::color(&s) {
                    Some(p) => { self.pic.paint = p; Ground::Color }
                    None => one(&GROUNDS, |s| say!("there is no ground \"{s}\""), &s).map_err(|e| (e.0, say!("use {}, a color such as {}, or {}", names(&GROUNDS), "\"#c25a30\"", colors())))?,
                };
                self.pic.shine = num(&mut c, "shine").map(|v| within(v, "shine", 0.0, 100.0)).transpose()?;
            }
            "lens" => { self.pic.lens = within(num(&mut c, "mm").unwrap_or(50.0), "mm", 16.0, 300.0)?; self.pic.deep = num(&mut c, "deep").map_or(Ok(0.0), |v| within(v, "deep", 0.1, 10000.0))?; }
            "scene" => self.scene(&mut c)?,
            "clip" => self.clip(&mut c)?,
            "voice" => self.voice(&mut c)?,
            "animate" => self.animate(&mut c)?,
            "join" => return self.join(&mut c),
            "hold" => for d in std::mem::take(&mut c.rest) { bodies(d, &mut self.joints.held); },
            "couple" => {
                let (a, b) = { let (a, b) = (c.take("a"), c.take("b")); (self.joint(a)?, self.joint(b)?) };
                let rate = match c.take("ratio") { Some(Datum::Text(s)) => Rate::Seen(Some(one(&TIES, |s| ecad_say::plain!("there is no link \"{s}\"").into(), &s)?)), Some(Datum::Num(v)) => Rate::By(v), _ => Rate::Seen(None) };
                if a == b { return no("a joint cannot follow itself", "couple(j1,j2,ratio=-2)"); }
                for j in [a, b] { if self.joints.list[j].kind.free() == 0 { return no(format!("{} is fixed", self.joints.list[j].name), "give it a kind that moves"); } }
                if rate == Rate::By(0.0) { return no("the ratio is 0", "how far the second one goes when the first goes 1, below 0 for the other way"); }
                self.joints.links.push(Tie { a, b, rate });
            }
            "drive" => {
                let j = { let d = c.take("j"); self.joint(d)? };
                let to = c.take("to").map(|d| self.goal(j, d)).transpose()?.unwrap_or_default();
                self.joints.set.push((j, to));
            }
            "clearance" => self.clearance(&mut c)?,
            "cable" => self.cable(&mut c)?,
            "stackup" => self.stackup(&mut c)?,
            "assembly" => self.assembly(&mut c)?,
            "robot" => self.robot(&mut c)?,
            "hide" => {
                let mut l = vec![];
                for d in std::mem::take(&mut c.rest) { bodies(d, &mut l); }
                let Some(s) = self.scenes.last_mut() else { return no(say!("there is no scene yet"), say!("put scene(...) before it")) };
                s.hide.extend(l);
            }
            "film" | "picture" if self.here.is_some() => self.set_up(&mut c, word == "film")?,
            "film" => self.film(&mut c)?,
            _ => self.picture(&mut c)?,
        }
        let (n, lamps) = (self.scenes.len(), self.pic.lamp_count());
        if word != "look" {
            self.told(|| match word {
                "light" => say!("The light is set"), "ready_look" => say!("The look is set"), "label" => say!("It is on the part"), "lamp" => say!("Lamp {lamps} is there"), "ground" => say!("The ground is set"), "lens" => say!("The lens is set"), "music" => say!("The music is there. The saved video has it"),
                "scene" | "clip" => say!("Scene {n} is there"), "voice" => say!("It is spoken in scene {n}"), "animate" => say!("It moves in scene {n}"), "hide" => say!("Hidden in scene {n}"),
                "film" => say!("The video is set. Save video makes the file"), _ => say!("The picture is set. Save picture makes the file"),
            });
        }
        Ok(Datum::None)
    }
}
