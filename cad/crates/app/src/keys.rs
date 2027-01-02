//! The keys of the tools, and what becomes of them when somebody moves one. A rule says which tool belongs on which
//! key, and it counts in every place that has this tool. If the key is taken, the two trade places.
use ecad_say::{Said, say};
use crate::app::{App, KeyPage, Sheet};
use crate::sketch::DRAW;
use crate::table::TOOLS;
use std::cell::RefCell;
use std::collections::HashMap;

/// What is on a key: the key it came with, a picture, a name, and what it does.
pub type OnKey = (&'static str, &'static str, Said, Said);
/// What has a key without standing in the strip of tools.
const PART: &[OnKey] = &[
    ("S", "search", say!("Quick"), say!("Often used tools and the search, at the pointer")), ("L", "line", say!("Line"), say!("Starts a sketch and draws lines")), ("C", "circle", say!("Circle"), say!("Starts a sketch and draws a circle")),
    ("R", "rect", say!("Rectangle"), say!("Starts a sketch and draws a rectangle")), ("A", "material", say!("Material"), say!("What the part is made of, and its colour")), ("V", "eye", say!("Hide"), say!("Hides what is picked. With nothing picked: shows or hides the planes")),
    ("N", "straight", say!("Look at it"), say!("Looks straight at what is picked")), ("Shift A", "all", say!("All tools"), say!("Every tool on one sheet")),
];
const SKETCH: &[OnKey] = &[("S", "search", say!("Quick"), say!("The search, at the pointer")), ("E", "extrude", say!("Extrude"), say!("Pulls the drawn shape up into a solid")), ("V", "eye", say!("Constraints"), say!("Shows or hides the signs of the constraints")), ("N", "straight", say!("Look at it"), say!("Looks straight at the drawing again"))];

/// Tools that had another name before. Rules that were made then still count.
const ONCE: &[(&'static str, &'static str)] = &[
    (ecad_say::code("Round"), ecad_say::code("Fillet")), (ecad_say::code("Block"), ecad_say::code("Box")), (ecad_say::code("Ball"), ecad_say::code("Sphere")), (ecad_say::code("Ring"), ecad_say::code("Torus")), (ecad_say::code("Sheet"), ecad_say::code("Base flange")), (ecad_say::code("Unfold"), ecad_say::code("Flat pattern")), (ecad_say::code("Sew"), ecad_say::code("Stitch")), (ecad_say::code("Strip"), ecad_say::code("Ruled surface")), (ecad_say::code("Pull"), ecad_say::code("Press pull")),
    (ecad_say::code("Base picture"), ecad_say::code("Canvas")), (ecad_say::code("Size"), ecad_say::code("Dimension")), (ecad_say::code("Helper line"), ecad_say::code("Construction line")), (ecad_say::code("Rules"), ecad_say::code("Constraints")),
];

/// Everything there is in one place of the program, with a key or without.
pub fn all(sketch: bool) -> Vec<OnKey> {
    if sketch { DRAW.iter().map(|p| (p.key, p.icon, p.name.clone(), p.say.clone())).chain(SKETCH.iter().cloned()).collect() } else { TOOLS.iter().map(|q| (q.key, q.icon, q.name.clone(), q.say.clone())).chain(PART.iter().cloned()).collect() }
}
/// A letter, with Shift or without. Only these can be moved.
fn letter(k: &str) -> bool { let l = k.strip_prefix("Shift ").unwrap_or(k); l.len() == 1 && l.chars().all(|c| c.is_ascii_uppercase()) }

/// Where the keys of one place are after some of them were moved.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Moved {
    /// From the key something came with to the one it is on now, and back.
    out: HashMap<String, String>, back: HashMap<String, String>,
    /// What came without a key, and the one it was given: written as if it had come with it.
    given: Vec<(String, String)>,
}
impl Moved {
    pub fn of(rules: &[(String, String)], sketch: bool) -> Self {
        let l = all(sketch);
        let mut m = Moved::default();
        for (name, to) in rules.iter().filter(|r| letter(&r.1)) {
            let name = ONCE.iter().find(|o| o.0 == name).map_or(&name[..], |o| o.1);
            let Some(q) = l.iter().find(|k| k.2 == name) else { continue };
            let other = m.came(to).to_string();
            let own = if q.0.is_empty() { m.given(q.2.english()).map(str::to_string) } else { Some(q.0.to_string()) };
            if let Some(d) = own {
                let from = m.now(&d).to_string();
                if from != *to { m.put(&d, to); m.put(&other, &from); }
            } else if !l.iter().any(|k| k.0 == other) && !m.given.iter().any(|g| g.1 == other) { m.given.push((q.2.english().to_string(), other)); }
        }
        m
    }
    fn put(&mut self, came: &str, now: &str) {
        if came == now { self.out.remove(came); self.back.remove(now); } else { self.out.insert(came.into(), now.into()); self.back.insert(now.into(), came.into()); }
    }
    /// The key that something is on now, by the one it came with.
    pub fn now<'a>(&'a self, k: &'a str) -> &'a str { self.out.get(k).map_or(k, |s| s) }
    /// The key that something came with, by the one it is on now.
    pub fn came<'a>(&'a self, k: &'a str) -> &'a str { self.back.get(k).map_or(k, |s| s) }
    pub fn given(&self, name: &str) -> Option<&str> { self.given.iter().find(|g| g.0 == name).map(|g| &g.1[..]) }
    /// What a key does now.
    pub fn on(&self, sketch: bool, k: &str) -> Option<OnKey> {
        let d = self.came(k);
        let new = self.given.iter().find(|g| g.1 == d).map(|g| g.0.clone());
        all(sketch).into_iter().find(|q| match &new { Some(n) => q.2 == *n, None => q.0 == d && !d.is_empty() })
    }
    /// What has no key.
    pub fn bare(&self, sketch: bool) -> Vec<OnKey> { all(sketch).into_iter().filter(|q| q.0.is_empty() && self.given(q.2.english()).is_none()).collect() }
}

// Everything that shows a key asks here how it is called now. Set before a view is built.
thread_local! { static HERE: RefCell<Moved> = RefCell::default(); }
pub fn show_for(m: &Moved) { HERE.with(|h| if *h.borrow() != *m { *h.borrow_mut() = m.clone(); }); }
/// A key as it is now.
pub fn shown(k: &str) -> String { HERE.with(|h| h.borrow().now(k).to_string()) }
/// The key of a tool, also if it came without one. `shown` says where it is now.
pub fn of(key: &str, name: &str) -> String { if key.is_empty() { HERE.with(|h| h.borrow().given(name).unwrap_or("").to_string()) } else { key.into() } }
/// The same in a sentence, where keys stand between two stars: "**N** looks at it".
pub fn said(s: impl ecad_say::Say) -> String { let s = app_ui::tongue::shown(&s); s.split("**").enumerate().map(|(i, w)| if i % 2 == 1 && letter(w) { format!("**{}**", shown(w)) } else if i % 2 == 1 { format!("**{w}**") } else { w.to_string() }).collect() }

impl App {
    /// The keys of the place one is in.
    /// While a form is shaped they stay as they are: its tools have few, and none of them can be moved.
    pub fn moved(&self) -> &Moved { &self.moved[if self.shaping().is_some() { 2 } else { self.session().is_some() as usize }] }
    /// After a rule came or went, and at the start.
    pub fn keys_changed(&mut self) { self.moved = [Moved::of(&self.set.keys, false), Moved::of(&self.set.keys, true), Moved::default()]; self.dirty = true; }
    /// Runs what came without a key and was given this one.
    pub fn given_key(&mut self, came: &str) -> bool {
        let Some(name) = self.moved().given.iter().find(|g| g.1 == came).map(|g| g.0.clone()) else { return false };
        if self.session().is_some() { if let Some(p) = DRAW.iter().find(|p| p.name == name) { self.pencil(Some(p.id)); } } else if let Some(q) = TOOLS.iter().find(|q| q.name == name) { self.start(q.id); }
        true
    }

    // ---- the page ----
    pub fn open_keys(&mut self) { self.keys = KeyPage { sketch: self.session().is_some(), ..Default::default() }; (self.menu, self.ring, self.sheet) = (None, None, Some(Sheet::Keys)); self.dirty = true; }
    /// On that page a key says what it does instead of doing it.
    pub fn key_seen(&mut self, k: &str) -> bool {
        if k == "Space" { return self.key_hit(k.into()); }
        if !letter(k) { return false; }
        self.keys.shift = k.len() > 1;
        self.key_hit(k.into())
    }
    /// A key of the page, clicked or pressed. If something is looking for a new key, it is this one.
    pub fn key_hit(&mut self, k: String) -> bool {
        self.dirty = true;
        (self.keys.news, self.keys.over) = (None, None);
        let go = self.keys.moving.take().filter(|_| k != "Space");
        if let Some((name, from)) = go && from != k {
            let was = self.moved[self.keys.sketch as usize].on(self.keys.sketch, &k).map(|q| q.2);
            self.new_rule(&name, &k, was.map(|w| say!(", {w} on {from}")));
        }
        self.keys.cur = Some(k);
        true
    }
    pub fn new_rule(&mut self, name: &str, to: &str, more: Option<Said>) {
        self.set.keys.push((name.into(), to.into()));
        self.keys_changed();
        self.keep_settings();
        self.keys.news = Some(say!("{name} is on {to} now{}", more.unwrap_or_default()));
    }
    /// Takes the last move back, or all of them.
    pub fn old_keys(&mut self, all: bool) {
        if all { self.set.keys.clear(); } else { self.set.keys.pop(); }
        self.keys_changed();
        self.keep_settings();
        (self.keys.cur, self.keys.moving, self.keys.news) = (None, None, all.then(|| say!("All keys are as they came")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(l: &[(&str, &str)]) -> Vec<(String, String)> { l.iter().map(|r| (r.0.to_string(), r.1.to_string())).collect() }
    fn name(m: &Moved, sketch: bool, k: &str) -> Said { m.on(sketch, k).map_or(Said::default(), |q| q.2) }

    #[test]
    fn a_taken_key_is_traded() {
        let m = Moved::of(&rules(&[("Extrude", "X")]), false);
        assert_eq!((name(&m, false, "X"), name(&m, false, "E")), ("Extrude".into(), "Section".into()));
        assert_eq!((m.now("E"), m.came("X"), m.now("H")), ("X", "E", "H"));
        // a free key: the old one is free then
        let m = Moved::of(&rules(&[("Hole", "B")]), false);
        assert_eq!((name(&m, false, "B"), name(&m, false, "H")), ("Hole".into(), "".into()));
        // there and back again is as if nothing had happened
        assert_eq!(Moved::of(&rules(&[("Extrude", "X"), ("Extrude", "E")]), false), Moved::default());
    }

    #[test]
    fn a_rule_counts_wherever_the_tool_is() {
        // also one from before the tool got its name
        for n in ["Fillet", "Round"] { for s in [false, true] { assert_eq!(name(&Moved::of(&rules(&[(n, "B")]), s), s, "B"), "Fillet"); } }
        // a sketch has no holes
        assert_eq!(Moved::of(&rules(&[("Hole", "B")]), true), Moved::default());
        // a mirror has a key on the part and none in a sketch
        let r = rules(&[("Mirror", "K")]);
        assert_eq!((name(&Moved::of(&r, false), false, "K"), name(&Moved::of(&r, true), true, "K")), ("Mirror".into(), "Mirror".into()));
        assert_eq!(name(&Moved::of(&r, false), false, "Shift M"), "");
    }

    #[test]
    fn an_old_name_leads_to_a_tool_that_is_there() {
        let names: Vec<String> = [false, true].into_iter().flat_map(all).map(|q| q.2.english().to_string()).collect();
        for (old, new) in ONCE { assert!(!names.iter().any(|n| n == old) && names.iter().any(|n| n == new), "{old}, {new}"); }
    }

    #[test]
    fn a_tool_without_a_key_gets_one() {
        let m = Moved::of(&rules(&[("Split", "K")]), false);
        assert_eq!((name(&m, false, "K"), m.given("Split")), ("Split".into(), Some("K")));
        assert!(m.bare(false).iter().all(|q| q.2 != "Split") && m.bare(false).iter().any(|q| q.2 == "Loft"));
        // and it can move on, also to a taken key
        let m = Moved::of(&rules(&[("Split", "K"), ("Split", "E")]), false);
        assert_eq!((name(&m, false, "E"), name(&m, false, "K")), ("Split".into(), "Extrude".into()));
        // a taken key is not given away
        assert_eq!(Moved::of(&rules(&[("Split", "E")]), false), Moved::default());
        // nothing but letters
        assert_eq!(Moved::of(&rules(&[("Extrude", "Enter"), ("Extrude", "Ctrl Z"), ("Extrude", "")]), false), Moved::default());
    }

    #[test]
    fn nothing_is_ever_lost() {
        let mut r = 7u64;
        let mut next = |n: usize| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; (r % n as u64) as usize };
        for round in 0..60 {
            let s = round % 2 == 1;
            let l = all(s);
            let mut list = vec![];
            for _ in 0..40 {
                let to = format!("{}{}", if next(3) == 0 { "Shift " } else { "" }, (b'A' + next(26) as u8) as char);
                list.push((l[next(l.len())].2.english().to_string(), to));
                let m = Moved::of(&list, s);
                // everything that came with a key is on exactly one, and it is found there
                let mut seen = std::collections::HashSet::new();
                for q in &l {
                    let Some(d) = (if q.0.is_empty() { m.given(q.2.english()) } else { Some(q.0) }) else { continue };
                    let k = m.now(d);
                    assert!(seen.insert(k.to_string()), "{k} has two meanings after {list:?}");
                    assert_eq!(name(&m, s, k), q.2, "after {list:?}");
                }
            }
        }
    }

    #[test]
    fn what_is_shown_goes_along() {
        show_for(&Moved::of(&rules(&[("Extrude", "X"), ("Split", "K")]), false));
        assert_eq!((shown("E"), shown("Ctrl E"), of("", "Split"), of("", "Loft"), of("H", "Hole")), ("X".into(), "Ctrl E".into(), "K".into(), String::new(), "H".into()));
        assert_eq!(said("**E** pulls it up. **Click** a shape, or **X** to cut"), "**X** pulls it up. **Click** a shape, or **E** to cut");
        show_for(&Moved::default());
        assert_eq!(shown("E"), "E");
    }

    #[test]
    fn every_key_says_what_it_does() {
        let m = Moved::default();
        for q in TOOLS.iter().filter(|q| !q.key.is_empty()) { assert_eq!(name(&m, false, q.key), q.name); }
        for q in DRAW.iter().filter(|q| !q.key.is_empty()) { assert_eq!(name(&m, true, q.key), q.name); }
        // what stands in the lists beside the tools must not hide a tool
        for k in PART { assert!(TOOLS.iter().all(|q| q.key != k.0 && q.name != k.2), "{} has two meanings", k.0); }
        for k in SKETCH { assert!(DRAW.iter().all(|q| q.key != k.0 && q.name != k.2), "{} has two meanings", k.0); }
        assert!(m.on(false, "Z").is_none() && m.on(false, "Shift Q").is_none() && m.on(false, "").is_none());
    }
}
