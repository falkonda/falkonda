//! A board that is larger than any real one, to see what gives way first.

use std::fmt::Write;
use std::io;
use std::path::Path;

/// Each part has this many pieces of track.
const TRACKS: usize = 20;

/// Resistors in rows, all in one long chain, with ground on the back.
pub fn write(parts: usize, file: &Path) -> io::Result<()> {
    std::fs::write(file, text(parts).map_err(io::Error::other)?)
}

fn text(parts: usize) -> Result<String, std::fmt::Error> {
    let across = (parts as f64).sqrt().ceil() as usize;
    let mut s = String::from(
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\")\n\
         (general (thickness 1.6)) (paper \"A0\")\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (1 \"F.Mask\" user) (3 \"B.Mask\" user)\n\
         (25 \"Edge.Cuts\" user) (31 \"F.CrtYd\" user) (35 \"F.Fab\" user) (13 \"F.Paste\" user))\n(net 0 \"\")\n(net 1 \"GND\")\n",
    );
    for i in 0..=parts {
        writeln!(s, "(net {} \"/N{i}\")", i + 2)?;
    }
    let place = |i: usize| (10.0 + (i % across) as f64 * 4.0, 10.0 + (i / across) as f64 * 4.0);
    for i in 0..parts {
        let (x, y) = place(i);
        writeln!(
            s,
            "(footprint \"R:R_0402\" (layer \"F.Cu\") (at {x} {y})\n\
             (property \"Reference\" \"R{}\" (at 0 -1 0) (layer \"F.SilkS\") (effects (font (size 0.6 0.6) (thickness 0.1))))\n\
             (property \"Value\" \"10k\" (at 0 1 0) (layer \"F.Fab\") (effects (font (size 0.6 0.6) (thickness 0.1)))) (attr smd)\n\
             (fp_rect (start -0.9 -0.5) (end 0.9 0.5) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))\n\
             (pad \"1\" smd roundrect (at -0.5 0) (size 0.5 0.6) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.25) (net {} \"/N{i}\"))\n\
             (pad \"2\" smd roundrect (at 0.5 0) (size 0.5 0.6) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.25) (net {} \"/N{}\")))",
            i + 1,
            i + 2,
            i + 3,
            i + 1
        )?;
        if (i + 1) % across == 0 {
            continue;
        }
        // A staircase to the next one.
        let (from, to) = (x + 0.5, x + 3.5);
        let step = (to - from) / TRACKS as f64;
        for t in 0..TRACKS {
            let at = |t: usize| (from + step * t as f64, y + if t == 0 || t == TRACKS { 0.0 } else { 0.2 * (t % 2) as f64 });
            let ((ax, ay), (bx, by)) = (at(t), at(t + 1));
            writeln!(s, "(segment (start {ax:.4} {ay:.4}) (end {bx:.4} {by:.4}) (width 0.2) (layer \"F.Cu\") (net {}))", i + 3)?;
        }
    }
    let end = 10.0 + across as f64 * 4.0;
    writeln!(s, "(gr_rect (start 5 5) (end {end} {end}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))")?;
    writeln!(
        s,
        "(zone (net 1) (net_name \"GND\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)\n\
         (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts (xy 5 5) (xy {end} 5) (xy {end} {end}) (xy 5 {end}))))\n)"
    )?;
    Ok(s)
}
