//! The files that autorouters of other programs read and write: Specctra's design file (`.dsn`) and session (`.ses`).
//!
//! Each part is written as it lies on the board, with its own image and never turned or mirrored. So the other program has
//! nothing to turn, and can't do it differently. Distances that only some things need (the edge, holes) are put into the
//! forbidden areas, as the format knows one distance for each class of nets.

mod design;
mod session;

pub use design::{Design, design};
pub use session::{Session, session};

use ecad_geom::Nm;

/// Names go between quotes, and a quote inside of one would end it.
fn word(name: &str) -> String {
    name.chars().map(|c| if c == '"' || c.is_control() { '_' } else { c }).collect()
}

/// In micrometres, as exact as the board.
fn um(v: Nm) -> String {
    let (sign, v) = (if v < 0 { "-" } else { "" }, v.unsigned_abs());
    match v % 1000 {
        0 => format!("{sign}{}", v / 1000),
        rest => format!("{sign}{}.{rest:03}", v / 1000).trim_end_matches('0').to_owned(),
    }
}

/// How a via is called: its layers, its width and its hole.
fn via_name(layers: [usize; 2], width: Nm, drill: Nm) -> String {
    format!("Via[{}-{}]_{}:{}_um", layers[0], layers[1], um(width), um(drill))
}

/// Layers, width and hole from such a name.
fn via_of(name: &str) -> Option<([usize; 2], Nm, Nm)> {
    let (layers, sizes) = name.strip_prefix("Via[")?.split_once("]_")?;
    let (from, to) = layers.split_once('-')?;
    let (width, drill) = sizes.strip_suffix("_um")?.split_once(':')?;
    let nm = |t: &str| t.parse::<f64>().ok().map(|v| ecad_geom::round(v * 1000.0)).filter(|v| *v > 0);
    Some(([from.parse().ok()?, to.parse().ok()?], nm(width)?, nm(drill)?))
}
