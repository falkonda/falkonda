//! Rolling bearings: how long they last (ISO 281:2007), whether they stand still loads (ISO 76), and which one to take.
use crate::line::cross;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { /** Deep groove ball bearing. */ Deep, /** Ball bearing at a slant of 40°, for a push along the axis. */ Slanted, /** Cylindrical rollers, free along the axis. */ Roller, /** Tapered rollers. */ Taper, /** Balls between two flat washers: a push along the axis alone. */ Thrust }
impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Deep, Kind::Slanted, Kind::Roller, Kind::Taper, Kind::Thrust];
    pub fn is_ball(self) -> bool { matches!(self, Kind::Deep | Kind::Slanted | Kind::Thrust) }
    /// The power in the sum of its life.
    pub fn power(self) -> f64 { if self.is_ball() { 3.0 } else { 10.0 / 3.0 } }
    /// It pushes along the axis by itself when it is loaded across, so there are always two of them.
    pub fn in_pairs(self) -> bool { matches!(self, Kind::Slanted | Kind::Taper) }
}

/// One bearing of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rolling {
    pub kind: Kind,
    pub name: &'static str,
    pub bore: f64,
    pub outer: f64,
    pub wide: f64,
    /// What it carries for a million turns, and standing still, in N.
    pub c: f64,
    pub c0: f64,
    pub f0: f64,
    pub e: f64,
    pub y: f64,
    pub y0: f64,
    /// As fast as it may turn with grease and with oil.
    pub grease: f64,
    pub oil: f64,
    pub mass: f64,
    /// From the closed side of its outer ring to where its force meets the axis. 0: in its middle.
    pub centre: f64,
}
pub fn find(name: &str) -> Option<&'static Rolling> { crate::catalog::ALL.iter().find(|b| b.name == name) }

/// e and Y of a deep groove bearing by f0·Fa/C0 (ISO 281, table 3; the steps between by straight lines).
const DEEP: [[f64; 3]; 9] = [[0.172, 0.19, 2.30], [0.345, 0.22, 1.99], [0.689, 0.26, 1.71], [1.03, 0.28, 1.55], [1.38, 0.30, 1.45], [2.07, 0.34, 1.31], [3.45, 0.38, 1.15], [5.17, 0.42, 1.04], [6.89, 0.44, 1.00]];
fn deep(x: f64) -> (f64, f64) {
    let x = x.clamp(DEEP[0][0], DEEP[8][0]);
    let i = (1..9).find(|i| x <= DEEP[*i][0]).unwrap_or(8);
    let t = (x - DEEP[i - 1][0]) / (DEEP[i][0] - DEEP[i - 1][0]);
    (DEEP[i - 1][1] + t * (DEEP[i][1] - DEEP[i - 1][1]), DEEP[i - 1][2] + t * (DEEP[i][2] - DEEP[i - 1][2]))
}

/// What a load means for a bearing: one that would wear it just as much straight across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Equal { pub p: f64, pub p0: f64, pub e: f64, pub x: f64, pub y: f64 }

impl Rolling {
    /// Halfway between its bore and its outside.
    pub fn middle(&self) -> f64 { 0.5 * (self.bore + self.outer) }
    /// The load below which the steel never tires (ISO 281, B.3.2.3, the simple way).
    pub fn endless(&self) -> f64 {
        let m = self.middle();
        if self.kind.is_ball() { self.c0 / 22.0 * if m > 100.0 { (100.0 / m).sqrt() } else { 1.0 } } else { self.c0 / 8.2 * if m > 100.0 { (100.0 / m).powf(0.3) } else { 1.0 } }
    }
    /// None where it can't take that load at all.
    pub fn equal(&self, across: f64, along: f64) -> Option<Equal> {
        let (fr, fa) = (across.abs(), along.abs());
        Some(match self.kind {
            Kind::Deep => {
                let (e, y) = deep(self.f0 * fa / self.c0);
                let (x, y) = if fa <= e * fr || fa == 0.0 { (1.0, 0.0) } else { (0.56, y) };
                Equal { p: x * fr + y * fa, p0: fr.max(0.6 * fr + 0.5 * fa), e, x, y }
            }
            Kind::Slanted => { let (x, y) = if fa <= self.e * fr { (1.0, 0.0) } else { (0.35, self.y) }; Equal { p: x * fr + y * fa, p0: fr.max(0.5 * fr + self.y0 * fa), e: self.e, x, y } }
            Kind::Taper => { let (x, y) = if fa <= self.e * fr { (1.0, 0.0) } else { (0.4, self.y) }; Equal { p: x * fr + y * fa, p0: fr.max(0.5 * fr + self.y0 * fa), e: self.e, x, y } }
            Kind::Roller => { if fa > 1e-6 { return None; } Equal { p: fr, p0: fr, e: 0.0, x: 1.0, y: 0.0 } }
            Kind::Thrust => { if fr > 1e-6 { return None; } Equal { p: fa, p0: fa, e: 0.0, x: 0.0, y: 1.0 } }
        })
    }
}

/// How sure it is that one lasts as long as said (ISO 281, table 12): in a hundred, and the factor a1.
pub const SURE: [(f64, f64); 7] = [(90.0, 1.0), (95.0, 0.64), (96.0, 0.55), (97.0, 0.47), (98.0, 0.37), (99.0, 0.25), (99.9, 0.093)];
pub fn sure(percent: f64) -> f64 {
    let p = percent.clamp(90.0, 99.9);
    let i = (1..SURE.len()).find(|i| p <= SURE[*i].0).unwrap_or(SURE.len() - 1);
    let (a, b) = (SURE[i - 1], SURE[i]);
    a.1 + (p - a.0) / (b.0 - a.0) * (b.1 - a.1)
}

/// How clean the lubricant stays (ISO 281, annex A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clean { /** Sealed for life, or oil through a fine filter. */ Very, /** Shields, or a good filter. */ Usual, /** Dust or wear of other parts gets in. */ Some, /** Dirty. */ Bad }
impl Clean { pub const ALL: [Clean; 4] = [Clean::Very, Clean::Usual, Clean::Some, Clean::Bad]; }

/// What makes it slide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oil { /** The number of its thickness: mm²/s at 40 °C. */ pub grade: f64, /** How warm it gets, °C. */ pub warm: f64, pub grease: bool, pub clean: Clean }
impl Oil {
    /// How thick it is when it is that warm, mm²/s: the line of Walther and Ubbelohde (ASTM D341) for an oil of index 95.
    pub fn thick(&self) -> f64 {
        // what an oil of index 95 has left at 100 °C, by the oils of ISO 3448
        const HOT: [(f64, f64); 12] = [(10.0, 2.55), (15.0, 3.3), (22.0, 4.25), (32.0, 5.4), (46.0, 6.8), (68.0, 8.7), (100.0, 11.4), (150.0, 15.0), (220.0, 19.4), (320.0, 24.6), (460.0, 30.9), (680.0, 39.0)];
        let i = (1..HOT.len()).find(|i| self.grade <= HOT[*i].0).unwrap_or(HOT.len() - 1);
        let (a, b) = (HOT[i - 1], HOT[i]);
        let hot = a.1 * (b.1 / a.1).powf((self.grade / a.0).ln() / (b.0 / a.0).ln());
        let w = |v: f64| (v + 0.7).log10().log10();
        let m = (w(self.grade) - w(hot)) / (373.15f64.log10() - 313.15f64.log10());
        let at = w(self.grade) - m * ((self.warm + 273.15).log10() - 313.15f64.log10());
        10f64.powf(10f64.powf(at)) - 0.7
    }
}
/// How thick the oil has to be for a bearing of this size at this speed (ISO 281, equations 28 and 29), mm²/s.
pub fn thick_enough(middle: f64, speed: f64) -> f64 { let n = speed.max(1.0); if n < 1000.0 { 45_000.0 * n.powf(-0.83) / middle.sqrt() } else { 4_500.0 / (n * middle).sqrt() } }

/// How much of the endless load dirt leaves, e_C (ISO 281, annex A, equations A.2 to A.13).
pub fn dirt(clean: Clean, grease: bool, kappa: f64, middle: f64) -> f64 {
    let (k, off) = match (grease, clean) {
        (false, Clean::Very) => (0.0864, 0.5663), (false, Clean::Usual) => (0.0432, 0.9987), (false, Clean::Some) => (0.0288, 1.6329), (false, Clean::Bad) => (0.0216, 2.3362),
        (true, Clean::Very) => (0.0864, 0.6796), (true, Clean::Usual) => (0.0432, 1.141), (true, Clean::Some) => (0.0177, 1.887), (true, Clean::Bad) => (0.0115, 2.662),
    };
    let a = (k * kappa.min(4.0).powf(0.68) * middle.powf(0.55)).min(1.0);
    (a * (1.0 - off / middle.cbrt())).max(0.0)
}
/// The factor of a modern life, a_ISO (ISO 281, equations 31 to 42): how well the oil parts steel from steel, against dirt and load.
pub fn modern(kind: Kind, kappa: f64, dirt: f64, endless: f64, p: f64) -> f64 {
    let k = kappa.min(4.0);
    if k < 0.1 || p <= 0.0 { return if k < 0.1 { 0.1 } else { 50.0 }; }
    let bend = if kind.is_ball() { if k < 0.4 { 2.5671 - 2.2649 / k.powf(0.054381) } else if k < 1.0 { 2.5671 - 1.9987 / k.powf(0.19087) } else { 2.5671 - 1.9987 / k.powf(0.071739) } }
        else if k < 0.4 { 1.5859 - 1.3993 / k.powf(0.054381) } else if k < 1.0 { 1.5859 - 1.2348 / k.powf(0.19087) } else { 1.5859 - 1.2348 / k.powf(0.071739) };
    let x = dirt * endless / p;
    let base = match kind { Kind::Thrust => 1.0 - bend.powf(0.83) * (x / 3.0).cbrt(), k if k.is_ball() => 1.0 - bend.powf(0.83) * x.cbrt(), _ => 1.0 - bend * x.powf(0.4) };
    if base <= 0.0 { return 50.0; }
    (0.1 * base.powf(if kind.is_ball() { -9.3 } else { -9.185 })).clamp(0.1, 50.0)
}

/// One stretch of what it does: how much of the time, how fast, and what pushes on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch { pub share: f64, pub speed: f64, pub across: f64, pub along: f64 }

/// What is asked of a bearing.
#[derive(Clone, Debug, PartialEq)]
pub struct Duty {
    pub stretches: Vec<Stretch>,
    /// It has to last that long, in hours, that surely, in a hundred.
    pub hours: f64,
    pub sure: f64,
    /// The worst push while it hardly turns, across and along.
    pub worst: (f64, f64),
    /// Shocks: 1 for a quiet machine, up to 1.5 and more for a hammering one.
    pub shock: f64,
    pub oil: Oil,
    /// Believe the modern sum where clean oil promises more than the simple one. Otherwise it may only take life away.
    pub believes: bool,
}
impl Default for Duty {
    fn default() -> Self { Self { stretches: vec![Stretch { share: 1.0, speed: 1500.0, across: 500.0, along: 0.0 }], hours: 10_000.0, sure: 90.0, worst: (0.0, 0.0), shock: 1.0, oil: Oil { grade: 100.0, warm: 60.0, grease: true, clean: Clean::Usual }, believes: false } }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Life {
    /// The load that stands for all stretches, and the one that stands for the worst moment.
    pub p: f64,
    pub p0: f64,
    /// Turns a minute on the average.
    pub speed: f64,
    /// Hours that nine of ten last, after the simple sum and after the modern one, and the modern one as surely as asked.
    pub basic: f64,
    pub modern: f64,
    pub a1: f64,
    pub a_iso: f64,
    pub thick: f64,
    pub enough: f64,
    pub kappa: f64,
    pub dirt: f64,
    /// C0 over P0.
    pub still: f64,
    /// Its speed over the one it may have.
    pub fast: f64,
    /// The load over C: below about 0.01 balls slide instead of roll.
    pub light: f64,
}
impl Life {
    /// Hours it lasts as surely as asked, and how much longer that is than asked. Above 1 it does.
    pub fn hours(&self, d: &Duty) -> f64 { if d.believes { self.modern } else { self.modern.min(self.basic * self.a1) } }
    pub fn of(&self, d: &Duty) -> f64 { self.hours(d) / d.hours.max(1e-9) }
}

/// How long a bearing lasts under that duty. None where it can't take the load.
pub fn life(b: &Rolling, d: &Duty) -> Option<Life> {
    let pw = b.kind.power();
    let (mut sum, mut turns, mut shares, mut p0, mut top) = (0.0, 0.0, 0.0, 0.0f64, 0.0f64);
    for s in d.stretches.iter().filter(|s| s.share > 0.0) {
        let q = b.equal(s.across * d.shock, s.along * d.shock)?;
        sum += q.p.powf(pw) * s.speed.abs() * s.share;
        turns += s.speed.abs() * s.share;
        shares += s.share;
        p0 = p0.max(q.p0);
        top = top.max(s.speed.abs());
    }
    p0 = p0.max(b.equal(d.worst.0, d.worst.1)?.p0);
    let speed = turns / shares.max(1e-12);
    let p = if turns > 0.0 { (sum / turns).powf(1.0 / pw) } else { p0 };
    let basic = if p > 0.0 && speed > 0.0 { (b.c / p).powf(pw) * 1e6 / (60.0 * speed) } else { f64::INFINITY };
    let (thick, enough) = (d.oil.thick(), thick_enough(b.middle(), speed));
    let kappa = thick / enough;
    let ec = dirt(d.oil.clean, d.oil.grease, kappa, b.middle());
    let a_iso = modern(b.kind, kappa, ec, b.endless(), p);
    let a1 = sure(d.sure);
    Some(Life { p, p0, speed, basic, modern: basic * a1 * a_iso, a1, a_iso, thick, enough, kappa, dirt: ec, still: if p0 > 0.0 { b.c0 / p0 } else { f64::INFINITY }, fast: top / if d.oil.grease { b.grease } else { b.oil }, light: p / b.c })
}

/// What has to be true of a bearing: it lasts, it doesn't get dents while it stands, it isn't too fast.
pub fn holds(l: &Life, d: &Duty, kind: Kind) -> bool { l.of(d) >= 1.0 && l.still >= rest(kind) && l.fast <= 1.0 }
/// The least C0 over P0 for a quiet run (ISO 76 leaves it to the maker; the catalogues say 1 for balls and 1.5 for rollers).
pub fn rest(kind: Kind) -> f64 { if kind.is_ball() { 1.0 } else { 1.5 } }

/// All bearings of a kind that hold, the smallest first. `bore`: exactly that wide, or 0 for any; `least`: the shaft has to be at least that thick.
pub fn pick(kinds: &[Kind], bore: f64, least: f64, outer: f64, d: &Duty) -> Vec<(&'static Rolling, Life)> {
    let mut l: Vec<_> = crate::catalog::ALL.iter().filter(|b| kinds.contains(&b.kind) && (bore <= 0.0 || (b.bore - bore).abs() < 1e-6) && b.bore >= least && (outer <= 0.0 || b.outer <= outer))
        .filter_map(|b| life(b, d).filter(|l| holds(l, d, b.kind)).map(|l| (b, l))).collect();
    let size = |b: &Rolling| b.outer * b.outer * b.wide;
    l.sort_by(|a, b| size(a.0).total_cmp(&size(b.0)).then(a.0.name.cmp(b.0.name)));
    l
}

/// Two bearings that stand against each other push each other apart when they are loaded across. What presses along the axis on each,
/// where `push` acts from the first towards the second (the usual way of the catalogues, with half of 1/Y).
pub fn pair(a: (f64, f64), b: (f64, f64), push: f64) -> (f64, f64) {
    let own = |(fr, y): (f64, f64)| 0.5 * fr / y;
    let (sa, sb) = (own(a), own(b));
    // the one the push drives into its cup takes it on top of what the other one gives
    if sa + push >= sb { (sa, sa + push) } else { (sb - push, sb) }
}
/// The least C that would do for that duty with the simple sum: what one looks up in a catalogue.
pub fn needed(kind: Kind, p: f64, speed: f64, hours: f64, a1: f64) -> f64 { p * (hours / a1 * 60.0 * speed / 1e6).powf(1.0 / kind.power()) }
/// The temperature at which the oil would just be thick enough.
pub fn coolest(o: &Oil, middle: f64, speed: f64) -> f64 { let need = thick_enough(middle, speed); cross(-20.0, 200.0, |t| Oil { warm: t, ..*o }.thick() - need) }
