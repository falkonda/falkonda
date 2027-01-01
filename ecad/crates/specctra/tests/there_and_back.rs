//! What goes out has to say what is on the board, and what comes back has to land on it.

use ecad_board::{Board, Layer, NetId};
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_sexpr::Doc;
use ecad_specctra::{design, session};

const BOARD: &str = r#"(kicad_pcb (version 20250901) (generator "t")
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
  (net 0 "") (net 1 "A B") (net 2 "/x-1")
  (gr_rect (start 100 100) (end 140 120) (stroke (width 0.1)) (fill none) (layer "Edge.Cuts"))
  (footprint "R" (layer "F.Cu") (at 110 110 90) (property "Reference" "R1" (at 0 0) (layer "F.Cu"))
    (pad "1" smd rect (at -1 0 90) (size 1 1.5) (layers "F.Cu") (net 1 "A B"))
    (pad "2" smd roundrect (at 1 0 90) (size 1 1.5) (layers "F.Cu") (roundrect_rratio 0.25) (net 2 "/x-1")))
  (footprint "J" (layer "B.Cu") (at 130 110) (property "Reference" "J-1" (at 0 0) (layer "B.Cu"))
    (pad "1" thru_hole circle (at 0 0) (size 1.7 1.7) (drill 1) (layers "*.Cu") (net 1 "A B"))
    (pad "1" thru_hole circle (at 0 2.54) (size 1.7 1.7) (drill 1) (layers "*.Cu") (net 2 "/x-1")))
  (segment (start 110 111) (end 112 111) (width 0.25) (locked yes) (layer "F.Cu") (net 1))
  (segment (start 110 109) (end 113 109) (width 0.25) (layer "F.Cu") (net 2)))"#;

fn board() -> Board {
    Board::parse(BOARD).unwrap()
}

#[test]
fn the_design_says_what_is_on_the_board() {
    let board = board();
    let rules = Rules::load(&board, &Places::new(&board));
    let d = design(&board, &rules, "a \"board\".dsn").unwrap();
    assert!(d.says.is_empty(), "{:?}", d.says);
    // A quote alone stands at `string_quote`, which our own reader can't take.
    let text = d.text.replace("(string_quote \")", "");
    let doc = Doc::parse(&text).unwrap();
    let root = doc.root();
    assert_eq!(doc.head(root), Some("pcb"));
    let network = doc.find(root, "network").unwrap();
    let nets: Vec<String> = doc.find_all(network, "net").map(|n| doc.raw(n).to_owned()).collect();
    assert_eq!(nets.len(), 2, "{nets:?}");
    for words in [
        "(place R1 110000 -110000 front 0)",
        "(pin Pad_1 1 0 -1000)",
        "(net \"A B\" (pins R1-1 part_1-1))",
        "(net \"/x-1\" (pins R1-2 part_1-pad_1))",
        "(shape (circle F.Cu 1700)) (shape (circle B.Cu 1700))",
        "(via \"Via[0-1]_600:300_um\")",
        "(wire (path F.Cu 250 110000 -111000 112000 -111000) (net \"A B\") (type fix))",
        "(wire (path F.Cu 250 110000 -109000 113000 -109000) (net \"/x-1\") (type route))",
        "(use_via \"Via[0-1]_600:300_um\")",
    ] {
        assert!(d.text.contains(words), "{words} in\n{}", d.text);
    }
}

#[test]
fn without_an_edge_there_is_no_design() {
    let board = Board::parse(&BOARD.replace("Edge.Cuts\"))", "F.Cu\"))")).unwrap();
    let rules = Rules::load(&board, &Places::new(&board));
    assert!(design(&board, &rules, "a").is_err_and(|e| e.contains("outline")));
}

const ROUTES: &str = r#"(session a (base_design a.dsn) (routes (resolution um 10) (parser (host_cad "x"))
  (network_out
    (net "A B"
      (wire (path F.Cu 2500 1100000 -1110000 1120000 -1110000))
      (wire (path F.Cu 2500 1120000 -1110000 1200003 -1110000))
      (via "Via[0-1]_600:300_um" 1200003 -1110000)
      (wire (path B.Cu 2500 1200003 -1110000 1299996 -1100004)))
    (net /x-1 (wire (path F.Cu 2500 1100000 -1090000 1150000 -1090000)))
    (net gone (wire (path F.Cu 2500 0 0 1 1))))))"#;

#[test]
fn tracks_come_back() {
    let mut board = board();
    let s = session(&board, &Rules::load(&board, &Places::new(&board)), ROUTES).unwrap();
    assert_eq!(s.says, ["1 nets of it are not on this board, such as gone"]);
    // The locked one is there already.
    assert_eq!((s.copper.tracks.len(), s.copper.vias.len()), (3, 1));
    let end = s.copper.tracks.iter().find(|t| t.layer == Layer::B_CU).unwrap().b;
    assert_eq!([end.x, end.y], [130_000_000, 110_000_000], "it ends in the middle of the pad");
    let before = board.clone();
    board.edit("Tracks", |e| s.put(e, &before)).unwrap();
    assert_eq!((board.tracks.len(), board.vias.len()), (4, 1));
    assert_eq!(board.tracks.iter().filter(|t| t.locked).count(), 1);
    assert!(board.tracks.iter().all(|t| t.net != NetId::NONE));
}

#[test]
fn what_does_not_belong_here_is_refused() {
    let board = board();
    for (text, says) in [
        ("(kicad_pcb)", "no session"),
        ("(session a)", "no tracks"),
        ("nothing", ""),
        (&ROUTES.replace("F.Cu", "In7.Cu"), "no layer In7.Cu"),
        (&ROUTES.replace("Via[0-1]_600:300_um", "VIA1"), "VIA1"),
        (&ROUTES.replace("Via[0-1]", "Via[0-9]"), "fewer layers"),
        (&ROUTES.replace("um 10)", "foot 10)"), "foot"),
        (&ROUTES.replace("1200003", "99999999999"), "metres"),
    ] {
        let said = session(&board, &Rules::load(&board, &Places::new(&board)), text).err().unwrap_or_else(|| panic!("{text}"));
        assert!(said.contains(says), "{said} for {says}");
    }
}

#[test]
fn thin_tracks_are_told() {
    let board = board();
    let rules = Rules::load(&board, &Places::new(&board));
    let s = session(&board, &rules, &ROUTES.replace("F.Cu 2500 1120000", "F.Cu 1000 1120000")).unwrap();
    assert!(s.says.iter().any(|s| s.starts_with("1 tracks are thinner")), "{:?}", s.says);
}
