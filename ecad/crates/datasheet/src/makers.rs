//! Pages that are written here, laid out as single makers lay them out. The words, parts and sizes
//! are made up, or those of a standard.

use crate::ends::Order;
use crate::make::{names, parts as ready};
use crate::outline::{self, Outline};
use crate::tests::{drawing, page, table, write};
use crate::{Page, Rule, adi, linear, st, ti};
use ecad_package::{Density, Form};

fn nominal(o: &Outline, key: &str) -> Vec<f64> {
    o.sizes[key].iter().map(|s| (s.nominal * 1e3).round() / 1e3).collect()
}

fn small(page: &mut Page, x: f64, y: f64, text: &str) {
    write(page, x, y, 7.0, text);
}

/// The upper limit above the lower one, as Texas Instruments and Analog Devices write them.
fn limits(page: &mut Page, x: f64, y: f64, high: &str, low: &str) {
    small(page, x, y, high);
    small(page, x, y + 7.7, low);
}

/// A pad with round corners, whose lines do not touch.
fn round_pad(page: &mut Page, at: [f64; 2], size: [f64; 2]) {
    let [x, y] = [300.0 + 30.0 * at[0], 320.0 + 30.0 * at[1]];
    let [w, h] = size.map(|s| 15.0 * s);
    for s in [-1.0, 1.0] {
        page.across.push(Rule { at: y + s * h, from: x - w + 1.5, to: x + w - 1.5 });
        page.down.push(Rule { at: x + s * w, from: y - h + 1.5, to: y + h - 1.5 });
    }
}

fn ti_head(what: &str) -> Page {
    let mut p = page();
    write(&mut p, 440.0, 50.0, 12.0, what);
    write(&mut p, 60.0, 70.0, 14.0, "RGT0016C");
    write(&mut p, 250.0, 72.0, 9.0, "VQFN - 1 mm max height");
    write(&mut p, 60.0, 740.0, 8.0, "NOTES:");
    write(&mut p, 440.0, 770.0, 8.0, "www.ti.com");
    p
}

/// A package with 16 contacts, and the drawing of its pads with one of them moved.
fn ti_pages(odd: f64) -> Vec<Page> {
    let mut p = ti_head("PACKAGE OUTLINE");
    limits(&mut p, 200.0, 120.0, "3.1", "2.9");
    limits(&mut p, 330.0, 200.0, "3.1", "2.9");
    small(&mut p, 120.0, 300.0, "1 MAX");
    small(&mut p, 430.0, 330.0, "SEATING PLANE");
    small(&mut p, 130.0, 420.0, "1.68 0.07");
    // The square before the number.
    p.shapes.push(kurbo::Rect::new(123.0, 415.0, 128.0, 420.0));
    small(&mut p, 130.0, 450.0, "12X");
    small(&mut p, 144.0, 450.0, "0.5");
    small(&mut p, 130.0, 480.0, "4X");
    small(&mut p, 142.0, 480.0, "1.5");
    small(&mut p, 302.0, 504.0, "16X");
    limits(&mut p, 316.0, 500.0, "0.30", "0.18");
    small(&mut p, 312.0, 524.0, "0.1");
    small(&mut p, 330.0, 524.0, "C");
    small(&mut p, 338.0, 524.0, "A");
    small(&mut p, 346.0, 524.0, "B");
    small(&mut p, 222.0, 604.0, "16X");
    limits(&mut p, 236.0, 600.0, "0.5", "0.3");
    small(&mut p, 180.0, 650.0, "EXPOSED");
    small(&mut p, 180.0, 660.0, "THERMAL PAD");
    let mut land = ti_head("EXAMPLE BOARD LAYOUT");
    for i in 0..4 {
        let along = -0.75 + 0.5 * f64::from(i);
        let moved = if i == 0 { along + odd } else { along };
        round_pad(&mut land, [-1.4, moved], [0.6, 0.24]);
        round_pad(&mut land, [1.4, along], [0.6, 0.24]);
        round_pad(&mut land, [along, -1.4], [0.24, 0.6]);
        round_pad(&mut land, [along, 1.4], [0.24, 0.6]);
    }
    round_pad(&mut land, [0.0, 0.0], [1.68, 1.68]);
    write(&mut land, 240.0, 460.0, 8.0, "LAND PATTERN EXAMPLE");
    vec![p, land]
}

#[test]
fn a_package_of_texas_instruments() {
    let all = outline::read(&ti_pages(0.0));
    let o = &all[0];
    assert_eq!((o.code.as_str(), o.pins, o.form), ("RGT16", 16, Form::NoLeadFour));
    assert_eq!(o.doubts, [""; 0]);
    let sizes = ["body", "pad", "pitch", "width", "lead", "height"].map(|k| nominal(o, k));
    assert_eq!(
        sizes.each_ref().map(Vec::as_slice),
        [&[3.0, 3.0][..], &[1.68, 1.68], &[0.5], &[0.24], &[0.4], &[1.0]]
    );
}

/// The maker's own pads share nothing with the numbers, so they show a mistake in them.
#[test]
fn pads_of_texas_instruments_that_differ_are_told() {
    let doubts = outline::read(&ti_pages(0.12)).remove(0).doubts;
    assert!(doubts.len() == 1 && doubts[0].starts_with("the pads of the maker differ"), "{doubts:?}");
    let alone = ti_pages(0.0).remove(0);
    assert!(outline::read(&[alone])[0].doubts[0].contains("not found to compare"));
}

fn short(all: &[Order]) -> Vec<(&str, &str, &str, bool)> {
    all.iter()
        .map(|o| (&o.order[..], &o.product[..], o.code.as_deref().unwrap_or(""), o.is_sold))
        .collect()
}

#[test]
fn order_numbers_of_texas_instruments() {
    let mut p = page();
    write(&mut p, 440.0, 50.0, 12.0, "PACKAGING INFORMATION");
    let rows = [
        "TPS7000RGTR Active Production VQFN (RGT) | 16 3000",
        "TPS7000DR Obsolete Production SOIC (D) | 8 -",
        "TPS7000EVM Active Board 1 2 3",
    ];
    for (i, row) in rows.iter().enumerate() {
        write(&mut p, 40.0, 120.0 + 14.0 * i as f64, 7.0, row);
    }
    // Without the maker's address nothing is taken for one of its order numbers.
    assert!(ti::orders(std::slice::from_ref(&p)).is_empty());
    write(&mut p, 440.0, 770.0, 8.0, "www.ti.com");
    assert_eq!(
        short(&ti::orders(&[p])),
        [("TPS7000RGTR", "TPS7000", "RGT16", true), ("TPS7000DR", "TPS7000", "D8", false)]
    );
}

fn st_page(caption: &str, rows: &[&[&str]]) -> Page {
    let mut p = page();
    write(&mut p, 200.0, 280.0, 9.0, caption);
    table(&mut p, 120.0, 300.0, &[70.0, 90.0, 90.0, 90.0], rows);
    write(&mut p, 60.0, 770.0, 8.0, "www.st.com STMicroelectronics");
    p
}

/// A table goes on at the top of the next page, and both halves belong to one package.
#[test]
fn a_table_of_st_goes_on_after_the_page() {
    let first: [&[&str]; 6] = [
        &["Symbol", "Min", "Typ", "Max"],
        &["A", "-", "-", "1.600"],
        &["A1", "0.050", "-", "0.150"],
        &["b", "0.170", "0.220", "0.270"],
        &["c", "0.090", "-", "0.200"],
        &["D", "8.800", "9.000", "9.200"],
    ];
    let second: [&[&str]; 6] = [
        &["Symbol", "Min", "Typ", "Max"],
        &["D1", "6.800", "7.000", "7.200"],
        &["E", "8.800", "9.000", "9.200"],
        &["E1", "6.800", "7.000", "7.200"],
        &["e", "0.450", "0.500", "0.550"],
        &["L", "0.450", "0.600", "0.750"],
    ];
    let pages = [
        st_page("Table 62. LQFP48 - Mechanical data", &first),
        st_page("Table 62. LQFP48 - Mechanical data (continued)", &second),
    ];
    assert!(st::is_mine(&pages));
    let all = st::read(&pages);
    assert_eq!(all.len(), 1);
    let o = &all[0];
    assert_eq!((o.code.as_str(), o.pins, o.form, o.page), ("LQFP48", 48, Form::FourSides, 1));
    assert_eq!(o.doubts, [""; 0]);
    assert_eq!([nominal(o, "body"), nominal(o, "span")], [[7.0, 7.0], [9.0, 9.0]]);
    // How exact a lead stands is no other pitch.
    let pitch = o.sizes["pitch"][0];
    assert_eq!((pitch.min, pitch.max), (0.5, 0.5));
}

#[test]
fn order_codes_of_st() {
    let mut p = page();
    write(&mut p, 60.0, 50.0, 20.0, "XYZ1234");
    table(
        &mut p,
        60.0,
        200.0,
        &[120.0, 120.0],
        &[&["Order code", "Package"], &["XYZ1234D", "SO-8"], &["XYZ1234Q", "QFN24"]],
    );
    write(&mut p, 60.0, 770.0, 8.0, "www.st.com STMicroelectronics");
    assert_eq!(
        short(&st::orders(&[p])),
        [("XYZ1234D", "XYZ1234", "SOIC8", true), ("XYZ1234Q", "XYZ1234", "QFN24", true)]
    );
}

/// Three numbers on top of each other are one size, and each caption has what stands above it.
#[test]
fn two_packages_on_a_page_of_analog_devices() {
    let mut p = page();
    write(&mut p, 60.0, 60.0, 14.0, "OUTLINE DIMENSIONS");
    for (i, text) in ["3.20", "3.00", "2.80"].iter().enumerate() {
        small(&mut p, 200.0, 100.0 + 8.0 * i as f64, text);
        small(&mut p, 120.0, 140.0 + 8.0 * i as f64, text);
    }
    for (i, text) in ["5.15", "4.90", "4.65"].iter().enumerate() {
        small(&mut p, 290.0, 140.0 + 8.0 * i as f64, text);
    }
    small(&mut p, 200.0, 190.0, "0.65 BSC");
    small(&mut p, 120.0, 230.0, "1.10 MAX");
    limits(&mut p, 160.0, 260.0, "0.40", "0.25");
    limits(&mut p, 330.0, 230.0, "0.23", "0.09");
    limits(&mut p, 100.0, 262.0, "0.15", "0.05");
    limits(&mut p, 380.0, 250.0, "0.80", "0.40");
    write(&mut p, 120.0, 310.0, 9.0, "Figure 9. 8-Lead Mini Small Outline Package [MSOP]");
    write(&mut p, 180.0, 322.0, 9.0, "(RM-8)");
    // Nothing is drawn above this one.
    write(&mut p, 120.0, 600.0, 9.0, "Figure 10. 8-Lead Standard Small Outline Package [SOIC_N]");
    write(&mut p, 180.0, 612.0, 9.0, "(R-8)");
    let all = adi::read(&p, 1);
    assert_eq!(all.len(), 1);
    let o = &all[0];
    assert_eq!((o.code.as_str(), o.pins, o.form), ("RM-8", 8, Form::TwoSides));
    assert_eq!([nominal(o, "body"), nominal(o, "pitch")], [vec![3.0, 3.0], vec![0.65]]);
    assert_eq!([nominal(o, "span"), nominal(o, "lead")], [[4.9], [0.6]]);
}

/// Each package has its own numbers in the descriptions, and no others.
#[test]
fn descriptions_of_linear_technology() {
    let mut p = page();
    write(&mut p, 60.0, 60.0, 12.0, "PIN FUNCTIONS (DD/MS8E)");
    let all = [
        "OUT (Pins 1, 2/Pin 1): Output.",
        "SET (Pin 3/Pin 2): Sets the output.",
        "NC (Pin 4/Pin 3): No connection.",
        "IN (Pins 5, 6/Pin 4): Input.",
        "GND (Exposed Pad Pin 7/Exposed Pad Pin 5): Ground.",
    ];
    for (i, text) in all.iter().enumerate() {
        write(&mut p, 60.0, 90.0 + 30.0 * i as f64, 9.0, text);
    }
    let lists = linear::lists(&[p]);
    let found: Vec<String> = lists
        .iter()
        .map(|l| {
            let all = l.pins.iter().map(|p| format!("{}={}", p.number, p.name));
            all.collect::<Vec<_>>().join(" ")
        })
        .collect();
    assert_eq!(found, ["1=OUT 2=OUT 3=SET 4=NC 5=IN 6=IN EP=GND", "1=OUT 2=SET 3=NC 4=IN EP=GND"]);
}

/// A title for two parts, and a drawing that names both.
#[test]
fn a_title_with_a_short_list_gives_all_parts() {
    let mut p = page();
    write(&mut p, 60.0, 40.0, 14.0, "XYZ3004/3008");
    let pins = ["VDD", "IN+", "IN-", "EN", "GND", "OUT", "NC", "SW"];
    drawing(&mut p, "XYZ3004 (8 LD SOIC) TOP VIEW", &pins);
    assert_eq!(names(std::slice::from_ref(&p)), ["XYZ3004", "XYZ3008"]);
    let all = ready(&[p], Density::default());
    assert!(all.iter().all(|r| r.pins.len() == 8), "{}", all.len());
}

/// A table can name the parts of a drawing better than its page does, but never less exactly: the
/// two kinds of one part can have other pins.
#[test]
fn a_heading_does_not_shorten_a_name() {
    use crate::part::tells_better;
    assert!(tells_better("XYZ488/XYZ490 DIP/SO", "XYZ481/XYZ483/XYZ488/XYZ490"));
    assert!(tells_better("XYZ488 SO", "XYZ490"));
    assert!(!tells_better("XYZ4041 XYZ4041 SOT-23", "XYZ4041B/C-ADJ (TOP VIEW)"));
    assert!(!tells_better("XYZ4041 SOT-23", "XYZ4041 (TOP VIEW)"));
    assert!(!tells_better("XYZ61021A/B", "XYZ61021A (TOP VIEW)"));
    assert!(!tells_better("PIN NAME", "XYZ4041 (TOP VIEW)"));
}

/// One drawing for two parts, and only one of them has all the pins.
#[test]
fn a_pin_of_the_other_part_is_not_connected() {
    let mut p = page();
    write(&mut p, 60.0, 40.0, 14.0, "XYZ8051/8053");
    let pins = ["NC", "-IN", "+IN", "-VS", "NC", "OUT", "+VS", "DISABLE (XYZ8053 ONLY)"];
    drawing(&mut p, "XYZ8051/8053 (TOP VIEW) SOIC-8", &pins);
    let all = ready(&[p], Density::default());
    let last = |name: &str| {
        let part = all.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no {name}"));
        part.pins.iter().find(|p| p.number == "8").map(|p| p.name.clone())
    };
    assert_eq!([last("XYZ8051"), last("XYZ8053")], ["NC", "DISABLE"].map(|n| Some(n.to_owned())));
}
