//! Makes a board one on metal, or one of glass and epoxy again.

use crate::rules::AREA;
use crate::{MASK, Metal};
use ecad_board::{Board, Layer, set_mask_color, set_stackup, stack_word};
use ecad_geom::MM;
use ecad_sexpr::Doc;

fn number(v: f64) -> String {
    let text = format!("{v:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The same board made of this, with a solder mask in this colour. White throws the light back, and is what factories
/// have for it. Boards with inner layers stay as they are, as nobody can say what is to become of them.
pub fn make(board: &Board, metal: &Metal, mask: Option<&str>) -> Result<Board, String> {
    if board.layers.iter().any(|l| l.layer.is_copper() && !l.layer.is_outer_copper()) {
        return Err("The board has inner layers. A board on aluminium has one layer of copper".to_owned());
    }
    let core = metal.thickness - metal.copper - metal.insulation;
    if core < 0.2 || metal.insulation <= 0.0 || metal.conducts <= 0.0 || metal.copper <= 0.0 {
        return Err("The insulation and the copper leave no room for the aluminium".to_owned());
    }
    let mut doc = board.doc.clone();
    let has = |doc: &Doc, l: Layer| {
        let mut all = doc.find(doc.root(), "layers").into_iter().flat_map(|n| doc.args(n));
        all.any(|n| doc.arg(n, 0).is_some_and(|a| doc.text(a) == l.name()))
    };
    let own = |doc: &Doc, l: Layer, kind: &str, rest: &str| match has(doc, l) {
        true => format!(" (layer \"{}\" (type \"{kind}\"){rest})", l.name()),
        false => String::new(),
    };
    let coat = |height: f64| format!(" (thickness {}) (material \"Epoxy\") (epsilon_r 3.8) (loss_tangent 0.02)", number(height));
    let finish = stack_word(&doc, None, "copper_finish").filter(|f| f != "None").unwrap_or_else(|| "HAL lead-free".to_owned());
    let old = stack_word(&doc, Some(Layer::F_MASK), "color");
    let text = [
        "(stackup".to_owned(),
        own(&doc, Layer::F_SILK, "Top Silk Screen", ""),
        own(&doc, Layer::F_PASTE, "Top Solder Paste", ""),
        own(&doc, Layer::F_MASK, "Top Solder Mask", &coat(MASK)),
        format!(" (layer \"F.Cu\" (type \"copper\") (thickness {}))", number(metal.copper)),
        format!(
            " (layer \"dielectric 1\" (type \"core\") (thickness {}) (material \"Thermal prepreg {} W/mK\") (epsilon_r 4.2) (loss_tangent 0.02) \
             addsublayer (thickness {}) (material \"Al\") (epsilon_r 8.7) (loss_tangent 0.001))",
            number(metal.insulation),
            number(metal.conducts),
            number(core),
        ),
        // KiCad has no board with one layer. This one has no copper and no mask, which its thickness says.
        " (layer \"B.Cu\" (type \"copper\") (thickness 0))".to_owned(),
        own(&doc, Layer::B_MASK, "Bottom Solder Mask", " (thickness 0)"),
        own(&doc, Layer::B_PASTE, "Bottom Solder Paste", ""),
        own(&doc, Layer::B_SILK, "Bottom Silk Screen", ""),
        format!(" (copper_finish \"{finish}\") (dielectric_constraints no))"),
    ];
    let thickness = (metal.thickness * f64::from(MM)).round() as i32;
    set_stackup(&mut doc, &text.concat(), thickness).map_err(|e| e.to_string())?;
    let color = mask.map(str::to_owned).or(old).unwrap_or_else(|| "White".to_owned());
    set_mask_color(&mut doc, thickness, &color).map_err(|e| e.to_string())?;
    Board::open_as(&board.path, doc.write(Default::default())).map_err(|e| e.to_string())
}

/// The same board without metal: nothing says any more what it is made of, so that it gets what is usual, and
/// the area over its back is gone.
pub fn unmake(board: &Board) -> Result<Board, String> {
    let mut doc = board.doc.clone();
    if let Some(setup) = doc.find(doc.root(), "setup") {
        doc.remove_where(setup, |doc, n| doc.head(n) == Some("stackup"));
    }
    let root = doc.root();
    let areas: Vec<_> = board.zones.iter().filter(|z| z.keepout.is_some() && z.name == AREA).map(|z| z.node).collect();
    areas.into_iter().for_each(|n| {
        doc.remove(root, n);
    });
    Board::open_as(&board.path, doc.write(Default::default())).map_err(|e| e.to_string())
}
