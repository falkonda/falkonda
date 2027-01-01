//! Box headers for ribbon cables, pitch 2.54 mm, by DIN 41651 and IEC 60603-13. The box is 10.2 mm longer
//! than the row of contacts and 8.9 mm deep, those with levers 21.84 mm longer while the levers are closed.

use crate::draw::mm;
use crate::plug::{Pad, Plug};

const PITCH: f64 = 2.54;
const DEEP: f64 = 8.9;

/// Contacts in a row, as the standard has them, and those that some makers add.
const PLAIN: [usize; 18] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 17, 20, 22, 25, 30, 32];
const LEVERS: [usize; 13] = [5, 6, 7, 8, 10, 12, 13, 15, 17, 20, 25, 30, 32];

/// Levers: what the name says, and how long they are when they lie open at each end.
const LEVER: [(&str, f64); 4] =
    [("_Latch", 0.0), ("_Latch6.5mm", 6.5), ("_Latch9.5mm", 9.5), ("_Latch12.0mm", 12.0)];

pub(crate) fn all() -> Vec<(String, String)> {
    let plain = PLAIN.iter().map(|&n| header(n, "", 10.2, String::new()));
    let levers = LEVERS.iter().flat_map(|&n| {
        LEVER.iter().map(move |&(name, open)| {
            let levers = match open {
                0.0 => ", with levers, room for closed ones".to_owned(),
                _ => format!(", with levers of {} mm, room for open ones", mm(open)),
            };
            header(n, name, 21.84 + 2.0 * open, levers)
        })
    });
    // 3M series 3000: a hole for a bolt #2-56 at each end, by the plan for the board (TS-0771, TS-0772).
    let held = LEVERS.iter().flat_map(|&n| {
        LEVER.iter().map(move |&(name, open)| {
            let more = ", with levers and holes for bolts #2-56";
            let mut plug = header(n, name, 21.84 + 2.0 * open, more.to_owned());
            plug.name = plug.name.replace("_P2.54mm", "-1MP_P2.54mm");
            let long = (n - 1) as f64 * PITCH;
            plug.pads.extend([-8.94, long + 8.94].map(|y| Pad {
                number: "MP".to_owned(),
                at: (PITCH - 1.52, y),
                size: (8.0, 8.0),
                hole: Some(2.69),
            }));
            plug
        })
    });
    plain.chain(levers).chain(held).map(Plug::file).collect()
}

fn header(rows: usize, levers: &str, longer: f64, more: String) -> Plug {
    let long = (rows - 1) as f64 * PITCH;
    let pads = (0..2 * rows)
        .map(|i| Pad {
            number: (i + 1).to_string(),
            at: ((i % 2) as f64 * PITCH, (i / 2) as f64 * PITCH),
            size: (1.7, 1.7),
            hole: Some(1.0),
        })
        .collect();
    let half = (DEEP - PITCH) / 2.0;
    Plug {
        library: "Connector_IDC",
        name: format!("IDC-Header_2x{rows:02}_P2.54mm{levers}_Vertical"),
        about: format!(
            "Box header for ribbon cable, 2 x {rows} contacts, pitch 2.54 mm, DIN 41651, IEC 60603-13{more}"
        ),
        tags: "connector IDC box header ribbon cable",
        body: [(-half, -longer / 2.0), (PITCH + half, long + longer / 2.0)],
        pads,
        has_model: levers.is_empty(),
        key: 4.5,
    }
}
