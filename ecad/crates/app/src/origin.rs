//! For people who know another tool: its keys, and the names it has for things.
//!
//! Keys that are not listed for a tool do what they do in this app. So a list only holds what
//! differs, and only what the app can do already.

use crate::app::{App, Command};
use crate::document::Document;
use crate::input::{Key, Mods};
use crate::own_keys::{OwnKey, Press};
use crate::theme;
use crate::ui::{Area, Side, id, text};
use std::path::PathBuf;
use Origin::*;
use When::*;

/// The tool whose keys are used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Here,
    KiCad,
    Altium,
    Eagle,
    EasyEda,
    OrCad,
    Pads,
}

/// Where a key counts.
#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Always,
    OnPages,
    OnBoards,
    /// While something is moved, placed or drawn.
    Held,
    /// The same, or while something is selected.
    Picked,
}

/// Keys as they are written for people: `Ctrl Shift Z`, or `P W` for one after the other.
type Keys = &'static [(When, &'static str, Command)];

const KICAD: Keys = &[
    (OnPages, "Q", Command::Unused),
    (OnPages, "X", Command::Swap),
    (OnPages, "Y", Command::MirrorDown),
    (OnPages, "F", Command::Footprint),
    (OnPages, "U", Command::Edit),
    (OnPages, "G", Command::Move),
    (OnBoards, "D", Command::Move),
    (OnBoards, "X", Command::Track),
    (OnBoards, "6", Command::Pair),
    (OnBoards, "7", Command::Lengths),
    (OnBoards, "8", Command::Lengths),
    (OnBoards, "9", Command::Lengths),
    (OnBoards, "L", Command::Lock),
    (OnBoards, "Ctrl Shift Z", Command::Zone),
    (OnBoards, "Ctrl Shift K", Command::KeepOut),
    (OnBoards, "Ctrl Shift H", Command::Measure),
    (OnBoards, "Ctrl Shift L", Command::Line),
    (OnBoards, "Ctrl Shift A", Command::Arc),
    (OnBoards, "Ctrl Shift C", Command::Circle),
    (OnBoards, "Ctrl Shift P", Command::Polygon),
    (OnBoards, "Shift O", Command::NextLoose),
    (OnBoards, "U", Command::SelectNet),
    (Always, "`", Command::SelectNet),
    (Always, "Ctrl U", Command::Units),
];

const ALTIUM: Keys = &[
    (Held, "Space", Command::Turn),
    (Held, "Shift Space", Command::TurnBack),
    (Held, "X", Command::Swap),
    (Held, "Y", Command::Flip),
    (Held, "L", Command::Swap),
    (OnPages, "P P", Command::Part),
    (OnPages, "P W", Command::Wire),
    (OnPages, "P B", Command::Bus),
    (OnPages, "P N", Command::Label),
    (OnPages, "P O", Command::Power),
    (OnPages, "P V N", Command::Unused),
    (OnPages, "P T", Command::Text),
    (OnPages, "D U", Command::Update),
    (OnPages, "Ctrl W", Command::Wire),
    (OnBoards, "P T", Command::Track),
    (OnBoards, "P I", Command::Pair),
    (OnBoards, "U R", Command::Lengths),
    (OnBoards, "U P", Command::Lengths),
    (OnBoards, "Ctrl W", Command::Track),
    (OnBoards, "P G", Command::Zone),
    (OnBoards, "P L", Command::Line),
    (OnBoards, "P A", Command::Arc),
    (OnBoards, "P R", Command::Polygon),
    (OnBoards, "P S", Command::BoardText),
    (OnBoards, "D I", Command::Update),
    (OnBoards, "N", Command::Loose),
    (OnBoards, "L", Command::Panels),
    (OnBoards, "Ctrl F", Command::Flip),
    (OnBoards, "3", Command::Space),
    (Always, "M M", Command::Move),
    (Always, "S N", Command::SelectNet),
    (Always, "Ctrl H", Command::SelectNet),
    (Always, "J C", Command::Search),
    (Always, "E D", Command::Delete),
    (Always, "V F", Command::Fit),
    (Always, "V D", Command::Fit),
    (Always, "Ctrl Page Down", Command::Fit),
    (Always, "Page Up", Command::Closer),
    (Always, "Page Down", Command::Further),
    (Always, "T P", Command::Preferences),
    (Always, "Q", Command::Units),
    (Always, "F11", Command::Panels),
];

const EAGLE: Keys = &[
    (Always, "F3", Command::Closer),
    (Always, "F4", Command::Further),
    (Always, "Alt F2", Command::Fit),
    (Always, "F7", Command::Move),
    (Always, "F9", Command::Undo),
    (Always, "F10", Command::Redo),
    (Always, "Alt Backspace", Command::Undo),
    (Always, "Shift Alt Backspace", Command::Redo),
    // From Fusion.
    (Always, "Ctrl 2", Command::Switch),
];

const EASYEDA: Keys = &[
    (Picked, "Space", Command::Turn),
    (Picked, "X", Command::Swap),
    (OnPages, "Y", Command::MirrorDown),
    (OnPages, "Shift F", Command::Part),
    (OnPages, "N", Command::Label),
    (OnBoards, "F", Command::Flip),
    (OnBoards, "Alt W", Command::Track),
    (OnBoards, "E", Command::Zone),
    (OnBoards, "Alt A", Command::Arc),
    (OnBoards, "Alt C", Command::Circle),
    (OnBoards, "T", Command::OnFront),
    (OnBoards, "B", Command::OnBack),
    (OnBoards, "Ctrl R", Command::Loose),
    (Always, "H", Command::SelectNet),
    (Always, "K", Command::Fit),
    (Always, "Q", Command::Units),
];

const ORCAD: Keys = &[
    (OnPages, "P", Command::Part),
    (OnPages, "F", Command::Power),
    (OnPages, "G", Command::Power),
    (OnPages, "N", Command::Label),
    (OnPages, "H", Command::Swap),
    (OnPages, "V", Command::MirrorDown),
    (OnPages, "I", Command::Closer),
    (OnPages, "O", Command::Further),
    (OnPages, "Ctrl E", Command::Edit),
    (OnPages, "Shift A", Command::SheetAbove),
    (OnPages, "Shift D", Command::OpenSheet),
    (OnPages, "Ctrl Shift W", Command::SelectNet),
    // From Allegro.
    (OnBoards, "F3", Command::Track),
    (OnBoards, "F2", Command::Fit),
    (OnBoards, "Shift F5", Command::Duplicate),
    (OnBoards, "Shift F6", Command::Move),
    (OnBoards, "F8", Command::Undo),
    (OnBoards, "F11", Command::Closer),
    (OnBoards, "F12", Command::Further),
    (OnBoards, "Ctrl D", Command::Delete),
];

const PADS: Keys = &[
    (Held, "Tab", Command::Turn),
    (OnPages, "F2", Command::Wire),
    (OnBoards, "F2", Command::Track),
    (OnPages, "Ctrl Shift F", Command::MirrorDown),
    (Always, "Ctrl E", Command::Move),
    (Always, "Ctrl R", Command::Turn),
    (Always, "Ctrl F", Command::Swap),
    (Always, "Ctrl Q", Command::Edit),
    (Always, "Ctrl B", Command::Fit),
    (Always, "Ctrl Alt E", Command::Fit),
    (Always, "Alt Z", Command::ZoomToSelection),
    (Always, "Page Up", Command::Closer),
    (Always, "Page Down", Command::Further),
    (Always, "S", Command::Search),
];

/// A command, where the words come from, and the words.
pub(crate) type Words = &'static [(Command, &'static [Origin], &'static [&'static str])];

/// What other tools, and people, call things. The tools are left out where a word is common.
const WORDS: Words = &[
    (Command::Part, &[], &["Component", "Symbol", "Chip"]),
    (Command::Part, &[KiCad], &["Place Symbols"]),
    (Command::Part, &[Altium, OrCad], &["Place Part"]),
    (Command::Part, &[Eagle, Pads], &["Add"]),
    (Command::Part, &[EasyEda], &["Place Device"]),
    (Command::Power, &[], &["Ground", "GND", "VCC", "+5V", "+3V3", "Supply"]),
    (Command::Power, &[KiCad], &["Place Power Symbols"]),
    (Command::Power, &[Altium], &["Power Port"]),
    (Command::Power, &[EasyEda], &["Net Flag"]),
    (Command::Power, &[OrCad], &["Place Power", "Place Ground"]),
    (Command::Wire, &[], &["Connect", "Connection"]),
    (Command::Wire, &[KiCad], &["Draw Wires"]),
    (Command::Wire, &[Altium, OrCad], &["Place Wire"]),
    (Command::Wire, &[Eagle], &["Net"]),
    (Command::Bus, &[Altium, OrCad], &["Place Bus"]),
    (Command::Track, &[], &["Route", "Trace"]),
    (Command::Track, &[KiCad], &["Route Single Track"]),
    (Command::Track, &[Altium], &["Interactive Routing"]),
    (Command::Track, &[EasyEda], &["Single Routing"]),
    (Command::Track, &[OrCad], &["Add Connect"]),
    (Command::Track, &[Pads], &["Add Route"]),
    (Command::Stroke, &[], &["Sketch", "Bus routing", "Guided routing", "Route a bus"]),
    (Command::Stroke, &[Altium], &["ActiveRoute", "Route Guide"]),
    (Command::Stroke, &[OrCad], &["Auto-interactive Trunk Route", "Route Vision"]),
    (Command::Stroke, &[Pads], &["Sketch Router", "Sketch Plan"]),
    (Command::Lengths, &[], &["Length tuning", "Delay", "Skew", "Meander", "Serpentine"]),
    (
        Command::Lengths,
        &[KiCad],
        &["Tune Length of a Single Track", "Tune Length of a Differential Pair", "Tune Skew"],
    ),
    (Command::Lengths, &[Altium], &["Interactive Length Tuning"]),
    (Command::Lengths, &[EasyEda], &["Track Length Tuning"]),
    (Command::Lengths, &[OrCad], &["Delay Tune", "Auto-interactive Delay Tune"]),
    (Command::Fanout, &[], &["Fanout", "BGA escape", "Escape routing", "Dog bone", "Breakout"]),
    (Command::Fanout, &[Altium], &["Fanout Component"]),
    (Command::Fanout, &[OrCad], &["Create Fanout"]),
    (Command::RoundOff, &[], &["Curved tracks", "Arcs", "Rounded traces"]),
    (Command::RoundOff, &[KiCad], &["Fillet Tracks"]),
    (Command::Rows, &[], &["Via stitching", "Via fence", "Via shielding", "Stitching vias", "Guard ring"]),
    (Command::Label, &[KiCad, Altium, EasyEda], &["Net Label"]),
    (Command::Label, &[OrCad], &["Net Alias"]),
    (Command::Label, &[Eagle], &["Name"]),
    (Command::Unused, &[KiCad, EasyEda], &["No Connect Flag"]),
    (Command::Unused, &[Altium], &["No ERC"]),
    (Command::Unused, &[OrCad], &["No Connect"]),
    (Command::Text, &[Altium], &["Text String"]),
    (Command::BoardText, &[Altium], &["String"]),
    (Command::BoardText, &[], &["Silkscreen text"]),
    (Command::Measure, &[], &["Dimension", "Measure"]),
    (Command::Measure, &[KiCad], &["Orthogonal Dimension", "Aligned Dimension", "Radial Dimension"]),
    (Command::Measure, &[Altium], &["Linear Dimension"]),
    (Command::Note, &[], &["Callout"]),
    (Command::Note, &[KiCad, Altium], &["Leader"]),
    (Command::KeepOut, &[], &["Keepout", "Restricted area"]),
    (Command::KeepDrawings, &[], &["Convert to rule area", "Convert to keepout", "Shapes as keep-outs"]),
    (Command::KeepDrawings, &[KiCad], &["Create Rule Area from Selection"]),
    (Command::Slot, &[], &["Milling", "Long hole", "Oblong hole", "Cutout", "Isolation slot", "NPTH", "Oval hole"]),
    (Command::SquareEnds, &[], &["Flat end", "Square trace", "Butt end", "End cap", "Round track ends"]),
    (Command::BareTracks, &[], &["Solder mask expansion", "Solder mask opening", "Exposed copper", "Bare track", "Tinned track", "Mask over track", "Remove solder mask"]),
    (Command::KeepOut, &[KiCad], &["Rule Area"]),
    (Command::KeepOut, &[Eagle], &["tRestrict", "bRestrict", "vRestrict"]),
    (Command::KeepOut, &[EasyEda], &["Prohibited Region"]),
    (Command::KeepOut, &[OrCad], &["Route Keepout", "Via Keepout"]),
    (
        Command::Flex,
        &[],
        &["Rigid-flex", "Flex PCB", "Flexible circuit", "FPC", "Bend line", "Stiffener", "Coverlay", "Fold the board"],
    ),
    (Command::Flex, &[Altium], &["Board Planning Mode", "Bending Line", "Board Regions"]),
    (Command::Flex, &[OrCad], &["Rigid-flex zones", "Bend area"]),
    (Command::Outline, &[], &["Board size", "Board edge", "Height limit"]),
    (Command::Outline, &[KiCad], &["Edge.Cuts"]),
    (Command::Outline, &[Altium], &["Board Shape", "Keepout outline"]),
    (Command::Outline, &[Eagle], &["Dimension"]),
    (Command::Outline, &[EasyEda, Pads], &["Board Outline"]),
    (Command::Outline, &[OrCad], &["Design Outline"]),
    (Command::Zone, &[], &["Ground plane", "Copper fill"]),
    (Command::Zone, &[KiCad], &["Filled Zone"]),
    (Command::Zone, &[Altium], &["Polygon Pour"]),
    (Command::Zone, &[Eagle], &["Polygon"]),
    (Command::Zone, &[EasyEda], &["Copper Area"]),
    (Command::Zone, &[OrCad], &["Shape Add", "Dynamic Copper"]),
    (Command::Zone, &[Pads], &["Copper Pour", "Flood"]),
    (Command::Polygon, &[Altium, EasyEda], &["Solid Region"]),
    (Command::Circle, &[Altium], &["Full Circle"]),
    (Command::Rectangle, &[Eagle], &["Rect"]),
    (Command::Move, &[KiCad], &["Drag"]),
    (Command::Turn, &[OrCad], &["Spin"]),
    (Command::Replace, &[], &["Rename a net", "Search and replace"]),
    (Command::Table, &[], &["Bulk edit", "Spreadsheet", "All values", "Fields of parts"]),
    (Command::Table, &[KiCad], &["Bulk Edit Symbol Fields", "Symbol Fields Table"]),
    (Command::Table, &[Altium], &["Parameter Manager"]),
    (Command::Alike, &[], &["Select similar", "Filter the selection"]),
    (Command::Alike, &[Altium], &["Find Similar Objects"]),
    (Command::Repeat, &[], &["Reuse a layout", "Copy a layout", "Channels", "Replicate"]),
    (Command::Repeat, &[KiCad], &["Repeat Layout"]),
    (Command::Repeat, &[Altium], &["Copy Room Formats", "Rooms"]),
    (Command::Repeat, &[OrCad], &["Place Replicate"]),
    (Command::Repeat, &[Pads], &["Physical Design Reuse"]),
    (Command::Pattern, &[], &["Circular pattern", "Linear pattern", "Rectangular pattern", "Array", "Ring of LEDs", "Lamp", "Keyboard matrix"]),
    (Command::Pattern, &[KiCad], &["Create Array"]),
    (Command::Pattern, &[Altium], &["Paste Array"]),
    (Command::Pattern, &[OrCad, Pads], &["Step and Repeat", "Polar Grid"]),
    (Command::LineLeft, &[], &["Align left", "Align"]),
    (Command::LineRight, &[], &["Align right"]),
    (Command::LineTop, &[], &["Align top"]),
    (Command::LineBottom, &[], &["Align bottom"]),
    (Command::LineMiddle, &[], &["Align horizontal centers", "Align vertically", "Column"]),
    (Command::LineCentre, &[], &["Align vertical centers", "Align horizontally", "Row"]),
    (Command::SpreadAcross, &[], &["Distribute horizontally", "Space evenly"]),
    (Command::SpreadDown, &[], &["Distribute vertically"]),
    (Command::PushAside, &[], &["Shove parts", "Shove footprints", "Push components", "Make room", "Component push and shove"]),
    (Command::PushAside, &[Altium], &["Push Component Placement", "Push"]),
    (Command::Array, &[KiCad], &["Create Array", "Create from Selection"]),
    (Command::Array, &[Altium], &["Paste Array", "Paste Special"]),
    (Command::Array, &[], &["Circle", "Ring", "Polar array", "Radial placement", "RadialComponentPlacement", "Place in a circle", "LED ring", "Matrix", "Rows and columns", "Step and repeat"]),
    (Command::KeyLayout, &[], &["kbplacer", "KLE", "keyboard-layout-editor", "VIA", "QMK", "Key switches", "Mechanical keyboard", "Cherry MX", "Choc", "Switch matrix", "Macropad"]),
    (Command::ToGrid, &[], &["Snap to grid", "Align to grid", "Off grid"]),
    (Command::ToGrid, &[Altium], &["Align To Grid", "Move All Components Origin To Grid"]),
    (Command::TurnView, &[], &["Rotate the view", "Rotate the canvas", "Turn the board around", "Upside down"]),
    (Command::Catch, &[], &["Snap", "Snapping", "Magnet", "Grid", "Grid step", "Free placement"]),
    (Command::Catch, &[KiCad], &["Grid Settings", "Magnetic points"]),
    (Command::Catch, &[Altium], &["Snap Options", "Snap Grid"]),
    (Command::Swap, &[KiCad], &["Flip", "Change Side"]),
    (Command::Swap, &[Eagle, OrCad], &["Mirror"]),
    (Command::Swap, &[Pads], &["Flip Side"]),
    (Command::Window, &[], &["New window", "Second project"]),
    (Command::Undo, &[OrCad], &["Oops"]),
    (Command::Lock, &[OrCad], &["Fix"]),
    (Command::Lock, &[Pads], &["Glue"]),
    (Command::Fields, &[KiCad], &["Autoplace Fields"]),
    (Command::Fields, &[Eagle], &["Smash"]),
    (Command::Number, &[KiCad, Altium, EasyEda, OrCad], &["Annotate"]),
    (Command::Number, &[Eagle, Pads], &["Renumber"]),
    (Command::Names, &[], &["Silkscreen", "Printed names", "Reference designators", "Hide names of parts", "Labels"]),
    (Command::Names, &[KiCad], &["Edit Text and Graphics Properties"]),
    (Command::Names, &[EasyEda], &["Hide Designator"]),
    (Command::Check, &[], &["Electrical rules", "ERC", "Errors", "Problems", "Will it solder", "Tombstoning"]),
    (Command::Check, &[KiCad], &["Electrical Rules Checker"]),
    (Command::Check, &[Altium], &["Validate Project", "Compile"]),
    (Command::Check, &[OrCad], &["Design Rules Check"]),
    (
        Command::Simulate,
        &[],
        &["Simulation", "Thermal", "Temperature", "Voltage drop", "Power supply", "Heat map"],
    ),
    (Command::Plots, &[], &["SPICE", "ngspice", "Bode plot", "AC analysis", "DC sweep", "Operating point", "Monte Carlo", "Tolerance", "Frequency response", "Transient analysis", "Filter"]),
    (
        Command::Measured,
        &[],
        &["Oscilloscope", "Scope", "Logic analyser", "Logic analyzer", "Waveform", "CSV", "VCD", "sigrok", "PulseView", "Saleae", "Import measurement", "Protocol decoder", "Decode I2C", "Decode SPI", "UART", "Measured beside simulated"],
    ),
    (Command::Plots, &[], &["SPICE", "ngspice", "Bode plot", "AC analysis", "DC sweep", "Operating point", "Monte Carlo", "Tolerance", "Frequency response", "Transient analysis", "Filter", "LTspice"]),
    (Command::Model, &[], &["SPICE model", "PSpice model", "LTspice model", "Simulation model", "Manufacturer model", "Model of the maker", "Give a part its maker's model", ".lib", ".mod", "Subcircuit"]),
    (Command::Model, &[OrCad], &["Associate PSpice Model"]),
    (Command::Plots, &[KiCad], &["Simulator"]),
    (Command::Model, &[KiCad], &["Edit Simulation Model"]),
    (Command::Plots, &[Altium], &["Simulation Dashboard"]),
    (Command::Plots, &[OrCad], &["PSpice", "Edit Simulation Profile"]),
    (Command::Simulate, &[Altium], &["Power Analyzer", "PDN"]),
    (Command::Simulate, &[OrCad], &["IR Drop"]),
    (
        Command::Encase,
        &[],
        &["Enclosure", "Housing", "Case", "STEP", "Openings", "Cutouts", "Mechanical check", "Collision", "Does it fit", "Lid", "Vents", "Heat in the case", "Thermal pad", "Fan"],
    ),
    (Command::Encase, &[Altium], &["MCAD CoDesigner"]),
    (
        Command::Cracks,
        &[],
        &[
            "Vibration", "Shock", "Drop test", "Thermal cycling", "Solder fatigue", "Cracked solder", "Broken solder", "Solder breaks", "Norris-Landzberg", "Coffin-Manson",
            "Steinberg", "Sherlock", "Cracked capacitor", "Flex crack", "Underfill", "Shaking", "Falls down", "Dropped", "In a car", "In a pocket", "Resonance", "Strain",
        ],
    ),
    (
        Command::Ages,
        &[],
        &["Lifetime", "Wear", "MTBF", "Reliability", "Endurance", "Derating", "Worn out", "End of life", "Relay life"],
    ),
    (
        Command::Battery,
        &[],
        &[
            "Battery", "Runtime", "How long does the battery last", "Days", "mAh", "LiPo", "Coin cell", "Current consumption", "Power consumption", "Power budget",
            "Low power", "Deep sleep", "Sleep current", "Quiescent current", "Standby", "Power profiler", "Energy",
        ],
    ),
    (
        Command::Cycle,
        &[],
        &[
            "Inrush current", "Inrush", "Hot plug", "Power-up sequence", "Power sequencing", "Startup", "Brown-out", "Brownout", "Power-on reset", "Backfeed",
            "Back-powering", "Phantom power", "Voltage dip", "Power off", "Hold-up time", "Bleeder resistor", "Long cable", "Ringing at the plug",
        ],
    ),
    (
        Command::Exact,
        &[],
        &["Error budget", "Accuracy", "Precision", "Tolerance analysis", "Worst case", "Uncertainty", "Offset", "Drift", "Noise floor", "Resolution", "ENOB", "ADC error", "Sensor", "Calibration", "Temperature sensor", "Thermistor", "Load cell", "Shunt"],
    ),
    (
        Command::Shocks,
        &[],
        &["ESD", "Static discharge", "Electrostatic discharge", "Lightning", "Surge", "TVS diode", "IEC 61000-4-2", "Protection", "Flyback diode", "Freewheeling diode", "Snubber", "Back EMF"],
    ),
    (
        Command::Conducted,
        &[],
        &["EMI filter", "Noise on the supply cable", "Noise on the cable", "Conducted noise", "LISN", "CISPR 25", "CISPR 32", "EN 55032", "FCC part 15", "EMC", "Input filter", "Pi filter", "LC filter", "Common mode choke", "Interference", "Middlebrook"],
    ),
    (
        Command::Misuse,
        &[],
        &["Used the wrong way", "Reverse polarity", "Reverse battery", "Overvoltage", "Input protection", "Polarity protection", "Short circuit", "Ideal diode", "Crowbar", "PTC fuse", "Wrong power supply", "Foolproof", "Abuse test", "Hot plug"],
    ),
    (
        Command::Broken,
        &[],
        &["FMEA", "Failure modes", "Failure analysis", "Single fault", "Fault injection", "Test coverage", "Safety review"],
    ),
    (
        Command::FirstOn,
        &[],
        &["Bring-up", "Bringup", "Test the board", "Debug the board", "Fault finding", "Troubleshoot", "Multimeter", "Test points", "Board is dead", "Repair a board"],
    ),
    (
        Command::Live,
        &[],
        &[
            "Run", "Oscilloscope", "Scope", "Probe", "Simulation", "Press a button", "Light an LED", "Debugger", "Breakpoint", "Step through the program", "gdb", "VS Code",
            "Trigger",
        ],
    ),
    (Command::Live, &[KiCad, OrCad], &["Transient"]),
    (Command::Live, &[Altium], &["Mixed Simulation"]),
    (
        Command::Signals,
        &[],
        &[
            "EMC",
            "EMI",
            "FCC",
            "CE",
            "CISPR",
            "Eye diagram",
            "Ringing",
            "Overshoot",
            "Termination",
            "Signal integrity",
        ],
    ),
    (Command::Signals, &[Altium], &["Signal Integrity"]),
    (
        Command::Returns,
        &[],
        &["Return path", "Return current", "Ground loop", "Loop area", "Current", "Way back"],
    ),
    (Command::Returns, &[Altium], &["Return Path"]),
    (
        Command::Pairs,
        &[],
        &["Skew", "Intra-pair skew", "Phase tuning", "Phase match", "Differential pair", "Fiber weave", "Glass weave", "Laminate", "Material"],
    ),
    (
        Command::Analyzer,
        &[],
        &[
            "VNA",
            "Smith chart",
            "S-parameters",
            "S11",
            "S21",
            "Antenna",
            "Matching",
            "RF",
            "Impedance",
        ],
    ),
    (
        Command::Wanted,
        &[],
        &[
            "Autorouter settings",
            "Routing strategy",
            "Net order",
            "Layer directions",
            "Route some nets",
            "Via cost",
        ],
    ),
    (Command::Rules, &[KiCad], &["Board setup", "Constraints", "Net classes"]),
    (Command::Rules, &[Altium], &["Design rules", "PCB rules and constraints"]),
    (
        Command::Rules,
        &[],
        &[
            "Width of tracks",
            "Clearance",
            "Net class",
            "Via size",
            "Differential pair width",
            "Edge clearance",
            "JLCPCB",
            "PCBWay",
        ],
    ),
    (Command::Around, &[], &["Decoupling", "Pull-up", "Connect chips", "Missing parts"]),
    (Command::Model3d, &[], &["STEP", "Free 3D body", "3D Body", "Insert", "Mechanical part", "Screw", "Standoff", "Display"]),
    (Command::Logo, &[], &["Bitmap to component", "Image Converter", "Import graphics", "SVG", "PNG", "Picture", "Photo", "Silkscreen art", "svg2shenzhen", "Gerbolyze", "PCB art", "Copper art", "Artwork"]),
    (Command::BoxedLabel, &[], &["KiBuzzard", "Buzzard", "Knockout text", "Inverted text", "Text in a box", "Badge", "Name plate", "Silkscreen label"]),
    (Command::Barcode, &[KiCad], &["Add Barcode"]),
    (Command::Barcode, &[], &["Data Matrix", "Code 128", "Code 39", "Serial number", "Link", "QR"]),
    (Command::NumberPages, &[], &["Edit Sheet Page Number", "Number Schematic Sheets", "Annotate sheets", "Renumber pages", "Rearrange sheets"]),
    (Command::LabelPins, &[], &["Name all pins", "Label all pins", "Pin labels", "Net names of pins", "Wire stubs"]),
    (Command::DefinePair, &[Altium], &["Differential Pair Directive", "Place Differential Pair"]),
    (Command::DefinePair, &[], &["Make a differential pair", "USB pair", "Name a pair", "Positive and negative line", "LVDS"]),
    (Command::NetTie, &[], &["Star ground", "Star point", "Net short", "Join grounds", "Short two nets", "Kelvin"]),
    (Command::Feed, &[], &["Power connector", "Power input", "Supply"]),
    (
        Command::Blocks,
        &[],
        &["Design block", "Hierarchical sheet", "USB-C", "Snippet"],
    ),
    (
        Command::Supplies,
        &[],
        &["DC-DC converter", "Voltage regulator", "Buck", "Boost", "LDO", "Step down", "Step up", "Power Designer", "Inductor calculator", "Make 5 V", "Make 3.3 V"],
    ),
    (
        Command::Loops,
        &[],
        &["Bode plot", "Phase margin", "Gain margin", "Control loop", "Compensation", "Load transient", "Stability", "Oscillation", "Ringing supply", "Regulator swings", "COMP pin"],
    ),
    (
        Command::Coils,
        &[],
        &["PCB coil", "Planar inductor", "Spiral inductor", "Printed inductor", "Planar transformer", "NFC antenna", "RFID antenna", "Wireless charging", "Qi", "Inductive sensor", "Metal detector", "Coil calculator", "Winding", "Make a coil"],
    ),
    (Command::Variants, &[KiCad], &["Design variants", "Do not populate", "DNP"]),
    (Command::Variants, &[Altium], &["Project variants", "Not fitted"]),
    (Command::Variants, &[], &["Assembly", "Version", "Bill of materials", "Not mounted"]),
    (Command::Signal, &[], &["Trace", "Path", "Where does it go", "Net"]),
    (Command::Tidy, &[], &["Clean up", "Neat", "Arrange", "Beautify"]),
    (Command::Arrange, &[], &["Autoplace", "Auto placement"]),
    (Command::Arrange, &[Altium], &["Arrange Within Room"]),
    (Command::Route, &[], &["Autorouter", "Auto route"]),
    (Command::Route, &[Altium], &["Situs"]),
    (Command::Route, &[OrCad], &["Automatic Router"]),
    (Command::Fill, &[], &["Pour copper", "Refill"]),
    (Command::Fill, &[KiCad], &["Fill All Zones"]),
    (Command::Fill, &[Altium], &["Repour All"]),
    (Command::Fill, &[EasyEda], &["Rebuild Copper Area"]),
    (Command::Fill, &[OrCad], &["Update Shapes"]),
    (Command::Fill, &[Pads], &["Flood All"]),
    (Command::FillSome, &[], &["Refill one zone", "Pour one area"]),
    (Command::FillSome, &[Altium], &["Repour Selected"]),
    (Command::Teardrops, &[], &["Tear drops", "Necks"]),
    (Command::Teardrops, &[KiCad], &["Edit Teardrops"]),
    (Command::Dsn, &[], &["Specctra", "DSN", "Other autorouter", "External router", "Export for a router", "TopoR", "Electra", "SPECCTRA"]),
    (Command::Ses, &[], &["Specctra", "SES", "Session", "Import routes", "Tracks of another router"]),
    (Command::Ses, &[KiCad], &["Import Specctra SES"]),
    (Command::Footprint, &[], &["Package", "Housing"]),
    (Command::Usual, &[], &["Assign footprints"]),
    (Command::Footprint, &[Altium], &["Footprint Manager"]),
    (Command::Footprint, &[Eagle], &["Change Package"]),
    (Command::Footprint, &[Pads], &["Decal"]),
    (Command::Edit, &[], &["Properties", "Reference", "Designator"]),
    (Command::Fit, &[KiCad], &["Zoom to Fit"]),
    (Command::Fit, &[Altium], &["Fit Board", "Fit Document"]),
    (Command::Fit, &[Eagle], &["Window Fit"]),
    (Command::Fit, &[OrCad], &["Zoom Fit"]),
    (Command::Fit, &[Pads], &["Zoom Board", "Extents"]),
    (Command::Flip, &[KiCad], &["Flip Board View"]),
    (Command::Flip, &[Altium, EasyEda], &["Flip Board"]),
    (Command::Flip, &[OrCad], &["Flip Design"]),
    (Command::SelectNet, &[KiCad, EasyEda], &["Highlight Net"]),
    (Command::SelectNet, &[Eagle], &["Show"]),
    (Command::OpenSheet, &[KiCad], &["Enter Sheet"]),
    (Command::OpenSheet, &[OrCad], &["Descend Hierarchy"]),
    (Command::OpenSheet, &[Pads], &["Push Hierarchy"]),
    (Command::SheetAbove, &[KiCad], &["Leave Sheet"]),
    (Command::SheetAbove, &[OrCad], &["Ascend Hierarchy"]),
    (Command::SheetAbove, &[Pads], &["Pop Hierarchy"]),
    (Command::Units, &[], &["Millimetres", "Inches", "Mils"]),
    (Command::Units, &[Altium], &["Toggle Units"]),
    (Command::Switch, &[KiCad], &["PCB Editor", "Schematic Editor"]),
    (Command::Switch, &[Eagle], &["Switch to board"]),
    (Command::Whole, &[], &["One click board", "Place and route", "Autoplace and autoroute"]),
    (
        Command::Compare,
        &[],
        &["Smallest board", "Cheapest board", "Shrink the board", "Side by side"],
    ),
    (Command::Update, &[], &["Convert schematic to PCB", "Send to board"]),
    (Command::Update, &[KiCad], &["Update PCB from Schematic"]),
    (Command::Update, &[Altium], &["Update PCB Document", "Import Changes", "ECO"]),
    (Command::Update, &[EasyEda], &["Import Changes"]),
    (Command::Update, &[OrCad], &["Netrev", "Create Netlist"]),
    (Command::Update, &[Pads], &["Send Netlist", "ECO"]),
    (Command::Loose, &[KiCad], &["Ratsnest"]),
    (Command::Loose, &[Altium], &["Show Connections"]),
    (Command::Loose, &[Eagle], &["Ratsnest", "Airwires"]),
    (Command::Loose, &[EasyEda], &["Ratline"]),
    (Command::Loose, &[OrCad], &["Show Rats"]),
    (Command::Loose, &[Pads], &["Unroutes"]),
    (Command::Guide, &[], &["Help", "What now?"]),
    (Command::ForCase, &[], &["STEP", "Export 3D", "CAD model", "SolidWorks", "Fusion", "Enclosure", "Mechanical"]),
    (Command::Remarks, &[], &["Comments", "Annotations", "Notes for others", "Pin a comment", "Redlining"]),
    (Command::Review, &[], &["Design review", "Checklist", "Sign off", "Release"]),
    (Command::Turning, &[], &["3D PDF", "PDF3D", "U3D", "Export 3D", "Show it to a customer"]),
    (Command::Gltf, &[KiCad], &["pcb2blender", "Export GLB", "GLB", "glTF"]),
    (Command::Gltf, &[], &["Blender", "Export glTF", "3D for a web page", "VRML", "Three.js"]),
    (Command::BoardView, &[KiCad], &["kicad-boardview"]),
    (Command::BoardView, &[], &["Boardview", "OpenBoardView", "BRD file", "Repair", "Find a pin", "Service file"]),
    (Command::Etch, &[], &["Etching", "Toner transfer", "Photoresist", "Film", "Transparency", "Print the copper", "Mirrored", "Make it at home", "Drill marks", "UV", "Press and peel"]),
    (Command::Mill, &[Eagle], &["pcb-gcode"]),
    (Command::Mill, &[], &["G-code", "Isolation milling", "Isolation routing", "CNC", "Engrave", "FlatCAM", "kicad2gcode", "Voronoi", "GRBL", "Make it yourself"]),
    (Command::Photo, &[KiCad], &["PcbDraw", "Raytracing", "Export Current View as PNG", "render3d"]),
    (Command::Photo, &[], &["Picture of the board", "Photo of the board", "Image of the board", "PNG", "Export image", "Product picture", "Board image for a shop", "Screenshot"]),
    (Command::Pinout, &[], &["Pin diagram", "Pin map", "Pin labels", "Which pin is which", "Picture with pin names", "Label the connectors", "Pins of a plug"]),
    (Command::Stencil, &[], &["Paste stencil", "Paste mask", "Solder stencil", "3D printed stencil", "STL", "Stencil frame", "Stencil alignment"]),
    (Command::Share, &[KiCad], &["KiCanvas", "Web viewer"]),
    (Command::Share, &[Altium], &["Altium 365 Viewer", "Share"]),
    (Command::Share, &[], &["Web page", "HTML viewer", "Show the design to somebody", "View in browser", "Share my design", "Send the design to somebody", "Publish"]),
    (Command::Print, &[], &["PDF", "SVG", "Save as picture", "Plot the schematic", "Paper"]),
    (Command::Print, &[Altium], &["Smart PDF"]),
    (Command::Make, &[], &["Gerber files", "Drill files", "Fabrication", "Order the board"]),
    (Command::Many, &[], &["Panel", "Panelize", "V-cut", "V-score", "Mouse bites", "Tabs", "Array", "Fiducials"]),
    (Command::Balance, &[], &["Copper balancing", "Copper thieving", "Thieving", "Copper balance", "Copper density", "Balance copper", "Warped board"]),
    (Command::Backdrill, &[], &["Back drilling", "Backdrill", "Backdrilling", "Via stubs", "Controlled depth drilling", "Counterbore"]),
    (Command::Cost, &[], &["Cost", "Price", "Cheaper", "Save money", "Cost reduction", "Design for manufacturing", "DFM", "Fewer parts", "BOM consolidation", "Too expensive", "What makes this board dear"]),
    (Command::Probes, &[], &["Test probes", "Test pads", "In-circuit test", "ICT", "Flying probe", "Bed of nails", "Test coverage", "Testpoints"]),
    (Command::Probes, &[Altium], &["Testpoint Manager", "Assign Testpoints"]),
    (Command::Probes, &[OrCad], &["Testprep"]),
    (Command::Probes, &[Pads], &["DFT Audit"]),
    (Command::SwapGates, &[], &["Gate swap", "Swap gates", "Swap units", "Pin swap", "Swap pins", "Pair swap", "Resistor array"]),
    (Command::SwapGates, &[KiCad], &["Swap Pad Nets", "Swap Gate Nets"]),
    (Command::SwapGates, &[Altium], &["Interactive Pin/Net Swapping", "FPGA pin swapping", "Automatic Net/Pin Optimizer"]),
    (Command::SwapGates, &[OrCad], &["Autoswap", "Swap Functions"]),
    (Command::Pins, &[], &["Pin planner", "Pinout", "GPIO", "Pin mapping"]),
    (Command::Many, &[Altium], &["Embedded Board Array"]),
    (Command::Drawings, &[], &["Fabrication drawing", "Assembly drawing", "Drill drawing", "Dimension drawing", "Fab notes", "Title block"]),
    (Command::Drawings, &[Altium], &["Draftsman", "Board Assembly View"]),
    (Command::Drawings, &[OrCad], &["Drill Chart", "Cross Section Chart"]),
    (Command::Product, &[], &["Multi-board", "System", "Harness", "Cable", "Wiring", "Interconnect", "Backplane", "Board to board", "Several boards in one case", "Enclosure", "Stacked boards", "Assembly"]),
    (Command::Product, &[Altium], &["Multi-board Schematic", "Multi-board Assembly", "Harness Design"]),
    (Command::Product, &[Pads], &["System Designer"]),
    (Command::Make, &[KiCad], &["Plot"]),
    (Command::Make, &[Altium], &["Fabrication Outputs", "Output Job"]),
    (Command::Make, &[Eagle], &["CAM Processor"]),
    (Command::Make, &[OrCad], &["Artwork", "NC Drill"]),
    (Command::Make, &[Pads], &["CAM"]),
    (Command::Space, &[], &["3D view", "Preview"]),
    (Command::Space, &[KiCad], &["3D Viewer"]),
    (Command::Space, &[Altium], &["3D Layout Mode"]),
    (Command::Preferences, &[], &["Options", "Settings"]),
    (Command::About, &[], &["Version", "License", "Credits"]),
    (Command::Problem, &[], &["Bug", "Mistake", "Crash", "Feedback", "Idea", "Wish", "Question", "Support", "Contact", "Tell us", "GitHub", "Issue"]),
    (Command::Newer, &[], &["Update the app", "Upgrade", "What is new", "Go back to the version before", "Release notes"]),
    (Command::Aide, &[], &["Artificial intelligence", "Claude", "ChatGPT", "Assistant", "Language model", "MCP", "Watch live"]),
    (Command::Differs, &[], &["Diff", "Compare two versions", "Compare with a file", "Changes since", "Revisions", "Git", "Compare behaviour", "What the board does differently", "Compare simulation", "Compare Gerber files", "Compare with Gerbers"]),
    (Command::Differs, &[Altium], &["Show differences", "Show physical differences", "Project history"]),
    (Command::Earlier, &[], &["Backups", "History", "Restore", "Revert", "Undo a save"]),
    (Command::Earlier, &[KiCad], &["Local History"]),
    (Command::Earlier, &[Altium], &["Storage Manager"]),
    (Command::Buy, &[], &["Bill of materials", "BOM", "Order parts", "Cost", "Prices", "Stock", "Part list", "Digikey", "Mouser", "LCSC", "Farnell", "Replacement", "Alternative part", "Substitute", "Second source"]),
    (Command::Buy, &[KiCad], &["Generate Bill of Materials"]),
    (Command::Buy, &[Altium], &["ActiveBOM"]),
    (Command::Packs, &[], &["My parts", "Share my parts", "Work offline", "Component library"]),
    (Command::Team, &[], &["Share parts with a team", "Shared library", "Database library", "Company library", "Library on a server", "Git library", "Who changed a part", "Approve a part", "Release a part", "Part revisions"]),
    (Command::Team, &[Altium], &["Altium 365", "Vault", "Workspace library", "Component lifecycle"]),
    (Command::NewerParts, &[], &["Newer parts of your team", "Update parts from library", "Outdated parts", "New revision of a part"]),
    (Command::NewerParts, &[KiCad], &["Update Footprints from Library", "Update Symbols from Library"]),
    (Command::NewerParts, &[Altium], &["Update From PCB Libraries", "Update From Libraries", "Item Manager"]),
    (Command::DrawSymbol, &[], &["Symbol editor", "Edit symbol", "Edit pins", "New symbol", "Schematic library editor"]),
    (Command::DrawFootprint, &[], &["Footprint editor", "Edit footprint", "Edit pads", "New footprint", "Land pattern", "PCB library editor"]),
    (Command::DrawFootprint, &[Pads], &["Decal editor", "PCB Decal"]),
    (Command::Give, &[], &["Contribute a part", "Publish a part", "Upload a component", "Share a part with the community"]),
    (Command::Packs, &[KiCad], &["Plugin and Content Manager", "Manage Symbol Libraries"]),
    (Command::Colors, &[], &["Theme", "Dark mode", "Light mode", "Appearance"]),
    (Command::Panels, &[Altium], &["View Configuration"]),
    // Everyday words, and what the tool was called here before.
    (Command::Part, &[], &["Resistor", "Capacitor", "Add a part", "Insert", "Mounting hole", "Hole for a screw", "Place a part"]),
    (Command::Around, &[], &["Resistors and capacitors", "Draw what a chip needs", "Draw what a chip needs, or join two"]),
    (Command::Power, &[], &["Place a power symbol"]),
    (Command::Feed, &[], &["Draw a connector for the power"]),
    (Command::Text, &[], &["Title", "Comment", "Write a text on the page", "Write a text"]),
    (Command::Arrange, &[], &["Arrange the parts", "Sort the parts", "Where do the parts go", "Place all parts", "Place all parts, or the selected ones"]),
    (Command::Whole, &[], &["Place and route in one go"]),
    (Command::Update, &[], &["Bring over what changed in the schematic", "Update the board from the schematic"]),
    (Command::Outline, &[], &["Size", "Shape", "Dimensions", "Shape and size of the board", "Draw the board's outline"]),
    (Command::Compare, &[], &["Smaller", "Cheaper", "Cooler", "Smaller, cheaper or cooler boards", "Compare with smaller, cheaper and cooler boards"]),
    (Command::Flex, &[], &["Flexible parts and bends", "Flexible parts, bends and stiffeners"]),
    (Command::Line, &[], &["Graphic line", "Draw a line"]),
    (Command::Arc, &[], &["Curve", "Bow", "Draw an arc"]),
    (Command::Rectangle, &[], &["Square", "Box", "Draw a rectangle"]),
    (Command::Circle, &[], &["Round", "Ring", "Draw a circle"]),
    (Command::Polygon, &[], &["Filled shape", "Draw a filled shape"]),
    (Command::BoardText, &[], &["Write a text on the board", "Write a text"]),
    (Command::Measure, &[], &["Size", "Ruler", "Write sizes on the board", "Write a size, with arrows"]),
    (Command::Note, &[], &["Write a note with an arrow"]),
    (Command::KeepOut, &[], &["Forbidden area", "Keep an area free", "Keep an area free of tracks and copper"]),
    (Command::Pointer, &[], &["Arrow", "Selection tool", "Pick"]),
    (Command::Undo, &[], &["Take back", "Back", "Step back"]),
    (Command::Redo, &[], &["Again", "Repeat the step"]),
    (Command::Move, &[], &["Place somewhere else"]),
    (Command::Turn, &[], &["Turn", "Spin"]),
    (Command::TurnBack, &[], &["Counterclockwise", "Rotate the other way"]),
    (Command::Swap, &[], &["Back side", "Bottom side", "Other side", "Move to the other side", "Mirror left to right"]),
    (Command::Delete, &[], &["Remove", "Erase"]),
    (Command::Edit, &[], &["Rename", "Change text", "Change the name or text"]),
    (Command::Value, &[], &["Ohms", "Farads", "Change the value"]),
    (Command::Width, &[], &["Wider", "Thicker", "Thinner", "Trace width", "Change width", "Line width", "Change the width"]),
    (Command::Footprint, &[], &["Size of a part", "Choose a footprint"]),
    (Command::Copy, &[], &["Clipboard"]),
    (Command::Cut, &[], &["Take away"]),
    (Command::Paste, &[], &["Insert the copy", "Clipboard"]),
    (Command::Lock, &[], &["Fixed", "Protect", "Unlock"]),
    (Command::Keep, &[], &["Pin down", "Do not move", "Keep the selected part here", "Keep it here, or let it go"]),
    (Command::Follow, &[], &["Rubber band", "Stretch", "Take tracks along, or leave them"]),
    (Command::SelectAll, &[], &["Everything", "Select everything"]),
    (Command::SelectNet, &[], &["Highlight a net", "Select the whole net"]),
    (Command::Alike, &[], &["Select all that are alike"]),
    (Command::Table, &[], &["Table of all parts", "Table of all parts, to change many at once"]),
    (Command::Number, &[], &["Numbers", "R?", "Number the parts"]),
    (Command::Tidy, &[], &["Order", "Tidy up the page"]),
    (Command::Fields, &[], &["Put the name beside the part", "Put the name and value beside the part"]),
    (Command::Usual, &[], &["Missing footprints", "Choose the usual footprints", "Choose the usual footprints for all parts"]),
    (Command::Pins, &[], &["Better pins for the processor", "Choose better pins for the processor"]),
    (Command::SwapGates, &[], &["Swap gates and pins that do the same"]),
    (Command::Names, &[], &["Choose the names printed on the board", "Names printed on the board"]),
    (Command::LineLeft, &[], &["Line up on the left"]),
    (Command::LineMiddle, &[], &["Line up in a column"]),
    (Command::LineRight, &[], &["Line up on the right"]),
    (Command::LineTop, &[], &["Line up at the top"]),
    (Command::LineCentre, &[], &["Line up in a row"]),
    (Command::LineBottom, &[], &["Line up at the bottom"]),
    (Command::SpreadAcross, &[], &["Same gaps from left to right"]),
    (Command::SpreadDown, &[], &["Same gaps from top to bottom"]),
    (Command::Duplicate, &[], &["Copy", "Double", "Clone"]),
    (Command::Pattern, &[], &["Spread LEDs evenly", "Put equal parts in a ring", "Put equal parts in a grid", "Space LEDs evenly along the edge"]),
    (Command::Repeat, &[], &["Same layout again", "Lay equal circuits out like this one"]),
    (Command::Blocks, &[], &["Reuse a circuit", "Template", "Make or place a block"]),
    (Command::Variants, &[], &["Choose or make a variant"]),
    (Command::MakePart, &[], &["PDF", "Data sheet", "Make a part from its datasheet"]),
    (Command::DrawSymbol, &[], &["Draw or change a symbol"]),
    (Command::DrawFootprint, &[], &["Draw or change a footprint"]),
    (Command::AddParts, &[], &["Download", "SnapEDA", "Ultra Librarian", "Add downloaded parts"]),
    (Command::Packs, &[], &["Your parts and packs"]),
    (Command::Give, &[], &["Give a part to everyone"]),
    (Command::Wire, &[], &["Cable", "Join", "Connect the parts", "Connect two pins", "Line", "Draw a wire"]),
    (Command::Label, &[], &["Name of a net", "Signal name", "Name a net", "Name a net with a label"]),
    (Command::Bus, &[], &["Bundle", "Draw a bus"]),
    (Command::Unused, &[], &["Not connected", "NC", "Cross", "Mark a pin as unused"]),
    (Command::Route, &[], &["Route", "Lay the tracks", "Connect everything", "Automatic tracks", "Route all connections"]),
    (Command::Wanted, &[], &["What I want of the tracks", "Say what I want of the tracks", "Equal tracks for equal circuits", "Same routing for all channels"]),
    (Command::Rules, &[], &["Minimum width", "Net classes", "Rules of this board"]),
    (Command::Track, &[], &["Track", "Draw a track", "Copper line", "Connect", "Lay a track by hand", "Lay a track"]),
    (Command::Pair, &[], &["USB", "Differential", "D+ and D-", "Lay a pair by hand", "Lay a differential pair"]),
    (Command::Zone, &[], &["Pour", "Ground", "Fill", "Fill an area with copper"]),
    (Command::Stroke, &[], &["Draw a line for many tracks", "Lay tracks along a line"]),
    (Command::Fanout, &[], &["Lead all pads of a chip out"]),
    (Command::Lengths, &[], &["Match the lengths of tracks"]),
    (Command::Rows, &[], &["Rows of vias", "Rows of vias, as a wall or all over an area"]),
    (Command::Fill, &[], &["Fill all copper areas again"]),
    (Command::FillSome, &[], &["Fill only the selected areas", "Fill only the selected copper areas"]),
    (Command::Teardrops, &[], &["Drops"]),
    (Command::RoundOff, &[], &["Make the corners of tracks round"]),
    (Command::SquareOff, &[], &["Sharp corners", "Make round corners sharp again", "Make round corners of tracks sharp again"]),
    (Command::Check, &[], &["DRC", "Mistakes", "What is wrong", "Wrong", "Is it ready", "Faults", "Test", "Is it right", "Look for mistakes"]),
    (Command::Repair, &[], &["Auto-fix", "Mend", "Put right", "Repair mistakes"]),
    (Command::What, &[], &["Explain", "Why", "Information", "Properties", "What is this, and why?", "What is this?"]),
    (Command::Returns, &[], &["Where the current flows", "Show where the current of a signal flows"]),
    (Command::Pairs, &[], &["Pairs, side by side", "Show where one line of a pair falls behind, and mend it there"]),
    (Command::Signals, &[], &["Signals and radio noise", "Disturbs the radio", "CE mark", "Is it allowed to sell", "Check fast signals and radio noise", "IBIS models of chips", "Eye diagram"]),
    (Command::Encase, &[], &["Check it in its case", "Does it fit in the case", "Box"]),
    (Command::Product, &[], &["Cables", "Stack of boards", "Several boards in one product"]),
    (Command::Remarks, &[], &["Remarks", "Leave a note", "Sticky note", "Write to a colleague", "Chat"]),
    (Command::Review, &[], &["Review", "Ready to order", "Ask somebody to look"]),
    (Command::Differs, &[], &["What has changed", "What changed"]),
    (Command::Live, &[], &["Switch on", "Turn it on", "Does it work", "Power on", "Play", "Press the buttons", "Try it", "Test the board", "Switch the board on and try it out"]),
    (Command::Plots, &[], &["Curves", "Measure voltage", "The circuit, in plots", "See what the circuit does, in plots"]),
    (Command::Simulate, &[], &["Warm", "Hot", "Watts", "Voltage", "Loss", "Cooling", "Power and heat", "Power the board up, and see how warm it gets"]),
    (Command::Cycle, &[], &["Switched on and off", "Unplug it", "Plug it in again", "Doesn't start", "Hangs after a power cut"]),
    (Command::Shocks, &[], &["Sparks and kicks", "Static electricity", "Touch it with a finger", "Shock", "Burned chip"]),
    (Command::Broken, &[], &["Break each part once", "What if a part breaks", "Is it safe", "What if it fails"]),
    (Command::Ages, &[], &["What ages, and when", "How long does it last", "Years", "Old", "Warranty"]),
    (Command::Battery, &[], &["What empties the battery", "Empty battery"]),
    (Command::Cracks, &[], &["Joints that crack"]),
    (Command::Exact, &[], &["How exactly it measures"]),
    (Command::Analyzer, &[], &["Measure antennas and lines, as a network analyzer does", "Range of the radio", "Wi-Fi", "WLAN", "Bluetooth", "NFC"]),
    (Command::Space, &[], &["Picture", "Look at the board", "See the board in 3D", "Show the board in 3D, or flat again"]),
    (Command::Fit, &[], &["See everything", "Whole board", "Overview", "Show the whole board"]),
    (Command::ZoomToSelection, &[], &["Closer to it"]),
    (Command::Closer, &[], &["Magnify", "Bigger"]),
    (Command::Further, &[], &["Smaller view"]),
    (Command::MirrorDown, &[], &["Mirror top to bottom", "Upside down"]),
    (Command::Flip, &[], &["Look at the back", "See it from behind", "Rear", "Turn the board over", "Flip the board over"]),
    (Command::Switch, &[], &["Board", "Schematic", "Go to the schematic"]),
    (Command::Signal, &[], &["Follow a signal", "Follow a signal through all sheets"]),
    (Command::NextLoose, &[], &["What is missing", "Unconnected", "Incomplete connection", "Go to the next open connection"]),
    (Command::Loose, &[], &["Missing connections", "Thin lines", "Hide or show open connections"]),
    (Command::Front, &[], &["Top layers", "Top"]),
    (Command::Back, &[], &["Bottom layers", "Bottom"]),
    (Command::Copper, &[], &["Only copper", "Show all copper"]),
    (Command::Default, &[], &["Reset the layers", "All layers", "Show the default layers"]),
    (Command::OnFront, &[], &["Top layer", "Work on the front"]),
    (Command::OnBack, &[], &["Bottom layer", "Work on the back"]),
    (Command::OpenSheet, &[], &["Into the sheet", "Open the selected sheet"]),
    (Command::SheetAbove, &[], &["Out of the sheet", "Parent sheet", "Go to the sheet above"]),
    (Command::NextSheet, &[], &["Next page", "Go to the next sheet"]),
    (Command::PreviousSheet, &[], &["Page before", "Go to the previous sheet"]),
    (Command::Panels, &[], &["Full screen", "Hide the sidebar"]),
    (Command::Make, &[], &["Order", "Order this board", "Send it to a factory", "Upload", "Zip", "Manufacture", "Produce", "Factory", "JLCPCB", "Make the files for the board house"]),
    (Command::Soldering, &[], &["Solder by hand", "Hand soldering", "Soldering", "Assemble", "Assembly", "Put parts on", "Where does this part go", "Placement guide", "iBOM", "HTML BOM", "Web page", "Tick off"]),
    (Command::Soldering, &[KiCad], &["InteractiveHtmlBom", "Interactive HTML BOM"]),
    (Command::Buy, &[], &["Price", "Shop", "Buy", "Parts to buy"]),
    (Command::Drawings, &[], &["Technical drawing", "Drawings for the board house and assembly", "Drawings for the board house, assembly and the case"]),
    (Command::Many, &[], &["Several boards on one sheet", "Several boards on one sheet (panel)"]),
    (Command::Balance, &[], &["Copper spread evenly"]),
    (Command::Backdrill, &[], &["Holes drilled back", "Holes drilled back for fast signals"]),
    (Command::Probes, &[], &["Places for test probes"]),
    (Command::Probes, &[], &["Test frame", "Test jig", "Test fixture", "Pogo pins", "Test my boards", "3D print a tester"]),
    (Command::ForCase, &[], &["3D file", "Export", "STP", "Save it as a STEP file", "Save as a STEP file for the case"]),
    (Command::Turning, &[], &["Save it as a 3D PDF", "Save as a 3D PDF that everybody can turn"]),
    (Command::FirstOn, &[], &["Measure", "Where do I measure", "Broken board", "First switch-on", "My board does not work", "It does not work", "Nothing happens", "Lamp does not light up", "Dead", "It came by mail"]),
    (Command::Program, &[], &["Firmware", "Program the board", "Program for the processor", "First program", "Write code", "Code", "Arduino", "Sketch", "MicroPython", "Python", "Rust", "Zephyr", "Device tree", "Overlay", "Pin header", "pins.h", "Blink", "Embedded software", "Board support package", "CubeMX", "Driver", "Software for my board", "How do I program it"]),
    (Command::New, &[], &["Create", "Empty design", "Begin", "New project"]),
    (Command::Listed, &[], &["Wizard", "Template", "Reference design", "Generator", "Example board", "ESP32 board", "Make a board for me", "Finished board"]),
    (Command::Open, &[], &["Load", "File", "Open", "Gerber viewer", "View Gerbers", "Open Gerber files", "ODB++"]),
    (Command::Save, &[], &["Store", "Keep my work"]),
    (Command::Start, &[], &["Home", "Recent files", "Courses", "Examples", "Go to the start screen"]),
    (Command::Window, &[], &["Second window", "Open another window"]),
    (Command::Earlier, &[], &["Go back to an earlier version", "Yesterday", "Older version", "Lost my work", "Recover"]),
    (Command::Reload, &[], &["Refresh", "Load again", "Read the file again"]),
    (Command::Bring, &[], &["Convert", "Import", "Altium", "Eagle", "Libraries", "Bring over a folder from another program"]),
    (Command::Search, &[], &["Find", "Command palette"]),
    (Command::Guide, &[], &["Tutorial", "Steps", "Show the next step, or hide it"]),
    (Command::Script, &[], &["Automate", "Macro", "Rhai", "Programming", "Write and run a script"]),
    (Command::Look, &[], &["Protect the file", "View only", "Only look, or allow changes"]),
    (Command::Units, &[], &["mm", "Change units"]),
    (Command::Colors, &[], &["Colours of the window and the design"]),
    (Command::Keys, &[], &["Hotkeys", "Hotkey list", "Mouse buttons", "Key bindings", "Shortcut editor", "Keys of your own", "Key for a script"]),
    (Command::Keys, &[KiCad], &["List Hotkeys"]),
    (Command::Keys, &[Altium], &["Customize"]),
    (Command::Newer, &[], &["Update", "Look for a new version"]),
];

/// Another word for a command, and the tools that use it.
pub struct Word {
    pub command: Command,
    pub word: &'static str,
    from: &'static [Origin],
}

impl Word {
    pub fn all() -> impl Iterator<Item = Word> {
        Word::of(WORDS).chain(Word::plugins())
    }

    /// The names of what people added to other tools.
    pub fn plugins() -> impl Iterator<Item = Word> {
        Word::of(crate::plugins::PLUGINS)
    }

    fn of(words: Words) -> impl Iterator<Item = Word> {
        let each = |&(command, from, words): &'static (Command, &'static [Origin], _)| {
            let words: &'static [&'static str] = words;
            words.iter().map(move |&word| Word { command, word, from })
        };
        words.iter().flat_map(each)
    }

    /// Whether someone who comes from there says it.
    pub fn is_from(&self, origin: Origin) -> bool {
        self.from.contains(&origin)
    }

    /// Whether it belongs to no tool.
    pub fn is_common(&self) -> bool {
        self.from.is_empty()
    }

    /// The word, and where it is said. Names the tool that one knows, if it is one of several.
    pub fn told(&self, origin: Origin) -> String {
        let from = self.from.iter().find(|o| **o == origin).or(self.from.first());
        from.map_or(self.word.to_owned(), |o| format!("{} in {}", self.word, o.name()))
    }
}

impl Origin {
    pub const ALL: [Origin; 7] = [Here, KiCad, Altium, Eagle, EasyEda, OrCad, Pads];

    pub fn name(self) -> &'static str {
        match self {
            Here => crate::NAME,
            KiCad => "KiCad",
            Altium => "Altium",
            Eagle => "EAGLE",
            EasyEda => "EasyEDA",
            OrCad => "OrCAD",
            Pads => "PADS",
        }
    }

    /// In the file of preferences.
    pub fn code(self) -> String {
        self.name().to_lowercase().replace(' ', "-")
    }

    fn keys(self) -> Keys {
        match self {
            Here => &[],
            KiCad => KICAD,
            Altium => ALTIUM,
            Eagle => EAGLE,
            EasyEda => EASYEDA,
            OrCad => ORCAD,
            Pads => PADS,
        }
    }
}

/// One press, with the keys held down during it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Stroke(Key, Mods);

impl Stroke {
    pub(crate) fn new(key: Key, mods: Mods) -> Stroke {
        // Shift only helps to type a sign.
        let is_sign = matches!(key, Key::Letter(c) if !c.is_alphanumeric());
        Stroke(key, Mods { shift: mods.shift && !is_sign, ..mods })
    }
}

/// Reads keys as they are written for people.
pub(crate) fn strokes(keys: &str) -> Vec<Stroke> {
    let (mut all, mut mods, mut page) = (Vec::new(), Mods::default(), false);
    let mut mouse = false;
    for word in keys.split(' ').filter(|w| !w.is_empty()) {
        let key = match word {
            "Mouse" => {
                mouse = true;
                continue;
            }
            n if std::mem::take(&mut mouse) => match n.parse() {
                Ok(n) => Key::Mouse(n),
                Err(_) => continue,
            },
            "Ctrl" => {
                mods.command = true;
                continue;
            }
            "Shift" => {
                mods.shift = true;
                continue;
            }
            "Alt" => {
                mods.alt = true;
                continue;
            }
            "Page" => {
                page = true;
                continue;
            }
            "Up" if page => Key::PageUp,
            "Down" if page => Key::PageDown,
            "Up" => Key::Up,
            "Down" => Key::Down,
            "Esc" => Key::Escape,
            "Enter" => Key::Enter,
            "Tab" => Key::Tab,
            "Space" => Key::Space,
            "Backspace" => Key::Backspace,
            "Del" => Key::Delete,
            "Home" => Key::Home,
            "End" => Key::End,
            "Left" => Key::Left,
            "Right" => Key::Right,
            _ => match (word.strip_prefix('F').and_then(|n| n.parse().ok()), word.chars().next()) {
                (Some(n), _) => Key::F(n),
                (None, Some(c)) => Key::Letter(c.to_ascii_lowercase()),
                (None, None) => continue,
            },
        };
        all.push(Stroke(key, mods));
        (mods, page) = (Mods::default(), false);
    }
    all
}

/// The other way round: how such keys are written for people.
pub(crate) fn written(all: &[Stroke]) -> String {
    let one = |Stroke(key, mods): &Stroke| {
        let name = match key {
            Key::Letter(c) => c.to_uppercase().to_string(),
            Key::Escape => "Esc".to_owned(),
            Key::Delete => "Del".to_owned(),
            Key::PageUp => "Page Up".to_owned(),
            Key::PageDown => "Page Down".to_owned(),
            Key::F(n) => format!("F{n}"),
            Key::Mouse(n) => format!("Mouse {n}"),
            key => format!("{key:?}"),
        };
        let held = [(mods.command, "Ctrl "), (mods.shift, "Shift "), (mods.alt, "Alt ")];
        held.into_iter().filter(|h| h.0).map(|h| h.1).collect::<String>() + &name
    };
    all.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// What a key means to someone who comes from another tool, or chose keys.
pub(crate) enum Heard {
    Run(Command),
    Script(PathBuf),
    /// It begins a row of keys, or ends one that means nothing.
    Taken,
    Nothing,
}

impl App {
    pub fn origin(&self) -> Origin {
        self.prefs.origin.unwrap_or(Here)
    }

    fn counts(&self, when: When, doc: Option<&Document>) -> bool {
        let on_page = doc.is_some_and(Document::is_schematic);
        let held = || self.moving.is_some() || self.drawing.is_some();
        match when {
            Always => true,
            OnPages => on_page,
            OnBoards => doc.is_some() && !on_page,
            Held => held(),
            Picked => held() || self.has_selection(),
        }
    }

    /// The keys of the chosen tool that count now.
    fn known(&self) -> impl Iterator<Item = (&'static str, Command)> {
        let doc = self.doc.as_ref();
        let counts =
            move |&&(when, _, c): &&(When, _, Command)| self.counts(when, doc) && c.fits(doc);
        self.origin().keys().iter().filter(counts).map(|&(_, keys, c)| (keys, c))
    }

    /// Looks a key up among those of the chosen tool.
    pub(crate) fn hear(&mut self, key: Key) -> Heard {
        let mut pressed = std::mem::take(&mut self.pressed);
        let goes_on = !pressed.is_empty();
        if goes_on && key == Key::Escape {
            return Heard::Taken;
        }
        pressed.push(Stroke::new(key, self.ui.input.mods));
        let mut begins = false;
        for own in self.own_keys() {
            let strokes = strokes(own.keys);
            if strokes == pressed {
                return match &own.does {
                    Press::Run(command) => Heard::Run(*command),
                    Press::Script(file) => Heard::Script(file.clone()),
                };
            }
            begins |= strokes.starts_with(&pressed);
        }
        // Keys that somebody chose come first, also where they only begin a row.
        let is_own = begins;
        for (keys, command) in self.known().filter(|_| !is_own) {
            let strokes = strokes(keys);
            if strokes == pressed {
                return Heard::Run(command);
            }
            begins |= strokes.starts_with(&pressed);
        }
        if begins {
            self.pressed = pressed;
        }
        if begins || goes_on { Heard::Taken } else { Heard::Nothing }
    }

    /// Those that somebody chose and that count for what is open.
    fn own_keys(&self) -> impl Iterator<Item = &OwnKey> {
        let doc = self.doc.as_ref();
        self.prefs.keys.iter().filter(move |o| match &o.does {
            Press::Run(c) => c.fits(doc),
            Press::Script(_) => doc.is_some(),
        })
    }

    /// Whether somebody chose something for this one alone.
    pub(crate) fn has_key(&self, key: Key) -> bool {
        self.own_keys().any(|o| strokes(o.keys).first().is_some_and(|s| s.0 == key))
    }

    /// The keys for a command, as they are written for people. Empty if there are none.
    pub fn keys_for(&self, command: Command) -> &'static str {
        if let Some(own) = self.own_keys().find(|o| o.does == Press::Run(command)) {
            return own.keys;
        }
        let usual = self.usual_keys(command);
        let new = strokes(usual);
        let taken = self.own_keys().any(|o| {
            let own = strokes(o.keys);
            own.starts_with(&new) || new.starts_with(&own)
        });
        if taken { "" } else { usual }
    }

    /// The usual ones, whatever is open.
    pub(crate) fn listed_keys(&self, command: Command) -> &'static str {
        let theirs = self.origin().keys();
        if let Some((_, keys, _)) = theirs.iter().find(|k| k.2 == command) {
            return keys;
        }
        let first = strokes(command.keys()).first().copied();
        let does = Press::Run(command);
        let taken = theirs.iter().any(|(_, keys, c)| does.meets(c.scope()) && strokes(keys).first().copied() == first);
        if taken { "" } else { command.keys() }
    }

    /// Those it has without any that somebody chose.
    pub(crate) fn usual_keys(&self, command: Command) -> &'static str {
        if let Some((keys, _)) = self.known().find(|(_, c)| *c == command) {
            return keys;
        }
        let own = command.keys();
        let first = strokes(own).first().copied();
        // Not if the other tool has something else there.
        let taken = self.known().any(|(keys, _)| strokes(keys).first().copied() == first);
        if taken { "" } else { own }
    }

    /// What can follow the keys pressed so far.
    pub(crate) fn show_pressed(&mut self, window: Area) {
        if self.pressed.is_empty() {
            return;
        }
        let begun = self.pressed.len();
        let mut rows: Vec<(String, String)> = Vec::new();
        let begins = |keys: &str| Some(strokes(keys)).filter(|s| s.starts_with(&self.pressed)).map(|s| written(&s[begun..]));
        for own in self.own_keys() {
            rows.extend(begins(own.keys).map(|rest| (rest, own.does.name())));
        }
        if rows.is_empty() {
            let doc = self.doc.as_ref();
            rows.extend(self.known().filter_map(|(keys, c)| Some((begins(keys)?, c.title(doc).to_owned()))));
        }
        let style = text(theme::BODY, theme::TEXT);
        let widest = rows.iter().map(|r| self.ui.width(&r.1, style)).fold(0.0, f32::max);
        let h = rows.len() as f32 * 26.0 + 16.0;
        let shown = self.ui.appear(id("pressed keys"));
        let room = self.rooms(window).design;
        let y = room.bottom() - self.scripts.height() - h - 10.0 + (1.0 - shown) * 6.0;
        let place = Area::new(room.x + 10.0, y, widest + 76.0, h);
        self.ui.panel(place);
        let mut rest = place.inset(14.0, 8.0);
        for (keys, title) in rows {
            let mut row = rest.cut_top(26.0);
            let key = text(theme::BODY, self.ui.light).semibold();
            self.ui.text(row.cut_left(48.0), Side::Left, &keys, key);
            self.ui.text(row, Side::Left, &title, style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_as_they_are_written() {
        let one = |key, command, shift, alt| Stroke(key, Mods { command, shift, alt });
        let z = one(Key::Letter('z'), true, true, false);
        assert_eq!(strokes("Ctrl Shift Z"), [z]);
        assert_eq!(strokes("Alt F2"), [one(Key::F(2), false, false, true)]);
        assert_eq!(strokes("Ctrl Page Down"), [one(Key::PageDown, true, false, false)]);
        assert_eq!(strokes("P V N").len(), 3);
        assert_eq!(strokes("F"), [one(Key::Letter('f'), false, false, false)]);
        assert_eq!(strokes("Ctrl ,"), [one(Key::Letter(','), true, false, false)]);
    }

    #[test]
    fn no_key_means_two_things() {
        let apart = |a: When, b: When| matches!((a, b), (OnPages, OnBoards) | (OnBoards, OnPages));
        for origin in Origin::ALL {
            let keys = origin.keys();
            for (i, a) in keys.iter().enumerate() {
                for b in keys[i + 1..].iter().filter(|b| !apart(a.0, b.0)) {
                    let (x, y) = (strokes(a.1), strokes(b.1));
                    // While something is held, its keys come first.
                    let first = matches!(a.0, Held | Picked) && !matches!(b.0, Held | Picked);
                    let clash = x.starts_with(&y) || y.starts_with(&x);
                    assert!(!clash || first, "{origin:?}: {} and {}", a.1, b.1);
                }
            }
        }
    }
}
