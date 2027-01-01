//! Chips that drive motors: which pins the motor goes to, and which ones have to be joined to something before it
//! turns.

use ecad_schematic::PinKind;

/// Whether a chip of this library drives motors.
pub fn is_driver(library: &str) -> bool {
    library == "Driver_Motor"
}

/// Whether a motor goes to a pin of a driver.
pub fn is_output(pin: &str, kind: PinKind) -> bool {
    const SHORT: [&str; 24] = [
        "AO1", "AO2", "BO1", "BO2", "OA1", "OA2", "OB1", "OB2", "1A", "1B", "2A", "2B", "A1", "A2", "B1", "B2", "1Y",
        "2Y", "3Y", "4Y", "FO", "BO", "A", "B",
    ];
    let name = pin.trim_start_matches("~{").trim_end_matches('}');
    let is_long = ["OUT", "AOUT", "BOUT", "O1A", "O1B", "O2A", "O2B"].iter().any(|s| name.starts_with(s));
    let gives = matches!(kind, PinKind::Output | PinKind::PowerOut | PinKind::TriState | PinKind::Passive);
    gives && (is_long || SHORT.contains(&name))
}

/// Pins that keep a driver asleep until something makes them high. Inside of the chip a resistor pulls them down,
/// or nothing holds them.
pub fn sleeps(chip: &str, pin: &str) -> bool {
    let chip = chip.to_uppercase();
    let of = |starts: &[&str], pins: &[&str]| starts.iter().any(|s| chip.starts_with(s)) && pins.contains(&pin);
    of(&["DRV8", "POLOLU_BREAKOUT_DRV8", "MAX22208"], &["~{SLEEP}", "~{SLP}", "~{RST}"])
        || of(&["TB6612", "STSPIN2"], &["STBY", "STBY/RESET"])
        || of(&["POLOLU_BREAKOUT_A4988"], &["~{RESET}"])
}

/// Pins of drivers where the current of the motor goes on to ground: at once, or through a small resistor that
/// limits it.
const RETURNS: [(&str, &[&str]); 11] = [
    ("DRV8833", &["AISEN", "BISEN"]),
    ("DRV8847", &["ISEN12", "ISEN34"]),
    ("DRV8848", &["AISEN", "BISEN"]),
    ("DRV8870", &["ISEN"]),
    ("DRV8872", &["ISEN"]),
    ("DRV8800", &["SENSE"]),
    ("DRV8801", &["SENSE"]),
    ("L293E", &["SENSE1", "SENSE2", "SENSE3", "SENSE4"]),
    ("L298", &["SENSE_A", "SENSE_B"]),
    ("A4954", &["LSS12", "LSS34"]),
    ("STSPIN2", &["SENSEA", "SENSEB", "SENSEU", "SENSEV", "SENSEW", "SENSEVW"]),
];

/// Whether that is so for a pin of a chip with this name.
pub fn returns(chip: &str, pin: &str) -> bool {
    let chip = chip.to_uppercase();
    RETURNS.iter().any(|(c, pins)| chip.starts_with(c) && pins.contains(&pin))
}
