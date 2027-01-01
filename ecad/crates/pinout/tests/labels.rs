//! What stands at the pins, and that nothing of it lies on something else.

use ecad_board::Board;
use ecad_geom::Pt;
use ecad_pinout::{Kind, Seen, draw, labels, plugs, png, svg};

/// A chip in the middle, a plug with five pins at the left edge and one with two rows at the bottom.
fn board() -> Board {
    let pad = |n: usize, x: f64, y: f64, net: &str, pin: &str| {
        format!("(pad \"{n}\" thru_hole circle (at {x} {y}) (size 1.7 1.7) (drill 1) (layers \"*.Cu\") (net \"{net}\") (pinfunction \"{pin}\"))")
    };
    let part = |name: &str, lib: &str, value: &str, x: f64, y: f64, pads: String| {
        format!("(footprint \"{lib}\" (layer \"F.Cu\") (at {x} {y}) (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.Cu\")) (property \"Value\" \"{value}\" (at 0 0) (layer \"F.Cu\")) {pads})")
    };
    let nets = ["GND", "+3V3", "/bus/SDA", "Net-(U1-IO5)", "unconnected-(J1-Pin_5-Pad5)"];
    let first: String = nets.iter().enumerate().map(|(i, n)| pad(i + 1, 0.0, 2.54 * i as f64, n, &format!("Pin_{}", i + 1))).collect();
    let chip: String = [("GND", "GND"), ("+3V3", "VDD"), ("/bus/SDA", "GPIO21/SDA_3"), ("Net-(U1-IO5)", "IO5"), ("A", "A"), ("B", "B"), ("C", "C"), ("D", "D")]
        .iter()
        .enumerate()
        .map(|(i, (n, p))| pad(i + 1, 1.27 * i as f64, 0.0, n, p))
        .collect();
    let second: String = (0..10).map(|i| pad(i + 1, 2.54 * (i / 2) as f64, 2.54 * (i % 2) as f64, ["A", "B", "C", "D", "GND"][i % 5], "")).collect();
    let text = format!(
        "(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) {}{}{})",
        part("J1", "Connector:Header", "Programming", 2.0, 10.0, first),
        part("U1", "Package:SO", "MCU", 20.0, 20.0, chip),
        part("J2", "Connector:Header2", "Conn_02x05", 20.0, 34.0, second),
    );
    Board::parse(&text).unwrap()
}

#[test]
fn a_pin_is_called_as_its_net_and_tells_the_pin_of_the_chip() {
    let board = board();
    assert_eq!(plugs(&board), ["J1", "J2"]);
    let all = labels(&board, &["J1".to_owned()]).unwrap();
    let said: Vec<_> = all.iter().map(|l| (l.number.as_str(), l.name.as_str(), l.also.as_deref(), l.kind)).collect();
    assert_eq!(
        said,
        [
            ("1", "GND", None, Kind::Ground),
            ("2", "+3V3", None, Kind::Supply),
            ("3", "SDA", Some("GPIO21"), Kind::Signal),
            ("4", "U1 IO5", None, Kind::Signal),
            ("5", "not connected", None, Kind::Nothing),
        ]
    );
    assert_eq!(all[0].title, "J1 Programming");
    assert_eq!(labels(&board, &["J2".to_owned()]).unwrap()[0].title, "J2");
    assert_eq!(labels(&board, &["J9".to_owned()]), Err("J9".to_owned()));
}

#[test]
fn labels_lie_beside_the_board_and_not_on_each_other() {
    let board = board();
    let all = labels(&board, &plugs(&board)).unwrap();
    let size = [800usize, 800];
    let rgba = vec![200u8; size[0] * size[1] * 4];
    let at = |p: Pt| [p.x as f32 / 1e6 * 20.0, p.y as f32 / 1e6 * 20.0];
    let seen = Seen { rgba: &rgba, size, at: &at };
    let d = draw(&all, &seen);
    // Boxes are the thick lines. Each but its own light edge lies free of all others.
    let boxes: Vec<[f32; 4]> = d.lines.iter().filter(|l| l.width > 12.0).map(|l| {
        let half = l.width / 2.0;
        let (a, b) = (l.points[0], l.points[1]);
        [a[0].min(b[0]) - half, a[1].min(b[1]) - half, a[0].max(b[0]) + half, a[1].max(b[1]) + half]
    }).collect();
    let is_same = |a: &[f32; 4], b: &[f32; 4]| (a[0] - b[0]).abs() < 2.0 && (a[1] - b[1]).abs() < 2.0;
    for (i, a) in boxes.iter().enumerate() {
        for b in boxes[i + 1..].iter().filter(|b| !is_same(a, b)) {
            assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "{a:?} {b:?}");
        }
        assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[2] <= d.size[0] as f32 && a[3] <= d.size[1] as f32, "{a:?}");
        // J1 is at the left and J2 at the bottom, so nothing lies over the board.
        assert!(a[2] <= d.board[0] || a[1] >= d.board[1] + 800.0, "{a:?} {:?}", d.board);
    }
    assert_eq!(d.words.len(), all.len() + 2);
    assert!(png(&d, &seen, None).unwrap().starts_with(b"\x89PNG"));
    let drawing = svg(&d, &seen, "a <board>").unwrap();
    assert!(drawing.contains("a &lt;board&gt;") && drawing.contains("SDA, GPIO21") && drawing.contains(ecad_pinout::MARK));
}
