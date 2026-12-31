//! Writes the device of the tests as files to try things on: `cargo run -p ecad-enclosure --example device FOLDER`.
//! Its micro USB opening is half a millimetre too far to the right, and a part is too tall for the lid.

#[path = "../tests/common/mod.rs"]
mod common;

use common::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    std::fs::create_dir_all(&folder)?;
    let mut parts = parts();
    let two = "(pad \"1\" smd rect (at -2 0) (size 2 2) (layers \"F.Cu\")) (pad \"2\" smd rect (at 2 0) (size 2 2) (layers \"F.Cu\"))";
    parts.push(footprint("Own:CP_Elec_6.3", "C1", [30.0, 18.0], 0.0, [-3.0, -3.0, 3.0, 3.0], 10.8, two));
    std::fs::write(folder.join("device.kicad_pcb"), text_with(&parts))?;
    let mut openings = openings();
    openings[3].at[0] += 0.5;
    let case: Vec<(String, ecad_solid::Solid)> = turned(bodies(&openings, 0.5), [12.0, 3.0, 0.0]).into_iter().map(|(n, s)| (n.to_owned(), s)).collect();
    std::fs::write(folder.join("case.step"), step(&case))?;
    Ok(())
}
