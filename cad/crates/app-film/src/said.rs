//! The other way round: the pictures and the film of a part in the words of a script, so that both can be read, copied and
//! typed on. Typed again, the lines make the same picture; what has no words is told as a remark.
use crate::words::{COMES, GROUNDS, INKS, LIGHTS, PLACES, QUALITIES, SIDES, STARTS, VIEWS};
use app_doc::Body as Name;
use app_picture::looks::{Look, color_name};
use app_doc::pic::{Coat, Ground, Ink, Light, Pic, Size};
use app_doc::reel::{Come, Cut, Eye, Pace, Place, Scene, Show};

/// A line, and the scene that it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line { pub text: String, pub scene: Option<usize> }

/// A plain number, short.
fn n(v: f64) -> String { format!("{}", (v * 1e4).round() / 1e4 + 0.0) }
fn row(l: &[f64]) -> String { format!("[{}]", l.iter().map(|v| n(*v)).collect::<Vec<_>>().join(",")) }
/// In quotes. A sign that would end them early becomes one that looks the same.
fn quoted(s: &str) -> String { format!("\"{}\"", s.replace('"', "”").replace('\\', "/").replace(['\n', '\r'], " ")) }
fn word<T: PartialEq>(l: &[(&'static str, T)], v: &T) -> &'static str { l.iter().find(|k| k.1 == *v).map_or("", |k| k.0) }
fn eye(e: &Eye) -> String {
    if e.look.is_none() && let Some(v) = VIEWS.iter().find(|v| v.1[..3] == [e.turn, e.tilt, e.zoom]) { return format!("\"{}\"", v.0); }
    let mut l = vec![e.turn, e.tilt];
    if e.zoom != 1.0 || e.look.is_some() { l.push(e.zoom); }
    l.extend(e.look.iter().flatten());
    row(&l)
}
/// How soft it gets behind if nothing is said about it.
fn usual_blur(e: &Eye) -> f64 { if e.look.is_some() { return 0.0; } VIEWS.iter().find(|v| v.1[..3] == [e.turn, e.tilt, e.zoom]).map_or(0.0, |v| v.1[3]) }

/// `holds` are the bodies of each variable of the script, `shown` those that can be seen, `scenes` those made by hand, and
/// `from` is where a picture is taken from. `plain` is the surface of a body that nobody has chosen one for, nothing if it has no words, and whether it is its own.
pub fn said(pic: &Pic, scenes: &[Scene], from: Option<Eye>, holds: &[(String, Vec<Name>)], shown: &[Name], file: &str, plain: &dyn Fn(Name) -> (Option<Coat>, bool)) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    let put = |out: &mut Vec<Line>, text: String| out.push(Line { text, scene: None });
    let vars: Vec<&(String, Vec<Name>)> = holds.iter().filter(|h| h.1.iter().any(|b| shown.contains(b))).collect();
    let all = |l: &[&str]| if let [one] = l { (*one).to_string() } else { format!("[{}]", l.join(",")) };
    let every = all(&vars.iter().map(|h| &*h.0).collect::<Vec<_>>());

    // surfaces, those that are the same in one line
    let mut coats: Vec<(Coat, Vec<&str>)> = vec![];
    let mut lost = 0;
    for h in &vars {
        let of = |b: &Name| pic.on(b, plain(*b).1);
        let c = h.1.first().and_then(|b| of(b).or_else(|| plain(*b).0));
        lost += h.1.iter().filter(|b| { let q = of(b).or_else(|| plain(**b).0); q.is_none() || q != c }).count();
        // what a script takes by itself needs no line
        let chosen = h.1.iter().any(|b| of(b).is_some());
        if let Some(c) = c.filter(|c| chosen || *c != crate::usual(Some(&h.0))) { match coats.iter_mut().find(|k| k.0 == c) { Some(k) => k.1.push(&h.0), None => coats.push((c, vec![&h.0])) } }
    }
    for (c, l) in &coats { put(&mut out, format!("look({},\"{}\"{})", all(l), c.skin.says(), if c.skin.tinted() { format!(",\"{}\"", c.tint.called()) } else { String::new() })); }
    if lost + pic.faces.len() > 0 { put(&mut out, "# Own colours, and surfaces of single faces, are only in the window".into()); }

    for l in &pic.labels {
        let Some(h) = vars.iter().find(|h| h.1.contains(&l.body)) else { continue };
        let mut a = vec![h.0.clone(), quoted(&l.art.name), match word(&SIDES, &l.front) { "" => row(&l.front), s => format!("\"{s}\"") }];
        if l.wide > 0.0 { a.push(format!("wide={}", n(l.wide))); }
        if l.turn != 0.0 { a.push(format!("turn={}", n(l.turn))); }
        if let Some(p) = &l.at { a.push(format!("at={}", row(p))); }
        if l.ink != Ink::Print { a.push(format!("finish=\"{}\"", word(&INKS, &l.ink))); }
        put(&mut out, format!("label({})", a.join(",")));
    }

    let ready = Look::all().find_map(|(_, _, l)| Some((l, l.of(pic)?)));
    if let Some((l, yaw)) = ready {
        put(&mut out, format!("ready_look(\"{}\"{})", l.name, if yaw == Look::YAW { String::new() } else { format!(",turn={}", n(yaw)) }));
    } else if pic.light == Light::Photo { put(&mut out, "# The photo that gives the light is only in the window".into()); } else {
        let mut l = format!("light(\"{}\"", word(&LIGHTS, &pic.light));
        if pic.power != 100.0 { l += &format!(",power={}", n(pic.power)); }
        let tone = |c: Option<[f64; 3]>| c.map_or(String::new(), |c| format!(",color=\"{}\"", color_name(c)));
        let tall = |v: f64| if v == 1.0 { String::new() } else { format!(",tall={}", n(v)) };
        if pic.light == Light::Own {
            l += &format!(",turn={},up={},wide={},warm={}{}{}", n(pic.turn), n(pic.up), n(pic.wide), n(pic.warm), tall(pic.tall), tone(pic.tone));
            if pic.fill != 20.0 { l += &format!(",fill={}", n(pic.fill)); }
        }
        put(&mut out, l + ")");
        if pic.light == Light::Own { for k in &pic.lamps { put(&mut out, format!("lamp({},{},power={},wide={},warm={}{}{})", n(k.turn), n(k.up), n(k.power), n(k.wide), n(k.warm), tall(k.tall), tone(k.tone))); } }
    }
    if ready.is_none() {
        let name = if pic.ground == Ground::Color { color_name(pic.paint) } else { word(&GROUNDS, &pic.ground).to_string() };
        put(&mut out, format!("ground(\"{name}\"{})", pic.shine.map_or(String::new(), |v| format!(",shine={}", n(v)))));
    }
    if ready.is_none() && pic.lens != 50.0 || pic.deep > 0.0 { put(&mut out, format!("lens({}{})", n(pic.lens), if pic.deep > 0.0 { format!(",deep={}", n(pic.deep)) } else { String::new() })); }

    let (w, h) = pic.points();
    let size = match pic.size { Size::Screen if pic.upright => ",size=\"phone\"".into(), Size::Screen => String::new(), Size::Square => ",size=\"square\"".into(), Size::A4 if !pic.upright => ",size=\"a4\"".into(), _ => format!(",size=[{w},{h}]") };
    let quality = match word(&QUALITIES, &pic.samples) { "" | "good" => String::new(), q => format!(",quality=\"{q}\"") };
    if pic.film == 0 {
        put(&mut out, format!("picture({every},\"{file}.png\"{}{size}{quality})", from.map_or(String::new(), |e| format!(",view={}", eye(&e)))));
        return out;
    }
    if let Some(m) = &pic.music { put(&mut out, format!("music({}{})", quoted(&m.name), if pic.loud != 80.0 { format!(",loud={}", n(pic.loud)) } else { String::new() })); }
    let style = pic.reel.style.filter(|_| pic.reel.scenes.is_empty());
    if style.is_none() { for (i, s) in scenes.iter().enumerate() { let old = i.checked_sub(1).map(|k| &scenes[k]); out.extend(scene(s, old, holds).into_iter().map(|text| Line { text, scene: Some(i) })); } }
    put(&mut out, format!("film({every},\"{file}.mp4\"{}{size}{quality})", style.map_or(String::new(), |s| format!(",style=\"{}\"", s.called()))));
    out
}

/// The words of a scene, and what is spoken in it.
fn written(s: &Scene, a: &mut Vec<String>) {
    if !s.title.is_empty() { a.push(format!("title={}", quoted(&s.title))); }
    if !s.say.is_empty() { a.push(format!("say={}", quoted(&s.say))); }
    if s.come != Come::Rise { a.push(format!("come=\"{}\"", word(&COMES, &s.come))); }
    if s.place != Place::Low { a.push(format!("place=\"{}\"", word(&PLACES, &s.place))); }
}
fn spoken(s: &Scene) -> Option<String> { let v = s.voice.as_ref()?; let mut a = vec![quoted(&v.sound)]; if v.at != 0.2 { a.push(format!("start={}", n(v.at))); } if v.loud != 100.0 { a.push(format!("loud={}", n(v.loud))); } Some(format!("voice({})", a.join(","))) }
fn clip(s: &Scene, q: &Show) -> Vec<String> {
    let mut a = vec![quoted(&q.clip), format!("long={}", n(s.long()))];
    if q.from != 0.0 { a.push(format!("at={}", n(q.from))); }
    if q.speed != 1.0 { a.push(format!("speed={}", n(q.speed))); }
    if q.whole { a.push("whole=True".into()); }
    if q.near != [1.0; 2] { a.push(format!("near={}", row(&q.near))); }
    if q.loud != 100.0 { a.push(format!("loud={}", n(q.loud))); }
    if !matches!(s.cut, Cut::Hard | Cut::On) { a.push(format!("start=\"{}\"", word(&STARTS, &s.cut))); }
    written(s, &mut a);
    std::iter::once(format!("clip({})", a.join(","))).chain(spoken(s)).collect()
}
fn scene(s: &Scene, old: Option<&Scene>, holds: &[(String, Vec<Name>)]) -> Vec<String> {
    if let Some(q) = &s.show { return clip(s, q); }
    let mut a = vec![n(s.long())];
    // without a view it is the same shot that goes on
    let same = s.cut == Cut::On && old.is_some_and(|o| o.to == s.from);
    if !same { a.push(format!("view={}", eye(&s.from))); }
    if (s.to.turn, s.to.tilt, s.to.zoom, s.to.look) != (s.from.turn, s.from.tilt, s.from.zoom, s.from.look) { a.push(format!("to={}", eye(&s.to))); }
    let moved = a.iter().any(|a| a.starts_with("to="));
    let from = if same { s.from.blur } else { usual_blur(&s.from) };
    if s.from.blur != from || s.to.blur != if moved { usual_blur(&s.to) } else { from } { a.push(if s.from.blur == s.to.blur { format!("blur={}", n(s.from.blur)) } else { format!("blur={}", row(&[s.from.blur, s.to.blur])) }); }
    let was = if s.cut == Cut::On { old.map_or(0.0, |o| o.apart[1]) } else { 0.0 };
    if s.apart != [was; 2] { a.push(format!("apart={}", row(&s.apart))); }
    if s.turn != 0.0 { a.push(format!("turn={}", n(s.turn))); }
    if s.cut != if same { Cut::On } else { Cut::Hard } { a.push(format!("start=\"{}\"", word(&STARTS, &s.cut))); }
    if (s.pace == Pace::Even) != (s.turn != 0.0) { a.push(format!("even={}", if s.pace == Pace::Even { "True" } else { "False" })); }
    written(s, &mut a);
    let mut out = vec![format!("scene({})", a.join(","))];
    out.extend(spoken(s));

    // a variable with several bodies says a movement of all of them once
    let mut done = vec![false; s.moves.len()];
    for i in 0..s.moves.len() {
        if done[i] { continue; }
        let m = s.moves[i];
        let Some((var, l)) = holds.iter().find(|h| h.1.contains(&m.body)) else { continue };
        for b in l { if let Some(k) = (i..s.moves.len()).find(|k| !done[*k] && app_doc::reel::Move { body: *b, ..m } == s.moves[*k]) { done[k] = true; } }
        let mut a = vec![var.clone()];
        for (k, v) in ["x", "y", "z"].iter().zip(m.by) { if v != 0.0 { a.push(format!("{k}={}", n(v))); } }
        if m.turn != 0.0 { a.push(format!("deg={}", n(m.turn))); if m.axis != [0.0, 0.0, 1.0] { a.push(format!("axis={}", row(&m.axis))); } if let Some(p) = m.at { a.push(format!("at={}", row(&p))); } }
        if m.to > m.from { if m.from > 0.0 { a.push(format!("start={}", n(m.from))); } if m.to < s.long() { a.push(format!("end={}", n(m.to))); } }
        out.push(format!("animate({})", a.join(",")));
    }
    let hide: Vec<&str> = holds.iter().filter(|h| h.1.iter().any(|b| s.hide.contains(b))).map(|h| &*h.0).collect();
    if !hide.is_empty() { out.push(format!("hide({})", hide.join(","))); }
    out
}
