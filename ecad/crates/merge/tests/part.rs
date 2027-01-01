//! Two people change the same symbol or footprint of a library.

use ecad_merge::{Merged, Winner, merge, told};
use ecad_sexpr::Doc;

const SYMBOL: &str = r#"(kicad_symbol_lib (version 20251024) (generator "x")
  (symbol "REG" (property "Reference" "U" (at 0 5 0)) (property "Value" "REG" (at 0 -5 0))
    (symbol "REG_0_1" (rectangle (start -5 5) (end 5 -5)) (polyline (pts (xy 0 0) (xy 1 1))) (polyline (pts (xy 2 2) (xy 3 3))))
    (symbol "REG_1_1"
      (pin passive line (at -7 2 0) (length 2) (name "IN") (number "1"))
      (pin passive line (at 7 2 180) (length 2) (name "OUT") (number "2"))
      (pin passive line (at 0 -7 90) (length 2) (name "GND") (number "3")))))"#;

const PADS: &str = r#"(footprint "SOT" (version 20251024) (generator "x") (layer "F.Cu")
  (property "Reference" "REF**" (at 0 -3) (uuid "a"))
  (fp_line (start -1 -1) (end 1 -1) (layer "F.SilkS") (uuid "b"))
  (fp_line (start -1 1) (end 1 1) (layer "F.SilkS") (uuid "c"))
  (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu") (uuid "d"))
  (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu") (uuid "e")))"#;

fn both(base: &str, mine: &str, theirs: &str) -> Merged {
    let name = if base == PADS { "a.kicad_mod" } else { "a.kicad_sym" };
    let m = merge(name, base, mine, theirs, Winner::Mine).unwrap();
    let other = merge(name, base, theirs, mine, Winner::Theirs).unwrap();
    assert_eq!(m.clashes.len(), other.clashes.len());
    m
}

fn flat(m: &Merged) -> String {
    m.text.split_whitespace().collect::<Vec<_>>().join(" ").replace(" )", ")")
}

fn words(old: &str, new: &str) -> Vec<String> {
    told(&Doc::parse(old).unwrap(), &Doc::parse(new).unwrap()).into_iter().map(String::from).collect()
}

#[test]
fn pins_go_by_their_numbers() {
    // One puts a pin before all others, one renames the third.
    let new = "(pin input line (at -7 0 0) (length 2) (name \"EN\") (number \"4\"))\n";
    let mine = SYMBOL.replace("(symbol \"REG_1_1\"\n", &format!("(symbol \"REG_1_1\"\n{new}"));
    let theirs = SYMBOL.replace("\"GND\"", "\"VSS\"").replace("(pin passive line (at 7 2 180)", "(pin power_out line (at 7 2 180)");
    let m = both(SYMBOL, &mine, &theirs);
    assert!(m.clashes.is_empty(), "{:?}", m.clashes);
    let text = flat(&m);
    for wanted in ["(name \"EN\")", "(name \"VSS\")", "(pin power_out line (at 7 2 180)", "(name \"IN\")"] {
        assert_eq!(text.matches(wanted).count(), 1, "{wanted} in {text}");
    }
    assert_eq!(text.matches("(pin ").count(), 4);
}

#[test]
fn drawings_go_by_how_they_look() {
    // One takes the first line out, one bends the second.
    let mine = SYMBOL.replace("(polyline (pts (xy 0 0) (xy 1 1)))", "");
    let theirs = SYMBOL.replace("(xy 3 3)", "(xy 3 4)");
    let m = both(SYMBOL, &mine, &theirs);
    assert!(m.clashes.is_empty(), "{:?}", m.clashes);
    assert!(flat(&m).contains("(xy 3 4)") && !flat(&m).contains("(xy 1 1)"));
    // Each draws a new one: both stay, and one that is the same comes once.
    let line = |y: u32| format!("(polyline (pts (xy 9 9) (xy 9 {y})))) (symbol \"REG_1_1\"");
    let with = |y| SYMBOL.replace(")\n    (symbol \"REG_1_1\"", &line(y));
    let m = both(SYMBOL, &with(1), &with(2));
    assert!(m.clashes.is_empty() && flat(&m).matches("(polyline").count() == 4, "{}", m.text);
    assert_eq!(flat(&both(SYMBOL, &with(1), &with(1).replace("\"IN\"", "\"VIN\""))).matches("(polyline").count(), 3);
}

#[test]
fn a_program_that_gave_new_ids_changed_nothing() {
    let mine = PADS.replace("(size 1 1) (layers \"F.Cu\") (uuid \"e\")", "(size 1.2 1) (layers \"F.Cu\") (uuid \"e\")");
    let mut theirs = PADS.replace("(at -1 0)", "(at -1.1 0)");
    for (old, new) in [("a", "v"), ("b", "w"), ("c", "x"), ("d", "y"), ("e", "z")] {
        theirs = theirs.replace(&format!("(uuid \"{old}\")"), &format!("(uuid \"{new}\")"));
    }
    let m = both(PADS, &mine, &theirs);
    let text = flat(&m);
    assert!(m.clashes.is_empty(), "{:?}", m.clashes);
    assert!(text.contains("(size 1.2 1)") && text.contains("(at -1.1 0)"));
    assert_eq!((text.matches("(pad ").count(), text.matches("(fp_line").count()), (2, 2), "{text}");
    assert_eq!(words(PADS, &theirs), ["pad 1 moved"]);
}

#[test]
fn what_both_changed_is_told_by_name() {
    let m = both(SYMBOL, &SYMBOL.replace("\"IN\"", "\"VIN\""), &SYMBOL.replace("\"IN\"", "\"VCC\""));
    let all: Vec<_> = m.clashes.iter().map(|c| format!("{}: {} or {}", c.what.english(), c.mine.english(), c.theirs.english())).collect();
    assert_eq!(all, ["pin 1: name: VIN or VCC"]);
    // Two new pins of one number: one of them stays, and that is told.
    let pin = |name: &str| SYMBOL.replace("(symbol \"REG_1_1\"\n", &format!("(symbol \"REG_1_1\"\n(pin input line (at -7 0 0) (length 2) (name \"{name}\") (number \"4\"))\n"));
    let m = both(SYMBOL, &pin("EN"), &pin("FB"));
    assert_eq!(m.clashes.len(), 1);
    assert_eq!(m.clashes[0].what, "pin 4");
    assert_eq!(flat(&m).matches("(number \"4\")").count(), 1);
}

#[test]
fn two_parts_of_one_name_are_not_mixed() {
    let other = SYMBOL.replace("(name \"GND\") (number \"3\")", "(name \"GND\") (number \"5\")");
    let m = merge("a.kicad_sym", "", SYMBOL, &other, Winner::Theirs).unwrap();
    assert_eq!((m.text.as_str(), m.clashes.len()), (other.as_str(), 1));
}

#[test]
fn changes_are_told_in_words() {
    let new = SYMBOL.replace("\"IN\"", "\"VIN\"").replace("(at 7 2 180)", "(at 7 3 180)").replace("(xy 3 3)", "(xy 3 4)")
        .replace("(pin passive line (at 0 -7 90)", "(pin power_in line (at 0 -7 90)")
        .replace("(property \"Value\" \"REG\"", "(property \"Datasheet\" \"a.pdf\" (at 0 0 0)) (property \"Value\" \"REG2\"");
    let want = [
        "Datasheet is new: a.pdf", "Value: REG2 instead of REG", "drawing changed", "pin 1: name: VIN instead of IN",
        "pin 2 moved", "pin 3: power_in instead of passive",
    ];
    assert_eq!(words(SYMBOL, &new), want);
    assert!(words(SYMBOL, SYMBOL).is_empty());
    let gone = words(PADS, &PADS.replace("(pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\") (uuid \"e\"))", ""));
    assert_eq!(gone, ["pad 2 is gone"]);
}

/// Newer files say more about the same symbol, and in other words.
#[test]
fn another_way_to_write_a_file_is_no_change() {
    let old = r#"(kicad_symbol_lib (version 20231120) (symbol "R" (pin_numbers hide) (pin_names (offset 0) hide)
        (in_bom yes) (on_board yes)
        (property "Reference" "R" (at 0 0 0) (effects (font (size 1.27 1.27))))
        (property "Footprint" "" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
        (property "Datasheet" "~" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
        (symbol "R_1_1" (pin passive line (at 0 5.08 270) (length 2.54)
            (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27))))))))"#;
    let new = r#"(kicad_symbol_lib (version 20251024) (symbol "R" (pin_numbers (hide yes)) (pin_names (offset 0) (hide yes))
        (exclude_from_sim no) (in_bom yes) (on_board yes) (in_pos_files yes) (duplicate_pin_numbers_are_jumpers no)
        (property "Reference" "R" (at 0 0 0) (show_name no) (do_not_autoplace no) (effects (font (size 1.27 1.27))))
        (property "Footprint" "" (at 0 0 0) (show_name no) (hide yes) (effects (font (size 1.27 1.27))))
        (property "Datasheet" "" (at 0 0 0) (hide yes) (effects (font (size 1.27 1.27))))
        (symbol "R_1_1" (pin passive line (at 0 5.08 270) (length 2.54)
            (name "" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27))))))
        (embedded_fonts no)))"#;
    let doc = |text: &str| ecad_sexpr::Doc::parse(text).unwrap();
    assert_eq!(ecad_merge::told(&doc(old), &doc(new)), [""; 0]);
    let shown = new.replacen("(show_name no) (hide yes)", "(show_name yes)", 1).replace("in_bom yes", "in_bom no");
    let told = ecad_merge::told(&doc(old), &doc(&shown));
    assert_eq!(told, ["in bom: no instead of yes", "Footprint: shown now", "Footprint: show name is new"]);
}
