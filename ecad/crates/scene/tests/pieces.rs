//! Each item is one piece of a sheet, so that it can be taken out or hidden.

use ecad_board::Board;

#[test]
fn items_follow_one_another() {
    let board = Board::parse(include_str!("everything.kicad_pcb")).unwrap();
    let scene = ecad_scene::build(&board);
    for sheet in &scene.sheets {
        let (mut bars, mut triangles) = (0, 0);
        for item in 0..scene.items.len() as u32 {
            let (b, t) = (sheet.bars_of(item), sheet.triangles_of(item));
            assert_eq!((b.start, t.start), (bars, triangles), "{item} on {:?}", sheet.surface);
            assert!(sheet.bars[b.clone()].iter().all(|bar| bar.item == item));
            let corners = &sheet.indices[t.start * 3..t.end * 3];
            assert!(corners.iter().all(|&i| sheet.vertices[i as usize].item == item));
            (bars, triangles) = (b.end, t.end);
        }
        assert_eq!((bars, triangles), (sheet.bars.len(), sheet.indices.len() / 3));
    }
}

/// Somebody types five thousand letters, or drags something metres away.
#[test]
fn nothing_is_too_long_or_too_far() {
    let text = include_str!("everything.kicad_pcb");
    let long = "8".repeat(5000);
    let far = |by: &str| text.replace("(xy 10 55)", &format!("(xy {by} {by})")).replace("(at 15 51 14)", &format!("(at {by} -{by} 14)"));
    let all = [
        text.replace("(suffix \"\")", &format!("(suffix \"{long}\")")).replace("(size 1.2 1)", "(size 20 20)"),
        text.replace("(gr_text \"x\"", &format!("(gr_text \"{long}\"")).replace("(size 1.2 1)", "(size 20 20)"),
        far("2147"),
        far("-2147"),
        text.replace("(text \"ABC\")", &format!("(text \"{long}\")")),
    ];
    for (i, text) in all.iter().enumerate() {
        let board = Board::parse(text).unwrap_or_else(|e| panic!("{i}: {e}"));
        assert!(!ecad_scene::build(&board).items.is_empty(), "{i}");
    }
}
