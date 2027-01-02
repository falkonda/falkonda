//! A case around a circuit board: what is known of the board, and the numbers of the case. The board itself stays in
//! its own file. What was measured on it is written down here, so that the project also opens without that file, and
//! so that a newer board can be compared with the one the case was made for.
//!
//! Millimetres. `x` and `y` are counted from the middle of the board to the right and up, heights from the side of it
//! they are on. Whatever can be cut or stands on its own has a number that stays with it, because its faces are called
//! after that.
use crate::steps::Num;
use crate::{choice, record};
use std::sync::Arc;

choice! {
    #[derive(Copy, Eq, Hash)]
    /// Where a socket looks to.
    pub enum Look { Front = "front", Right = "right", Back = "back", Left = "left", Up = "up" }
}
impl Look {
    pub const WALLS: [Look; 4] = [Look::Front, Look::Right, Look::Back, Look::Left];
    /// The way along the wall, seen from outside from left to right, and the way out.
    pub fn ways(self) -> ([f64; 2], [f64; 2]) { match self { Look::Front | Look::Up => ([1.0, 0.0], [0.0, -1.0]), Look::Right => ([0.0, 1.0], [1.0, 0.0]), Look::Back => ([-1.0, 0.0], [0.0, 1.0]), Look::Left => ([0.0, -1.0], [-1.0, 0.0]) } }
}
choice! {
    #[derive(Copy, Eq, Hash)]
    pub enum Kind {
        /// Something is plugged into it.
        Plug = "plug",
        /// Its cable usually stays inside, such as the one of a battery.
        Inner = "inner",
        Light = "light", Button = "button", Part = "part",
    }
}
record! {
    /// A hole of the board for a screw.
    pub struct Peg { pub no: u32 = 0, pub id: String = String::new(), pub x: f64 = 0.0, pub y: f64 = 0.0, pub d: f64 = 3.2 }
}
record! {
    /// The way into a socket.
    pub struct Mouth {
        pub look: Look = Look::Front,
        /// Its middle: beside the middle of the board as `x` or `y`, and above the upper side of the board. For one that
        /// looks up both are places on the board.
        pub at: f64 = 0.0, pub up: f64 = 0.0,
        /// How far the socket stands out over the edge of the board. Less than nothing: it stands behind it. For one that looks up: how high it is.
        pub over: f64 = 0.0,
        /// What goes in: width, height and the rounding of its corners.
        pub nose: [f64; 3] = [0.0; 3],
        /// The grip of the plug behind that, if it is wider.
        pub grip: Option<[f64; 3]> = None,
        /// How far the grip may stay in front of the socket and still make contact.
        pub reach: f64 = 0.0,
    }
}
record! {
    /// A part on the board. The boxes are left, front, right, back, and how far it stands out of that side of the board.
    pub struct Thing {
        pub no: u32 = 0, pub id: String = String::new(), pub name: String = String::new(), pub kind: Kind = Kind::Part,
        pub above: Option<[f64; 5]> = None, pub below: Option<[f64; 5]> = None,
        pub mouth: Option<Mouth> = None,
        /// Screws of a terminal, which a screwdriver has to reach.
        pub turn: Vec<[f64; 2]> = vec![],
        /// Nobody knows how high it really is.
        pub guess: bool = false,
        /// A pin of it carries the mains.
        pub live: bool = false,
    }
}
impl Thing {
    pub fn middle(&self) -> [f64; 2] { self.above.or(self.below).map_or([0.0; 2], |b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]) }
    pub fn high(&self) -> f64 { self.above.map_or(0.0, |b| b[4]) }
}
record! {
    /// A board as it was when it was read last.
    pub struct Board {
        pub name: String = String::new(),
        /// Where its file is.
        pub file: String = String::new(),
        /// Stands for the content of the file.
        pub stamp: String = String::new(),
        pub w: f64 = 0.0, pub d: f64 = 0.0, pub t: f64 = 1.6,
        /// The rounding of its corners.
        pub r: f64 = 0.0,
        /// It does not fill the box around it: round, or with a piece cut out.
        pub odd: bool = false,
        /// It carries the mains, as far as its names and parts tell.
        pub live: bool = false,
        /// Its middle in the file.
        pub from: [f64; 2] = [0.0; 2],
        pub pegs: Vec<Peg> = vec![], pub things: Vec<Thing> = vec![],
    }
}
impl Board {
    pub fn thing(&self, no: u32) -> Option<&Thing> { self.things.iter().find(|t| t.no == no) }
}

choice! {
    /// What the screws hold in.
    pub enum Hold { Insert = "insert", Plastic = "plastic" }
}
choice! {
    /// Whether the case opens for a part.
    #[derive(Copy, Eq, Hash)]
    pub enum Way {
        /// As it is usual for its kind.
        Usual = "usual",
        Open = "open", Closed = "closed",
    }
}
record! {
    /// What somebody wants for one part, other than usual.
    pub struct Own { pub no: u32 = 0, pub way: Way = Way::Usual, /** Room around the plug. */ pub room: Option<Num> = None,
        /** The wall it has to be on, if not the one where the board has it. */ pub wall: Option<Look> = None,
        /** How far its middle has to be from the left end of the wall, seen from outside. */ pub along: Option<Num> = None }
}
impl Own { pub fn leads(&self) -> bool { self.wall.is_some() || self.along.is_some() } }
record! {
    pub struct Case {
        pub board: Arc<Board> = Arc::default(),
        pub gap: Num = Num::from(1.0), pub wall: Num = Num::from(2.0), pub floor: Num = Num::from(2.0), pub lid: Num = Num::from(2.0),
        pub below: Num = Num::from(4.0), pub above: Num = Num::from(1.5), pub corner: Num = Num::from(4.0), pub room: Num = Num::from(0.4), pub post: Num = Num::from(7.0),
        pub light: Num = Num::from(3.0),
        pub hold: Hold = Hold::Insert,
        /// Openings over lights, a printed pin over each button, and holes over the screws of terminals.
        pub lights: bool = true, pub pins: bool = true, pub drive: bool = true,
        /// Sides with slits for air, the side with an opening for a fan, and how large that is.
        pub slits: Vec<Look> = vec![], pub fan: Option<Look> = None, pub fan_size: Num = Num::from(40.0),
        pub own: Vec<Own> = vec![],
        /// How large it has to be outside. The board has to follow that; until it did, the case stays around the board as it is.
        pub wide: Option<Num> = None, pub deep: Option<Num> = None, pub high: Option<Num> = None,
    }
}
impl Case {
    /// Whether the case says something the board has to follow.
    pub fn leads(&self) -> bool { self.wide.is_some() || self.deep.is_some() || self.high.is_some() || self.own.iter().any(Own::leads) }
    /// The board decides again.
    pub fn follow(&mut self) { (self.wide, self.deep, self.high) = (None, None, None); for o in &mut self.own { (o.wall, o.along) = (None, None); } self.tidy(); }
    pub fn own(&self, no: u32) -> Option<&Own> { self.own.iter().find(|o| o.no == no) }
    /// To change what is wanted for one part. An entry that wants nothing is taken out again by [`Case::tidy`].
    pub fn own_mut(&mut self, no: u32) -> &mut Own {
        let i = self.own.iter().position(|o| o.no == no).unwrap_or_else(|| { self.own.push(Own { no, ..Own::default() }); self.own.len() - 1 });
        &mut self.own[i]
    }
    pub fn tidy(&mut self) { let b = self.board.clone(); self.own.retain(|o| (o.way != Way::Usual || o.room.is_some() || o.leads()) && b.thing(o.no).is_some()); }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// A case with something in every field.
    pub(crate) fn case() -> Case {
        let plug = Thing { no: 5, live: true, id: "J1".into(), name: "USB-C".into(), kind: Kind::Plug, above: Some([-4.5, -20.5, 4.5, -13.0, 3.3]), below: Some([-4.0, -18.0, 4.0, -14.0, 1.0]), mouth: Some(Mouth { look: Look::Front, at: 0.5, up: 1.63, over: 0.5, nose: [8.25, 2.4, 1.2], grip: Some([12.35, 6.5, 2.6]), reach: 0.5 }), turn: vec![[1.0, 2.0]], guess: true };
        let board = Board { name: "Lamp".into(), live: true, file: "/a b/lamp.kicad_pcb".into(), stamp: "12".into(), w: 60.0, d: 40.0, t: 1.6, r: 2.0, odd: true, from: [100.0, 80.0], pegs: vec![Peg { no: 1, id: "H1".into(), x: -26.0, y: -16.0, d: 3.2 }], things: vec![plug] };
        let mut c = Case { board: Arc::new(board), gap: "wall / 2".into(), hold: Hold::Plastic, ..Case::default() };
        c.own_mut(5).room = Some(1.5.into());
        c
    }

    #[test]
    fn a_wish_that_wants_nothing_goes() {
        let mut c = case();
        c.own_mut(5).way = Way::Closed;
        c.own_mut(9).way = Way::Open;
        c.tidy();
        assert_eq!(c.own.len(), 1, "part 9 is not on the board");
        *c.own_mut(5) = Own { no: 5, ..Own::default() };
        c.tidy();
        assert!(c.own.is_empty());
    }
}
