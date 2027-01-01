//! Symbols. Pins have the same numbers, kinds and places as those of KiCad with the
//! same name, or the wires of a schematic would end beside them. What is drawn between them is our own.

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
            name: "Switch",
            description: "Switches and push buttons",
            symbols: switch::all(),
        },
        Symbols {
            name: "Transistor_BJT",
            description: "Bipolar transistors by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("transistor_bjt.txt")),
        },
        Symbols { name: "power", description: "Supplies and grounds", symbols: power::all() },
    ]
}
