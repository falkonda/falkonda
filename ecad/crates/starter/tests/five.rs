//! The plans for five boards whose programs were built with the usual tools and ran on the simulated board, pins that
//! can't do what their net asks for, and what becomes of files that somebody changed.

use ecad_schematic::{Design, Nets};
use ecad_starter::files::{Came, Language, files, write};
use ecad_starter::{Job, Plan, brains, plan};
use std::path::{Path, PathBuf};

fn board(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards").join(format!("{name}.kicad_sch"))
}

fn read(path: &Path) -> Plan {
    let design = Design::load(path).unwrap();
    let nets = Nets::new(&design);
    plan(&design, &nets, &brains(&design, &nets)[0]).unwrap()
}

/// A folder that is gone again at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("ecad-starter-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    /// A board with other words in its schematic.
    fn changed(&self, name: &str, change: impl Fn(String) -> String) -> Plan {
        let path = self.0.join(format!("{name}.kicad_sch"));
        std::fs::write(&path, change(std::fs::read_to_string(board(name)).unwrap())).unwrap();
        read(&path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every pin with its name and its work, then the chips with their addresses.
fn short(plan: &Plan) -> String {
    let work = |job: &Job| match job {
        Job::Light { is_low } => if *is_low { "light-low" } else { "light" }.to_owned(),
        Job::Button { is_low, .. } => if *is_low { "button-low" } else { "button" }.to_owned(),
        Job::Output { .. } => "switch".to_owned(),
        Job::Input { .. } => "input".to_owned(),
        Job::Voltage { times, .. } => format!("volts-{times}"),
        Job::Pixels { count, .. } => format!("pixels-{count}"),
        Job::Line => "line".to_owned(),
        Job::Free => "free".to_owned(),
    };
    let pins = plan.uses.iter().map(|u| format!("{}={}:{}", u.name, plan.brain.call(u.pin), work(&u.job)));
    let chips = plan.devices.iter().map(|d| match d.address {
        Some(a) => format!("{}@{a:x}", d.reference),
        None => format!("{}@{}", d.reference, d.select.map_or("", |k| &plan.uses[k].name)),
    });
    pins.chain(chips).collect::<Vec<_>>().join(" ")
}

#[test]
fn five_boards_are_read_right() {
    let right = [
        ("pico", "LIGHT=GPIO15:light BOARD_LIGHT=GPIO25:light BUTTON=GPIO14:button-low KNOB=GPIO26:volts-1 SDA=GPIO4:line \
            SCL=GPIO5:line U2@44 U3@3c"),
        ("pill", "STATUS=PC13:light-low BUTTON=PA0:button-low KNOB=PA1:volts-1 LCD_CS=PA4:line LCD_SCK=PA5:line \
            LCD_MOSI=PA7:line UART_TX=PA9:line UART_RX=PA10:line LCD_DC=PB0:line LCD_RST=PB1:line SCL=PB6:line SDA=PB7:line \
            U3@49 U4@LCD_CS"),
        ("nordic", "LED1=P0.13:light-low LED2=P0.14:light-low KEY=P0.11:button-low LEVEL=P0.03:volts-1 TXD=P0.06:line \
            RXD=P0.08:line SDA=P0.26:line SCL=P0.27:line U2@77 U3@3c"),
        ("c3", "LAMP=GPIO6:light BOOT=GPIO9:button-low VBAT=GPIO0:volts-2 SDA=GPIO4:line SCL=GPIO5:line U2@49 U3@3c"),
        ("c6", "LIGHT=GPIO15:light PIXEL=GPIO8:pixels-1 BUTTON=GPIO9:button-low LEVEL=GPIO2:volts-1 FAN=GPIO3:switch \
            SDA=GPIO6:line SCL=GPIO7:line LCD_CS=GPIO18:line LCD_MOSI=GPIO19:line LCD_SCK=GPIO20:line LCD_RST=GPIO21:line \
            LCD_DC=GPIO22:line U2@45 U3@LCD_CS"),
    ];
    for (name, right) in right {
        let plan = read(&board(name));
        assert_eq!(short(&plan), right, "{name}");
        assert_eq!(plan.troubles, [], "{name}");
        for language in Language::ALL {
            assert_eq!(language.refuses(&plan), None, "{name} {}", language.name());
            // Every pin is in the file with the pins. Zephyr has its own words for the lines of a bus.
            let pins = &files(&plan, name, language)[0].text;
            for u in plan.uses.iter().filter(|u| language != Language::Zephyr || u.job != Job::Line) {
                let has = pins.contains(&u.name) || pins.contains(&u.name.to_lowercase()) || pins.contains(&plan.brain.call(u.pin))
                    || pins.contains(&plan.brain.call(u.pin).replace('.', "_"));
                assert!(has, "{name} {}: {} is missing", language.name(), u.name);
            }
        }
    }
}

#[test]
fn what_a_pin_cant_do_is_told_and_not_written() {
    let folder = Folder::new("wrong");
    let plan = folder.changed("pico", |t| t.replace("\"SDA\"", "\"X\"").replace("\"SCL\"", "\"SDA\"").replace("\"X\"", "\"SCL\""));
    assert_eq!(plan.buses, []);
    assert_eq!(plan.devices.len(), 0);
    let told: Vec<&str> = plan.troubles.iter().map(|t| t.at.as_str()).collect();
    assert_eq!(told, ["SDA", "SCL"]);
    assert!(plan.troubles[0].text.contains("GPIO5 can't be"), "{}", plan.troubles[0].text);
    for language in Language::ALL {
        let all = files(&plan, "pico", language);
        assert!(all[0].text.contains("GPIO5 can't be"), "{}", language.name());
        assert!(all.iter().any(|f| f.at == "README.md" && f.text.contains("GPIO5 can't be")));
        // The rest is there still.
        assert!(all[0].text.to_uppercase().contains("LIGHT"));
    }
}

#[test]
fn only_the_pins_change_with_the_schematic() {
    let folder = Folder::new("files");
    let before = read(&board("pico"));
    let after = folder.changed("pico", |t| t.replace("\"KNOB\"", "\"VOLUME\""));
    for language in Language::ALL {
        let name = language.name();
        let came = |plan: &Plan| write(&folder.0, plan, "pico", language).unwrap();
        let first = came(&before);
        assert!(first.iter().all(|c| c.1 == Came::New), "{name}");
        assert!(came(&before).iter().all(|c| matches!(c.1, Came::Same)), "{name}");

        // Somebody goes on with the program.
        let own = files(&before, "pico", language).iter().position(|f| f.at.contains("main") || f.at.ends_with(".ino"));
        if let Some(own) = own {
            std::fs::write(&first[own].0, "mine\n").unwrap();
        }
        let second = came(&after);
        assert_eq!(second[0].1, Came::Renewed, "{name}");
        assert!(std::fs::read_to_string(&second[0].0).unwrap().to_uppercase().contains("VOLUME"), "{name}");
        if let Some(own) = own {
            assert_eq!(second[own].1, Came::Kept, "{name}");
            assert_eq!(std::fs::read_to_string(&first[own].0).unwrap(), "mine\n");
        }

        // Somebody wrote into the file with the pins. It is made anew, and what they wrote lies beside it.
        let text = std::fs::read_to_string(&second[0].0).unwrap() + "mine too\n";
        std::fs::write(&second[0].0, text).unwrap();
        let third = came(&before);
        let Came::Aside(aside) = &third[0].1 else { panic!("{name}: {:?}", third[0].1) };
        assert!(std::fs::read_to_string(aside).unwrap().ends_with("mine too\n"), "{name}");
        assert!(!std::fs::read_to_string(&third[0].0).unwrap().contains("mine too"), "{name}");
    }
}
