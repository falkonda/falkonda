//! Symbols. Pins have the same numbers, kinds and places as those of KiCad with the
//! same name, or the wires of a schematic would end beside them. What is drawn between them is our own.

mod connector;
mod device;
mod figures;
mod generic;
mod named;
mod power;
mod sign;
mod switch;
mod table;

/// A library of symbols.
#[derive(Clone, Debug)]
pub struct Symbols {
    pub name: &'static str,
    pub description: &'static str,
    /// Name and file.
    pub symbols: Vec<(String, String)>,
}

/// All of them, by name.
pub fn symbols() -> Vec<Symbols> {
    use generic::Extra;
    vec![
        Symbols {
            name: "4xxx",
            description: "Logic chips of the 4000 family",
            symbols: table::read(include_str!("logic_4000.txt")),
        },
        Symbols {
            name: "74xGxx",
            description: "Logic chips with one, two or three gates",
            symbols: table::read(include_str!("logic_single.txt")),
        },
        Symbols {
            name: "74xx",
            description: "Logic chips of the 7400 family",
            symbols: table::read(include_str!("logic_7400.txt")),
        },
        Symbols {
            name: "Amplifier_Operational",
            description: "Operational amplifiers by their order numbers",
            symbols: table::read(include_str!("amplifier_operational.txt")),
        },
        Symbols {
            name: "Comparator",
            description: "Comparators by their order numbers",
            symbols: table::read(include_str!("comparator.txt")),
        },
        Symbols {
            name: "Connector",
            description: "Connectors of every kind, jacks, holders for cards, buses, test points",
            symbols: connector::all(),
        },
        Symbols {
            name: "Connector_Generic",
            description: "Connectors of one and two rows",
            symbols: generic::all(Extra::None),
        },
        Symbols {
            name: "Connector_Generic_MountingPin",
            description: "Connectors of one and two rows with nails that can be connected",
            symbols: generic::all(Extra::Nails),
        },
        Symbols {
            name: "Connector_Generic_Shielded",
            description: "Connectors of one and two rows with a shield",
            symbols: generic::all(Extra::Shield),
        },
        Symbols {
            name: "Device",
            description: "Resistors, capacitors, coils, diodes, transistors and other parts without a maker",
            symbols: device::all(),
        },
        Symbols {
            name: "Diode",
            description: "Diodes by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("diode.txt")),
        },
        Symbols {
            name: "Diode_Bridge",
            description: "Bridge rectifiers by their order numbers",
            symbols: named::read(include_str!("diode_bridge.txt")),
        },
        Symbols {
            name: "Jumper",
            description: "Jumpers of pins and of solder",
            symbols: table::read(include_str!("jumper.txt")),
        },
        Symbols {
            name: "LED",
            description: "Light emitting diodes by their order numbers",
            symbols: named::read(include_str!("led.txt")),
        },
        Symbols {
            name: "Converter_DCDC",
            description: "Ready converters from one voltage to another",
            symbols: table::read(include_str!("converter_dcdc.txt")),
        },
        Symbols {
            name: "Converter_DCDC_Isolated",
            description: "Ready converters whose output is isolated from the input",
            symbols: table::read(include_str!("converter_dcdc_isolated.txt")),
        },
        Symbols {
            name: "Regulator_Switching",
            description: "Switching voltage regulators by their order numbers",
            symbols: table::read(include_str!("regulator_switching.txt")),
        },
        Symbols {
            name: "Converter_ACDC",
            description: "Ready supplies for the mains",
            symbols: table::read(include_str!("converter_acdc.txt")),
        },
        Symbols {
            name: "Reference_Voltage",
            description: "Voltage references by their order numbers",
            symbols: table::read(include_str!("reference_voltage.txt")),
        },
        Symbols {
            name: "Timer",
            description: "Timers and clocks by their order numbers",
            symbols: table::read(include_str!("timer.txt")),
        },
        Symbols {
            name: "Isolator",
            description: "Optocouplers and digital isolators",
            symbols: table::read(include_str!("isolator.txt")),
        },
        Symbols {
            name: "Relay",
            description: "Relays",
            symbols: table::read(include_str!("relay.txt")),
        },
        Symbols {
            name: "Amplifier_Audio",
            description: "Amplifiers for sound",
            symbols: table::read(include_str!("amplifier_audio.txt")),
        },
        Symbols {
            name: "Regulator_Linear",
            description: "Linear voltage regulators by their order numbers",
            symbols: table::read(include_str!("regulator_linear.txt")),
        },
        Symbols {
            name: "Switch",
            description: "Switches and push buttons",
            symbols: switch::all(),
        },
        Symbols {
            name: "Transistor_Array",
            description: "Several drivers in one case, by their order numbers",
            symbols: named::read(include_str!("transistor_array.txt")),
        },
        Symbols {
            name: "Transistor_BJT",
            description: "Bipolar transistors by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("transistor_bjt.txt")),
        },
        Symbols {
            name: "Transistor_FET",
            description: "Field effect transistors by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("transistor_fet.txt")),
        },
        Symbols {
            name: "Transistor_IGBT",
            description: "IGBTs by their order numbers",
            symbols: named::read(include_str!("transistor_igbt.txt")),
        },
        Symbols {
            name: "Transistor_Power_Module",
            description: "Bridges of power transistors in one case",
            symbols: named::read(include_str!("transistor_power_module.txt")),
        },
        Symbols { name: "power", description: "Supplies and grounds", symbols: power::all() },
    ]
}
