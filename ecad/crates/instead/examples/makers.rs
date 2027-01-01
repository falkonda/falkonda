//! Asks for each replacement that a maker names itself whether it is found here, or why not.
use ecad_instead::{Named, StandIn, is_of, named_by_makers};

fn main() {
    let libraries = ecad_library::Libraries::for_project(std::path::Path::new("."));
    let shelf = ecad_instead::Shelf::new(libraries);
    let all: Vec<String> = shelf.ids().collect();
    for n in named_by_makers() {
        let base = n.of.trim_end_matches('*');
        let like = all.iter().filter(|id| id.split_once(':').is_some_and(|(_, name)| is_of(name, n.of)));
        let mut names: Vec<String> = like.cloned().collect();
        names.push(base.to_owned());
        let mut best: Option<(u8, String)> = None;
        for name in names {
            let Ok(part) = shelf.original(&name) else { continue };
            let (rank, says) = match shelf.check(&part, n.by) {
                Err(e) => (0, format!("?\t{e}")),
                Ok(Err(e)) => (if e.kind == ecad_instead::Reason::Missing { 1 } else { 2 }, format!("refused\t{:?}: {e}", e.kind)),
                Ok(Ok(s)) => (6 - s.way as u8, told(&s)),
            };
            if best.as_ref().is_none_or(|b| b.0 < rank) {
                best = Some((rank, format!("{} {}\t{says}", part.id, part.package)));
            }
        }
        let Named { of, by, .. } = n;
        println!("{of}\t{by}\t{}", best.map_or("\t?\tno library has the old part".to_owned(), |b| b.1));
    }
}

fn told(s: &StandIn) -> String {
    let notes: Vec<&str> = s.notes.iter().map(|n| n.text()).collect();
    format!("found\t{:?} {} {}: {}", s.way, s.id, s.footprint, notes.join("; "))
}
