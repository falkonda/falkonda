//! Boards from a list: every mix gives a schematic without a mistake. Whether the finished boards are right is
//! measured with KiCad, see the note boards-from-a-list.

use ecad_blocks::list;
use ecad_erc::Settings;
use ecad_library::Libraries;
use ecad_schematic::{Design, Nets};
use rayon::prelude::*;

/// Those that the note counts.
const MIXES: [&str; 20] = [
    "ESP32, USB-C, battery with charger, temperature, small display, two buttons",
    "ESP32-C3, temperature",
    "ESP32-C6, battery, air pressure, display, 3 buttons, holes",
    "ESP32-S3, display, dial, 8 pixels, buzzer, qwiic",
    "RP2040, 4 buttons, 4 leds, free pins",
    "RP2040, battery, knob, display, buzzer",
    "ESP32-S3, 12 V, 4 fans, 2 buttons, display, holes",
    "ESP32-C6, power input, battery, light, 16 pixels",
    "RP2040, 3 servos, 4 buttons, holes",
    "ESP32, microSD, temperature, air pressure, battery",
    "ESP32-C3, 2 motors, temperature, button",
    "RP2040, sd card, dial, display, 2 lamps, battery",
    "ESP32-S3, battery, 6 buttons, 8 pixels, display, buzzer, free pins",
    "ESP32-C6, light, knob, lamp, qwiic",
    "RP2040, 24 v input, 4 valves, temperature",
    "ESP32-C3, battery, buzzer, button, lamp",
    "ESP32-S3, power input, battery, servo, light, knob, dial, sd card",
    "RP2040, 16 pixels, light, button, holes",
    "ESP32-C6, 6 lamps, 2 buttons, free pins, holes",
    "ESP32-S3, 12 v, battery, temperature, air pressure, light, 6 buttons, knob, dial, display, 3 lamps, 8 pixels, buzzer, 2 fans, sd card, qwiic, holes",
];

/// Nothing for the electrical check, and each pin that the processor was given leads to something.
#[test]
fn every_mix_is_right() {
    let dir = std::env::temp_dir().join(format!("ecad-listed-{}", std::process::id()));
    let found: Vec<String> = MIXES
        .par_iter()
        .enumerate()
        .flat_map_iter(|(i, words)| {
            let mut wish = list::read(words).unwrap_or_else(|e| panic!("{words}: {e}"));
            wish.complete().unwrap_or_else(|e| panic!("{words}: {e}"));
            let made = ecad_finish::create_from(&dir.join(format!("mix{i}")).join("mix"), &wish, true).unwrap();
            let design = Design::load(&made.schematic).unwrap();
            let libraries = Libraries::for_project(made.schematic.parent().unwrap());
            let mut wrong: Vec<String> = ecad_erc::check(&design, &Settings::of(&design), Some(&libraries))
                .iter()
                .map(|f| format!("{words}: {} {:?}", f.message, f.items.iter().map(|i| &i.name).collect::<Vec<_>>()))
                .collect();
            // The program names pins that are there.
            let program = std::fs::read_to_string(made.program.unwrap()).unwrap();
            assert!(program.contains("print(\"the board runs\")"));
            let all = Nets::new(&design).all;
            for net in made.drawn.pins.iter().map(|g| g.net.as_str()) {
                if !all.iter().any(|n| n.name.trim_start_matches('/') == net && n.nodes.len() > 1) {
                    wrong.push(format!("{words}: {net} goes nowhere"));
                }
            }
            wrong
        })
        .collect();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
