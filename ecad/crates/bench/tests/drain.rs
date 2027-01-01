//! How long a battery lasts while a board runs its real program: everything that is counted has to come out of the
//! battery, and what is known of a chip has to be found again.

mod common;

use common::{board, part, two};
use ecad_bench::{Drain, Drained, Drains, Rhythm, Settings, Taker};
use std::path::PathBuf;

fn with(part: String, field: &str, text: &str) -> String {
    part.replacen("(pad ", &format!(r#"(property "{field}" "{text}" (at 0 0) (layer "F.Fab") (hide yes)) (pad "#), 1)
}

/// The program of an ATmega328P that counts for 0.13 s, then sleeps as deep as it can until its watchdog wakes it after
/// about one second. The guard of its supply stays on.
fn sleeper(name: &str) -> PathBuf {
    let mut words = vec![0xC00C_u16, 0];
    words.resize(0x0C, 0);
    // What the watchdog calls only goes back.
    words.push(0x9518);
    words.extend([
        0x95A8, 0xE108, 0x9300, 0x0060, 0xE406, 0x9300, 0x0060, 0xE005, 0xBF03, 0x9478, // watchdog, kind of sleep
        0xE018, 0x9701, 0xF7F1, 0x951A, 0xF7E1, 0x9588, 0xCFF9, // counts, sleeps, and again
    ]);
    let mut hex = String::new();
    for (i, line) in words.chunks(8).enumerate() {
        let bytes: Vec<u8> = line.iter().flat_map(|w| w.to_le_bytes()).collect();
        let at = 16 * i;
        let head = [bytes.len() as u8, (at >> 8) as u8, at as u8, 0];
        let all: Vec<u8> = head.into_iter().chain(bytes).collect();
        let sum = all.iter().fold(0u8, |s, b| s.wrapping_add(*b)).wrapping_neg();
        hex += &format!(":{}{sum:02X}\n", all.iter().map(|b| format!("{b:02X}")).collect::<String>());
    }
    hex += ":00000001FF\n";
    let file = std::env::temp_dir().join(format!("drain-{name}-{}.hex", std::process::id()));
    std::fs::write(&file, hex).unwrap();
    file
}

/// An ATmega328P with its quartz.
fn processor() -> Vec<String> {
    let mut nets = [""; 28];
    (nets[0], nets[6], nets[7], nets[19], nets[21]) = ("/RESET", "+5V", "GND", "+5V", "GND");
    (nets[8], nets[9]) = ("/X1", "/X2");
    let names = [
        "PC6/~{RESET}", "PD0", "PD1", "PD2", "PD3", "PD4", "VCC", "GND", "PB6/XTAL1", "PB7/XTAL2", "PD5", "PD6", "PD7", "PB0",
        "PB1", "PB2", "PB3", "PB4", "PB5", "AVCC", "AREF", "GND", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5",
    ];
    let numbers: Vec<String> = (1..=28).map(|n| n.to_string()).collect();
    let kind = |net: &str| if matches!(net, "+5V" | "GND") { "power_in" } else { "bidirectional" };
    let pads: Vec<_> = (0..28).map(|i| (&*numbers[i], nets[i], names[i], kind(nets[i]))).collect();
    vec![
        part("Package_DIP:DIP-28_W7.62mm", "U1", "ATmega328P-PU", &pads),
        two("Crystal:Crystal_HC49-4H_Vertical", "Y1", "16MHz", "/X1", "/X2"),
        two("Resistor_SMD:R_0805", "R1", "10k", "+5V", "/RESET"),
    ]
}

fn drained(parts: &[String], asks: &Drains) -> Result<Drained, ecad_say::Said> {
    let edge = r#"(gr_rect (start -5 -15) (end 50 35) (stroke (width 0.1)) (layer "Edge.Cuts"))"#.to_owned();
    let all: Vec<String> = parts.iter().cloned().chain([edge]).collect();
    Drain::of(board(&all), None, &Settings::default(), asks, &mut |_| true)
}

fn amps(d: &Drain, name: &str) -> [f64; 2] {
    d.eaters.iter().find(|e| d.called(&e.parts) == name).unwrap_or_else(|| panic!("{name} is not in {:#?}", d.eaters)).amps
}

#[track_caller]
fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a} for {b}");
}

#[test]
fn a_board_that_sleeps_lasts_as_long_as_its_currents_say() {
    let mut parts = processor();
    parts.push(two("Battery:BatteryHolder", "BT1", "5V 1000mAh", "+5V", "GND"));
    // A divider that nobody switches off: 5 V through 200 k are 25 µA.
    parts.push(two("Resistor_SMD:R_0805", "R2", "100k", "+5V", "/HALF"));
    parts.push(two("Resistor_SMD:R_0805", "R3", "100k", "/HALF", "GND"));
    let file = sleeper("usual");
    let told = drained(&parts, &Drains { programs: vec![(None, file.clone())], ..Drains::default() });
    std::fs::remove_file(file).unwrap();
    let told = told.unwrap();
    let d = &told.drain;
    let Rhythm::Rounds(_, round) = d.rhythm else { panic!("{:?}", d.rhythm) };
    assert!((1.0..1.4).contains(&round), "{round}");
    let awake = d.seconds[0] / (d.seconds[0] + d.seconds[1]);
    near(awake, 0.131 / round, 0.05);
    let [works, sleeps] = amps(d, "U1");
    near(works, 14.82e-3, 0.02);
    // The guard, the watchdog, and what leaks.
    near(sleeps, 26.1e-6, 0.05);
    let divider = amps(d, "R2 + R3");
    near(divider[0], 25e-6, 0.02);
    near(divider[1], 25e-6, 0.02);
    // All of them together are what the battery gives.
    near(d.eaters.iter().map(|e| e.mean).sum(), d.mean, 1e-9);
    near(awake * d.amps[0] + (1.0 - awake) * d.amps[1], d.mean, 1e-6);
    // Never longer than what is in it divided by what flows.
    let hours = d.lasts().unwrap() / 3600.0;
    let plain = 1.0 / d.mean;
    assert!(hours <= plain && hours > 0.9 * plain, "{hours} of {plain}");
    // Twice the time asleep is what helps, and a divider of this size isn't worth a word.
    assert!(d.helps.iter().any(|h| h.says.contains("wake only every") && d.with(h).unwrap() > 1.7 * d.lasts().unwrap()), "{:#?}", d.helps);
    assert!(d.unknown.is_empty(), "{:?}", d.unknown);
    assert!(d.csv().lines().count() == d.eaters.len() + 1);
}

#[test]
fn what_nobody_knows_is_named_and_can_be_told() {
    let battery = two("Battery:BatteryHolder", "BT1", "CR2032", "+3V0", "GND");
    let chip = part("Package_SO:SOIC-8", "U7", "XYZ1234", &[("1", "+3V0", "VDD", "power_in"), ("4", "GND", "GND", "power_in"), ("5", "/A", "A", "input")]);
    let told = drained(&[battery.clone(), chip.clone()], &Drains::default()).unwrap();
    let d = &told.drain;
    assert_eq!(d.rhythm, Rhythm::Plain);
    assert!(d.unknown.iter().any(|(p, why)| d.called(&[*p]) == "U7" && why.contains("Load")), "{:?}", d.unknown);
    let told = drained(&[battery, with(chip, "Load", "5uA")], &Drains::default()).unwrap();
    let d = &told.drain;
    assert!(d.unknown.is_empty(), "{:?}", d.unknown);
    near(amps(d, "U7")[0], 5e-6, 0.02);
    assert_eq!(d.eaters[0].sort, Taker::Chip);
    // 225 mAh give 5 µA for 5 years and a little, less what is lost by itself.
    let years = d.lasts().unwrap() / (365.0 * 86_400.0);
    assert!((3.5..5.2).contains(&years), "{years}");
}

#[test]
fn the_battery_is_what_somebody_says() {
    let lamp = two("Resistor_SMD:R_0805", "R1", "1k", "+BATT", "GND");
    let plug = two("Connector_JST:JST_PH_1x02", "J1", "Conn_01x02", "+BATT", "GND");
    let asks = |battery: &str| Drains { battery: Some(battery.to_owned()), ..Drains::default() };
    let d = drained(&[plug.clone(), lamp.clone()], &asks("LiPo 1200 mAh")).unwrap().drain;
    near(d.mean, 3.7e-3, 0.02);
    let field = with(plug.clone(), "Battery", "3xAA");
    let d = drained(&[field.clone(), lamp.clone()], &Drains::default()).unwrap().drain;
    near(d.mean, 4.5e-3, 0.02);
    // What is asked for counts more than what stands on the board.
    let d = drained(&[field, lamp.clone()], &asks("LiPo 1200 mAh")).unwrap().drain;
    near(d.mean, 3.7e-3, 0.02);
    assert!(drained(&[plug, lamp.clone()], &asks("a big one")).unwrap_err().contains("LiPo 1200 mAh"));
    // Where there is only another supply, a battery can take its place.
    let jack = two("Connector_BarrelJack:BarrelJack", "J1", "12V", "+12V", "GND");
    let heavy = lamp.replace("+BATT", "+12V");
    let told = drained(&[jack.clone(), heavy.clone()], &Drains::default()).unwrap();
    assert!(told.drain.battery.is_instead && told.drain.lasts().is_none(), "{:?}", told.drain.battery);
    near(told.drain.mean, 12e-3, 0.02);
    let d = drained(&[jack, heavy], &asks("8xAA")).unwrap().drain;
    near(d.lasts().unwrap(), 2.2 / 12e-3 * 3600.0, 0.1);
    // With a net by its name it goes even without a plug.
    let chip = part("Package_SO:SOIC-8", "U7", "XYZ1234", &[("1", "+BATT", "VDD", "power_in"), ("4", "GND", "GND", "power_in"), ("5", "/A", "A", "input")]);
    let told = drained(&[lamp, with(chip, "Load", "1mA")], &Drains { from: Some("+BATT".to_owned()), ..asks("LiPo 1200 mAh") }).unwrap();
    assert_eq!(told.drain.battery.part, None);
    near(told.drain.mean, 4.7e-3, 0.02);
}
