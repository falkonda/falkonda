//! A product film of a part: scenes one after the other, each with its own way of the camera, parts that move, and words.
//! Places are said against the part, not in millimetres, so that a film still fits after the part has changed.
use crate::names::Body;
use crate::pic::Sound;
use crate::{choice, record};
use std::sync::Arc;

choice! {
    /// A film that makes itself from the part.
    #[derive(Copy, Eq, Hash)]
    pub enum Style { /** Dark, slow, near first. */ Launch = "launch", /** On white, everything seen once. */ Catalogue = "catalogue", /** The parts come apart and together again. */ Apart = "apart", /** Turns once and begins again without a jump. */ Turntable = "turntable", /** Upright and quick, for a phone. */ Short = "short" }
}
impl Style {
    pub const ALL: [Style; 5] = [Style::Launch, Style::Catalogue, Style::Apart, Style::Turntable, Style::Short];
    pub fn called(self) -> &'static str { match self { Style::Launch => "launch", Style::Catalogue => "catalogue", Style::Apart => "apart", Style::Turntable => "turntable", Style::Short => "short" } }
}

choice! {
    /// How a scene begins.
    #[derive(Copy, Eq)]
    pub enum Cut { /** At once. */ Hard = "cut", /** One picture melts into the next. */ Mix = "mix", /** Out of nothing: the colour of the ground. */ Fade = "fade", /** The camera goes on from where it stood. */ On = "on" }
}
choice! {
    /// How the camera goes.
    #[derive(Copy, Eq)]
    pub enum Pace { /** Starts and stops gently. */ Soft = "soft", /** Moves on evenly, as if it never stopped. */ Even = "even" }
}

record! {
    /// From where the part is seen: turned around it and tilted, in degrees. -90 is from the front.
    #[derive(Copy)]
    pub struct Eye {
        pub turn: f64 = -58.0, pub tilt: f64 = 24.0,
        /** 1: all of it is in the picture. 2: twice as near. */ pub zoom: f64 = 1.0,
        /** What is in the middle. Nothing: the middle of the part, or near to it the place with the most to see. */ pub look: Option<[f64; 3]> = None,
        /** How soft it gets in front and behind, 0 to 1. */ pub blur: f64 = 0.0,
    }
}
record! {
    /// A body goes somewhere, or turns around an axis, between two times of the scene. It stays there in the scenes after it.
    #[derive(Copy)]
    pub struct Move {
        pub body: Body = Body { step: 0, piece: 0 },
        /** In seconds from the beginning of the scene. The same twice: all of the scene. */ pub from: f64 = 0.0, pub to: f64 = 0.0,
        pub by: [f64; 3] = [0.0; 3],
        /** In degrees around `axis` through `at`. */ pub turn: f64 = 0.0, pub axis: [f64; 3] = [0.0, 0.0, 1.0], pub at: Option<[f64; 3]> = None,
    }
}
record! {
    /// A number of a joint goes to a value between two times of the scene, and everything that hangs on it follows. For assemblies.
    #[derive(Copy)]
    pub struct Drive {
        /** The joint by its number, and which of its numbers. */ pub joint: u32 = 0, pub value: u32 = 0,
        /** In degrees or mm. */ pub to: f64 = 0.0,
        /** In seconds from the beginning of the scene. The same twice: all of the scene. */ pub from: f64 = 0.0, pub until: f64 = 0.0,
    }
}
choice! {
    /// How the words of a scene come.
    #[derive(Copy, Eq)]
    pub enum Come { /** They fade in and come up a little. */ Rise = "rise", /** One after the other, as they are spoken. */ Each = "each", /** Letter by letter. */ Type = "type", /** Out of the side. */ Slide = "slide", /** Large, and they settle. */ Grow = "grow" }
}
choice! {
    /// Where the words of a scene stand.
    #[derive(Copy, Eq)]
    pub enum Place { /** Below, at the left. */ Low = "low", /** In the middle of the picture, large. */ Middle = "middle", /** Above, at the left. */ High = "high", /** Below, in the middle: what is spoken. */ Under = "under" }
}
record! {
    /// A film or a picture of the person's own, as it lies in the project. Its file is packed as text; `app_picture::clip` knows how.
    #[derive(Eq)]
    pub struct Clip { /** Of the file it came from. No two in a film have the same. */ pub name: String = String::new(), pub w: u32 = 0, pub h: u32 = 0, /** In thousandths of a second. 0: a picture. */ pub ms: u32 = 0, /** There is sound in it. */ pub heard: bool = false, pub px: String = String::new() }
}
record! {
    /// A scene shows one of the [`Clip`]s instead of the part.
    pub struct Show {
        /** The name of the clip. */ pub clip: String = String::new(),
        /** Begins at this second of it. */ pub from: f64 = 0.0, /** 2: twice as fast. */ pub speed: f64 = 1.0,
        /** Of its own sound, in percent. */ pub loud: f64 = 100.0,
        /** All of it is seen, with something soft beside it. Else it fills the picture, and what does not fit is cut off. */ pub whole: bool = false,
        /** How near it is at the beginning and at the end. 1: all of it. */ pub near: [f64; 2] = [1.0; 2],
    }
}
record! {
    /// Something spoken that begins with a scene. If it is longer it goes on over the next ones.
    pub struct Voice { /** The name of the recording. */ pub sound: String = String::new(), /** So many seconds after the scene. */ pub at: f64 = 0.2, /** In percent. */ pub loud: f64 = 100.0 }
}
record! {
    pub struct Scene {
        /** In seconds. */ pub long: f64 = 3.0,
        pub from: Eye = Eye::default(), pub to: Eye = Eye::default(), pub pace: Pace = Pace::Soft,
        /** The part turns by this, as on a turntable, in degrees. */ pub turn: f64 = 0.0,
        /** How far the bodies are apart at the beginning and at the end, 0 to 1. */ pub apart: [f64; 2] = [0.0; 2],
        pub title: String = String::new(), pub say: String = String::new(), pub come: Come = Come::Rise, pub place: Place = Place::Low,
        /** Instead of the part. */ pub show: Option<Show> = None, pub voice: Option<Voice> = None,
        pub cut: Cut = Cut::Hard,
        pub moves: Vec<Move> = vec![], pub drives: Vec<Drive> = vec![], pub hide: Vec<Body> = vec![],
    }
}
record! {
    pub struct Reel {
        /** What the scenes come from, as long as none was changed by hand. */ pub style: Option<Style> = None,
        /** Made by hand, or once a scene of a ready film was changed. */ pub scenes: Vec<Scene> = vec![],
        /** Ends in the colour of the ground. */ pub out: bool = true,
        /** What scenes show. */ pub clips: Vec<Arc<Clip>> = vec![], /** What is spoken in them. */ pub voices: Vec<Arc<Sound>> = vec![],
    }
}
/// No film is longer.
pub const LONGEST: f64 = 600.0;
impl Scene { pub fn long(&self) -> f64 { if self.long.is_finite() { self.long.clamp(0.25, 120.0) } else { 3.0 } } }

impl Reel {
    pub fn clip(&self, name: &str) -> Option<&Arc<Clip>> { self.clips.iter().find(|c| c.name == name) }
    pub fn voice(&self, name: &str) -> Option<&Arc<Sound>> { self.voices.iter().find(|c| c.name == name) }
    /// Lets go of what no scene shows or says any more.
    pub fn tidy(&mut self) {
        let l = &self.scenes;
        self.clips.retain(|c| l.iter().any(|s| s.show.as_ref().is_some_and(|q| q.clip == c.name)));
        self.voices.retain(|c| l.iter().any(|s| s.voice.as_ref().is_some_and(|q| q.sound == c.name)));
    }
    /// Takes a clip in and says under which name: `intro.mp4`, or `intro 2.mp4` if that is another one.
    pub fn take_clip(&mut self, mut c: Clip) -> String {
        if let Some(o) = self.clips.iter().find(|o| ***o == Clip { name: o.name.clone(), ..c.clone() }) { return o.name.clone(); }
        c.name = free(&c.name, |n| self.clip(n).is_some());
        self.clips.push(Arc::new(c.clone()));
        c.name
    }
    pub fn take_voice(&mut self, mut c: Sound) -> String {
        if let Some(o) = self.voices.iter().find(|o| ***o == Sound { name: o.name.clone(), ..c.clone() }) { return o.name.clone(); }
        c.name = free(&c.name, |n| self.voice(n).is_some());
        self.voices.push(Arc::new(c.clone()));
        c.name
    }
    /// It holds something that came after the first films: clips, voices, words that move.
    pub fn newest(&self) -> bool { !self.clips.is_empty() || !self.voices.is_empty() || self.scenes.iter().any(|s| s.show.is_some() || s.voice.is_some() || (s.come, s.place) != (Come::Rise, Place::Low)) }
}
/// A name that is not taken.
fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) { return name.into(); }
    let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((name, ""), |i| name.split_at(i));
    (2..).map(|i| format!("{stem} {i}{end}")).find(|n| !taken(n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_belongs_to_one_clip() {
        let mut r = Reel::default();
        let c = |name: &str, px: &str| Clip { name: name.into(), px: px.into(), ..Clip::default() };
        assert_eq!([c("a.b.mp4", "1"), c("a.b.mp4", "2"), c("a.b.mp4", "1"), c("a.b.mp4", "3"), c(".x", "4"), c(".x", "5")].map(|c| r.take_clip(c)), ["a.b.mp4", "a.b 2.mp4", "a.b.mp4", "a.b 3.mp4", ".x", ".x 2"]);
        r.take_voice(Sound { name: "v".into(), ..Sound::default() });
        r.scenes = vec![Scene { show: Some(Show { clip: "a.b 2.mp4".into(), ..Show::default() }), ..Scene::default() }];
        r.tidy();
        assert_eq!((r.clips.len(), r.voices.len(), &*r.clips[0].px), (1, 0, "2"));
    }
}
