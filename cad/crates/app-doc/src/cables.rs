//! Cables, bundles of wires, hoses and pipes of an assembly. Here is only what somebody asked for: where one begins and ends, by what it is
//! held on its way, how thick it is and how much it may bend. How it runs follows from that and from everything around it, see `app-cable`.
use ecad_say::{word};
use crate::assembly::Grip;
use crate::{choice, record};
use app_joint::Vec3;

choice! {
    /// What runs there.
    pub enum Sort { /** Wires in one jacket. */ Cable = "cable", /** Single wires side by side. */ Bundle = "bundle", /** Bends, and something flows in it. */ Hose = "hose", /** Straight pieces with elbows, or bent on a machine. */ Pipe = "pipe" }
}
impl Sort {
    pub const ALL: [Self; 4] = [Self::Cable, Self::Bundle, Self::Hose, Self::Pipe];
    pub fn name(&self) -> &'static str { match self { Self::Cable => word!("Cable"), Self::Bundle => word!("Bundle"), Self::Hose => word!("Hose"), Self::Pipe => word!("Pipe") } }
    /// It has wires in it.
    pub fn wired(&self) -> bool { matches!(self, Self::Cable | Self::Bundle) }
}
record! {
    pub struct Wire {
        /// What it carries, such as `GND`.
        pub name: String = String::new(),
        /// By the letters of IEC 60757, such as `RD`, or `WHBK` for white with a black stripe.
        pub color: String = String::new(),
        /// Its copper, in mm².
        pub mm2: f64 = 0.22,
        /// Where it ends on both sides, such as `J3.1`.
        pub from: String = String::new(),
        pub to: String = String::new(),
    }
}
impl Wire {
    /// How thick it is with its plastic, in mm: the usual kind inside of cases, for 300 V.
    pub fn across(&self) -> f64 { 2.0 * (self.mm2.max(0.0) / std::f64::consts::PI).sqrt() * 1.12 + 0.8 }
}
record! {
    /// A point that holds it: a plug at both ends, on the way a clip, a tie or a hole. It sits on a component and goes where that goes.
    pub struct Stop {
        pub id: u32 = 0,
        /// The number of its component.
        pub on: u32 = 0,
        /// Seen from that.
        pub at: [f64; 3] = [0.0; 3],
        /// Which way it runs there. At both ends it is the way out of the plug. None: as it comes.
        pub way: Option<[f64; 3]> = None,
        /// It lies on a face there: the way out of that. Then it runs along the face.
        pub up: Option<[f64; 3]> = None,
        /// The face it was put on, so that it is found again when the part changes, and how high above that it lies.
        pub grip: Grip = Grip::default(),
        pub high: f64 = 0.0,
        /// What it is called: the plug at an end, such as `J3`.
        pub name: String = String::new(),
        /// It begins or ends at this point of another cable: that one's number and the number of its point.
        pub tie: Option<(u32, u32)> = None,
    }
}
impl Stop {
    pub fn p(&self) -> Vec3 { Vec3::new(self.at[0], self.at[1], self.at[2]) }
    pub fn w(&self) -> Option<Vec3> { self.way.map(|w| Vec3::new(w[0], w[1], w[2])) }
}
record! {
    pub struct Cable {
        pub name: String = String::new(),
        pub sort: Sort = Sort::Cable,
        /// From its beginning to its end, two at least.
        pub stops: Vec<Stop> = vec![],
        pub wires: Vec<Wire> = vec![],
        /// How thick it is, in mm. None: as thick as its wires make it.
        pub d: Option<f64> = None,
        /// The wall of a hose or pipe.
        pub wall: f64 = 1.0,
        /// The smallest radius of its middle line. None: what is usual for its kind and thickness.
        pub bend: Option<f64> = None,
        /// So much air it keeps to everything else.
        pub gap: f64 = 1.0,
        /// How long it is between its ends. None: as short as it can be and still follow everything that moves.
        pub long: Option<f64> = None,
        /// So much more is cut off for it, for what goes into the plugs.
        pub spare: f64 = 0.0,
        /// A pipe with elbows between its pieces instead of bends.
        pub elbows: bool = false,
        /// `#rrggbb`, or nothing for what is usual.
        pub color: String = String::new(),
        pub material: String = String::new(),
        pub hide: bool = false,
    }
}
/// How thick one is that nobody has said anything about, in mm.
pub const USUAL: f64 = 5.0;
impl Cable {
    /// How much it may be bent if nobody has said so: a rule of thumb for its kind. What moves again and again has to bend less.
    pub fn usual_bend(sort: &Sort, d: f64, moves: bool) -> f64 {
        let k = match (sort, moves) { (Sort::Cable | Sort::Bundle, false) => 4.0, (Sort::Cable | Sort::Bundle, true) => 8.0, (Sort::Hose, false) => 5.0, (Sort::Hose, true) => 8.0, (Sort::Pipe, _) => 2.0 };
        // never finer than half a millimetre: it is a rule of thumb
        (k * d * 2.0).ceil() / 2.0
    }
    pub fn stop(&self, id: u32) -> Option<&Stop> { self.stops.iter().find(|s| s.id == id) }
    pub fn stop_mut(&mut self, id: u32) -> Option<&mut Stop> { self.stops.iter_mut().find(|s| s.id == id) }
    pub fn free_id(&self) -> u32 { self.stops.iter().map(|s| s.id).max().unwrap_or(0) + 1 }
    /// Which one of its points it is: an end or one on the way.
    pub fn is_end(&self, id: u32) -> bool { self.stops.first().is_some_and(|s| s.id == id) || self.stops.last().is_some_and(|s| s.id == id) }
}

/// The colours of wires: letters of IEC 60757, the name, and how it looks.
pub const COLORS: [(&str, &str, [u8; 3]); 13] = [
    ("BK", "black", [24, 24, 26]), ("RD", "red", [204, 38, 32]), ("YE", "yellow", [236, 198, 44]), ("GN", "green", [52, 148, 84]), ("BU", "blue", [48, 106, 190]), ("WH", "white", [230, 230, 224]), ("OG", "orange", [224, 120, 36]),
    ("VT", "violet", [128, 86, 158]), ("BN", "brown", [108, 66, 38]), ("GY", "grey", [140, 142, 148]), ("PK", "pink", [234, 152, 172]), ("TQ", "turquoise", [52, 172, 172]), ("GNYE", word!("green with yellow"), [120, 172, 60]),
];
/// How a wire looks, by its letters. The stripe of one with two colours is left out.
pub fn looks(code: &str) -> [u8; 3] {
    let up = code.trim().to_ascii_uppercase();
    let of = |c: &str| COLORS.iter().find(|q| q.0 == c).map(|q| q.2);
    of(&up).or_else(|| of(up.get(..2)?)).unwrap_or([140, 142, 148])
}
/// The colour of the next wire of a cable, so that no two of the first twelve look alike.
pub fn next_color(have: &[Wire]) -> &'static str { COLORS[..12].iter().map(|c| c.0).find(|c| !have.iter().any(|w| w.color == *c)).unwrap_or("BK") }

impl crate::Assembly {
    pub fn free_cable(&self, base: &str) -> String {
        let taken = |n: &str| self.cables.values().any(|c| c.name == n);
        if !taken(base) { return base.into(); }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_default()
    }
    /// Puts one in and gives its number.
    pub fn lay(&mut self, c: Cable) -> u32 { let id = self.cables.keys().max().map_or(1, |k| k + 1); self.cables.insert(id, c); id }
    /// Cables whose plug went with its component are gone, a clip only takes its point along. Ends that sit on another cable follow it.
    pub(crate) fn sweep_cables(&mut self) {
        let mech = &self.mech;
        let here = |s: &Stop| mech.component(app_joint::CompId::new(s.on)).is_some();
        self.cables.retain(|_, c| [c.stops.first(), c.stops.last()].into_iter().flatten().all(here));
        for c in self.cables.values_mut() { c.stops.retain(here); }
        self.cables.retain(|_, c| c.stops.len() > 1);
        // a branch of a branch: as often as it takes
        for _ in 0..self.cables.len().min(16) {
            let now: Vec<(u32, u32, u32, [f64; 3])> = self.cables.iter().flat_map(|(k, c)| c.stops.iter().map(move |s| (*k, s.id, s.on, s.at))).collect();
            let mut same = true;
            for (k, c) in &mut self.cables { for s in &mut c.stops { if let Some((a, b)) = s.tie {
                match now.iter().find(|n| n.0 == a && n.1 == b && a != *k) { Some(n) => if (s.on, s.at) != (n.2, n.3) { (s.on, s.at) = (n.2, n.3); same = false; }, None => { s.tie = None; same = false; } }
            } } }
            if same { break; }
        }
    }
    /// The point where a branch may begin: one that holds this cable already.
    pub fn branches(&self, cable: u32) -> impl Iterator<Item = (u32, u32)> { self.cables.iter().flat_map(|(k, c)| c.stops.iter().map(move |s| (*k, s))).filter_map(move |(k, s)| s.tie.filter(|t| t.0 == cable).map(|_| (k, s.id))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::tests::arm;
    use crate::{Project, What};

    #[test]
    fn it_is_kept_and_goes_with_its_parts() {
        let mut a = arm(1, 2);
        let (b, c) = (a.mech.components()[0].id, a.mech.components()[1].id);
        let s = |id, on: app_joint::CompId, at| Stop { id, on: on.number(), at, way: Some([0.0, 0.0, 1.0]), ..Stop::default() };
        let main = a.lay(Cable { name: "Motor".into(), stops: vec![s(1, b, [0.0; 3]), s(3, b, [5.0, 0.0, 2.0]), s(2, c, [1.0, 2.0, 3.0])], wires: vec![Wire { name: "GND".into(), color: "BK".into(), ..Wire::default() }], long: Some(120.0), ..Cable::default() });
        let side = a.lay(Cable { name: "Sensor".into(), sort: Sort::Bundle, stops: vec![Stop { tie: Some((main, 3)), ..s(1, b, [9.0; 3]) }, s(2, b, [0.0, 9.0, 0.0])], ..Cable::default() });
        a.sweep();
        assert_eq!(a.cables[&side].stops[0].at, [5.0, 0.0, 2.0], "a branch begins where the other cable is held");
        let mut p = Project::new("Cables");
        p.add(What::Assembly(a.clone()));
        let t = p.write();
        assert!(t.starts_with("(cad-project 56 "), "{t}");
        assert_eq!(Project::read(&t).unwrap(), p);
        // the plug goes, and the cable with it; what branched off stays where it was
        a.remove(&[c]);
        assert_eq!(a.cables.keys().copied().collect::<Vec<_>>(), [side]);
        assert!(a.cables[&side].stops[0].tie.is_none() && a.cables[&side].stops[0].at == [5.0, 0.0, 2.0]);
    }
    #[test]
    fn colors_and_sizes() {
        assert_eq!(looks("rd"), [204, 38, 32]);
        assert_eq!(looks("WHBK"), looks("WH"));
        assert_ne!(looks("GNYE"), looks("GN"));
        // AWG 24 with PVC is about 1.4 mm thick
        assert!((Wire::default().across() - 1.39).abs() < 0.01);
        assert_eq!((Cable::usual_bend(&Sort::Cable, 5.0, false), Cable::usual_bend(&Sort::Cable, 5.0, true)), (20.0, 40.0));
        assert_eq!(next_color(&[Wire { color: "BK".into(), ..Wire::default() }]), "RD");
    }
}
