//! Tantalum capacitors in a moulded body, with leads that are bent back below it.

use crate::diode::{two_leads, under};

/// The size as KiCad writes it, half of the body, the widest lead. All are Kemet's cases (T491), with the
/// same sizes at Vishay (TL3, TM3), or Kyocera AVX's (TAJ, TPS).
struct Case {
    name: &'static str,
    long: [f64; 2],
    wide: [f64; 2],
    lead: f64,
    foot: [f64; 2],
}

const fn case(
    name: &'static str,
    long: [f64; 2],
    wide: [f64; 2],
    lead: f64,
    foot: [f64; 2],
) -> Case {
    Case { name, long, wide, lead, foot }
}

const SHORT: [f64; 2] = [0.5, 1.1];
const LONG: [f64; 2] = [1.0, 1.6];

const CASES: [Case; 19] = [
    case("2012-12_Kemet-R", [1.85, 2.25], [1.2, 1.5], 1.1, [0.3, 0.8]),
    case("2012-15_AVX-P", [1.85, 2.25], [1.25, 1.55], 1.1, [0.3, 0.8]),
    case("3216-10_Kemet-I", [3.0, 3.4], [1.4, 1.8], 1.4, SHORT),
    case("3528-15_AVX-H", [3.3, 3.7], [2.6, 3.0], 2.4, SHORT),
    case("6032-20_AVX-F", [5.7, 6.3], [2.9, 3.5], 2.4, LONG),
    case("7361-38_AVX-V", [7.0, 7.6], [5.9, 6.4], 3.3, LONG),
    case("7361-438_AVX-U", [7.0, 7.6], [5.9, 6.4], 3.3, LONG),
    case("3216-12_Kemet-S", [3.0, 3.4], [1.4, 1.8], 1.3, SHORT),
    case("3216-18_Kemet-A", [3.0, 3.4], [1.4, 1.8], 1.3, SHORT),
    case("3528-12_Kemet-T", [3.3, 3.7], [2.6, 3.0], 2.3, SHORT),
    case("3528-21_Kemet-B", [3.3, 3.7], [2.6, 3.0], 2.3, SHORT),
    case("6032-15_Kemet-U", [5.7, 6.3], [2.9, 3.5], 2.3, LONG),
    case("6032-28_Kemet-C", [5.7, 6.3], [2.9, 3.5], 2.3, LONG),
    case("7343-15_Kemet-W", [7.0, 7.6], [4.0, 4.6], 2.5, LONG),
    case("7343-20_Kemet-V", [7.0, 7.6], [4.0, 4.6], 2.5, LONG),
    case("7343-31_Kemet-D", [7.0, 7.6], [4.0, 4.6], 2.5, LONG),
    case("7343-40_Kemet-Y", [7.0, 7.6], [4.0, 4.6], 2.5, LONG),
    case("7343-43_Kemet-X", [7.0, 7.6], [4.0, 4.6], 2.5, LONG),
    case("7360-38_Kemet-E", [7.0, 7.6], [5.7, 6.3], 4.2, LONG),
];

pub(crate) fn all() -> Vec<(String, String)> {
    CASES.iter().flat_map(|c| [false, true].map(|hand| c.file(hand))).collect()
}

impl Case {
    fn pad(&self, by_hand: bool) -> [f64; 3] {
        // The most and the middle amount of solder that IPC-7351B knows.
        let (solder, more) = if by_hand { ([0.8, 0.25], 0.1) } else { ([0.5, 0.15], 0.0) };
        under(self.long, self.foot, self.lead + more, solder)
    }

    fn file(&self, by_hand: bool) -> (String, String) {
        let model = format!("CP_EIA-{}", self.name);
        let name = if by_hand { format!("{model}_HandSolder") } else { model.clone() };
        let (size, letter) = self.name.split_once('_').expect("both are there");
        let (maker, letter) = letter.split_once('-').expect("both are there");
        let hand = if by_hand { ", long pads for soldering by hand" } else { "" };
        let about = format!(
            "Tantalum capacitor, EIA {size}, case {letter} of {maker}, plus at 1, pads by IPC-7351B{hand}"
        );
        let half = [self.long, self.wide].map(|[least, most]| (least + most) / 4.0);
        let model = format!("Capacitor_Tantalum_SMD.3dshapes/{model}");
        let text =
            two_leads([&name, &about, "capacitor tantalum"], half, self.pad(by_hand), &model);
        (name, text)
    }
}

/// Kemet prints the pads that IPC-7351 gives for these cases: inner end, outer end.
#[test]
fn pads_reach_as_far_as_the_maker_wants() {
    let sheet = [
        ("3216-18_Kemet-A", [0.41, 2.21], [0.31, 2.51]),
        ("3528-21_Kemet-B", [0.56, 2.36], [0.46, 2.67]),
        ("6032-28_Kemet-C", [1.285, 3.655], [1.185, 3.955]),
        ("7343-31_Kemet-D", [1.935, 4.305], [1.835, 4.605]),
    ];
    for (name, usual, by_hand) in sheet {
        let case = CASES.iter().find(|c| c.name == name).unwrap();
        for (theirs, hand) in [(usual, false), (by_hand, true)] {
            let ours = case.pad(hand);
            assert!((ours[0] - theirs[0]).abs() < 0.051, "{name}: {ours:?} {theirs:?}");
            assert!((ours[1] - theirs[1]).abs() < 0.051, "{name}: {ours:?} {theirs:?}");
        }
    }
}
