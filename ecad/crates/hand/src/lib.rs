//! A page for whoever puts the parts of a board on by hand: the board from both sides, the list beside it, and
//! what is done already. One file that every browser opens, without a network.
//!
//! Names come from the design, and a design can come from anywhere. So nothing of it is ever read as part of the page:
//! it lies there as data, the page writes it as plain text, and the browser is told to run this one script and
//! no other, by its sum.

mod path;
mod plan;

pub use plan::{Line, PadShape, Part, Plan, Side, Step, Variant};

use ecad_board::Board;
use sha2::{Digest, Sha256};

/// What is in every such page, so that one of ours can be told from other files.
pub const MARK: &str = "<meta name=\"generator\" content=\"Falkonda, page for soldering\">";

const PAGE: &str = include_str!("page.html");
const STYLE: &str = include_str!("page.css");
const SCRIPT: &str = include_str!("page.js");

/// The page of a board. `date` is the day on which it is made.
pub fn page(board: &Board, name: &str, date: &str) -> String {
    write(&Plan::new(board, name, date))
}

pub fn write(plan: &Plan) -> String {
    // Browsers count each end of a line as one letter, so a checkout with two would change the sums.
    let [style, script] = [STYLE, SCRIPT].map(|t| t.replace("\r\n", "\n"));
    let parts = [
        ("{{MARK}}", MARK.to_owned()),
        ("{{STYLE SUM}}", sum(&style)),
        ("{{SCRIPT SUM}}", sum(&script)),
        ("{{TITLE}}", as_text(&plan.name)),
        ("{{STYLE}}", style),
        ("{{SCRIPT}}", script),
        ("{{PLAN}}", as_data(&serde_json::to_string(plan).unwrap_or_default())),
    ];
    // Each is put in once, from the start to the end, so that a name that looks like one of them stays a name.
    let mut out = String::new();
    let mut rest = PAGE;
    while let Some((at, (word, text))) = parts.iter().filter_map(|p| Some((rest.find(p.0)?, p))).min_by_key(|p| p.0) {
        out += &rest[..at];
        out += text;
        rest = &rest[at + word.len()..];
    }
    out + rest
}

/// The sum by which the browser knows a script or a style.
fn sum(text: &str) -> String {
    format!("'sha256-{}'", ecad_paper::base64(&Sha256::digest(text.as_bytes())))
}

fn as_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// JSON that can't end the element it stands in, or begin another.
fn as_data(json: &str) -> String {
    json.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}
