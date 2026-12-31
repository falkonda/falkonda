//! Writes the device of the tests as files to try things on: `cargo run -p ecad-enclosure --example device FOLDER`.
//! Its micro USB opening is half a millimetre too far to the right, and a part is too tall for the lid.

#[path = "../tests/common/mod.rs"]
mod common;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).ok_or("which folder?")?;
    common::write(std::path::Path::new(&folder), 0.5)?;
    Ok(())
}
