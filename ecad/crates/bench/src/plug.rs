//! All connectors and batteries of a board: what each is, who reaches it, and what each of its contacts is for.
//! Found by their names and by what hangs on them. Nobody has to tell anything.

use crate::input::{NOBODY, looks};
use crate::view::{View, is_called};
use crate::{Bench, Does, End};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};

/// What a connector is for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Sort {
    /// USB-C: a charger may give it up to 20 V, and up to 48 V with the newest ones.
    UsbC,
    /// All other kinds of USB.
    Usb,
    /// A round plug for a power brick.
    Barrel,
    /// Single wires under screws or springs.
    Terminal,
    /// A holder that cells are put into.
    Holder,
    /// A cell with its own wires or tabs, on the board for good.
    Cell,
    /// A plug on a cable that fits only one way round: JST, Molex, XT60.
    Keyed,
    /// Bare pins or a socket for them, which fits turned round and shifted too.
    Pins,
    Network,
    Audio,
    Video,
    Card,
    Antenna,
    /// D-Sub and round ones of machines and cars.
    Machine,
    /// Another board or a flat cable of the same product: M.2, PCIe, FFC.
    Board,
    /// Pads that wires are soldered to, or needles touch.
    Pads,
    Other,
}

impl Sort {
    /// Its name for people.
    pub fn says(self) -> &'static str {
        match self {
            Sort::UsbC => "USB-C",
            Sort::Usb => "USB",
            Sort::Barrel => "round power plug",
            Sort::Terminal => "terminal for wires",
            Sort::Holder => "battery holder",
            Sort::Cell => "battery",
            Sort::Keyed => "plug on a cable",
            Sort::Pins => "bare pins",
            Sort::Network => "network",
            Sort::Audio => "audio",
            Sort::Video => "screen",
            Sort::Card => "card",
            Sort::Antenna => "antenna",
            Sort::Machine => "plug of machines",
            Sort::Board => "another board",
            Sort::Pads => "soldered wires",
            Sort::Other => "connector",
        }
    }
}

/// Who gets to a connector.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Who {
    /// Whoever uses the product.
    Anybody,
    /// Only somebody who opens the case, or builds the product.
    Builder,
}

/// What a contact is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    /// A supply comes in here, with so many volts.
    Brings(f64),
    /// The board gives a supply to what is plugged in. None if nobody told its voltage.
    Gives(Option<f64>),
    Ground,
    Signal,
    /// The metal around the contacts, and what only holds the part.
    Shell,
    /// Connected to nothing.
    Free,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Contact {
    pub pad: PadRef,
    pub number: String,
    pub net: NetId,
    pub role: Role,
}

/// A connector or a battery.
#[derive(Clone, PartialEq, Debug)]
pub struct Plug {
    pub part: u32,
    pub sort: Sort,
    pub who: Who,
    /// Connectors of one family with as many contacts fit into each other: `JST PH`, `pins 2.54`.
    pub family: String,
    /// One for each number, in the order of the numbers.
    pub contacts: Vec<Contact>,
}

impl Plug {
    /// Whether what is plugged in goes in the wrong way round too, or is easily wired so.
    pub fn turns(&self) -> bool {
        matches!(self.sort, Sort::Barrel | Sort::Terminal | Sort::Holder | Sort::Cell | Sort::Keyed | Sort::Pins | Sort::Pads | Sort::Other)
    }

    /// The contacts through which the board is fed.
    pub fn feeds(&self) -> impl Iterator<Item = (&Contact, f64)> {
        self.contacts.iter().filter_map(|c| if let Role::Brings(volts) = c.role { Some((c, volts)) } else { None })
    }

    /// Whether the cable of another connector goes in here by mistake.
    pub fn takes(&self, other: &Plug) -> bool {
        self.part != other.part && self.sort == other.sort && self.family == other.family && !self.family.is_empty()
            && self.contacts.len() == other.contacts.len()
    }
}

/// The sorts by words of the footprint and of the names of a part, the clearest first. In capitals, with `_` for `-`
/// and blanks.
const SORTS: [(Sort, &[&str]); 15] = [
    (Sort::Board, &["M.2", "MPCIE", "PCIE", "PCI_E", "BUS_PC", "FFC", "FPC", "MEZZANINE", "EDGE_CONNECTOR", "SODIMM", "DIMM", "MICTOR", "FX10A", "ISA"]),
    (Sort::UsbC, &["USB_C", "TYPE_C", "TYPEC", "USB3.1_C", "USB4", "USB_TYPEC", "USBC"]),
    (Sort::Usb, &["USB_A", "USB_B", "USB_MI", "MICRO_USB", "MINI_USB", "MICROUSB", "MINIUSB", "USB3_A", "USB2", "USB_", "_USB"]),
    (Sort::Barrel, &["BARREL", "JACK_DC", "DC_JACK", "DC_0", "DC_POWER", "DCJACK", "PJ_002", "PJ_102", "PJ_202", "POWER_JACK"]),
    (Sort::Network, &["RJ45", "RJ11", "RJ12", "RJ9", "8P8C", "6P6C", "MAGJACK", "ETHERNET", "HR911"]),
    (Sort::Video, &["HDMI", "DISPLAYPORT", "DVI"]),
    (Sort::Card, &["MICROSD", "MICRO_SD", "SD_CARD", "SDCARD", "SD_KYOCERA", "TF_CARD", "SIM_CARD", "SIMCARD", "NANO_SIM", "MICRO_SIM", "CONNECTOR_CARD", "SMARTCARD"]),
    (Sort::Antenna, &["SMA_", "COAXIAL", "U.FL", "UFL", "MMCX", "IPEX", "BNC"]),
    (Sort::Audio, &["AUDIO", "JACK_3.5", "JACK_6.35", "JACK_2.5", "RCA", "XLR", "SPEAKON", "PJ_3", "HEADPHONE"]),
    (Sort::Machine, &["DSUB", "D_SUB", "DB9", "DB25", "DE9", "DE_9", "VGA", "M12", "M8_", "OBD", "DIN_", "MINI_DIN", "IDC_DSUB"]),
    (Sort::Terminal, &["TERMINALBLOCK", "TERMINAL_BLOCK", "TERMINAL", "SCREW", "PHOENIX", "WAGO", "SPRING_CLAMP", "BORNIER", "MSTB", "1935", "KF301", "KF350", "KF2EDG", "MKDS", "BANANA", "FASTON"]),
    (Sort::Keyed, &["JST", "MOLEX", "XT30", "XT60", "XT90", "MR30", "MR60", "DEANS", "GROVE", "QWIIC", "STEMMA", "HIROSE", "DF13", "DF11", "PICOBLADE", "DF5", "DF57", "DF58", "M80_", "HARWIN", "TFML", "MINI_FIT", "MINIFIT", "MICRO_FIT", "MICROFIT", "MATE_N_LOK", "GH1.25", "XH2", "XH_2", "PH_2", "PH2", "TE_", "TE_CONNECTIVITY", "AMASS", "WURTH", "IDC", "BOX_HEADER", "SHROUDED", "HY2.0", "ZH1.5", "SH1.0", "VH3.96", "JAE", "SAMTEC", "AMPHENOL"]),
    (Sort::Pins, &["PINHEADER", "PINSOCKET", "PIN_HEADER", "PIN_SOCKET", "PINHD", "HEADER", "HDR", "SIL", "1X0", "1X1", "2X0", "2X1", "2X2", "2X3"]),
    (Sort::Pads, &["SOLDERWIRE", "SOLDER_WIRE", "WIREPAD", "WIRE_PAD", "SOLDERPAD", "TAG_CONNECT", "POGO", "CASTELLATED"]),
    (Sort::Other, &[]),
];

/// Of these anybody gets to the contacts, whatever case there is.
const OPEN: [Sort; 10] = [
    Sort::UsbC, Sort::Usb, Sort::Barrel, Sort::Network, Sort::Video, Sort::Card, Sort::Antenna, Sort::Audio, Sort::Machine, Sort::Terminal,
];

/// Makers whose many rows don't fit into each other: the word behind tells which.
const MAKERS: [&str; 8] = ["JST", "MOLEX", "HIROSE", "WURTH", "TE", "AMPHENOL", "SAMTEC", "PHOENIX"];

/// What is written about a part, with one sign between the words.
fn text(view: &View, part: u32) -> String {
    let text = format!("{} {}", view.footprint(part).lib_id.to_uppercase(), view.about(part));
    text.replace(['-', ' '], "_")
}

fn sort_of(view: &View, part: u32) -> Sort {
    let text = text(view, part);
    if view.part_kind(part) == Kind::Battery {
        let is_holder = ["HOLDER", "KEYSTONE", "CLIP", "SOCKET", "BH_", "2032", "BS_"].iter().any(|w| text.contains(w));
        // Most that stand for a battery in a schematic are holders or plugs.
        let fixed = ["SOLDER", "TAB", "WELD"].iter().any(|w| text.contains(w)) && !is_holder;
        let own = SORTS.iter().find(|(sort, words)| matches!(sort, Sort::Keyed | Sort::Terminal | Sort::Pins) && words.iter().any(|w| text.contains(w)));
        return match own {
            _ if fixed => Sort::Cell,
            Some((sort, _)) if !is_holder => *sort,
            _ => Sort::Holder,
        };
    }
    // The footprint says more than a value such as `USB_RELAY`, and more than the library that it is in.
    let whole = view.footprint(part).lib_id.to_uppercase().replace(['-', ' '], "_");
    let (shelf, name) = whole.split_once(':').unwrap_or(("", &whole));
    let find = |text: &str| SORTS.iter().find(|(_, words)| words.iter().any(|w| text.contains(w))).map(|s| s.0);
    find(name).or_else(|| find(shelf)).or_else(|| find(&text)).unwrap_or(Sort::Other)
}

/// The distance between the two nearest contacts, in millimetres.
fn pitch(view: &View, contacts: &[Contact]) -> Option<f64> {
    let pads = &view.footprint(contacts.first()?.pad.part).pads;
    let at = |c: &Contact| pads.get(c.pad.pad as usize).map(|p| (f64::from(p.position.x), f64::from(p.position.y)));
    let all: Vec<(f64, f64)> = contacts.iter().filter_map(at).collect();
    let far = |a: &(f64, f64), b: &(f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) / 1e6;
    let pairs = all.iter().enumerate().flat_map(|(i, a)| all[i + 1..].iter().map(move |b| far(a, b)));
    pairs.filter(|d| *d > 0.1).min_by(f64::total_cmp)
}

/// What a plug has to have in common with another one to fit into it.
fn family(view: &View, part: u32, sort: Sort, contacts: &[Contact]) -> String {
    let Some(pitch) = pitch(view, contacts) else { return String::new() };
    let text = text(view, part);
    let words: Vec<&str> = text.split(['_', ':', '.', ',']).filter(|w| !w.is_empty()).collect();
    match sort {
        Sort::Keyed => {
            let maker = MAKERS.iter().find(|m| words.contains(m)).copied().unwrap_or("");
            // `Connector_JST:JST_PH_B2B-PH-K`: the series is behind the last name of the maker.
            let series = words.iter().rposition(|w| *w == maker).and_then(|i| words.get(i + 1)).copied();
            let series = series.filter(|s| !s.bytes().all(|b| b.is_ascii_digit())).unwrap_or("");
            format!("{maker} {series} {pitch:.2}").trim().to_owned()
        }
        Sort::Pins | Sort::Terminal => format!("{} {pitch:.2}", sort.says()),
        Sort::UsbC | Sort::Usb | Sort::Barrel | Sort::Audio | Sort::Network => sort.says().to_owned(),
        _ => String::new(),
    }
}

impl Bench<'_> {
    /// All connectors and batteries of the board, those that anybody reaches first.
    pub fn plugs(&self) -> Vec<Plug> {
        let view = self.view();
        let mut out: Vec<Plug> = (0..self.parts.len() as u32).filter_map(|part| self.plug_of(&view, part)).collect();
        out.sort_by_key(|p| (p.who, p.feeds().next().is_none()));
        out
    }

    fn plug_of(&self, view: &View, part: u32) -> Option<Plug> {
        let kind = view.part_kind(part);
        // Something with a model of its own, such as a sensor on a socket, is more than a connector.
        let does = |e: &&crate::Element| e.part == part && !matches!(e.does, Does::Source { .. });
        if !view.is_entry(part) || view.is_absent(part) || kind == Kind::Connector && view.ready(part).is_some() || self.elements.iter().filter(does).count() > 0 {
            return None;
        }
        let sort = sort_of(view, part);
        let lib = view.footprint(part).lib_id.to_uppercase();
        // A socket for a chip, an antenna of copper, a wire over the board, a can or an oscillator are no connectors.
        let reference = view.part(part).reference.to_uppercase();
        let is_else = ["ANTENNA", "SHIELDING", "OSCILLATOR", "CRYSTAL"].iter().any(|w| text(view, part).contains(w))
            || ["WJ", "Y"].iter().any(|w| reference.strip_prefix(w).is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit())));
        if ["DIP-", "DIP_", "PLCC"].iter().any(|w| lib.contains(w)) || sort == Sort::Other && is_else {
            return None;
        }
        let fed: Vec<(NetId, f64)> = self.inputs.iter().filter(|i| i.part == Some(part) && i.part != Some(NOBODY)).map(|i| (i.net, i.volts)).collect();
        let role = |r: PadRef, number: &str| {
            let net = view.net(r);
            if matches!(number, "SH" | "S1" | "SHIELD" | "MP" | "MH") || is_called(&view.pin(r), &["SHIELD", "SHELL", "SH", "MP", "MOUNT"]) {
                return Role::Shell;
            }
            if net == NetId::NONE || view.on(net).len() < 2 {
                return Role::Free;
            }
            if view.kind(r) == NetKind::Ground || view.is_low(net) {
                return Role::Ground;
            }
            let rail = self.rails.of(net);
            if let Some((_, volts)) = fed.iter().find(|(n, _)| self.rails.of(*n) == rail) {
                return Role::Brings(*volts);
            }
            let volts = self.rails.volts(net).filter(|v| *v != 0.0);
            let is_supply = view.kind(r) == NetKind::Supply || volts.is_some() || self.inputs.iter().any(|i| self.rails.of(i.net) == rail);
            if is_supply {
                return Role::Gives(volts);
            }
            // Where USB has its supply, whoever takes it: a socket of a computer or hub gives it, all others take it.
            let is_vbus = matches!(sort, Sort::Usb | Sort::UsbC) && (is_called(&view.pin(r), &["VBUS"]) || view.net_name(net).to_uppercase().contains("VBUS"));
            match is_vbus {
                true if lib.contains("USB_A_REC") || lib.contains("USB3_A_REC") => Role::Gives(Some(5.0)),
                true => Role::Brings(5.0),
                false => Role::Signal,
            }
        };
        let mut contacts: Vec<Contact> = view.by_number(part).into_iter().map(|pad| {
            let number = view.roles.pad(pad).number.to_string();
            Contact { pad, role: role(pad, &number), net: view.net(pad), number }
        }).collect();
        contacts.sort_by_key(|c| (c.number.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().unwrap_or(u32::MAX), c.number.clone()));
        // The way back may go through a transistor, a fuse or a coil first.
        if !fed.is_empty() && !contacts.iter().any(|c| c.role == Role::Ground) {
            let is_ground = |end: End| end == End::Ground || end.net(view).is_some_and(|n| view.roles.kind(n) == NetKind::Ground);
            let leads_back = |net: NetId| self.elements.iter().any(|e| {
                let (a, b) = match e.does {
                    Does::Field { .. } | Does::Bipolar { .. } => (0, 2),
                    Does::Resistor { ohms } if ohms > 1.0 => return false,
                    Does::Resistor { .. } | Does::Coil { .. } | Does::Switch { .. } | Does::Diode(_) => (0, 1),
                    _ => return false,
                };
                let ends = [e.ends[a], e.ends[b]];
                ends.iter().any(|end| end.net(view) == Some(net)) && ends.into_iter().any(is_ground)
            });
            if let Some(c) = contacts.iter_mut().find(|c| c.role == Role::Signal && leads_back(c.net)) {
                c.role = Role::Ground;
            }
        }
        let is_used = |c: &Contact| !matches!(c.role, Role::Shell | Role::Free);
        if !contacts.iter().any(is_used) {
            return None;
        }
        let inner: Vec<Contact> = contacts.iter().filter(|c| c.role != Role::Shell).cloned().collect();
        // A holder behind a lid is for whoever uses it. Of other plugs for a cable only what looks like a way in for power.
        let who = if OPEN.contains(&sort) || sort == Sort::Holder || sort == Sort::Keyed && !fed.is_empty() && looks(view, part) >= 5 { Who::Anybody } else { Who::Builder };
        Some(Plug { part, sort, who, family: family(view, part, sort, &inner), contacts })
    }
}
