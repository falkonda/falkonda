//! Prints footprints of the libraries as the search for parts sees them.
fn main() {
    let word = std::env::args().nth(1).expect("part of a name");
    for s in ecad_photo::parts::shapes() {
        if s.id.contains(&word) || s.alike.iter().any(|a| a.contains(&word)) {
            println!("{} ({} alike) rare {:.2}, {} points of print", s.id, s.alike.len(), s.rare, s.print.len());
            s.pads.iter().for_each(|p| println!("    {p:.2?}"));
        }
    }
}
