//! Footprints that need no data sheet, as a standard or plain geometry fixes them.
//!
//! They take the place of KiCad's, one library after the other, or first some parts of a library. Names and the places of
//! pads are the same as there, so that designs find their parts. All else is our own: sizes come from
//! the sources that each module names, and nothing is copied from KiCad's files.

mod array;
mod battery;
mod bga;
mod bite;
mod buzzer;
mod can;
mod chip;
mod choke;
mod clip;
mod clock;
mod coil;
mod converter;
mod coupler;
mod diode;
mod dip;
mod draw;
mod dsub;
mod fiducial;
mod flat;
mod header;
mod hirose;
mod hole;
mod idc;
mod jst;
mod jumper;
mod lamp;
mod lead;
mod led;
mod light;
mod little;
mod ly20;
mod metal;
mod milligrid;
mod molex;
mod nail;
mod named;
mod phoenix;
mod plcc;
mod plug;
mod power;
mod probe;
mod push;
mod qfn;
mod qfp;
mod quartz;
mod relay;
mod reset;
mod rows;
mod samtec;
mod samtec_fast;
mod slide;
mod small;
mod so;
mod soj;
mod son;
mod sot;
mod sot89;
mod spacer;
mod strip;
mod switch;
mod symbols;
mod tab;
mod tantalum;
mod terminal;
mod tie;
mod trimmer;
mod usb;
mod varistor;
mod vias;
mod wire;

pub use symbols::{Symbols, symbols};

/// A library as folders have it.
#[derive(Clone, Debug)]
pub struct Library {
    pub name: &'static str,
    pub description: &'static str,
    /// Name and file.
    pub footprints: Vec<(String, String)>,
}

/// All of them, by name.
pub fn libraries() -> Vec<Library> {
    vec![
        Library {
            name: "Capacitor_SMD",
            description: "Capacitors for the surface of the board",
            footprints: [chip::capacitors(), can::all()].concat(),
        },
        Library {
            name: "Capacitor_Tantalum_SMD",
            description: "Tantalum capacitors that lie on the board",
            footprints: tantalum::all(),
        },
        Library { name: "Connector_JAE", description: "Headers of JAE", footprints: ly20::all() },
        Library {
            name: "Connector_JST",
            description: "Headers of JST for cables",
            footprints: jst::all(),
        },
        Library {
            name: "Connector_PinHeader_1.00mm",
            description: "Pin headers with a pitch of 1.00 mm",
            footprints: [header::headers_1_00(), strip::all(1.0, false)].concat(),
        },
        Library {
            name: "Connector_PinHeader_1.27mm",
            description: "Pin headers with a pitch of 1.27 mm",
            footprints: [header::headers_1_27(), strip::all(1.27, false)].concat(),
        },
        Library {
            name: "Connector_PinHeader_2.00mm",
            description: "Pin headers with a pitch of 2.00 mm",
            footprints: [header::headers_2_00(), strip::all(2.0, false)].concat(),
        },
        Library {
            name: "Connector_PinSocket_1.00mm",
            description: "Sockets for pin headers with a pitch of 1.00 mm",
            footprints: [header::sockets_1_00(), strip::all(1.0, true)].concat(),
        },
        Library {
            name: "Connector_PinSocket_2.00mm",
            description: "Sockets for pin headers with a pitch of 2.00 mm",
            footprints: [header::sockets_2_00(), strip::all(2.0, true)].concat(),
        },
        Library {
            name: "Connector_PinSocket_1.27mm",
            description: "Sockets for pin headers with a pitch of 1.27 mm",
            footprints: [header::sockets_1_27(), strip::all(1.27, true)].concat(),
        },
        Library {
            name: "Connector_PinHeader_2.54mm",
            description: "Pin headers with a pitch of 2.54 mm",
            footprints: [header::headers(), strip::all(2.54, false)].concat(),
        },
        Library {
            name: "Connector_PinSocket_2.54mm",
            description: "Sockets for pin headers with a pitch of 2.54 mm",
            footprints: [header::sockets(), strip::all(2.54, true)].concat(),
        },
        Library {
            name: "Connector_IDC",
            description: "Box headers for ribbon cables",
            footprints: idc::all(),
        },
        Library {
            name: "Connector_Molex",
            description: "Headers of Molex for cables",
            footprints: molex::all(),
        },
        Library {
            name: "Connector_Wire",
            description: "Places to solder wires to",
            footprints: lead::all(),
        },
        Library {
            name: "Converter_DCDC",
            description: "DC/DC converters as blocks",
            footprints: converter::all(),
        },
        Library {
            name: "Potentiometer_THT",
            description: "Trimmers and slide potentiometers through the board",
            footprints: trimmer::all(),
        },
        Library { name: "Buzzer_Beeper", description: "Buzzers", footprints: buzzer::all() },
        Library {
            name: "Connector_USB",
            description: "USB sockets and plugs",
            footprints: usb::all(),
        },
        Library {
            name: "Battery",
            description: "Holders for button cells",
            footprints: battery::all(),
        },
        Library {
            name: "Relay_THT",
            description: "Relays with pins through the board",
            footprints: relay::all(),
        },
        Library {
            name: "Fiducial",
            description: "Marks by which machines find the board",
            footprints: fiducial::all(),
        },
        Library {
            name: "MountingHole",
            description: "Holes for screws, with and without copper",
            footprints: hole::all(),
        },
        Library {
            name: "Mounting_Wuerth",
            description: "Spacers of steel that are soldered to the board",
            footprints: spacer::all(),
        },
        Library {
            name: "Button_Switch_SMD",
            description: "Switches that lie on the board",
            footprints: slide::all().into_iter().chain(push::pads()).collect(),
        },
        Library {
            name: "Button_Switch_THT",
            description: "Buttons and switches with leads through the board",
            footprints: switch::all().into_iter().chain(push::legs()).collect(),
        },
        Library {
            name: "NetTie",
            description: "Copper that joins nets at one place",
            footprints: tie::all(),
        },
        Library { name: "Oscillator", description: "Clock oscillators", footprints: clock::all() },
        Library {
            name: "Panelization",
            description: "Holes along which boards break out of a panel",
            footprints: bite::all(),
        },
        Library {
            name: "Connector_Phoenix_GMSTB",
            description: "Headers for plugs with terminals, Phoenix Contact GMSTB 2,5",
            footprints: phoenix::all("Connector_Phoenix_GMSTB"),
        },
        Library {
            name: "Connector_Phoenix_MC",
            description: "Headers for plugs with terminals, Phoenix Contact MC 1,5",
            footprints: phoenix::all("Connector_Phoenix_MC"),
        },
        Library {
            name: "Connector_Phoenix_MC_HighVoltage",
            description: "Headers for plugs with terminals, Phoenix Contact MC 1,5 with 5.08 mm",
            footprints: phoenix::all("Connector_Phoenix_MC_HighVoltage"),
        },
        Library {
            name: "Connector_Phoenix_MSTB",
            description: "Headers for plugs with terminals, Phoenix Contact MSTB 2,5",
            footprints: phoenix::all("Connector_Phoenix_MSTB"),
        },
        Library {
            name: "Connector_Phoenix_SPT",
            description: "Terminals with springs of Phoenix Contact, SPT",
            footprints: phoenix::springs(),
        },
        Library {
            name: "Connector_Samtec_EdgeRate",
            description: "Connectors from board to board, 0.8 mm, Samtec ERF8 and ERM8",
            footprints: samtec_fast::edge_rate(),
        },
        Library {
            name: "Connector_Samtec_FSI",
            description: "Springs that press on another board, 1 mm, Samtec FSI",
            footprints: samtec_fast::springs(),
        },
        Library {
            name: "Connector_Samtec_HSEC8",
            description: "Sockets for the edge of a board, 0.8 mm, and the edge itself, Samtec HSEC8",
            footprints: samtec_fast::edges(),
        },
        Library {
            name: "Connector_Samtec_MicroMate",
            description: "Headers for cables, 1 mm, Samtec T1M",
            footprints: samtec_fast::micro_mate(),
        },
        Library {
            name: "Connector_Samtec_MicroPower",
            description: "Connectors from board to board for power, 2 mm, Samtec UMPT and UMPS",
            footprints: samtec_fast::micro_power(),
        },
        Library {
            name: "Connector_Dsub",
            description: "D-sub connectors",
            footprints: dsub::all(),
        },
        Library {
            name: "Connector_FFC-FPC",
            description: "Connectors for flat cables",
            footprints: [flat::all(), hirose::flat()].concat(),
        },
        Library {
            name: "Connector_Hirose",
            description: "Connectors of Hirose",
            footprints: hirose::boxes(),
        },
        Library {
            name: "Connector_Hirose_DF40",
            description: "Small connectors from board to board, 0.4 mm, Hirose DF40",
            footprints: hirose::small(),
        },
        Library {
            name: "Connector_Molex_Milligrid",
            description: "Box headers with two rows for the surface, Molex Milli-Grid",
            footprints: milligrid::all(),
        },
        Library {
            name: "Connector_Samtec_HLE_SMD",
            description: "Low sockets with two rows for the surface, Samtec HLE",
            footprints: samtec::sockets(),
        },
        Library {
            name: "Connector_Samtec_HLE_THT",
            description: "Low sockets with two rows and leads through the board, Samtec HLE",
            footprints: samtec::through(),
        },
        Library {
            name: "Connector_Samtec_LTMM",
            description: "Low headers in a box, Samtec LTMM",
            footprints: samtec::boxes(),
        },
        Library {
            name: "TerminalBlock_Phoenix",
            description: "Terminal blocks with screws, Phoenix Contact",
            footprints: terminal::all(),
        },
        Library {
            name: "Varistor",
            description: "Varistors with wires",
            footprints: varistor::all(),
        },
        Library {
            name: "Package_LCC",
            description: "Chips with leads bent below the body at four sides, and sockets for them",
            footprints: plcc::all(),
        },
        Library {
            name: "Package_BGA",
            description: "Chips with balls of solder below them",
            footprints: bga::all(),
        },
        Library {
            name: "Package_CSP",
            description: "Chips as small as their silicon, with balls below them",
            footprints: [bga::chips(), named::lfcsp()].concat(),
        },
        Library {
            name: "Package_DIP",
            description: "Chips with two rows of leads through the board",
            footprints: dip::all(),
        },
        Library {
            name: "Diode_SMD",
            description: "Diodes that lie on the board",
            footprints: [diode::all(), chip::diodes(), little::diodes()].concat(),
        },
        Library {
            name: "Diode_THT",
            description: "Diodes with wires",
            footprints: [wire::diodes(), rows::diodes()].concat(),
        },
        Library { name: "Crystal", description: "Crystals", footprints: quartz::all() },
        Library {
            name: "Jumper",
            description: "Places that a drop of solder joins",
            footprints: jumper::all(),
        },
        Library {
            name: "Inductor_THT",
            description: "Inductors with wires",
            footprints: [wire::inductors(), choke::all()].concat(),
        },
        Library {
            name: "Resistor_THT",
            description: "Resistors with wires",
            footprints: [wire::resistors(), rows::resistors()].concat(),
        },
        Library {
            name: "Capacitor_THT",
            description: "Capacitors with wires",
            footprints: wire::capacitors(),
        },
        Library {
            name: "Fuse",
            description: "Fuses",
            footprints: [chip::fuses(), reset::all(), clip::all()].concat(),
        },
        Library {
            name: "Inductor_SMD",
            description: "Inductors that lie on the board",
            footprints: [chip::inductors(), coil::all()].concat(),
        },
        Library {
            name: "OptoDevice",
            description: "Parts that see light",
            footprints: light::resistors(),
        },
        Library {
            name: "Connector_Pin",
            description: "Pins to solder a wire to",
            footprints: nail::all(),
        },
        Library {
            name: "LED_SMD",
            description: "LEDs that lie on the board",
            footprints: [chip::leds(), lamp::all()].concat(),
        },
        Library { name: "LED_THT", description: "LEDs with legs", footprints: led::all() },
        Library {
            name: "Package_TO_SOT_SMD",
            description: "Transistors and small chips that lie on the board",
            footprints: [sot::all(), little::all(), sot89::all(), power::all()].concat(),
        },
        Library {
            name: "Package_TO_SOT_THT",
            description: "Transistors with leads through the board",
            footprints: [tab::all(), metal::all(), small::all()].concat(),
        },
        Library {
            name: "Package_DFN_QFN",
            description: "Flat chips with contacts under their edges",
            footprints: [qfn::all(), son::dfn(), named::flat()].concat(),
        },
        Library {
            name: "Package_QFP",
            description: "Chips with bent leads at all four sides",
            footprints: qfp::all(),
        },
        Library {
            name: "Package_SO",
            description: "Chips with two rows of bent leads that lie on the board",
            footprints: [so::all(), soj::all(), coupler::all()].concat(),
        },
        Library {
            name: "Package_SON",
            description: "Flat chips with contacts under two edges",
            footprints: [son::son(), named::small()].concat(),
        },
        Library {
            name: "Resistor_SMD",
            description: "Resistors for the surface of the board",
            footprints: [chip::resistors(), array::all()].concat(),
        },
        Library {
            name: "TestPoint",
            description: "Places to measure at",
            footprints: probe::all(),
        },
    ]
}
