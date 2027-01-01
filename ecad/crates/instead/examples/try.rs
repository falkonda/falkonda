//! `try NAME...` prints what can stand in for parts. `try NAME=OTHER` asks about one.
fn main() {
    let libraries = ecad_library::Libraries::for_project(std::path::Path::new("."));
    let shelf = ecad_instead::Shelf::new(libraries);
    for name in std::env::args().skip(1) {
        let (name, other) = name.split_once('=').unwrap_or((&name, ""));
        let (name, package) = name.split_once('@').unwrap_or((name, ""));
        println!("== {name}");
        let part = shelf.original(name);
        let part = part.map(|p| if package.is_empty() { p } else { p.in_package(package) });
        let print = |s: &ecad_instead::StandIn| {
            println!("  {:?} {} | {} | {}", s.way, s.name, s.footprint, s.description);
            s.notes.iter().for_each(|n| println!("      {} {}", if n.is_less { "-" } else { " " }, n.text));
        };
        if !other.is_empty() {
            match part.and_then(|o| shelf.check(&o, other)) {
                Err(e) => println!("{e}"),
                Ok(Err(e)) => println!("  {other}: refused, {e}"),
                Ok(Ok(s)) => print(&s),
            }
            continue;
        }
        let begin = std::time::Instant::now();
        match part.and_then(|o| shelf.find(&o)) {
            Err(e) => println!("{e}"),
            Ok(all) => {
                let of = |w| all.iter().filter(move |s| s.way == w);
                use ecad_instead::Way::{Package, Pins, Same};
                println!("{} same, {} pins, {} package, {:?}", of(Same).count(), of(Pins).count(), of(Package).count(), begin.elapsed());
                [Same, Pins, Package].into_iter().for_each(|w| of(w).take(4).for_each(print));
            }
        }
    }
}
