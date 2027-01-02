//! `ecad measured`, and `--measured` beside a circuit, a running board and its first switch-on.

use std::fmt::Write;
use std::process::Command;

const CIRCUIT: &str = "* a divider with a capacitor
V1 in 0 PULSE(0 5 100u 10n 10n 500u 1m)
R1 in out 10k
R2 out 0 20k
C1 out 0 10n
.tran 1u 4m
.end
";

/// 2.5 V behind 5 kΩ that charge 150 nF, where the board has 100 nF.
fn charging() -> String {
    let mut words = "Time,Channel A\n(ms),(V)\n\n".to_owned();
    for i in 0..4000 {
        let t = f64::from(i) * 2.5e-6;
        let v = if t > 2e-3 { 2.5 * (1.0 - (-(t - 2e-3) / 750e-6).exp()) } else { 0.0 };
        let _ = writeln!(words, "{:.6},{:.5}", 1e3 * t, v);
    }
    words
}

/// The circuit with 13 nF, out of step by 1.3 ms.
fn divided() -> String {
    let tau = 13e-9 * 20e3 / 3.0;
    let mut words = "Source,CH1\nSecond,Volt\n".to_owned();
    let mut v = 0.0;
    for i in 0..3000 {
        let t = f64::from(i) * 1e-6;
        let to = if (t + 0.2e-3) % 1e-3 < 0.5e-3 { 10.0 / 3.0 } else { 0.0 };
        v += (to - v) * (1.0 - (-1e-6_f64 / tau).exp());
        let _ = writeln!(words, "{t:.7},{v:.5}");
    }
    words
}

/// A line that says `Hi` at 9600 baud, once every 5 ms.
fn talking() -> String {
    let mut words = "Time (s),TX\n".to_owned();
    for i in 0..2000 {
        let t = f64::from(i) * 1e-5;
        let bit = ((t % 5e-3 - 1e-3) * 9600.0).floor() as i64;
        let of = |b: u8, k: i64| match k {
            0 => 0,
            1..=8 => b >> (k - 1) & 1,
            _ => 1,
        };
        let level = match bit {
            0..=9 => of(b'H', bit),
            10..=19 => of(b'i', bit - 10),
            _ => 1,
        };
        let _ = writeln!(words, "{t:.6},{level}");
    }
    words
}

fn board() -> String {
    let part = |lib: &str, name: &str, value: &str, x: f64, nets: [&str; 2]| {
        let pads = [0, 1].map(|i| {
            format!(r#"(pad "{}" smd rect (at {} 0) (size 1 1) (layers "F.Cu" "F.Mask") (net "{}") (pintype "passive"))"#, i + 1, 3 * i, nets[i])
        });
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {})"#,
            pads.concat()
        )
    };
    let parts = [
        part("Connector_BarrelJack:BarrelJack", "J1", "5V", 5.0, ["+5V", "GND"]),
        part("Resistor_SMD:R_0603", "R1", "10k", 15.0, ["+5V", "/MID"]),
        part("Resistor_SMD:R_0603", "R2", "10k", 25.0, ["/MID", "GND"]),
        part("Capacitor_SMD:C_0603", "C1", "100n", 35.0, ["/MID", "GND"]),
    ];
    format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 45 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    )
}

#[test]
fn a_file_is_told_and_laid_over_what_is_simulated() {
    let at = std::env::temp_dir().join(format!("ecad-measured-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let files = [("c.cir", CIRCUIT.to_owned()), ("a.kicad_pcb", board()), ("up.csv", charging()), ("div.csv", divided()), ("tx.csv", talking()), ("no.csv", "hello\n".to_owned())];
    files.iter().for_each(|(name, words)| std::fs::write(at.join(name), words).unwrap());
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).current_dir(&at).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said)
    };
    let has = |words: &[&str], all: &[&str]| {
        let (is_well, said) = ecad(words);
        assert!(is_well, "{words:?}: {said}");
        all.iter().for_each(|w| assert!(said.contains(w), "{w} is missing after {words:?}: {said}"));
    };
    has(&["measured", "tx.csv"], &["9600 baud", "Hi"]);
    has(&["simulate", "c.cir", "--measured", "div.csv"], &["CH1 lies at V(out)", "C1 has 13", "instead of 10 nF"]);
    has(&["live", "a.kicad_pcb", "--measured", "up.csv"], &["Channel A lies at /MID", "rises slower"]);
    has(&["live", "a.kicad_pcb", "--measured", "up.csv", "--as", "Channel A=+5V"], &["Channel A lies at +5V"]);
    has(&["first", "a.kicad_pcb", "--measured", "up.csv", "--as", "Channel A=+5V"], &["+5V"]);
    // What can't be done is said in a sentence.
    for (words, says) in [
        (&["measured", "no.csv"][..], "no.csv"),
        (&["live", "a.kicad_pcb", "--measured", "up.csv", "--as", "Channel A=/NO"], "/NO"),
        (&["live", "a.kicad_pcb", "--measured", "up.csv", "--as", "CH9=/MID"], "CH9"),
    ] {
        let (is_well, said) = ecad(words);
        assert!(!is_well && said.contains(says) && !said.contains("panicked"), "{words:?}: {said}");
    }
    std::fs::remove_dir_all(&at).unwrap();
}
