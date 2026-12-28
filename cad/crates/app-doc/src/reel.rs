//! A product film of a part: scenes one after the other, each with its own way of the camera, parts that move, and words.
//! Places are said against the part, not in millimetres, so that a film still fits after the part has changed.
use crate::names::Body;
use crate::{choice, record};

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
record! {
    pub struct Scene {
        /** In seconds. */ pub long: f64 = 3.0,
        pub from: Eye = Eye::default(), pub to: Eye = Eye::default(), pub pace: Pace = Pace::Soft,
        /** The part turns by this, as on a turntable, in degrees. */ pub turn: f64 = 0.0,
        /** How far the bodies are apart at the beginning and at the end, 0 to 1. */ pub apart: [f64; 2] = [0.0; 2],
        pub title: String = String::new(), pub say: String = String::new(),
        pub cut: Cut = Cut::Hard,
        pub moves: Vec<Move> = vec![], pub drives: Vec<Drive> = vec![], pub hide: Vec<Body> = vec![],
    }
}
record! {
    pub struct Reel {
        /** What the scenes come from, as long as none was changed by hand. */ pub style: Option<Style> = None,
        /** Made by hand, or once a scene of a ready film was changed. */ pub scenes: Vec<Scene> = vec![],
        /** Ends in the colour of the ground. */ pub out: bool = true,
    }
}
/// No film is longer.
pub const LONGEST: f64 = 600.0;
impl Scene { pub fn long(&self) -> f64 { if self.long.is_finite() { self.long.clamp(0.25, 120.0) } else { 3.0 } } }
