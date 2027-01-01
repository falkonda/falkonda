//! The table of what chips take for themselves, and batteries as people write them.

use std::sync::LazyLock;

/// How a chip comes to rest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Regulator,
    Itself,
    Told,
    Always,
    Charger,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Row {
    names: Vec<&'static str>,
    pub way: Way,
    /// Amperes at work and at rest.
    pub works: f64,
    pub rests: Option<f64>,
    pub source: &'static str,
    /// Nobody has read it again.
    pub is_open: bool,
}

/// `55 µA`, `0.35 mA`.
fn amps(text: &str) -> Option<f64> {
    let (number, unit) = text.split_once(' ')?;
    let of = match unit {
        "µA" => 1e-6,
        "mA" => 1e-3,
        _ => return None,
    };
    Some(number.parse::<f64>().ok()? * of)
}

static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
    let lines = include_str!("drain.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
    let row = |line: &'static str| {
        let own: Vec<&str> = line.split('|').map(str::trim).collect();
        let [names, way, works, rests, source] = own[..] else { panic!("{line}") };
        let way = match way {
            "regulator" => Way::Regulator,
            "itself" => Way::Itself,
            "told" => Way::Told,
            "always" => Way::Always,
            "charger" => Way::Charger,
            _ => panic!("{line}"),
        };
        let bare = source.strip_suffix(", by heart");
        Row {
            names: names.split_whitespace().collect(),
            way,
            works: amps(works).unwrap_or_else(|| panic!("{line}")),
            rests: (rests != "-").then(|| amps(rests).unwrap_or_else(|| panic!("{line}"))),
            source: bare.unwrap_or(source),
            is_open: bare.is_some(),
        }
    };
    lines.map(row).collect()
});

/// What is known of a part with these names in capitals.
pub(crate) fn row(names: &str) -> Option<&'static Row> {
    let fits = ROWS.iter().filter_map(|r| {
        let fits = r.names.iter().filter(|n| crate::relay::find(names, n).is_some());
        Some((fits.map(|n| n.len()).max()?, r))
    });
    fits.max_by(|a, b| a.0.cmp(&b.0).then(a.1.works.total_cmp(&b.1.works))).map(|f| f.1)
}

/// What a battery is made of, as far as it matters here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cells {
    /// Can be charged: 4.2 V when full, 3 V when empty.
    Lithium,
    /// Coin cells and others that can't, with 3 V.
    Coin,
    /// 1.5 V a cell.
    Alkaline,
    Other,
}

impl Cells {
    /// By the voltage that a cell of it usually has.
    pub(crate) fn of(volts: f64) -> Cells {
        match volts {
            v if (v - 3.7).abs() < 0.11 => Cells::Lithium,
            v if (v - 3.0).abs() < 0.01 => Cells::Coin,
            v if (v - 1.5).abs() < 0.01 || (v - 9.0).abs() < 0.01 => Cells::Alkaline,
            _ => Cells::Other,
        }
    }

    /// The part of its charge that is left at so many volts, of 1 for the usual voltage of the battery. By usual curves
    /// at small currents.
    pub(crate) fn left(self, volts: f64) -> f64 {
        let curve: &[(f64, f64)] = match self {
            // The same that the model of a MAX17048 has.
            Cells::Lithium => &[
                (0.811, 0.0), (0.932, 0.05), (0.973, 0.1), (1.0, 0.25), (1.022, 0.45), (1.046, 0.6), (1.081, 0.8), (1.13, 1.0),
            ],
            // 3 V for most of its life, then down to 2 V.
            Cells::Coin => &[(0.667, 0.0), (0.833, 0.07), (0.9, 0.15), (0.94, 0.4), (0.967, 0.9), (1.0, 1.0)],
            Cells::Alkaline => &[(0.533, 0.0), (0.667, 0.08), (0.733, 0.2), (0.8, 0.4), (0.867, 0.7), (0.933, 0.9), (1.0, 1.0)],
            Cells::Other => return 0.0,
        };
        let after = curve.iter().position(|p| p.0 >= volts).unwrap_or(curve.len());
        match after {
            0 => 0.0,
            n if n == curve.len() => 1.0,
            n => {
                let ((a, u), (b, v)) = (curve[n - 1], curve[n]);
                u + (v - u) * (volts - a) / (b - a)
            }
        }
    }

    /// From where to where the voltage goes while it empties, of 1 for the usual one.
    pub(crate) fn empty(self) -> f64 {
        match self {
            Cells::Lithium => 0.811,
            Cells::Coin => 0.667,
            Cells::Alkaline => 0.533,
            Cells::Other => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_read_whole() {
        assert!(ROWS.len() > 15);
        assert!(ROWS.iter().all(|r| r.rests.is_none_or(|rests| rests < r.works)));
        // Nothing tells which of the two it is, so the one that takes more.
        let works = |name: &str, amps: f64| row(name).is_some_and(|r| (r.works - amps).abs() < 1e-9);
        assert!(works("AP2112/RT9080-3.3", 55e-6) && works("RT9080-33GJ5", 2e-6));
        assert!(row("AMS1117-3.3").is_some_and(|r| !r.is_open && r.way == Way::Regulator));
        assert!(row("SHT31-DIS-B").is_some_and(|r| r.is_open));
        assert_eq!(row("NE555"), None);
    }

    #[test]
    fn a_battery_empties_along_its_curve() {
        assert_eq!(Cells::of(3.7), Cells::Lithium);
        assert_eq!(Cells::Lithium.left(2.9 / 3.7), 0.0);
        assert!((Cells::Lithium.left(1.0) - 0.25).abs() < 1e-9);
        assert_eq!(Cells::Alkaline.left(1.1), 1.0);
        assert!((0.3..0.5).contains(&Cells::Alkaline.left(1.2 / 1.5)));
    }
}
