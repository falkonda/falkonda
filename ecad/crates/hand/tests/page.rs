use ecad_board::Board;
use ecad_hand::{Plan, Step, page, write};

/// A part of two pads or more, in a row.
fn part(name: &str, value: &str, footprint: &str, place: &str, side: &str, pads: usize, more: &str) -> String {
    let front = side == "F";
    let row: String = (0..pads)
        .map(|i| {
            let layers = format!("\"{side}.Cu\" \"{side}.Mask\"");
            format!("(pad \"{}\" smd rect (at {} 0) (size 0.8 1) (layers {layers}) (net \"N{i}\"))", i + 1, i as f64 * 1.5)
        })
        .collect();
    let mirror = if front { "" } else { "(justify mirror)" };
    let width = (pads as f64 - 1.0) * 1.5;
    format!(
        "(footprint \"{footprint}\" (layer \"{side}.Cu\") (uuid \"id-{name}\") (at {place})
           (property \"Reference\" \"{name}\" (at 0 0 0) (layer \"{side}.Fab\") (effects (font (size 1 1) (thickness 0.15)) {mirror}))
           (property \"Value\" \"{value}\" (at 0 0 0) (layer \"{side}.Fab\") (effects (font (size 1 1) (thickness 0.15)) {mirror}))
           (fp_rect (start 0 -0.6) (end {width} 0.6) (stroke (width 0.1) (type solid)) (fill no) (layer \"{side}.Fab\"))
           {row} {more})"
    )
}

fn board(parts: &[String]) -> Board {
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))
           (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (25 \"Edge.Cuts\" user) (35 \"F.Fab\" user) (33 \"B.Fab\" user))
           (gr_rect (start 10 10) (end 50 40) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")) {})",
        parts.concat()
    );
    Board::parse(&text).unwrap()
}

/// The names of the parts of each line, with its step.
fn lines(plan: &Plan, variant: usize) -> Vec<(Step, String, Vec<&str>)> {
    let names = |l: &ecad_hand::Line| l.parts.iter().map(|p| plan.parts[*p].name.as_str()).collect();
    plan.variants[variant].lines.iter().map(|l| (l.step, l.value.clone(), names(l))).collect()
}

#[test]
fn parts_that_are_the_same_share_a_line() {
    let b = board(&[
        part("R10", "10k", "R:R_0603", "20 20", "F", 2, "(attr smd)"),
        part("R2", "10k", "R:R_0603", "20 25", "B", 2, "(attr smd)"),
        part("D1", "red", "LED:LED_0603", "30 20 90", "F", 2, "(attr smd)"),
        part("R3", "10k", "R:R_0603", "20 30", "F", 2, "(attr smd dnp)"),
        part("X1", "", "x:logo", "20 35", "F", 0, "(attr exclude_from_pos_files exclude_from_bom)"),
    ]);
    let plan = Plan::new(&b, "a", "2026-12-31");
    let mut all = lines(&plan, 0);
    all.sort();
    assert_eq!(
        all,
        [
            (Step::Flat, "10k".to_owned(), vec!["R2", "R10"]),
            (Step::Flat, "red".to_owned(), vec!["D1"]),
            (Step::Not, "10k".to_owned(), vec!["R3"]),
        ]
    );
    assert_eq!(plan.count(), [3, 1]);
    let of = |name: &str| plan.parts.iter().find(|p| p.name == name).unwrap();
    assert_eq!((of("R10").side, of("R2").side), (0, 1));
    assert_eq!(of("R10").at, [20.0, -20.0, 0.0]);
    // From the corner of the board, in micrometres.
    assert_eq!(of("R10").pads[1].at, [11_500, 10_000]);
    assert_eq!(plan.nets[of("R10").pads[1].net as usize], "N1");
    assert_eq!((of("R10").sign.as_str(), of("D1").sign.as_str(), of("D1").first.as_slice()), ("", "K", &[0][..]));
    assert!(of("D1").says.contains("only what is usual"), "{}", of("D1").says);
}

#[test]
fn pads_below_a_body_need_hot_air_however_it_is_turned() {
    let chip = |name: &str, turn: u32, pad: &str| {
        let legs: String = (0..4)
            .map(|i| format!("(pad \"{}\" smd rect (at {} {} {turn}) (size 0.6 0.3) (layers \"F.Cu\"))", i + 1, if i < 2 { -1.6 } else { 1.6 }, if i % 2 == 0 { -1.0 } else { 1.0 }))
            .collect();
        format!(
            "(footprint \"x:chip\" (layer \"F.Cu\") (uuid \"{name}\") (at 30 {} {turn}) (attr smd)
              (property \"Reference\" \"{name}\" (at 0 0 0) (layer \"F.Fab\"))
              (property \"Value\" \"{name}\" (at 0 0 0) (layer \"F.Fab\"))
              (fp_rect (start -1.5 -1.5) (end 1.5 1.5) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.Fab\")) {legs} {pad})",
            if name == "U1" { 20 } else { 30 }
        )
    };
    let below = |turn: u32| format!("(pad \"5\" smd rect (at 0 0 {turn}) (size 1.8 1.8) (layers \"F.Cu\"))");
    for turn in [0, 45, 90] {
        let plan = Plan::new(&board(&[chip("U1", turn, &below(turn)), chip("U2", turn, "")]), "a", "");
        let steps: Vec<_> = lines(&plan, 0).into_iter().map(|(s, v, _)| (s, v)).collect();
        assert_eq!(steps, [(Step::Hot, "U1".to_owned()), (Step::Flat, "U2".to_owned())], "{turn}°");
        assert_eq!(plan.parts[0].sign, "1");
    }
}

#[test]
fn each_variant_has_its_own_values_and_empty_places() {
    let b = board(&[
        part("R1", "10k", "R:R_0603", "20 20", "F", 2, "(attr smd) (variant (name \"Lite\") (dnp yes)) (variant (name \"Pro\") (field (name \"Value\") (value \"22k\")))"),
        part("R2", "10k", "R:R_0603", "20 25", "F", 2, "(attr smd dnp) (variant (name \"Pro\") (dnp no))"),
    ]);
    let plan = Plan::new(&b, "a", "");
    let names: Vec<&str> = plan.variants.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["", "Lite", "Pro"]);
    let line = |step, value: &str, name| (step, value.to_owned(), vec![name]);
    assert_eq!(lines(&plan, 0), [line(Step::Flat, "10k", "R1"), line(Step::Not, "10k", "R2")]);
    assert_eq!(lines(&plan, 1), [(Step::Not, "10k".to_owned(), vec!["R1", "R2"])]);
    let mut pro = lines(&plan, 2);
    pro.sort();
    assert_eq!(pro, [line(Step::Flat, "10k", "R2"), line(Step::Flat, "22k", "R1")]);

    let mut lite = b.clone();
    assert!(lite.choose_variant("Lite"));
    let plan = Plan::new(&lite, "a", "");
    assert_eq!((plan.variants.len(), plan.variants[0].name.as_str(), plan.count()), (1, "Lite", [0, 2]));
}

#[test]
fn names_of_the_design_stay_names() {
    let bad = "</script><script>alert(1)</script><!--<img src=x onerror=alert(2)>{{SCRIPT}}\u{2028}";
    let b = board(&[part("R1", bad, "R:R_0603", "20 20", "F", 2, "(attr smd)")]);
    let html = page(&b, bad, "2026-12-31");
    let plain = page(&board(&[part("R1", "10k", "R:R_0603", "20 20", "F", 2, "(attr smd)")]), "a", "2026-12-31");
    let count = |t: &str, what: &str| t.to_lowercase().matches(what).count();
    assert_eq!(count(&html, "<script"), 3);
    assert_eq!(count(&html, "</script"), 3);
    assert_eq!(count(&html, "<img"), 0);
    assert_eq!(count(&html, "<!--"), 0);
    assert_eq!(count(&html, "'use strict'"), count(&plain, "'use strict'"));
    assert!(html.contains("default-src 'none'; script-src 'sha256-"));
    assert!(!plain.contains("http://") && !plain.contains("src="), "nothing comes from elsewhere");
    // What is read out of it is what was put in.
    let data = html.split("id=\"plan\">").nth(1).unwrap().split("</script>").next().unwrap();
    let read: serde_json::Value = serde_json::from_str(data).unwrap();
    assert_eq!(read["name"], bad);
}

#[test]
fn a_board_without_anything_has_a_page() {
    let empty = Board::parse("(kicad_pcb (version 20241229) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)))").unwrap();
    let plan = Plan::new(&empty, "a", "");
    assert_eq!(plan.count(), [0, 0]);
    assert!(write(&plan).contains(ecad_hand::MARK));
}
