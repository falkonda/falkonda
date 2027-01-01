//! What insulation and copper foil are made of, and how that changes with frequency.
//!
//! A maker gives permittivity and loss at one or at several frequencies. Loss at one of them says how fast the
//! permittivity falls around it, as nothing may have an effect before its cause. So the fall comes from the loss
//! here, and the makers' own values for it, which they measure in different ways, are only what it is checked with.

use ecad_say::word;
use std::f64::consts::TAU;
use std::sync::LazyLock;

/// The frequency that permittivity and loss are for where nobody says it, in hertz.
pub const USUAL: f64 = 1e9;
/// Where permittivity begins and ends to fall, in radians per second. It ends at 1 THz, far above all that boards
/// carry, or loss would get less from some 20 GHz on, which no measurement shows.
const FALLS: [f64; 2] = [1e4, TAU * 1e12];
/// Between them the loss may change at these frequencies, in hertz.
const BENDS: [f64; 5] = [3e8, 1e9, 3e9, 1e10, 3e10];
const MIL: f64 = 0.0254;

/// Copper foil by the names that makers use, with how rough its two sides are in the middle, as the root of the
/// mean square in micrometres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Foil {
    pub name: &'static str,
    pub words: &'static str,
    pub roughness: f64,
}

/// From the roughest to the smoothest. A peak to valley of 5.2, 3.8, 2.4 and 1.4 µm, over 2√3.
pub const FOILS: [Foil; 4] = [
    Foil { name: "std", words: word!("usual foil"), roughness: 1.5 },
    Foil { name: "rtf", words: word!("foil with its rough side treated"), roughness: 1.1 },
    Foil { name: "vlp", words: word!("smooth foil"), roughness: 0.7 },
    Foil { name: "hvlp", words: word!("very smooth foil"), roughness: 0.4 },
];

impl Foil {
    pub fn named(name: &str) -> Option<&'static Foil> {
        FOILS.iter().find(|f| f.name.eq_ignore_ascii_case(name))
    }
}

/// An insulating material as its maker describes it.
#[derive(PartialEq, Debug)]
pub struct Laminate {
    pub name: &'static str,
    others: Vec<String>,
    pub foil: &'static Foil,
    /// Its permittivity was measured without copper on it.
    pub is_bare: bool,
    pub points: Vec<Point>,
}

/// What a maker says about one frequency.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    pub hertz: f64,
    pub permittivity: f64,
    pub loss: f64,
}

/// Woven glass inside of insulation. Lengths are in millimetres.
#[derive(PartialEq, Debug)]
pub struct Cloth {
    pub name: &'static str,
    pub warp: Bundles,
    pub fill: Bundles,
    /// How thick its glass would be as a plain pane.
    pub glass: f64,
    /// Whether somebody measured its bundles. Otherwise they are guessed from its thickness.
    pub is_measured: bool,
}

/// Threads in one direction, side by side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bundles {
    /// From one bundle to the next.
    pub pitch: f64,
    pub height: f64,
    pub width: f64,
}

/// What is known about a sheet beside its values.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Made {
    pub laminate: Option<&'static Laminate>,
    pub cloth: Option<&'static Cloth>,
    pub foil: Option<&'static Foil>,
    /// The frequency that permittivity and loss are for.
    pub hertz: f64,
}

impl Made {
    /// Nothing but the values is known.
    pub const PLAIN: Made = Made { laminate: None, cloth: None, foil: None, hertz: USUAL };
}

impl Default for Made {
    fn default() -> Made {
        Made::PLAIN
    }
}

fn plain(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

fn lines(list: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    list.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('|').map(str::trim).collect())
}

static LAMINATES: LazyLock<Vec<Laminate>> = LazyLock::new(|| {
    let point = |text: &str| {
        let mut v = text.split_whitespace().map_while(|v| v.parse().ok());
        Some(Point { hertz: v.next()? * 1e9, permittivity: v.next()?, loss: v.next()? })
    };
    let read = |f: Vec<&'static str>| {
        let &[name, others, foil, how, points] = &f[..] else { return None };
        let mut others: Vec<String> = others.split(',').map(plain).collect();
        others.push(plain(name));
        let points = points.split(',').filter_map(point).collect();
        Some(Laminate { name, others, foil: Foil::named(foil)?, is_bare: how == "bare", points })
    };
    lines(include_str!("laminates.txt")).filter_map(read).collect()
});

static CLOTHS: LazyLock<Vec<Cloth>> = LazyLock::new(|| {
    let two = |text: &str| {
        let mut v = text.split_whitespace().map_while(|v| v.trim_start_matches('~').parse::<f64>().ok());
        Some([v.next()? * MIL, v.next()? * MIL])
    };
    let read = |f: Vec<&'static str>| {
        let &[name, weight, pitch, warp, fill] = &f[..] else { return None };
        let bundles = |pitch: f64, size: &str| two(size).map(|[height, width]| Bundles { pitch, height, width });
        let [along, across] = two(pitch)?;
        let is_measured = !warp.starts_with('~');
        // Glass weighs 2.54 grams per cubic centimetre.
        let glass = weight.parse::<f64>().ok()? / 2540.0;
        Some(Cloth { name, warp: bundles(along, warp)?, fill: bundles(across, fill)?, glass, is_measured })
    };
    lines(include_str!("cloths.txt")).filter_map(read).collect()
});

impl Laminate {
    pub fn all() -> &'static [Laminate] {
        &LAMINATES
    }

    /// The one that a name of a material speaks of, such as `Isola FR408HR 1080`.
    pub fn named(text: &str) -> Option<&'static Laminate> {
        let text = plain(text);
        LAMINATES.iter().find(|l| l.others.iter().any(|o| text.contains(o.as_str())))
    }

    /// What its maker says about the frequency that lies the nearest.
    pub fn at(&self, hertz: f64) -> Point {
        let off = |p: &&Point| (p.hertz / hertz).ln().abs();
        *self.points.iter().min_by(|a, b| off(a).total_cmp(&off(b))).expect("each has some")
    }

    /// The frequency for which somebody took these values from the maker's sheet.
    fn meant(&self, permittivity: f64, loss: f64) -> f64 {
        let off = |p: &&Point| (loss / p.loss).ln().abs() + (permittivity / p.permittivity).ln().abs();
        self.points.iter().min_by(|a, b| off(a).total_cmp(&off(b))).map_or(USUAL, |p| p.hertz)
    }
}

/// How much more a sheet between two layers of foil seems to take than the same sheet without foil. The teeth of the
/// foil reach into it from both sides, so its height is less for the field than for a ruler. After Simonovich,
/// who found it in two boards. `height` is in millimetres, `roughness` in micrometres.
pub fn between_foils(height: f64, roughness: f64) -> f64 {
    let teeth = roughness * 12f64.sqrt() * 1e-3;
    height / (height - 2.0 * teeth).max(0.8 * height)
}

impl Cloth {
    pub fn all() -> &'static [Cloth] {
        &CLOTHS
    }

    /// The one that a name of a material speaks of, such as `7628` or `FR408HR 2x1080`.
    pub fn named(text: &str) -> Option<&'static Cloth> {
        let mut words = text.split(|c: char| !c.is_ascii_digit()).filter(|w| w.len() >= 3);
        words.find_map(|w| CLOTHS.iter().find(|c| c.name == w))
    }

    /// From one side of the cloth to the other.
    pub fn height(&self) -> f64 {
        self.warp.height + self.fill.height
    }

    /// What a sheet of some height is mostly made with, and how many cloths of it.
    pub fn usual(height: f64) -> (&'static Cloth, usize) {
        const UP_TO: [(f64, &str); 5] = [(0.06, "106"), (0.09, "1080"), (0.107, "3313"), (0.15, "2116"), (0.3, "7628")];
        let named = |name: &str| Cloth::named(name).expect("it is in the list");
        match UP_TO.iter().find(|u| height <= u.0) {
            Some(u) => (named(u.1), 1),
            None => (named("7628"), (height / 0.2).round() as usize),
        }
    }

    /// How many of this cloth fill a sheet.
    pub fn count(&self, height: f64) -> usize {
        // One of them pressed has as much resin as makes it 2.4 times as thick as its glass, up to 4 for thin ones.
        let one = 1.25 * self.height().max(2.4 * self.glass);
        ((height / one).floor() as usize).max(1)
    }
}

impl Made {
    /// Whether the board has the very number of the maker's sheet, which was measured without foil. One that somebody
    /// found with finished lines has the foil in it already.
    pub(crate) fn is_bare(&self, permittivity: f64) -> bool {
        self.laminate.is_some_and(|l| l.is_bare && (l.at(self.hertz).permittivity / permittivity - 1.0).abs() < 0.004)
    }

    /// What the name of a material says, with its values and the frequency that the board gives for them.
    pub fn of(name: &str, permittivity: f64, loss: f64, hertz: Option<f64>) -> Made {
        let laminate = Laminate::named(name);
        // KiCad writes 1 GHz everywhere without being asked, so that says nothing.
        let said = hertz.filter(|&h| h > 0.0 && h != USUAL);
        let hertz = said.or(laminate.map(|l| l.meant(permittivity, loss))).unwrap_or(USUAL);
        let mut words = name.split(|c: char| !c.is_ascii_alphanumeric());
        // Without the digits of the laminate, as in Megtron 6 or 370HR 1080.
        Made { laminate, cloth: Cloth::named(name), foil: words.find_map(Foil::named), hertz }
    }

    /// Tells materials apart that change differently with frequency.
    pub(crate) fn key(&self) -> [i64; 2] {
        let laminate = self.laminate.and_then(|l| LAMINATES.iter().position(|o| std::ptr::eq(o, l)));
        [laminate.map_or(-1, |i| i as i64), self.hertz.round() as i64]
    }
}

/// How a material changes with frequency: an even spread of things that turn with the field at their own speed,
/// which is the model of Djordjevic and Sarkar, with more or less of them from band to band.
#[derive(Clone, PartialEq, Debug)]
pub struct Curve {
    /// Where a band begins and ends in radians per second, and how much there is in it.
    bands: Vec<([f64; 2], f64)>,
    /// What the bands add at the frequency that the values are for.
    given: f64,
}

/// What one band adds to the permittivity, and takes as loss, if there is as much as 1 in it.
fn band([low, high]: [f64; 2], omega: f64) -> [f64; 2] {
    let size = ((high * high + omega * omega) / (low * low + omega * omega)).ln() / 2.0;
    [size, (omega / low).atan() - (omega / high).atan()]
}

impl Curve {
    pub fn new(loss: f64, made: &Made) -> Curve {
        let mut bands = made.laminate.map_or_else(|| vec![(FALLS, 1.0)], |l| fit(l, made.hertz));
        let sum = |i: usize| bands.iter().map(|b| b.1 * band(b.0, TAU * made.hertz)[i]).sum::<f64>();
        let by = loss / sum(1);
        let given = by * sum(0);
        bands.iter_mut().for_each(|b| b.1 *= by);
        Curve { bands, given }
    }

    /// How far the permittivity is from what the maker says and how large its lossy part is, both as a part of
    /// the permittivity that the maker says.
    pub fn at(&self, hertz: f64) -> [f64; 2] {
        let each = self.bands.iter().map(|b| (band(b.0, TAU * hertz), b.1));
        let [more, loss] = each.fold([0.0; 2], |sum, (v, by)| [sum[0] + by * v[0], sum[1] + by * v[1]]);
        [more - self.given, loss]
    }
}

/// How much there is in each band for the loss that a maker gives. Neighbours are kept alike as far as the
/// loss allows it, so what nobody measured follows what was.
fn fit(laminate: &Laminate, hertz: f64) -> Vec<([f64; 2], f64)> {
    const ALIKE: f64 = 0.1;
    let mut edges = vec![FALLS[0]];
    edges.extend(BENDS.map(|h| TAU * h));
    edges.push(FALLS[1]);
    let bands: Vec<[f64; 2]> = edges.windows(2).map(|e| [e[0], e[1]]).collect();
    let own = laminate.at(hertz).permittivity;
    // Rows of what each band adds, and what they should add up to, all as parts of the loss.
    let mut rows: Vec<(Vec<f64>, f64)> = Vec::new();
    let mean = laminate.points.iter().map(|p| p.loss).sum::<f64>() / laminate.points.len() as f64;
    for p in &laminate.points {
        rows.push((bands.iter().map(|&b| band(b, TAU * p.hertz)[1]).collect(), p.loss * p.permittivity / own / mean));
    }
    for i in 1..bands.len() {
        let row = (0..bands.len()).map(|j| if j == i { ALIKE } else if j + 1 == i { -ALIKE } else { 0.0 });
        rows.push((row.collect(), 0.0));
    }
    let mut much = vec![0.6; bands.len()];
    for _ in 0..4000 {
        for j in 0..much.len() {
            let (mut up, mut down) = (0.0, 0.0);
            for (row, wanted) in &rows {
                let rest: f64 = row.iter().zip(&much).enumerate().filter(|(k, _)| *k != j).map(|(_, (r, m))| r * m).sum();
                up += row[j] * (wanted - rest);
                down += row[j] * row[j];
            }
            much[j] = (up / down).max(0.0);
        }
    }
    bands.into_iter().zip(much).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_are_read() {
        let count = |list: &str| list.lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(Laminate::all().len(), count(include_str!("laminates.txt")));
        assert_eq!(Cloth::all().len(), count(include_str!("cloths.txt")));
        assert!(Laminate::all().iter().all(|l| l.points.len() >= 2));
        for c in Cloth::all() {
            assert!([c.warp, c.fill].iter().all(|b| b.width < b.pitch && b.height < b.width), "{}", c.name);
        }
    }

    #[test]
    fn names_are_understood() {
        let made = Made::of("Isola FR408-HR 2x1080 VLP", 3.65, 0.0095, None);
        assert_eq!(made.laminate.unwrap().name, "FR408HR");
        assert_eq!(made.cloth.unwrap().name, "1080");
        assert_eq!(made.foil.unwrap().name, "vlp");
        assert_eq!(made.hertz, 1e10);
        assert_eq!(Made::of("FR408HR", 3.69, 0.0091, Some(1e9)).hertz, 1e9);
        assert_eq!(Made::of("FR408HR", 3.69, 0.0091, Some(5e9)).hertz, 5e9);
        assert_eq!(Made::of("7628", 4.4, 0.0168, None).cloth.unwrap().name, "7628");
        assert_eq!(Made::of("FR4", 4.5, 0.02, Some(1e9)), Made::default());
        assert_eq!(Made::of("FR-4 core", 4.6, 0.02, None), Made::default());
    }

    /// The worst is 370HR, whose sheet jumps from 0.016 to 0.021 between 1 and 2 GHz.
    #[test]
    fn curves_follow_the_loss_that_makers_give() {
        for l in Laminate::all() {
            let given = l.at(1e10);
            let curve = Curve::new(given.loss, &Made { laminate: Some(l), hertz: given.hertz, ..Made::default() });
            let mut worst = 0.0f64;
            for p in &l.points {
                let [more, lossy] = curve.at(p.hertz);
                let loss = lossy / (1.0 + more);
                println!(
                    "{:12} {:5.1} GHz  loss {:.4} for {:.4}  permittivity {:.3} for {:.3}",
                    l.name, p.hertz / 1e9, loss, p.loss, given.permittivity * (1.0 + more), p.permittivity
                );
                worst = worst.max((loss / p.loss - 1.0).abs());
            }
            println!("{:12} beyond: {:.4} at 40 GHz", l.name, curve.at(4e10)[1]);
            assert!(worst < 0.16, "{} {worst}", l.name);
        }
    }

    #[test]
    fn a_plain_material_changes_as_before() {
        let curve = Curve::new(0.02, &Made::default());
        let [more, loss] = curve.at(1e9);
        assert!(more.abs() < 1e-12 && (loss - 0.02).abs() < 1e-12);
        // By 2/π of the loss for each time that the frequency grows by e.
        let fall = curve.at(1e10)[0];
        assert!((fall + 0.02 * 2.0 / std::f64::consts::PI * 10f64.ln()).abs() < 3e-4, "{fall}");
    }
}
