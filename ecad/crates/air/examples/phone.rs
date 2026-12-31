//! Lets an ESP32 with Bluetooth run its program, with a phone and a sensor near it.

use ecad_air::handset::{Handset, Stage};
use ecad_air::{handset::Kind, sensor::{Adjust, Gadget}};
use ecad_mcu::{Ask, Told, Esp, EspKind, Stop};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, seconds, name] = &args[..] else { return Err("phone PROGRAM SECONDS MODULE".into()) };
    let kind = EspKind::of(name).ok_or("This is no such module.")?;
    let file = ecad_mcu::read(&std::fs::read(path)?)?;
    let mut esp = Esp::start(&file, kind, kind.model.quartz())?;
    let mut phone = Handset::default();
    phone.look();
    let names: Vec<Kind> = esp.numbers().iter().filter_map(|n| Kind::read(n)).collect();
    let mut near = Gadget::new(1, &names, 0.0);
    let mut count = 0;
    let (mut now, mut shown) = (0.0, String::new());
    while now < seconds.parse()? {
        now += 0.01;
        while !matches!(esp.run(now), Stop::Time) {}
        std::io::stdout().write_all(&esp.said())?;
        for told in esp.take_near() {
            if let Told::Did(_, did) = &told
                && let Some(answer) = near.hear(did)
            {
                esp.ask_near(answer);
            }
            phone.hear(told, now);
        }
        count += 1;
        near.go_on(now);
        esp.ask_near(Ask::Near(vec![near.sensor.shown()]));
        if count % 100 == 0 && let Some(says) = near.change(Adjust::Now(0, format!("{count}").into_bytes())) {
            esp.ask_near(says);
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
