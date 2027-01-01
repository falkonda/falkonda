//! What the board has besides its processor and its power: sensors, a display, buttons, lamps, outputs and sockets.

use ecad_say::Said;
use super::brain::{Given, Need};
use super::plate::{Bit, Legs, Plate, To, V33, bit, capacitor, net, resistor};
use super::power::PLUG;
use crate::Refusal;
use crate::ready::Ready;
use ecad_schematic::Shape;

fn into(name: &str) -> To {
    To::Port(name.to_owned(), Shape::Input)
}

fn out(name: &str) -> To {
    To::Port(name.to_owned(), Shape::Output)
}

fn data(name: &str) -> To {
    To::Port(name.to_owned(), Shape::Bidirectional)
}

const NEAR: &str = "takes the quick edges, so it is right beside the supply pin";
const QUICK: &str = "100nF 16V X7R";

fn done(p: Plate, title: &'static str, summary: &'static str, check: &[&'static str]) -> Result<Ready, Refusal> {
    let below = p.below();
    Ok(Ready::new(Said::same(title), Said::same(summary), check.iter().map(|c| Said::same(c)).collect(), p.d, below))
}

pub fn temperature(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "measures temperature and humidity (Sensirion SHT4x data sheet, version 7.3, pages 3, 9 and 21). I2C address 0x44";
    p.chip(&bit("Sensor_Humidity:SHT4x", "SHT40-AD1B", "Sensor_Humidity:Sensirion_DFN-4_1.5x1.5mm_P0.8mm_SHT4x_NoCentralPad", "Temperature sensor", why), &[
        ("1", data("SDA")), ("2", into("SCL")), ("3", V33), ("4", To::Ground),
    ])?;
    p.stores(&V33, &[(QUICK, NEAR)])?;
    done(p, "Temperature", "Temperature and humidity of the air", &[
        "Keep it away from what gets warm, such as the processor and the regulator, or it measures those.",
    ])
}

pub fn weather(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "measures air pressure, temperature and humidity (Bosch BME280 data sheet, revision 1.6, pages 38 and 39). I2C address 0x76";
    p.chip(&bit("Sensor:BME280", "BME280", "Package_LGA:Bosch_LGA-8_2.5x2.5mm_P0.65mm_ClockwisePinNumbering", "Pressure sensor", why), &[
        ("1 7", To::Ground), ("2", V33), ("3", data("SDA")), ("4", into("SCL")), ("5", net("ADDRESS")), ("6 8", V33),
    ])?;
    p.hang(net("ADDRESS"), vec![(resistor("10k", "Address resistor", "gives the sensor the address 0x76"), To::Ground)])?;
    p.stores(&V33, &[(QUICK, NEAR), (QUICK, NEAR)])?;
    done(p, "Air pressure", "Air pressure, temperature and humidity", &["The hole in its lid must stay open: no glue, no washing."])
}

pub fn display(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "shows 128 x 32 dots, with an SSD1306 inside. I2C address 0x3C";
    p.chip(&bit("Display_Graphic:ER_OLEDM0.91_1x-I2C", "ER-OLEDM0.91-1W-I2C", "Display:ER_OLEDM0.91_1x-I2C", "Display", why), &[
        ("1", To::Ground), ("2", V33), ("3", into("SCL")), ("4", data("SDA")),
    ])?;
    let burst = "gives the current when many dots light up";
    p.stores(&V33, &[(QUICK, NEAR), ("4.7uF 10V X5R", burst)])?;
    done(p, "Display", "Small display of 0.91 inch, 128 x 32 dots", &[
        "Other modules of this size may have their four pins in another order: compare before you buy another one.",
    ])
}

pub fn buttons(all: &[Given], legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    p.head("Pressed, the pin is low. The processor holds it up by itself (turn on its pull-up)");
    for one in all {
        p.hang(out(&one.net), vec![(bit("Switch:SW_Push", "Button", "Button_Switch_SMD:SW_SPST_TL3342", "Button", "to press"), To::Ground)])?;
    }
    done(p, "Buttons", "Buttons to press", &[])
}

pub fn lamps(all: &[Given], legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    p.head("The lamp is on while the pin is high");
    for one in all {
        p.hang(into(&one.net), vec![
            (resistor("470", "Lamp resistor", "lets 2 to 3 mA through, which is bright enough and easy for the pin"), To::Open),
            (bit("Device:LED", "green", "LED_SMD:LED_0603_1608Metric", "Lamp", "shows what the program wants"), To::Ground),
        ])?;
    }
    done(p, "Lamps", "Small lamps that the program turns on", &[])
}

const DOWN: &str = "keeps the output off until the program says otherwise";

/// Colour lamps in a chain, fed from `five`.
pub fn pixels(count: usize, five: To, is_boosted: bool, legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "lifts the signal from 3.3 to 5 V, as the lamps want 3.15 V and more (onsemi MC74VHC1GT125, Rev. 15, page 4)";
    p.chip(&bit("74xGxx:74AHCT1G125", "MC74VHC1GT125DT", "Package_TO_SOT_SMD:SOT-23-5", "Level shifter", why), &[
        ("1", To::Ground), ("2", into("PIXELS")), ("3", To::Ground), ("4", net("LIFTED")), ("5", five.clone()),
    ])?;
    let damp = "damps the edges on the way to the first lamp";
    p.hang(net("LIFTED"), vec![(resistor("330", "Data resistor", damp), net("DATA1"))])?;
    p.stores(&five, &[(QUICK, NEAR), ("10uF 10V X5R", "gives the current when all lamps change at once")])?;
    if is_boosted {
        let why = "a link of no resistance: taken off, the lamps are without current, and it is the place to measure what they take";
        p.hang(into("LAMPS5V"), vec![(resistor("0", "Link", why), five.clone())])?;
        p.flag(five.clone());
    }
    p.next_row();
    p.head("Colour lamps, one after the other. The first gets the data for all");
    for i in 1..=count {
        let to = if i < count { net(&format!("DATA{}", i + 1)) } else { To::Open };
        let from = net(&format!("DATA{i}"));
        let why = "a lamp of any colour with a chip in it, at most 36 mA (Worldsemi WS2812B-V5, pages 2 and 3)";
        p.chip(&bit("LED:WS2812B", "WS2812B", "LED_SMD:LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm", "Colour lamp", why), &[
            ("1", five.clone()), ("2", to), ("3", To::Ground), ("4", from),
        ])?;
    }
    p.next_row();
    p.head("One capacitor for each lamp");
    for _ in 0..count {
        p.stores(&five, &[(QUICK, "takes the quick edges of one lamp, so it is right beside it")])?;
    }
    done(p, "Colour lamps", "Colour lamps in a chain, each with a colour of its own", &[])
}

pub fn buzzer(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "beeps, loudest at 4 kHz. It needs a wave from the program (Murata PKMCS0909E4000-R1, pages 1 and 10)";
    p.chip(&bit("Device:Buzzer", "PKMCS0909E4000-R1", "Buzzer_Beeper:Buzzer_Murata_PKMCS0909E", "Buzzer", why), &[("1", net("TONE")), ("2", To::Ground)])?;
    p.hang(into("BUZZER"), vec![(resistor("1k", "Buzzer resistor", "keeps the pin safe, as the maker asks for"), net("TONE"))])?;
    done(p, "Buzzer", "Buzzer for beeps", &[])
}

/// Outputs for a motor, a fan, a valve or a strip of lamps, fed from the plug.
pub fn switches(all: &[Given], legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    for one in all {
        let n = one.net.trim_start_matches(|c: char| !c.is_ascii_digit());
        let (gate, load) = (format!("GATE{n}"), format!("LOAD{n}"));
        let why = "turns on what hangs on the terminal. 0.11 ohm at most with 2.5 V at its gate, bears 30 V (onsemi NTR4170N, Rev. 1)";
        p.chip(&bit("Transistor_FET:Q_NMOS_GSD", "NTR4170N", "Package_TO_SOT_SMD:SOT-23", "Switch", why), &[
            ("1", net(&gate)), ("2", To::Ground), ("3", net(&load)),
        ])?;
        let why = "for a motor, a fan, a valve or a strip of lamps, up to 1 A: plus above, the switched side below";
        p.chip(&bit("Connector:Screw_Terminal_01x02", "Output", "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-3-2-5.08_1x02_P5.08mm_Horizontal", "Output terminal", why), &[
            ("1", PLUG), ("2", net(&load)),
        ])?;
        p.hang(into(&one.net), vec![
            (resistor("100", "Gate resistor", "makes the edges a bit slower, for less noise"), net(&gate)),
            (resistor("10k", "Gate resistor", DOWN), To::Ground),
        ])?;
        let kick = "leads the kick of a motor or coil back when it is turned off";
        p.hang(PLUG, vec![(Bit { top: "1", ..bit("Diode:SS34", "SS34", "Diode_SMD:D_SMA", "Freewheeling diode", kick) }, net(&load))])?;
        p.next_row();
    }
    done(p, "Switched outputs", "Outputs that the program turns on, with the voltage of the plug", &["Up to 1 A for each output. What starts with much more, such as a large motor, needs a larger transistor."])
}

pub fn servos(all: &[Given], five: To, legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    for one in all {
        let n = one.net.trim_start_matches(|c: char| !c.is_ascii_digit());
        let pulse = format!("PULSE{n}");
        let why = "takes the usual plug of a model servo: signal, 5 V, ground";
        p.chip(&bit("Connector_Generic:Conn_01x03", "Servo", "Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical", "Servo plug", why), &[
            ("1", net(&pulse)), ("2", five.clone()), ("3", To::Ground),
        ])?;
        p.hang(into(&one.net), vec![(resistor("220", "Signal resistor", "keeps the pin safe if the plug is swapped"), net(&pulse))])?;
        p.stores(&five, &[("10uF 10V X5R", "gives the current when the servo starts")])?;
        p.next_row();
    }
    done(p, "Servos", "Plugs for model servos", &["The signal has 3.3 V. Nearly all servos take that, few want 5 V."])
}

pub fn knob(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "gives a voltage that says how far it is turned";
    p.chip(&bit("Device:R_Potentiometer", "10k linear", "Potentiometer_THT:Potentiometer_Bourns_PTV09A-1_Single_Vertical", "Knob", why), &[
        ("1", V33), ("2", To::Both("KNOB".into(), Shape::Output)), ("3", To::Ground),
    ])?;
    p.hang(net("KNOB"), vec![(capacitor(QUICK, "Filter", "makes the reading calm. The makers of the processors ask for it"), To::Ground)])?;
    done(p, "Knob", "A knob to turn, from one end to the other", &[])
}

pub fn light(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    p.head("The brighter, the higher the voltage");
    p.hang(V33, vec![
        (bit("Device:R_Photo", "GL5528", "OptoDevice:R_LDR_5.0x4.1mm_P3mm_Vertical", "Light sensor", "conducts better the more light falls on it"), To::Both("LIGHT".into(), Shape::Output)),
        (resistor("10k", "Divider", "makes a voltage of it, best between a dim and a bright room"), To::Ground),
    ])?;
    p.hang(net("LIGHT"), vec![(capacitor(QUICK, "Filter", "makes the reading calm. The makers of the processors ask for it"), To::Ground)])?;
    done(p, "Light", "Tells how bright it is", &["It tells bright from dark, not lux: each one is a bit different."])
}

pub fn dial(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "turns without an end, in steps, and can be pressed";
    p.chip(&bit("Device:RotaryEncoder_Switch", "EC11E", "Rotary_Encoder:RotaryEncoder_Alps_EC11E-Switch_Vertical_H20mm", "Rotary encoder", why), &[
        ("A", net("A")), ("B", net("B")), ("C", To::Ground), ("S1", out("TURN_PRESS")), ("S2", To::Ground),
    ])?;
    for (own, port) in [("A", "TURN_A"), ("B", "TURN_B")] {
        let calm = "takes the bouncing of the contacts away, together with its partner: 10k and 10nF";
        p.hang(V33, vec![
            (resistor("10k", "Pull-up", "holds the line up while the contact is open"), net(own)),
            (resistor("10k", "Filter", calm), To::Both(port.into(), Shape::Output)),
            (capacitor("10nF 50V X7R", "Filter", calm), To::Ground),
        ])?;
    }
    done(p, "Dial", "A dial that turns without an end and can be pressed", &[])
}

pub fn card(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "takes a microSD card, joined by SPI, which every card knows";
    p.chip(&bit("Connector:Micro_SD_Card", "microSD", "Connector_Card:microSD_HC_Hirose_DM3D-SF", "Card socket", why), &[
        ("1", net("DAT2")), ("2", To::Both("CARD_CS".into(), Shape::Input)), ("3", into("MOSI")), ("4", V33), ("5", into("SCK")), ("6", To::Ground),
        ("7", To::Both("MISO".into(), Shape::Output)), ("8", net("DAT1")), ("SH", To::Ground),
    ])?;
    p.next_row();
    let up = "holds the line up, as cards ask for, also while no card is in";
    for name in ["CARD_CS", "MISO", "DAT1", "DAT2"] {
        p.hang(V33, vec![(resistor("47k", "Pull-up", up), net(name))])?;
    }
    p.stores(&V33, &[(QUICK, NEAR), ("10uF 10V X5R", "gives the current when a card writes, up to 200 mA")])?;
    done(p, "Memory card", "Socket for a microSD card", &[])
}

pub fn socket(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "takes the cable of small boards called Qwiic or STEMMA QT: ground, 3.3 V, SDA, SCL";
    p.chip(&bit("Connector_Generic:Conn_01x04", "Qwiic", "Connector_JST:JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal", "I2C socket", why), &[
        ("1", To::Ground), ("2", V33), ("3", data("SDA")), ("4", into("SCL")),
    ])?;
    p.stores(&V33, &[("10uF 10V X5R", "gives the current when a board is plugged in")])?;
    done(p, "Socket", "Socket for more sensors, by a cable and without solder", &["Two boards with the same address on one bus don't work."])
}

const ROWS: [(&str, &str, usize); 4] = [
    ("Connector_Generic:Conn_01x04", "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical", 4),
    ("Connector_Generic:Conn_01x06", "Connector_PinHeader_2.54mm:PinHeader_1x06_P2.54mm_Vertical", 6),
    ("Connector_Generic:Conn_01x08", "Connector_PinHeader_2.54mm:PinHeader_1x08_P2.54mm_Vertical", 8),
    ("Connector_Generic:Conn_01x10", "Connector_PinHeader_2.54mm:PinHeader_1x10_P2.54mm_Vertical", 10),
];

/// How many free pins a row can lead out, if so many are left.
pub fn led_out(left: usize) -> usize {
    ROWS.iter().rev().map(|r| r.2 - 2).find(|n| *n <= left).unwrap_or(0)
}

pub fn row(all: &[Given], legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let (symbol, footprint, count) = *ROWS.iter().find(|r| r.2 == all.len() + 2).ok_or(Refusal::No("there is no row of so many pins"))?;
    let numbers: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
    let mut joins = vec![("1", V33), ("2", To::Ground)];
    joins.extend(numbers[2..].iter().map(String::as_str).zip(all.iter().map(|g| data(&g.net))));
    p.chip(&bit(symbol, "Free pins", footprint, "Row of pins", "leads out pins that nothing uses yet, with 3.3 V and ground"), &joins)?;
    done(p, "Free pins", "Pins for your own ideas", &["They bear 3.3 V, not 5 V."])
}

/// Four holes for screws.
pub fn holes(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    for _ in 0..4 {
        p.chip(&bit("Mechanical:MountingHole", "M3", "MountingHole:MountingHole_3.2mm_M3", "Hole", "takes a screw M3"), &[])?;
    }
    done(p, "Holes", "Holes for screws", &[])
}

/// What a list asks of the pins of the processor.
pub fn needs(wants: &super::List) -> Vec<(String, Need)> {
    let mut out: Vec<(String, Need)> = Vec::new();
    let many = |name: &str, count: usize, out: &mut Vec<(String, Need)>| out.extend((1..=count).map(|i| (format!("{name}{i}"), Need::Any)));
    if wants.uses_i2c() {
        out.extend([("SDA".into(), Need::I2cData), ("SCL".into(), Need::I2cClock)]);
    }
    if wants.has("battery") {
        out.push(("BATTERY".into(), Need::Volts));
    }
    for (key, name) in [("light", "LIGHT"), ("knob", "KNOB")] {
        if wants.has(key) {
            out.push((name.into(), Need::Volts));
        }
    }
    many("BUTTON", wants.count("buttons"), &mut out);
    if wants.has("dial") {
        out.extend(["TURN_A", "TURN_B", "TURN_PRESS"].map(|n| (n.into(), Need::Any)));
    }
    many("LAMP", wants.count("lamps"), &mut out);
    if wants.has("pixels") {
        out.push(("PIXELS".into(), Need::Any));
    }
    if wants.has("buzzer") {
        out.push(("BUZZER".into(), Need::Any));
    }
    many("SWITCH", wants.count("switches"), &mut out);
    many("SERVO", wants.count("servos"), &mut out);
    if wants.has("card") {
        out.extend([("SCK".into(), Need::SpiClock), ("MOSI".into(), Need::SpiOut), ("MISO".into(), Need::SpiIn), ("CARD_CS".into(), Need::Any)]);
    }
    out
}
