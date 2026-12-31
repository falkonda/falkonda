//! A line that somebody built, measured up to 40 GHz and published, against the calculation.
//!
//! The board is CMP-28 of Wild River Technology: FR408HR with foil whose rough side is treated. The numbers are
//! from L. Simonovich, "Practical Method for Modeling Conductor Surface Roughness Using The Cannonball Stack
//! Principle", White Paper Issue 2, 2015: a stripline of 6 inches, his table of the cut through it, and
//! the measured curves of his figure 17, read off to 0.04 dB and 0.002 of permittivity.

use ecad_signal::field::{LIGHT, Section, Sheet, Strip};
use ecad_signal::loss::Surface;
use ecad_signal::material::{Laminate, Made, between_foils};
use ecad_wave::Line;
use ecad_wave::line::DECIBELS;
use std::f64::consts::TAU;

/// GHz, dB on the whole way, and the permittivity that the wave sees.
const MEASURED: [(f64, f64, f64); 7] = [
    (5.0, -2.35, 3.786),
    (7.5, -3.371, 3.771),
    (10.0, -4.424, 3.760),
    (15.0, -6.531, 3.746),
    (25.0, -10.850, 3.727),
    (30.0, -12.992, 3.720),
    (40.0, -17.170, 3.712),
];
const METRES: f64 = 6.0 * 0.0254;

fn line(roughness: f64) -> Line {
    let made = Made { laminate: Laminate::named("FR408HR"), hertz: 1e10, ..Made::default() };
    // The data sheet's permittivity, which was measured without foil.
    let sheet = |permittivity: f64, loss, height| {
        Sheet { made, ..Sheet::new(permittivity * between_foils(height, roughness), loss, height) }
    };
    let section = Section {
        below: vec![sheet(3.65, 0.0094, 0.3046)],
        above: vec![sheet(3.59, 0.0095, 0.269)],
        is_covered: true,
        coat: None,
        copper: 0.03173,
        strips: vec![Strip { left: 0.0, right: 0.2792, is_ground: false }],
    };
    Line::of_section(&section, Surface { resistivity: 1.724e-8, roughness }).unwrap()
}

#[test]
fn a_stripline_loses_as_much_as_a_measured_one() {
    // Peak to valley of 3.175 µm on one side and 4.443 µm on the other, over 2√3 and in the middle.
    let rough = line((3.175 + 4.443) / 2.0 / 12f64.sqrt());
    let smooth = line(0.0);
    let mut worst = [0.0f64; 2];
    for (ghz, decibels, permittivity) in MEASURED {
        let hertz = ghz * 1e9;
        let of = |l: &Line| {
            let wave = l.at(hertz).single().1;
            (-wave.re * DECIBELS * METRES, (wave.im * LIGHT / (TAU * hertz)).powi(2))
        };
        let ((loss, seen), (least, plain)) = (of(&rough), of(&smooth));
        let off = [loss / decibels - 1.0, seen / permittivity - 1.0].map(|v| 100.0 * v);
        println!(
            "{ghz:5.1} GHz  loss {loss:7.3} dB for {decibels:7.3} {:+5.1} % (smooth {least:7.3})   permittivity {seen:.3} for \
             {permittivity:.3} {:+5.1} % (smooth {plain:.3})",
            off[0], off[1]
        );
        worst = [worst[0].max(off[0].abs()), worst[1].max(off[1].abs())];
    }
    println!("at most {:.1} % and {:.1} % off", worst[0], worst[1]);
    assert!(worst[0] < 6.0 && worst[1] < 2.0, "{worst:?}");
}
