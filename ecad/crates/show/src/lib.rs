//! A design as one page for any browser, for whoever has no program for boards: every sheet of the schematic and the
//! board, to move around in, to search, and to follow a net from one to the other. It needs no network, so it can lie on
//! a web server, in a mail or beside the files of a project.
//!
//! What comes from the design lies in the page as data and is written as plain text, as in `ecad_hand`.

mod views;

pub use views::{Layer, Part, Shape, Show, View};

/// What is in every such page, so that one of ours can be told from other files.
pub const MARK: &str = "<meta name=\"generator\" content=\"Falkonda, page to look at\">";

/// The page for a browser.
pub fn write(show: &Show) -> String {
    let own = ecad_hand::Page {
        body: include_str!("page.html"),
        style: include_str!("page.css"),
        script: include_str!("page.js"),
        mark: MARK,
    };
    own.with(&show.name, show)
}
