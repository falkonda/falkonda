//! Words lie where the lines of their letters are drawn.

use ecad_board::{Board, Layer};
use ecad_geom::Vec2;
use ecad_scene::{Surface, Word, board_words, build};

const LAYERS: &str = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (7 "B.SilkS" user))"#;

fn words(items: &str, layer: Layer) -> (Board, Vec<Word>) {
    let board = Board::parse(format!("(kicad_pcb (version 20260710) {LAYERS} {items})")).unwrap();
    let words = board_words(&board, layer);
    (board, words)
}

/// How far the drawing goes beyond the word, or the word beyond the drawing, in millimetres: to the
/// left, to the right, over the letters and under them. Seen along the word.
fn off(board: &Board, layer: Layer, word: &Word) -> [f64; 4] {
    let scene = build(board);
    let sheet = scene.sheet(Surface::Layer(layer)).unwrap();
    let bars = sheet.bars.iter().flat_map(|b| {
        let c = Vec2::new(b.center[0].into(), b.center[1].into());
        let [x, y] = b.along.map(f64::from);
        // The ends of the pen's way.
        let d = Vec2::new(x, y).scaled(1.0 - f64::from(b.radius) / x.hypot(y));
        [c + d, c - d]
    });
    let corners = sheet.vertices.iter().map(|v| Vec2::new(v.at[0].into(), v.at[1].into()));
    let level: Vec<Vec2> = bars.chain(corners).map(|p| (p - word.at).rotated(-word.angle)).collect();
    let most = |of: fn(&Vec2) -> f64| level.iter().map(of).fold(f64::MIN, f64::max) / 1e6;
    let (width, height) = (f64::from(word.width) / 1e6, f64::from(word.height) / 1e6);
    [most(|p| -p.x), most(|p| p.x) - width, most(|p| -p.y) - height, most(|p| p.y)]
}

#[test]
fn they_lie_on_their_letters_however_turned() {
    for (layer, mirror) in [(Layer::F_SILK, ""), (Layer::F_SILK, "mirror"), (Layer::B_SILK, "mirror")] {
        for justify in ["", "left bottom", "right top"] {
            for angle in [0, 30, 90, 135, 180, 270] {
                let text = format!(
                    r#"(gr_text "HE~{{LL}}EH" (at 50 40 {angle}) (layer "{}")
                    (effects (font (size 2 1.5) (thickness 0.2)) (justify {justify} {mirror})))"#,
                    layer.name()
                );
                let (board, words) = words(&text, layer);
                let [word] = &*words else { panic!("{words:?}") };
                assert_eq!(word.text, "HELLEH", "without the marks for the bar");
                let off = off(&board, layer, word);
                // Letters have a little room beside them, and the bar is above.
                let near = [(-0.4, 0.0), (-0.4, 0.0), (0.0, 0.6), (-0.1, 0.1)];
                let is_near = off.iter().zip(near).all(|(v, (a, b))| (a..=b).contains(v));
                assert!(is_near, "{off:?} at {angle}, {justify} {mirror} {}", layer.name());
            }
        }
    }
}

#[test]
fn letters_of_another_font_are_found_by_their_box() {
    // One wide block in place of the letters, 8 mm long and 2 mm high, turned by 90 degrees.
    let text = r#"(gr_text "Wide" (at 50 40 90) (layer "F.SilkS")
        (effects (font (face "Other") (size 2 2)))
        (render_cache "Wide" 90 (polygon (pts (xy 49 44) (xy 49 36) (xy 51 36) (xy 51 44)))))"#;
    let (board, words) = words(text, Layer::F_SILK);
    let off = off(&board, Layer::F_SILK, &words[0]);
    assert!(off.iter().all(|v| v.abs() < 0.01), "{off:?} {words:?}");
}

#[test]
fn everything_that_is_written_has_its_words() {
    let board = Board::parse(include_str!("everything.kicad_pcb")).unwrap();
    let on = |l| board_words(&board, l).into_iter().map(|w| w.text).collect::<Vec<_>>();
    let front = on(Layer::F_SILK);
    // Texts, boxes, tables, sizes, barcodes, and those of footprints.
    for text in ["Left text", "words 0", "Outline", "12", "12.0000 mm", "ABC", "U74", "FP", "note"] {
        assert!(front.iter().any(|t| t == text), "{text} in {front:?}");
    }
    assert!(on(Layer::B_CU).contains(&"Cut out".to_owned()));
}

#[test]
fn what_is_hidden_or_on_another_layer_is_no_word() {
    let part = r#"(footprint "a:b" (layer "F.Cu") (at 20 20)
        (property "Reference" "R1" (at 0 0) (layer "F.SilkS") (effects (font (size 1 1))))
        (property "Value" "10k" (at 0 2) (layer "F.SilkS") (hide yes) (effects (font (size 1 1)))))"#;
    let (_, front) = words(part, Layer::F_SILK);
    assert_eq!(front.iter().map(|w| &*w.text).collect::<Vec<_>>(), ["R1"]);
    assert!(words(part, Layer::B_SILK).1.is_empty());
}

#[test]
fn a_barcode_says_what_it_holds() {
    for (layer, angle) in [(Layer::F_SILK, 0), (Layer::B_SILK, 0), (Layer::B_SILK, 90)] {
        let code = format!(
            r#"(barcode (at 40 15 {angle}) (layer "{}") (size 12 8) (text "HELLO") (text_height 1.2)
            (type qr) (ecc_level L) (hide no) (knockout no))"#,
            layer.name()
        );
        let (board, words) = words(&code, layer);
        let scene = build(&board);
        let sheet = scene.sheet(Surface::Layer(layer)).unwrap();
        let word = &words[0];
        let level = |v: &ecad_scene::Vertex| {
            (Vec2::new(v.at[0].into(), v.at[1].into()) - word.at).rotated(-word.angle)
        };
        // The letters are below the code.
        let letters: Vec<Vec2> =
            sheet.vertices.iter().map(level).filter(|p| p.y > -1.4e6).collect();
        assert!(!letters.is_empty());
        let (width, room) = (f64::from(word.width), 0.3e6);
        assert!(letters.iter().all(|p| p.x > -room && p.x < width + room && p.y < room), "{word:?}");
        let left = letters.iter().map(|p| p.x).fold(f64::MAX, f64::min);
        let right = letters.iter().map(|p| p.x).fold(f64::MIN, f64::max);
        assert!(left < room && right > width - 2.0 * room, "{left} {right} {word:?}");
    }
}
