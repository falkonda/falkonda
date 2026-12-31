//! Connectors for flat cables that lie on the board, by TE's catalogue 1-1773440-6, "FPC connectors".

use crate::plug::{Pad, Plug};

struct Kind {
    /// Its number between the two that give the count of contacts.
    number: &'static str,
    pitch: f64,
    counts: std::ops::RangeInclusive<usize>,
    /// Which side of the cable has the contacts.
    side: &'static str,
    /// The pads, and those of the two tabs.
    pad: (f64, f64),
    tab: (f64, f64),
    /// From the middle of the last contact to the end of the tab, and along the cable from the end of the
    /// contacts to where the tab begins. Below nothing if both are beside each other.
    out: f64,
    gap: f64,
    /// How much longer than its contacts the body is, and how deep it is with the slide pulled out.
    more: f64,
    deep: f64,
    /// Where the middle of the contact pads and the front of the body are.
    at: f64,
    front: f64,
}

const KINDS: [Kind; 3] = [
    Kind {
        number: "84952",
        pitch: 1.0,
        counts: 4..=30,
        side: "below",
        pad: (0.61, 2.0),
        tab: (2.68, 3.6),
        out: 4.33,
        gap: 0.0,
        more: 8.92,
        deep: 7.3,
        at: -1.8,
        front: -0.8,
    },
    Kind {
        number: "84953",
        pitch: 1.0,
        counts: 4..=30,
        side: "above",
        pad: (0.61, 2.0),
        tab: (2.68, 3.6),
        out: 4.33,
        gap: 0.0,
        more: 8.92,
        deep: 7.3,
        at: -1.8,
        front: -0.8,
    },
    Kind {
        number: "1734839",
        pitch: 0.5,
        counts: 5..=50,
        side: "above",
        pad: (0.3, 1.1),
        tab: (2.3, 3.1),
        out: 2.82,
        gap: 0.7 - 1.1,
        more: 5.93,
        deep: 4.4,
        at: -1.35,
        front: -0.65,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    KINDS.iter().flat_map(|k| k.counts.clone().map(|count| draw(k, count))).collect()
}

fn draw(kind: &Kind, count: usize) -> (String, String) {
    let end = (count - 1) as f64 / 2.0 * kind.pitch;
    let mut pads: Vec<Pad> = (0..count)
        .map(|i| Pad {
            number: (i + 1).to_string(),
            at: (i as f64 * kind.pitch - end, kind.at),
            size: kind.pad,
            hole: None,
        })
        .collect();
    let tab = (
        end + kind.out - kind.tab.0 / 2.0,
        kind.at + kind.pad.1 / 2.0 + kind.gap + kind.tab.1 / 2.0,
    );
    pads.extend([-1.0, 1.0].map(|s| Pad {
        number: "MP".to_owned(),
        at: (s * tab.0, tab.1),
        size: kind.tab,
        hole: None,
    }));
    let (tens, ones) = (count / 10, count % 10);
    // Only the shorter number is written without a digit in front.
    let ahead = if tens == 0 && kind.number.len() < 7 { String::new() } else { format!("{tens}-") };
    let order = format!("{ahead}{}-{ones}", kind.number);
    let (pitch, side) = (kind.pitch, kind.side);
    let half = end + kind.more / 2.0;
    Plug {
        library: "Connector_FFC-FPC",
        name: format!("TE_{order}_1x{count:02}-1MP_P{pitch:.1}mm_Horizontal"),
        about: format!(
            "Connector for a flat cable, TE {order}, {count} contacts, {pitch:.1} mm pitch, \
             contacts {side} the cable"
        ),
        tags: "te ffc fpc flat cable connector",
        body: [(-half, kind.front), (half, kind.front + kind.deep)],
        pads,
        has_model: kind.number != "1734839",
        key: 0.0,
    }
    .file()
}
