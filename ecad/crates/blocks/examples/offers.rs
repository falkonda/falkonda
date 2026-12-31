//! Shows the supplies that are offered for some words, and with a folder as the last one puts the first of them on a page there.
//! `cargo run -p ecad-blocks --example offers -- "12V battery, 5V at 3A, quiet" "usb to 3.3V 500mA"`

use ecad_blocks::ready::{offers, read};

fn main() {
    for words in std::env::args().skip(1) {
        println!("\n{words}");
        let found = read(&words).unwrap_or(Err("not about a supply".into())).and_then(|(ask, wish)| offers(ask, wish));
        match found {
            Err(why) => println!("  {why}"),
            Ok(all) => {
                for o in all {
                    let f = o.figures;
                    println!("  {:<12} {} [{}]", o.chip, o.ready.summary, o.best.join(", "));
                    println!(
                        "     {:.2} W, {:.0} °C, ripple {:.1} mV out {:.0} mV in, {:.0} mm², {} parts, price {}",
                        f.loss, f.hot, 1e3 * f.ripple, 1e3 * f.input_ripple, f.area, f.parts, f.price_class()
                    );
                    for n in &o.ready.notes {
                        println!("       {:<20} {}: {}", n.value, n.role, n.why);
                    }
                }
            }
        }
    }
}
