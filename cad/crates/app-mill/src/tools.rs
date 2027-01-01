//! Cutters, materials to be cut and machines, with the values one starts from. They are the usual ones of workshops and tool makers, chosen
//! on the careful side: the sheet of the tool that is really in the spindle always knows better.
use crate::cutter::Cutter;
use ecad_say::{Said, say, word};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind { /** An end mill with a flat end. */ Flat, Ball, /** 90° at its tip: straight edges, and starting points for a drill. */ Point, Drill }
impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Flat, Kind::Ball, Kind::Point, Kind::Drill];
    pub fn id(self) -> &'static str { match self { Kind::Flat => "flat", Kind::Ball => "ball", Kind::Point => "point", Kind::Drill => "drill" } }
    pub fn name(self) -> Said { match self { Kind::Flat => say!("End mill"), Kind::Ball => say!("Ball end mill"), Kind::Point => say!("Chamfer mill 90°"), Kind::Drill => say!("Drill", as "tool") } }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool { pub kind: Kind, /** mm */ pub d: f64, /** So long are its edges, and so deep it may go. */ pub flute: f64, pub teeth: u32 }
/// Half the flat tip of a chamfer mill.
pub const TIP: f64 = 0.1;
/// Tip of a drill of 118°: so high for 1 mm across.
pub const POINT: f64 = 0.300_4;
impl Tool {
    /// The usual one of this size.
    pub fn new(kind: Kind, d: f64) -> Self {
        let near = |l: &[(f64, f64)]| l.windows(2).find(|w| d <= w[1].0).map_or(l[l.len() - 1].1, |w| w[0].1 + (w[1].1 - w[0].1) * ((d - w[0].0) / (w[1].0 - w[0].0)).max(0.0));
        let flute = match kind {
            Kind::Flat => near(&[(1.0, 3.0), (2.0, 6.0), (3.0, 12.0), (4.0, 14.0), (5.0, 16.0), (6.0, 20.0), (8.0, 25.0), (10.0, 30.0), (12.0, 35.0), (16.0, 40.0), (20.0, 45.0)]),
            Kind::Ball => near(&[(1.0, 3.0), (2.0, 8.0), (3.0, 12.0), (4.0, 14.0), (6.0, 20.0), (8.0, 25.0), (10.0, 30.0), (12.0, 32.0)]),
            Kind::Point => d / 2.0 - TIP,
            // the short row of DIN 338, a little less
            Kind::Drill => (15.5 * d.powf(0.7)).min(12.0 * d),
        };
        Self { kind, d, flute: (flute * 2.0).round() / 2.0, teeth: match kind { Kind::Flat if d >= 3.0 => 3, Kind::Point if d >= 6.0 => 4, _ => 2 } }
    }
    pub fn cutter(&self) -> Cutter { match self.kind { Kind::Flat => Cutter::flat(self.d), Kind::Ball => Cutter::ball(self.d), Kind::Point => Cutter { r: self.d / 2.0, round: 0.0, cone: Some((TIP, 1.0)) }, Kind::Drill => Cutter { r: self.d / 2.0, round: 0.0, cone: Some((0.0, 2.0 * POINT)) } } }
    pub fn name(&self) -> Said { say!("{} {} mm", self.kind.name(), num(self.d, 2)) }
    /// How it is written down, such as `flat 6 20 3`.
    pub fn id(&self) -> String { format!("{} {} {} {}", self.kind.id(), num(self.d, 3), num(self.flute, 2), self.teeth) }
    pub fn read(s: &str) -> Option<Self> {
        let mut w = s.split_whitespace();
        let (k, d) = (w.next()?, w.next()?.parse::<f64>().ok()?);
        let mut t = Self::new(Kind::ALL.into_iter().find(|q| q.id() == k)?, d);
        if let Some(f) = w.next() { t.flute = f.parse().ok()?; }
        if let Some(n) = w.next() { t.teeth = n.parse().ok()?; }
        (t.d.is_finite() && t.d >= 0.1 && t.d <= 100.0 && t.flute.is_finite() && t.flute > 0.0 && t.flute <= 500.0 && (1..=20).contains(&t.teeth)).then_some(t)
    }
}
/// Everything a tool shop has in the drawer, up to this size.
pub fn drawer(most: f64) -> Vec<Tool> {
    let mut l: Vec<Tool> = [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0].map(|d| Tool::new(Kind::Flat, d)).to_vec();
    // the long ones
    l.extend([(3.0, 20.0), (4.0, 25.0), (6.0, 40.0), (8.0, 45.0), (10.0, 55.0), (12.0, 60.0), (16.0, 75.0)].map(|(d, flute)| Tool { flute, ..Tool::new(Kind::Flat, d) }));
    l.extend([1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0].map(|d| Tool::new(Kind::Ball, d)));
    l.extend([(3.0, 25.0), (6.0, 45.0), (10.0, 60.0)].map(|(d, flute)| Tool { flute, ..Tool::new(Kind::Ball, d) }));
    l.extend([6.0, 10.0].map(|d| Tool::new(Kind::Point, d)));
    l.extend((10..=130).map(|i| Tool::new(Kind::Drill, f64::from(i) / 10.0)));
    l.retain(|t| t.d <= most || t.kind == Kind::Drill && t.d <= most * 1.7);
    l
}

/// What a material is for a cutter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    pub id: &'static str, pub name: &'static str, pub metal: bool,
    /// Speed of the edge, m/min, with hard metal.
    pub speed: f64, /** How much each tooth takes, for 1 mm across. */ pub bite: f64, /** How deep, in diameters, on a stiff machine. */ pub deep: f64,
    /// N/mm² that cutting takes.
    pub force: f64,
    /// For drills of high-speed steel: m/min, and mm for each turn and 1 mm across.
    pub drill: (f64, f64),
    /// What helps the chips and the edge.
    pub cool: &'static str, /** Something to know first. */ pub mind: Option<&'static str>,
}
pub const STUFFS: [Stuff; 10] = [
    Stuff { id: "alu", name: word!("Aluminium"), metal: true, speed: 250.0, bite: 0.012, deep: 1.0, force: 800.0, drill: (60.0, 0.02), cool: word!("Coolant, or air and a little spirit"), mind: None },
    Stuff { id: "brass", name: word!("Brass, bronze, copper"), metal: true, speed: 180.0, bite: 0.011, deep: 0.8, force: 900.0, drill: (45.0, 0.018), cool: word!("Air is enough for brass, coolant for copper"), mind: None },
    Stuff { id: "steel", name: word!("Steel"), metal: true, speed: 110.0, bite: 0.007, deep: 0.5, force: 2000.0, drill: (25.0, 0.017), cool: word!("Coolant or air"), mind: None },
    Stuff { id: "inox", name: word!("Stainless steel"), metal: true, speed: 65.0, bite: 0.005, deep: 0.35, force: 2400.0, drill: (12.0, 0.012), cool: word!("Plenty of coolant"), mind: Some(word!("Stainless hardens where the tool rubs. Never let it stand still in the cut")) },
    Stuff { id: "iron", name: word!("Cast iron"), metal: true, speed: 100.0, bite: 0.008, deep: 0.5, force: 1200.0, drill: (22.0, 0.02), cool: word!("Dry"), mind: Some(word!("The dust of cast iron grinds the guides of a machine. Cover them")) },
    Stuff { id: "ti", name: word!("Titanium"), metal: true, speed: 50.0, bite: 0.005, deep: 0.3, force: 1600.0, drill: (10.0, 0.01), cool: word!("Plenty of coolant"), mind: Some(word!("Thin chips of titanium can catch fire, and water makes it worse. Keep sand or a class D extinguisher at hand")) },
    Stuff { id: "plastic", name: word!("Plastic"), metal: false, speed: 250.0, bite: 0.018, deep: 1.0, force: 200.0, drill: (45.0, 0.02), cool: word!("Air. It melts when the feed is too slow"), mind: None },
    Stuff { id: "wood", name: word!("Wood"), metal: false, speed: 450.0, bite: 0.02, deep: 1.0, force: 80.0, drill: (60.0, 0.03), cool: word!("Dust collector"), mind: None },
    Stuff { id: "fibre", name: word!("Carbon or glass fibre"), metal: false, speed: 120.0, bite: 0.007, deep: 0.5, force: 400.0, drill: (40.0, 0.01), cool: word!("Dust collector, or under water"), mind: Some(word!("The dust of these fibres harms the lungs and conducts electricity. Wear a mask, and suck it off right at the tool")) },
    Stuff { id: "magnesium", name: word!("Magnesium"), metal: true, speed: 250.0, bite: 0.013, deep: 1.0, force: 500.0, drill: (60.0, 0.02), cool: word!("Dry with sharp tools, or oil"), mind: Some(word!("Chips of magnesium burn, and water makes it worse. Keep sand or a class D extinguisher at hand")) },
];
pub fn stuff(id: &str) -> &'static Stuff { STUFFS.iter().find(|s| s.id == id).unwrap_or(&STUFFS[0]) }

/// Which words the control of a machine understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control { Grbl, Mach, LinuxCnc, Fanuc, Haas, Siemens }
impl Control {
    pub fn name(self) -> &'static str { match self { Self::Grbl => "Grbl", Self::Mach => "Mach3 and Mach4", Self::LinuxCnc => "LinuxCNC", Self::Fanuc => "Fanuc", Self::Haas => "Haas", Self::Siemens => "Siemens Sinumerik" } }
    /// What its files end with.
    pub fn end(self) -> &'static str { match self { Self::Mach => "tap", Self::LinuxCnc => "ngc", Self::Siemens => "mpf", _ => "nc" } }
    /// It cannot change tools by itself, so each tool gets a file.
    pub fn one_each(self) -> bool { self == Self::Grbl }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Machine {
    /// How it is called in a file. Never changes.
    pub id: &'static str, pub name: &'static str, pub short: &'static str, pub say: &'static str, pub control: Control,
    pub room: [f64; 3], /** Turns a minute, least and most. */ pub turns: [f64; 2], /** mm/min */ pub feed: f64, pub rapid: f64, /** kW at the spindle. */ pub power: f64,
    /// Against a heavy machine, which is 1.
    pub stiff: f64, /** mm/s² */ pub accel: f64, /** Seconds for another tool. */ pub change: f64,
    /// The largest end mill it holds well, and the nut or holder above the tool: across, and how high.
    pub most: f64, pub holder: [f64; 2],
}
pub const MACHINES: [Machine; 6] = [
    Machine { id: "desk", name: word!("Small desk router, Grbl"), short: word!("Desk router"), say: word!("Such as a 3018"), control: Control::Grbl, room: [300.0, 180.0, 45.0], turns: [1000.0, 10_000.0], feed: 1000.0, rapid: 1500.0, power: 0.05, stiff: 0.08, accel: 60.0, change: 240.0, most: 6.0, holder: [17.0, 25.0] },
    Machine { id: "router", name: word!("Hobby router, Grbl"), short: word!("Router"), say: word!("A belt or screw driven one with a trim router"), control: Control::Grbl, room: [800.0, 800.0, 90.0], turns: [10_000.0, 30_000.0], feed: 3000.0, rapid: 5000.0, power: 0.7, stiff: 0.25, accel: 400.0, change: 180.0, most: 8.0, holder: [22.0, 30.0] },
    Machine { id: "mach", name: word!("Bench mill, Mach3 or Mach4"), short: word!("Bench mill"), say: word!("Changes tools by hand"), control: Control::Mach, room: [450.0, 200.0, 300.0], turns: [200.0, 6000.0], feed: 1500.0, rapid: 2500.0, power: 1.0, stiff: 0.45, accel: 300.0, change: 120.0, most: 16.0, holder: [40.0, 60.0] },
    Machine { id: "linux", name: word!("Mill with LinuxCNC"), short: word!("LinuxCNC mill"), say: word!("Changes tools by hand"), control: Control::LinuxCnc, room: [500.0, 300.0, 400.0], turns: [100.0, 8000.0], feed: 3000.0, rapid: 6000.0, power: 2.2, stiff: 0.6, accel: 600.0, change: 120.0, most: 16.0, holder: [40.0, 60.0] },
    Machine { id: "haas", name: word!("Machining centre, Haas"), short: word!("Haas"), say: word!("The size of a VF-2"), control: Control::Haas, room: [762.0, 406.0, 508.0], turns: [60.0, 8100.0], feed: 12_000.0, rapid: 25_000.0, power: 15.0, stiff: 1.0, accel: 3000.0, change: 8.0, most: 20.0, holder: [50.0, 60.0] },
    Machine { id: "fanuc", name: word!("Machining centre, Fanuc"), short: word!("Fanuc centre"), say: word!("Also for most controls that read the same words"), control: Control::Fanuc, room: [800.0, 500.0, 500.0], turns: [60.0, 10_000.0], feed: 12_000.0, rapid: 30_000.0, power: 11.0, stiff: 1.0, accel: 3000.0, change: 8.0, most: 20.0, holder: [50.0, 60.0] },
];
/// The seventh stands by itself, as it differs from the one before only in its words.
pub const SIEMENS: Machine = Machine { id: "siemens", name: word!("Machining centre, Siemens"), short: word!("Siemens centre"), say: word!("Sinumerik 828D and 840D"), control: Control::Siemens, ..MACHINES[5] };
pub fn machines() -> impl Iterator<Item = &'static Machine> { static S: Machine = SIEMENS; MACHINES.iter().chain([&S]) }
/// The machine with this name in a file, or the usual one.
pub fn machine(id: &str) -> &'static Machine { machines().find(|m| m.id == id).unwrap_or(&MACHINES[1]) }

/// How a tool runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run { /** Turns a minute. */ pub turns: f64, /** mm/min along, and straight down. */ pub feed: f64, pub down: f64, /** How deep and how far beside the last way, mm. */ pub deep: f64, pub beside: f64, /** kW */ pub power: f64, /** What holds it back. */ pub held: Option<Held> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held { /** It cannot turn faster. */ Fast, /** It cannot turn slower, so the edge gets hotter than is good. */ Slow, Feed, Power }

/// Less than this a tool only rubs, and a part would need thousands of rounds.
pub fn least_deep(t: &Tool) -> f64 { (t.d * 0.02).max(0.02) }

/// The values for a tool in this material on this machine. `hurry` = 1 for the usual ones, `most` = a slower spindle of one's own.
pub fn run(t: &Tool, s: &Stuff, m: &Machine, hurry: f64, most: Option<f64>) -> Run {
    let top = most.unwrap_or(m.turns[1]).clamp(m.turns[0], m.turns[1]);
    let v = if t.kind == Kind::Drill { s.drill.0 } else { s.speed };
    // light machines are run slower in metal
    let v = v * if s.metal && t.kind != Kind::Drill { m.stiff.powf(0.2) } else { 1.0 };
    let want = v * 1000.0 / (std::f64::consts::PI * t.d);
    let turns = want.clamp(m.turns[0], top);
    let mut held = if want > top * 1.02 { Some(Held::Fast) } else if want < m.turns[0] * 0.75 { Some(Held::Slow) } else { None };
    let turns = (turns / 10.0).round() * 10.0;
    if t.kind == Kind::Drill { let f = (turns * s.drill.1 * t.d * hurry).min(m.feed * 0.5); return Run { turns, feed: f, down: f, deep: t.d, beside: 0.0, power: s.force * std::f64::consts::PI * t.d * t.d / 4.0 * f / 60e6 / 0.8, held }; }
    let deep = (t.d * s.deep * m.stiff.powf(if s.metal { 1.0 } else { 0.35 })).min(t.flute).min(t.d * 1.5);
    let deep = ((deep * 20.0).round() / 20.0).max(0.05);
    let beside = t.d * if t.kind == Kind::Ball { 0.3 } else { 0.4 };
    let mut feed = turns * f64::from(t.teeth) * s.bite * t.d.max(0.5) * m.stiff.powf(if s.metal { 0.25 } else { 0.1 }) * hurry;
    if feed > m.feed { feed = m.feed; held = held.or(Some(Held::Feed)); }
    let power = |f: f64| deep * beside * f * s.force / 60e6 / 0.8;
    // not more than three quarters of what the spindle has
    let max = m.power * 0.75;
    if power(feed) > max { feed *= max / power(feed); held = Some(Held::Power); }
    let feed = (feed / 5.0).round().max(1.0) * 5.0;
    Run { turns, feed, down: (feed * if s.metal { 0.3 } else { 0.4 }).max(10.0).min(feed), deep, beside, power: power(feed), held }
}

/// A number without zeros at its end.
pub fn num(v: f64, digits: usize) -> String { let s = format!("{v:.digits$}"); let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }; if s == "-0" { "0".into() } else { s } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_that_a_workshop_would_take() {
        // 6 mm, three teeth, aluminium on a real machining centre: held back by 8100 turns
        let r = run(&Tool::new(Kind::Flat, 6.0), stuff("alu"), machine("haas"), 1.0, None);
        assert!(r.turns == 8100.0 && (1500.0..2000.0).contains(&r.feed) && r.deep == 6.0 && r.held == Some(Held::Fast), "{r:?}");
        // the same on a desk router takes a tenth of it
        let r = run(&Tool::new(Kind::Flat, 3.0), stuff("alu"), machine("desk"), 1.0, None);
        assert!(r.deep <= 0.3 && r.feed < 700.0 && r.power < 0.05, "{r:?}");
        let r = run(&Tool::new(Kind::Drill, 6.0), stuff("steel"), machine("fanuc"), 1.0, None);
        assert!((1200.0..1400.0).contains(&r.turns) && (100.0..160.0).contains(&r.feed), "{r:?}");
        // steel is too slow for a router that turns 10 000 at least
        assert_eq!(run(&Tool::new(Kind::Flat, 8.0), stuff("steel"), machine("router"), 1.0, None).held, Some(Held::Slow));
        for m in machines() { for s in &STUFFS { for t in drawer(m.most) { let r = run(&t, s, m, 1.0, None); assert!(r.turns >= m.turns[0] && r.turns <= m.turns[1] && r.feed > 0.0 && r.feed <= m.feed && r.down <= r.feed && r.deep > 0.0 && r.deep <= t.flute.max(t.d), "{} {} {t:?} {r:?}", m.id, s.id); } } }
    }
    #[test]
    fn written_and_read() {
        for t in drawer(16.0) { assert_eq!(Tool::read(&t.id()), Some(t)); }
        for s in ["", "flat", "flat x", "flat -3", "saw 3", "flat 3 0", "flat 3 10 99"] { assert_eq!(Tool::read(s), None, "{s}"); }
    }
}
