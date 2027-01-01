//! Coils for what is written on the command line, or for a few usual wishes.
use ecad_winding::{METALS, Place, Stack, ask, offers, over_metal};

fn main() {
    let typed: Vec<String> = std::env::args().skip(1).collect();
    let usual = ["10 µH, 1 A, at most 20 mm wide", "1 uH 2 A", "4.7 uH 500 mA small", "10 µH, 1 A, at most 20 mm wide, 4 layers", "nfc tag 50 x 30 mm", "charging 5 W over 5 mm", "metal sensor 18 mm", "47 uH 1 A 15 mm"];
    let all: Vec<String> = if typed.is_empty() { usual.map(String::from).to_vec() } else { vec![typed.join(" ")] };
    for words in all {
        println!("\n{words}");
        let Some(Ok(wish)) = ask::read(&words) else { println!("  ?"); continue };
        let place = Place { stack: Stack::usual(wish.layers.unwrap_or(2).max(2)), ..Place::default() };
        let start = std::time::Instant::now();
        match offers(&wish, &place) {
            Err(e) => println!("  {e}"),
            Ok(found) => for o in found {
                let (c, v) = (&o.coil, o.values);
                println!("  {} {:?}: {:.1?} mm, {} turns, {:.3}/{:.3} mm, middle {:.1?}; {:.3} uH, {:.3} ohm, {:.3} there, Q {:.1}, {:.1} MHz, {:.0} K, {:.2} W", o.kind, o.best, c.form.size(), c.turns, c.width, c.gap, c.middle(), v.henries * 1e6, v.ohms, v.ohms_there, v.quality, v.resonance / 1e6, v.warmer, v.watts);
                if let Some(l) = o.link { println!("    {l:.3?}"); }
                if wish.purpose == ask::Purpose::Metal {
                    for m in METALS { for away in [1.0, 3.0, 6.0, 12.0] {
                        let [h, r] = over_metal(c, m, away, wish.hertz).unwrap();
                        print!("    {} {away} mm {:+.1} % {:+.2} ohm", m.name, (h / v.henries - 1.0) * 100.0, r - v.ohms_there);
                    } println!(); }
                }
                for n in &o.notes { println!("    {n}"); }
            }
        }
        println!("  {:?}", start.elapsed());
    }
}
