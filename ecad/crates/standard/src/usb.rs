//! USB sockets, by the drawings of their makers. The front, where the cable goes in, is down (+y);
//! at USB-B it is to the right.

use crate::plug::{Pad, Plug, SHELL};

const TAGS: &str = "usb socket receptacle connector";

struct Socket {
    name: String,
    /// "USB-C socket GCT USB4105, 16 contacts".
    about: String,
    body: [(f64, f64); 2],
    contacts: Vec<Pad>,
    /// The feet at the right, each with its mirror image at the left: place, size, and how wide the slot
    /// or hole is, if there is one.
    feet: Vec<([f64; 4], Option<f64>)>,
    /// Pegs of plastic, the same way: place and hole.
    pegs: Vec<[f64; 3]>,
    /// Where the board ends.
    edge: f64,
    has_model: bool,
}

fn pad(number: &str, at: (f64, f64), size: (f64, f64)) -> Pad {
    Pad { number: number.to_owned(), at, size, hole: None }
}

/// The 16 contacts of USB-C without its fast pairs: supply and ground of both rows share pads.
fn sixteen(y: f64, wide: f64, long: f64, [ground, supply]: [f64; 2]) -> Vec<Pad> {
    let shared = [("A1", -ground), ("B12", -ground), ("A4", -supply), ("B9", -supply)];
    let other = [("B4", supply), ("A9", supply), ("B1", ground), ("A12", ground)];
    let small = ["B8", "A5", "B7", "A6", "A7", "B6", "A8", "B5"];
    let small = small.iter().enumerate().map(|(i, n)| (*n, 0.5 * i as f64 - 1.75));
    let big = shared.into_iter().map(|(n, x)| pad(n, (x, y), (wide, long)));
    big.chain(small.map(|(n, x)| pad(n, (x, y), (0.3, long))))
        .chain(other.into_iter().map(|(n, x)| pad(n, (x, y), (wide, long))))
        .collect()
}

/// The 6 contacts of USB-C for charging only: ground, supply and what tells the charger how much.
fn six(y: f64, long: f64, [ground, supply, sense]: [f64; 3]) -> Vec<Pad> {
    let all = [("B12", -2.75, ground), ("B9", -1.52, supply), ("A5", -0.5, sense)];
    let more = [("B5", 0.5, sense), ("A9", 1.52, supply), ("A12", 2.75, ground)];
    all.into_iter().chain(more).map(|(n, x, wide)| pad(n, (x, y), (wide, long))).collect()
}

/// Contacts 1 to 5 of Micro-B, 0.65 mm apart.
fn micro(y: f64, wide: f64, long: f64) -> Vec<Pad> {
    row(5, 0.65, y, (wide, long))
}

fn row(count: usize, pitch: f64, y: f64, size: (f64, f64)) -> Vec<Pad> {
    let x = |i: usize| (i as f64 - (count - 1) as f64 / 2.0) * pitch;
    (0..count).map(|i| pad(&(i + 1).to_string(), (x(i), y), size)).collect()
}

fn half(wide: f64, top: f64, bottom: f64) -> [(f64, f64); 2] {
    [(-wide / 2.0, top), (wide / 2.0, bottom)]
}

pub(crate) fn all() -> Vec<(String, String)> {
    // The two rows of feet of most: 8.64 mm apart, the front one 2.6 mm behind the edge.
    let mut out = vec![usb4105()];
    let mut contacts = Vec::new();
    for (number, x) in [("1", -3.5), ("2", -1.0), ("3", 1.0), ("4", 3.5)] {
        contacts.push(pad(number, (x, -7.25), (1.3, 3.0)));
    }
    out.push(Socket {
        name: "USB_A_Receptacle_GCT_USB1046".to_owned(),
        about: "USB-A socket GCT USB1046".to_owned(),
        body: half(14.5, -6.67, 6.73),
        contacts,
        feet: vec![([6.4, -3.55, 1.2, 2.9], Some(0.6))],
        pegs: vec![],
        edge: -3.55 + 9.0,
        has_model: false,
    });
    out.push(Socket {
        name: "USB_Micro-B_GCT_USB3076-30-A".to_owned(),
        about: "Micro-USB socket GCT USB3076".to_owned(),
        body: half(7.4, -1.6, 3.95),
        contacts: micro(-1.45, 0.4, 1.4),
        feet: vec![
            ([3.575, 1.2, 1.05, 1.9], Some(0.45)),
            ([2.32, -1.03, 1.15, 1.45], None),
            ([1.125, 1.2, 1.75, 1.9], None),
        ],
        pegs: vec![],
        edge: 1.2 + 1.45,
        has_model: false,
    });
    out.push(Socket {
        name: "USB_C_Receptacle_GCT_USB4135-GF-A_6P_TopMnt_Horizontal".to_owned(),
        about: "USB-C socket GCT USB4135, 6 contacts for power".to_owned(),
        body: half(8.94, -3.45, 3.45),
        // The far ends of contacts and rear feet are 0.13 mm apart.
        contacts: six(-3.03, 1.2, [0.8, 0.76, 0.7]),
        feet: vec![([5.125, 0.6, 1.8, 1.5], None), ([5.125, 0.6 - 3.58, 1.8, 1.35], None)],
        pegs: vec![],
        edge: 3.45,
        has_model: true,
    });
    for (stake, long) in [("", "1"), ("-0190", "1.9")] {
        let name = format!("USB_C_Receptacle_GCT_USB4125-xx-x{stake}_6P_TopMnt_Horizontal");
        let about = format!("USB-C socket GCT USB4125, 6 contacts for power, feet of {long} mm");
        // The contacts end 0.68 mm behind the middle of the rear feet.
        out.push(power(name, about, true));
    }
    // By its sheet the same as USB4125.
    let name = "USB_C_Receptacle_GCT_USB4970_6P_TopMnt_Horizontal".to_owned();
    out.push(power(name, "USB-C socket GCT USB4970, 6 contacts for power".to_owned(), false));
    // The sheet has the contacts of USB4105, whose body and pegs these share.
    out.push(Socket {
        name: "USB_C_Receptacle_GCT_USB4110".to_owned(),
        about: "USB-C socket GCT USB4110, 16 contacts for USB 2.0, nothing goes through the board"
            .to_owned(),
        feet: vec![([5.11, 0.825, 2.18, 2.0], None), ([5.11, 0.825 - 3.93, 2.18, 2.0], None)],
        has_model: false,
        ..usb4105()
    });
    out.push(Socket {
        name: "USB_C_Receptacle_GCT_USB4106_16P_TopMnt_Horizontal".to_owned(),
        about: "USB-C socket GCT USB4106, 16 contacts for USB 2.0".to_owned(),
        has_model: false,
        ..usb4105()
    });
    let mut out: Vec<_> = out.into_iter().map(Socket::file).collect();
    out.extend(type_b());
    out
}

fn usb4105() -> Socket {
    Socket {
        name: "USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal".to_owned(),
        about: "USB-C socket GCT USB4105, 16 contacts for USB 2.0".to_owned(),
        body: half(8.94, -3.675, 3.675),
        contacts: sixteen(-3.68, 0.6, 1.15, [3.2, 2.4]),
        feet: vec![([4.32, 1.075, 1.0, 1.8], Some(0.6)), ([4.32, -3.105, 1.0, 2.1], Some(0.6))],
        pegs: vec![[2.89, -2.605, 0.65]],
        edge: 3.675,
        has_model: true,
    }
}

fn power(name: String, about: String, has_model: bool) -> Socket {
    Socket {
        name,
        about,
        body: half(8.94, -3.4, 3.4),
        contacts: six(-3.08, 1.2, [0.8, 0.76, 0.7]),
        feet: vec![([4.32, 0.8, 1.1, 1.7], Some(0.6)), ([4.32, -3.0, 1.1, 1.7], Some(0.6))],
        pegs: vec![],
        edge: 3.4,
        has_model,
    }
}

/// USB-B through the board. All makers have the same holes, and the front at most 10.4 mm from the feet.
fn type_b() -> Vec<(String, String)> {
    // Contacts 1 to 4 go around, the others are the two feet.
    let lying = [(0.0, 0.0), (0.0, 2.5), (2.0, 2.5), (2.0, 0.0), (4.71, -4.77), (4.71, 7.27)];
    let upright = [(0.0, 0.0), (-2.5, 0.0), (-2.5, 3.2), (0.0, 3.2), (-7.27, 2.71), (4.77, 2.71)];
    let front = 4.71 + 10.28;
    [
        (
            "OST_USB-B1HSxx_Horizontal",
            "OST USB-B1HS, lying",
            lying,
            [(-1.21, -4.77), (front, 7.27)],
        ),
        (
            "Samtec_USB-B-S-x-x-TH_Horizontal",
            "Samtec USB-B-S-TH, lying",
            lying,
            [(-1.09, -4.8), (15.11, 7.3)],
        ),
        (
            "TE_5787834_Vertical",
            "TE 5787834, upright",
            upright,
            [(-1.25 - 7.35, 2.71 - 6.47), (-1.25 + 7.35, 2.71 + 6.47)],
        ),
    ]
    .into_iter()
    .map(|(name, about, holes, body)| {
        let pads = holes.into_iter().enumerate().map(|(i, at)| {
            let (number, size, hole) = match i {
                0..4 => ((i + 1).to_string(), 1.7, 0.92),
                _ => (SHELL.to_owned(), 3.5, 2.3),
            };
            Pad { number, at, size: (size, size), hole: Some(hole) }
        });
        let end = if name.ends_with("_Horizontal") { body[1].0 } else { f64::INFINITY };
        Plug {
            library: "Connector_USB",
            name: format!("USB_B_{name}"),
            about: format!("USB-B socket {about}"),
            tags: TAGS,
            body,
            pads: pads.collect(),
            has_model: false,
            key: 0.0,
        }
        .file_up_to((end, f64::INFINITY))
    })
    .collect()
}

impl Socket {
    fn file(self) -> (String, String) {
        let mut pads = self.contacts;
        for side in [-1.0, 1.0] {
            pads.extend(self.pegs.iter().map(|&[x, y, hole]| Pad::boss((side * x, y), hole)));
            pads.extend(self.feet.iter().map(|&([x, y, w, h], hole)| Pad {
                number: SHELL.to_owned(),
                at: (side * x, y),
                size: (w, h),
                hole,
            }));
        }
        let plug = Plug {
            library: "Connector_USB",
            name: self.name,
            about: self.about,
            tags: TAGS,
            body: self.body,
            pads,
            has_model: self.has_model,
            key: 0.0,
        };
        plug.file_up_to((f64::INFINITY, self.edge))
    }
}
