//! Lets an ESP32 with Bluetooth run its program, and tells what a phone near it finds.

use ecad_air::handset::{Handset, Stage};
use ecad_air::{handset::Kind, sensor::Sensor};
use ecad_mcu::{Ask, Did, Esp, EspKind, Stop};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, seconds, name] = &args[..] else { return Err("phone PROGRAM SECONDS MODULE".into()) };
    let kind = EspKind::of(name).ok_or("This is no such module.")?;
    let file = ecad_mcu::read(&std::fs::read(path)?)?;
    let mut esp = Esp::start(&file, kind, kind.model.quartz())?;
    let mut phone = Handset::default();
    phone.look();
    let own = |b: &str| Kind::Own(u128::from_str_radix(&b.replace('-', ""), 16).unwrap().to_le_bytes());
    let mut sensor = Sensor::new([1, 2, 3, 4, 5, 0xC0], "Thermometer", own("4fafc201-1fb5-459e-8fcc-c5c9c331914b"));
    sensor = sensor.offer(own("beb5483e-36e1-4688-b7f5-ea07361b26a8"), b"21.5", true);
    esp.ask_near(Ask::Near(vec![sensor.shown()]));
    let mut count = 0;
    let (mut now, mut shown) = (0.0, String::new());
    while now < seconds.parse()? {
        now += 0.01;
        while !matches!(esp.run(now), Stop::Time) {}
        std::io::stdout().write_all(&esp.said())?;
        for told in esp.take_near() {
            if let ecad_mcu::Told::Did(who, did) = &told {
                if std::env::var("DBG").is_ok() { println!("{now:.3} {did:02x?}"); }
                match did {
                    Did::Joined => sensor.joined(true),
                    Did::Left(_) => sensor.joined(false),
                    Did::Said(message) => {
                        if let Some(answer) = sensor.hear(message) {
                            if std::env::var("DBG").is_ok() { println!("{answer:02x?}"); }
                            esp.ask_near(Ask::Answer(*who, answer));
                        }
                    }
                }
            }
            phone.hear(told, now);
        }
        count += 1;
        if count % 100 == 0 && let Some(says) = sensor.set(0, format!("{count}").into_bytes()) {
            esp.ask_near(Ask::Answer(sensor.who, says));
        }
        for ask in phone.go_on(now) {
            esp.ask_near(ask);
        }
        if let (None, Some(near)) = (phone.stage(), phone.near.iter().find(|n| n.is_open)) {
            println!("{now:.2} {near:?}");
            phone.join(near.who);
        }
        let mut text = format!("{:?}\n", phone.stage());
        if matches!(phone.stage(), Some(Stage::Ready(_))) {
            for (s, service) in phone.services.clone().iter().enumerate() {
                text += &format!("  {} {:?}\n", service.kind, service.kind.name());
                for (v, value) in service.values.iter().enumerate() {
                    text += &format!("    {value:?}\n");
                    if value.can_tell && !value.is_told && value.trouble.is_none() {
                        phone.listen(s, v, true);
                    }
                }
            }
        }
        if text != shown {
            println!("{now:.2} {text}");
            shown = text;
        }
    }
    Ok(())
}
