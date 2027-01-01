//! Says what the buses in a file of an instrument say: `buses FILE...`

use ecad_measured::{Settings, bus, open};
use std::path::Path;

fn main() -> Result<(), String> {
    for file in std::env::args().skip(1) {
        let m = open(Path::new(&file), &Settings::default())?;
        let lines: Vec<bus::Logic> = m.channels.iter().map(|c| bus::Logic::of(&c.name, &c.curve)).collect();
        println!("{file}");
        for b in bus::find(&lines) {
            let names: Vec<&str> = b.lines.iter().map(|i| lines[*i].name.as_str()).collect();
            println!("  {} at {}, {}", b.name(), names.join(", "), b.says.english());
            b.told().iter().take(12).for_each(|(t, s)| println!("    {t:.6}  {}", s.chars().take(150).collect::<String>()));
        }
    }
    Ok(())
}
