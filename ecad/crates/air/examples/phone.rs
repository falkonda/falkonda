//! Lets an ESP32 with Bluetooth run its program, and tells what a phone near it finds.

use ecad_air::handset::{Handset, Stage};
use ecad_mcu::{Ask, Shown, Esp, EspKind, Stop};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, seconds, name] = &args[..] else { return Err("phone PROGRAM SECONDS MODULE".into()) };
    let kind = EspKind::of(name).ok_or("This is no such module.")?;
    let file = ecad_mcu::read(&std::fs::read(path)?)?;
    let mut esp = Esp::start(&file, kind, kind.model.quartz())?;
    let mut phone = Handset::default();
    phone.look();
    let who = |k: u8| [k, 2, 3, 4, 5, 0xC0];
    let near = |k, name: &[u8], is_open| Shown { who: who(k), is_random: true, is_open, says: vec![2, 1, 6, 3, 3, 0x1A, 0x18], adds: [&[name.len() as u8 + 1, 9][..], name].concat() };
    esp.ask_near(Ask::Near(vec![near(1, b"Thermometer", true), near(2, b"Beacon", false)]));
    let (mut now, mut shown) = (0.0, String::new());
    while now < seconds.parse()? {
        now += 0.01;
        while !matches!(esp.run(now), Stop::Time) {}
        std::io::stdout().write_all(&esp.said())?;
        for told in esp.take_near() {
            if let ecad_mcu::Told::Did(..) = &told { println!("{now:.3} {told:02x?}"); }
            phone.hear(told, now);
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
