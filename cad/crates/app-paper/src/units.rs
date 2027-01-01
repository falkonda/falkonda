//! In what sizes are told: millimetres, or inches as workshops in America read them.

use crate::size::Tolerance;
use crate::words::num;

pub(crate) const INCH: f64 = 25.4;

/// In what the sizes of a sheet are written. The part itself always is in millimetres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Unit { #[default] Mm, Inch }

impl Unit {
    pub fn name(self) -> &'static str { if self == Unit::Inch { "in" } else { "mm" } }
    /// How many millimetres one of it is.
    pub fn mm(self) -> f64 { if self == Unit::Inch { INCH } else { 1.0 } }
}

/// How lengths are written on a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Style {
    pub unit: Unit,
    /// Decimals of every size. Without it a millimetre has as many as say something, and an inch three.
    pub places: Option<u8>,
    /// The other unit stands behind it in brackets.
    pub both: bool,
}

/// How rough something is in thousandths of a millimetre, from millionths of an inch: by the steps that belong together.
pub(crate) fn ra_of(v: f64) -> f64 {
    const PAIRS: [(f64, f64); 12] = [(1.0, 0.025), (2.0, 0.05), (4.0, 0.1), (8.0, 0.2), (16.0, 0.4), (32.0, 0.8), (63.0, 1.6), (125.0, 3.2), (250.0, 6.3), (500.0, 12.5), (1000.0, 25.0), (2000.0, 50.0)];
    PAIRS.iter().find(|p| (p.0 - v).abs() < 0.03 * v).map_or(v * 0.0254, |p| p.1)
}

/// Inches as ASME Y14.5 asks for: always all decimals, and no nought before the point.
fn inches(mm: f64, n: usize) -> String {
    let t = format!("{:.n$}", mm.abs() / INCH + 1e-9);
    let t = t.strip_prefix("0.").map_or(t.clone(), |r| format!(".{r}"));
    if mm < 0.0 && t.bytes().any(|b| (b'1'..=b'9').contains(&b)) { format!("-{t}") } else { t }
}

impl Style {
    /// A length by itself.
    pub(crate) fn len(&self, mm: f64) -> String { self.put(mm, self.least()) }
    /// So many decimals a size has at least.
    pub(crate) fn least(&self) -> usize { self.places.map_or(if self.unit == Unit::Inch { 3 } else { 0 }, usize::from) }
    /// With `n` decimals. A millimetre of which nobody chose them has only those that say something.
    pub(crate) fn put(&self, mm: f64, n: usize) -> String {
        if !mm.is_finite() { return "?".into(); }
        match (self.unit, self.places) {
            (Unit::Inch, _) => inches(mm, n),
            (Unit::Mm, None) => num(mm, 3),
            (Unit::Mm, Some(_)) => { let t = format!("{:.n$}", mm.abs() + 1e-9); if mm < 0.0 && t.bytes().any(|b| (b'1'..=b'9').contains(&b)) { format!("-{t}") } else { t } }
        }
    }
    /// How many decimals a size and its tolerance take together: in inches both have the same number of them.
    pub(crate) fn digits(&self, t: &Tolerance, size: f64) -> usize {
        let n = self.least();
        if self.unit == Unit::Mm && self.places.is_none() { return n; }
        let Ok(Some((up, lo))) = t.limits(size) else { return n };
        let (k, most) = if self.unit == Unit::Inch { (1.0 / INCH, 4) } else { (1.0, 3) };
        let fits = |n: usize| [up, lo].iter().all(|v| { let v = v.abs() * k; let s = 10f64.powi(n as i32); v < 1e-9 || ((v * s).round() / s - v).abs() <= 0.04 * v });
        (n..=most.max(n)).find(|n| fits(*n)).unwrap_or(most.max(n))
    }
    /// How far something may be off, without a sign.
    pub(crate) fn off(&self, mm: f64, n: usize) -> String { if self.unit == Unit::Mm && self.places.is_none() { num(mm.abs(), 3) } else { self.put(mm.abs(), n) } }
    /// `+0.021`, `−0.007` or `0`
    pub(crate) fn signed(&self, mm: f64, n: usize) -> String {
        let t = self.off(mm, n);
        if !t.bytes().any(|b| (b'1'..=b'9').contains(&b)) { return if self.unit == Unit::Inch { format!("{}{t}", if mm < 0.0 { "−" } else { "+" }) } else { "0".into() }; }
        format!("{}{t}", if mm < 0.0 { "−" } else { "+" })
    }
    /// The same length in the other unit, where a sheet has both.
    pub(crate) fn other(&self) -> Option<Style> { self.both.then(|| Style { unit: if self.unit == Unit::Inch { Unit::Mm } else { Unit::Inch }, ..Style::default() }) }
    /// A length by itself, with the other unit behind it where a sheet has both.
    pub(crate) fn told(&self, mm: f64) -> String { self.len(mm) + &self.other().map_or(String::new(), |o| format!(" [{}]", o.len(mm))) }
    /// How wide the zone of a tolerance is: with as many decimals as it needs.
    pub(crate) fn zone(&self, mm: f64) -> String {
        if self.unit == Unit::Mm { return num(mm, 4); }
        self.put(mm, (3..5).find(|n| { let s = 10f64.powi(*n); let v = mm / INCH; ((v * s).round() / s - v).abs() <= 0.02 * v }).unwrap_or(4) as usize)
    }
    /// How rough: in thousandths of a millimetre, or in millionths of an inch by the steps that are usual there.
    pub(crate) fn rough(&self, ra: f64) -> String {
        if self.unit == Unit::Mm { return num(ra, 3); }
        const USUAL: [f64; 14] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 20.0, 40.0];
        let v = ra / 0.0254;
        USUAL.into_iter().find(|u| (u - v).abs() < 0.03 * v).map_or_else(|| num(v, if v < 10.0 { 1 } else { 0 }), |u| num(u, 0))
    }
    /// Grams, or kilograms from one on; pounds with inches.
    pub(crate) fn mass(&self, g: f64) -> String {
        if self.unit == Unit::Inch { let lb = g / 453.592_37; return format!("{} lb", num(lb, if lb < 0.1 { 4 } else if lb < 10.0 { 3 } else { 1 })); }
        if g >= 1000.0 { format!("{} kg", num(g / 1000.0, 2)) } else { format!("{} g", num(g, if g < 10.0 { 2 } else { 1 })) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inches_are_written_as_in_america() {
        let s = Style { unit: Unit::Inch, ..Style::default() };
        for (mm, t) in [(25.4, "1.000"), (12.7, ".500"), (6.35, ".250"), (-12.7, "-.500"), (0.0, ".000"), (100.0, "3.937"), (0.0001, ".000"), (-0.0001, ".000"), (304.8, "12.000")] { assert_eq!(s.len(mm), t); }
        assert_eq!(Style { places: Some(2), ..s }.len(12.7), ".50");
        assert_eq!(s.len(f64::NAN), "?");
        // size and tolerance have the same decimals, as many as the tolerance needs
        assert_eq!((s.digits(&Tolerance::None, 25.4), s.digits(&Tolerance::Both(0.127), 25.4), s.digits(&Tolerance::Both(0.0127), 25.4)), (3, 3, 4));
        assert_eq!((s.signed(0.127, 3), s.signed(-0.0254, 3), s.signed(0.0, 3)), ("+.005".into(), "−.001".into(), "+.000".into()));
        for (ra, t) in [(0.4, "16"), (0.8, "32"), (1.6, "63"), (3.2, "125"), (6.3, "250"), (12.5, "500"), (0.1, "4"), (5.0, "197")] { assert_eq!(s.rough(ra), t); }
        assert_eq!((s.mass(453.59237), s.mass(45359.237), s.mass(10.0)), ("1 lb".into(), "100 lb".into(), "0.022 lb".into()));
    }

    #[test]
    fn millimetres_have_as_many_decimals_as_somebody_chose() {
        let s = Style::default();
        assert_eq!((s.len(12.5), s.signed(0.021, 0), s.signed(0.0, 0), s.told(25.4)), ("12.5".into(), "+0.021".into(), "0".into(), "25.4".into()));
        let s = Style { places: Some(2), both: true, ..s };
        assert_eq!((s.len(12.5), s.len(-0.001), s.told(25.4)), ("12.50".into(), "0.00".into(), "25.40 [1.000]".into()));
        assert_eq!(Style { unit: Unit::Inch, ..s }.told(12.7), ".50 [12.7]");
        let s = Style { unit: Unit::Inch, ..Style::default() };
        assert_eq!((s.zone(0.254), s.zone(0.0127), Style::default().zone(0.05)), (".010".into(), ".0005".into(), "0.05".into()));
    }
}
