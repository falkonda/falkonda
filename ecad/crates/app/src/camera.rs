//! Where on the board we look, and how the view moves there.

use ecad_geom::{Rect, round};
use ecad_render::{View, turned};

/// Pixels per nanometre at the closest zoom: 100 pixels for a micrometre.
const CLOSEST: f64 = 0.1;
const FARTHEST: f64 = 1e-7;
/// How fast a zoom step settles, per second.
const ZOOM_RATE: f64 = 28.0;
const FLIGHT: f64 = 0.28;

/// A point on screen in pixels, or on the board in nanometres.
pub type Point = [f64; 2];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    center: Point,
    scale: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Motion {
    Still,
    /// Zooms while `board` stays under `screen`.
    Zoom {
        screen: Point,
        board: Point,
        scale: f64,
    },
    Flight {
        from: Pose,
        to: Pose,
        time: f64,
    },
}

/// Room at the edges of the window that panels cover: left, top, right, bottom.
pub type Insets = [f64; 4];

#[derive(Clone, Debug)]
pub struct Camera {
    pose: Pose,
    flipped: bool,
    /// Quarter turns to the right.
    turns: u8,
    size: Point,
    motion: Motion,
    framed: Option<Framed>,
}

/// What the view was fitted to. It stays fitted when a panel opens, until a person moves it.
#[derive(Clone, Copy, Debug)]
struct Framed {
    area: Rect,
    closest: f64,
    insets: Insets,
    size: Point,
    pose: Pose,
}

impl Camera {
    pub fn new(size: Point) -> Camera {
        let pose = Pose { center: [0.0; 2], scale: 1e-5 };
        Camera { pose, flipped: false, turns: 0, size, motion: Motion::Still, framed: None }
    }

    pub fn size(&self) -> Point {
        self.size
    }

    pub fn resize(&mut self, size: Point) {
        self.size = [size[0].max(1.0), size[1].max(1.0)];
    }

    /// Pixels per nanometre.
    pub fn scale(&self) -> f64 {
        self.pose.scale
    }

    pub fn flipped(&self) -> bool {
        self.flipped
    }

    pub fn moving(&self) -> bool {
        self.motion != Motion::Still
    }

    /// -1 when seen from the back, else 1.
    pub fn side(&self) -> f64 {
        if self.flipped { -1.0 } else { 1.0 }
    }

    /// Quarter turns to the right that the board is seen with.
    pub fn turns(&self) -> u8 {
        self.turns
    }

    /// Where a way on the board leads on screen, both of any length.
    pub fn way_on_screen(&self, [x, y]: Point) -> Point {
        turned([x * self.side(), y], self.turns)
    }

    /// Where a way on screen leads on the board.
    pub fn way_on_board(&self, by: Point) -> Point {
        let [x, y] = turned(by, 4 - self.turns);
        [x * self.side(), y]
    }

    pub fn to_board(&self, screen: Point) -> Point {
        let Pose { center, scale } = self.pose;
        let by = [0, 1].map(|i| (screen[i] - self.size[i] / 2.0) / scale);
        let by = self.way_on_board(by);
        [center[0] + by[0], center[1] + by[1]]
    }

    pub fn to_screen(&self, board: Point) -> Point {
        let Pose { center, scale } = self.pose;
        let by = self.way_on_screen([0, 1].map(|i| (board[i] - center[i]) * scale));
        [by[0] + self.size[0] / 2.0, by[1] + self.size[1] / 2.0]
    }

    /// Moves the board by this many pixels.
    pub fn pan(&mut self, by: Point) {
        match &mut self.motion {
            Motion::Zoom { screen, .. } => *screen = [screen[0] + by[0], screen[1] + by[1]],
            _ => self.motion = Motion::Still,
        }
        let by = self.way_on_board(by);
        self.pose.center[0] -= by[0] / self.pose.scale;
        self.pose.center[1] -= by[1] / self.pose.scale;
    }

    /// Zooms by `factor` around a point on screen, in a short glide.
    pub fn zoom(&mut self, factor: f64, screen: Point) {
        let goal = match self.motion {
            Motion::Zoom { scale, .. } => scale,
            _ => self.pose.scale,
        };
        let scale = (goal * factor).clamp(FARTHEST, CLOSEST);
        self.motion = Motion::Zoom { screen, board: self.to_board(screen), scale };
    }

    /// Zooms at once, for fingers on a touchpad, which already move smoothly.
    pub fn zoom_now(&mut self, factor: f64, screen: Point) {
        let board = self.to_board(screen);
        self.motion = Motion::Still;
        self.pose.scale = (self.pose.scale * factor).clamp(FARTHEST, CLOSEST);
        self.hold(board, screen);
    }

    /// Puts a board point under a point on screen.
    fn hold(&mut self, board: Point, screen: Point) {
        let now = self.to_board(screen);
        self.pose.center[0] += board[0] - now[0];
        self.pose.center[1] += board[1] - now[1];
    }

    /// Turns the board over, around the middle of the view.
    pub fn flip(&mut self) {
        self.flipped = !self.flipped;
        self.motion = Motion::Still;
    }

    /// Turns what is seen by quarters to the right, around the middle of the view.
    pub fn turn(&mut self, quarters: u8) {
        self.turn_to((self.turns + quarters) % 4);
    }

    pub fn turn_to(&mut self, turns: u8) {
        if self.turns != turns {
            self.turns = turns;
            self.motion = Motion::Still;
            self.framed = None;
        }
    }

    fn pose_for(&self, area: Rect, insets: Insets, closest: f64) -> Option<Pose> {
        if area.is_empty() {
            return None;
        }
        let [left, top, right, bottom] = insets;
        let room = [
            (self.size[0] - left - right).max(self.size[0] * 0.2),
            (self.size[1] - top - bottom).max(self.size[1] * 0.2),
        ];
        let (w, h) = area.size();
        let (w, h) = if self.turns % 2 == 1 { (h, w) } else { (w, h) };
        let scale = 0.94 * (room[0] / w.max(1) as f64).min(room[1] / h.max(1) as f64);
        let scale = scale.min(closest).clamp(FARTHEST, CLOSEST);
        let mid = |a: i32, b: i32| (a as f64 + b as f64) / 2.0;
        let by = self.way_on_board([(left - right) / 2.0 / scale, (top - bottom) / 2.0 / scale]);
        let center = [mid(area.min.x, area.max.x) - by[0], mid(area.min.y, area.max.y) - by[1]];
        Some(Pose { center, scale })
    }

    /// Shows all of `area` at once.
    pub fn jump(&mut self, area: Rect, insets: Insets) {
        self.jump_near(area, insets, CLOSEST);
    }

    /// The same, no closer than `closest` pixels per nanometre.
    pub fn jump_near(&mut self, area: Rect, insets: Insets, closest: f64) {
        if let Some(pose) = self.pose_for(area, insets, closest) {
            self.pose = pose;
            self.motion = Motion::Still;
            self.framed = Some(Framed { area, closest, insets, size: self.size, pose });
        }
    }

    /// Leaves the view as it is from now on, also when the room for it changes.
    pub fn stay(&mut self) {
        self.framed = None;
    }

    /// Fits the same area again if the room for it is another than it was, and nobody has moved
    /// the view since. Tells whether it did.
    pub fn keep_framed(&mut self, insets: Insets) -> bool {
        let Some(f) = self.framed else { return false };
        let is_other = (f.insets, f.size) != (insets, self.size) && f.pose == self.pose();
        if is_other {
            self.jump_near(f.area, insets, f.closest);
        }
        is_other
    }

    /// Where this looks, or will once it has come to rest.
    pub fn pose(&self) -> Pose {
        match self.motion {
            Motion::Flight { to, .. } => to,
            _ => self.pose,
        }
    }

    pub fn set(&mut self, pose: Pose) {
        self.pose = pose;
        self.motion = Motion::Still;
    }

    /// Looks at a point from the front or the back, with this many pixels per nanometre.
    pub fn look(&mut self, center: Point, scale: f64, flipped: bool) {
        self.set(Pose { center, scale: scale.clamp(FARTHEST, CLOSEST) });
        self.flipped = flipped;
    }

    /// Glides until all of `area` is seen, no closer than `closest` pixels per nanometre.
    pub fn fly(&mut self, area: Rect, insets: Insets, closest: f64) {
        if let Some(to) = self.pose_for(area, insets, closest) {
            self.motion = Motion::Flight { from: self.pose, to, time: 0.0 };
            self.framed = Some(Framed { area, closest, insets, size: self.size, pose: to });
        }
    }

    /// Moves on by `dt` seconds.
    pub fn advance(&mut self, dt: f64) {
        match self.motion {
            Motion::Still => {}
            Motion::Zoom { screen, board, scale } => {
                let left = (scale / self.pose.scale).ln();
                if left.abs() < 1e-3 {
                    self.pose.scale = scale;
                    self.motion = Motion::Still;
                } else {
                    self.pose.scale *= (left * (1.0 - (-dt * ZOOM_RATE).exp())).exp();
                }
                self.hold(board, screen);
            }
            Motion::Flight { from, to, time } => {
                let time = time + dt / FLIGHT;
                if time >= 1.0 {
                    self.pose = to;
                    self.motion = Motion::Still;
                } else {
                    self.pose = between(from, to, 1.0 - (1.0 - time).powi(3));
                    self.motion = Motion::Flight { from, to, time };
                }
            }
        }
    }

    pub fn view(&self) -> View {
        View {
            center: ecad_geom::pt(round(self.pose.center[0]), round(self.pose.center[1])),
            scale: self.pose.scale,
            flipped: self.flipped,
            turns: self.turns,
            width: self.size[0] as u32,
            height: self.size[1] as u32,
            thinnest: 0.0,
        }
    }
}

/// A pose on the way, chosen so that the path looks like one straight zoom.
fn between(from: Pose, to: Pose, t: f64) -> Pose {
    let (wide, goal) = (1.0 / from.scale, 1.0 / to.scale);
    let width = wide * (goal / wide).powf(t);
    let left =
        if (wide / goal - 1.0).abs() < 1e-3 { 1.0 - t } else { (width - goal) / (wide - goal) };
    let mix = |i: usize| to.center[i] + (from.center[i] - to.center[i]) * left;
    Pose { center: [mix(0), mix(1)], scale: 1.0 / width }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::pt;

    fn near(a: Point, b: Point, by: f64) -> bool {
        (a[0] - b[0]).abs() < by && (a[1] - b[1]).abs() < by
    }

    fn settle(c: &mut Camera) {
        for _ in 0..600 {
            c.advance(1.0 / 120.0);
        }
        assert!(!c.moving());
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        for flip in [false, true] {
            let mut c = Camera::new([1200.0, 800.0]);
            if flip {
                c.flip();
            }
            let at = [913.0, 77.0];
            let before = c.to_board(at);
            c.zoom(7.0, at);
            for _ in 0..5 {
                c.advance(1.0 / 60.0);
                assert!(near(c.to_board(at), before, 1.0));
            }
            settle(&mut c);
            assert!(near(c.to_board(at), before, 1.0));
            assert!((c.scale() / 7e-5 - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn pan_during_a_zoom_moves_with_the_pointer() {
        let mut c = Camera::new([1000.0, 1000.0]);
        let under = c.to_board([400.0, 300.0]);
        c.zoom(3.0, [400.0, 300.0]);
        c.advance(0.01);
        c.pan([50.0, -20.0]);
        settle(&mut c);
        assert!(near(c.to_board([450.0, 280.0]), under, 1.0));
    }

    #[test]
    fn a_flight_ends_with_the_area_in_the_free_room() {
        let mut c = Camera::new([1600.0, 900.0]);
        c.flip();
        let area = Rect::of([pt(10_000_000, 20_000_000), pt(90_000_000, 70_000_000)]);
        c.fly(area, [0.0, 50.0, 300.0, 0.0], 1.0);
        settle(&mut c);
        for p in [area.min, area.max] {
            let s = c.to_screen([p.x as f64, p.y as f64]);
            assert!(s[0] > 0.0 && s[0] < 1300.0 && s[1] > 50.0 && s[1] < 900.0, "{s:?}");
        }
    }

    #[test]
    fn a_whole_view_stays_whole_until_it_is_moved() {
        let mut c = Camera::new([1600.0, 900.0]);
        let area = Rect::of([pt(0, 0), pt(100_000_000, 50_000_000)]);
        let right = |c: &Camera| c.to_screen([100_000_000.0, 0.0])[0];
        c.jump(area, [0.0; 4]);
        c.keep_framed([0.0, 0.0, 600.0, 0.0]);
        assert!(right(&c) < 1000.0);
        c.keep_framed([0.0; 4]);
        assert!(right(&c) > 1500.0);
        c.pan([10.0, 0.0]);
        c.keep_framed([0.0, 0.0, 600.0, 0.0]);
        assert!(right(&c) > 1500.0);
    }

    #[test]
    fn screen_and_board_agree() {
        for turns in 0..4 {
            let mut c = Camera::new([1600.0, 900.0]);
            c.flip();
            c.turn(turns);
            let under = c.to_board([100.0, 200.0]);
            c.pan([33.0, 12.0]);
            assert!(near(c.to_board([133.0, 212.0]), under, 1e-3));
            let p = [123.0, 456.0];
            assert!(near(c.to_screen(c.to_board(p)), p, 1e-6));
        }
    }

    #[test]
    fn a_turned_view_shows_the_whole_board_too() {
        let mut c = Camera::new([1600.0, 900.0]);
        c.turn(1);
        let area = Rect::of([pt(0, 0), pt(100_000_000, 50_000_000)]);
        c.jump(area, [0.0, 0.0, 300.0, 0.0]);
        // Its left upper corner is at the right now.
        let (a, b) = (c.to_screen([0.0, 0.0]), c.to_screen([100e6, 50e6]));
        assert!(a[0] > b[0] && a[1] < b[1], "{a:?} {b:?}");
        assert!([a, b].iter().all(|p| p[0] > 0.0 && p[0] < 1300.0 && p[1] > 0.0 && p[1] < 900.0));
        assert!((b[1] - a[1]) > 800.0);
        c.turn(3);
        assert_eq!(c.turns(), 0);
    }
}
