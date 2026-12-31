//! Footprints that need no data sheet, as a standard or plain geometry fixes them.
//!
//! They take the place of KiCad's libraries, one library after the other. Names and the places of
//! pads are the same as there, so that designs find their parts. All else is our own: sizes come from
//! the sources that each module names, and nothing is copied from KiCad's files.

mod draw;
mod fiducial;
mod hole;
mod tie;

/// A library as folders have it.
#[derive(Clone, Debug)]
pub struct Library {
    pub name: &'static str,
    pub description: &'static str,
    /// Name and file.
    pub footprints: Vec<(String, String)>,
}

/// All of them, by name.
pub fn libraries() -> Vec<Library> {
    vec![
        Library {
            name: "Fiducial",
            description: "Marks by which machines find the board",
            footprints: fiducial::all(),
        },
        Library {
            name: "MountingHole",
            description: "Holes for screws, with and without copper",
            footprints: hole::all(),
        },
        Library {
            name: "NetTie",
            description: "Copper that joins nets at one place",
            footprints: tie::all(),
        },
    ]
}
