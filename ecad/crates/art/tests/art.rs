use ecad_art::{Art, As, Code, End, How, Label, Needs, Palette, Seen, Unread, add, code, footprint, free_place, least_width, rows};
use ecad_barcode::{Correction, Kind};
use ecad_board::Board;
use ecad_geom::{Pt, pt};
use ecad_poly::PolySet;

const MM: i32 = 1_000_000;

fn mm2(set: &PolySet) -> f64 {
    set.area().abs() / 1e12
}

fn svg(inner: &str) -> Art {
    Art::read(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"i\" width=\"100\" height=\"50\">{inner}</svg>").as_bytes()).unwrap()
}

/// A picture as a file, from a colour for each point.
fn picture(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Art {
    let mut out = Vec::new();
    let mut file = png::Encoder::new(&mut out, width, height);
    file.set_color(png::ColorType::Rgba);
    file.set_depth(png::BitDepth::Eight);
    let all: Vec<u8> = (0..width * height).flat_map(|i| color(i % width, i / width)).collect();
    file.write_header().unwrap().write_image_data(&all).unwrap();
    Art::read(&out).unwrap()
}

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a} instead of {b}");
}

fn wide(mm: i32) -> How {
    How { width: mm * MM, ..How::default() }
}

#[test]
fn a_drawing_keeps_its_size_and_its_holes() {
    // A ring, and a square with a hole by the rule of odd and even.
    let art = svg("<circle cx='25' cy='25' r='20' fill='none' stroke='black' stroke-width='10'/><path fill-rule='evenodd' d='M50 0H100V50H50Z M60 10H90V40H60Z'/>");
    let s = art.shapes(&wide(100));
    // What is seen begins at the ring, so the drawing is as wide as from there to its end.
    let scale = 100.0 / 100.0;
    near(mm2(&s.print), (std::f64::consts::PI * (625.0 - 225.0) + 2500.0 - 900.0) * scale, 0.002);
    assert_eq!(s.print.polygons.iter().map(|p| p.holes.len()).sum::<usize>(), 2);
    assert!(s.copper.is_empty() && s.open.is_empty() && s.edge.is_empty());
    let b = s.print.bounds();
    assert!((b.min.x + 50 * MM).abs() < 20_000 && (b.max.x - 50 * MM).abs() < 20_000, "{b:?}");
}

#[test]
fn white_on_black_leaves_a_gap() {
    let art = svg("<rect width='100' height='50'/><rect x='40' y='20' width='20' height='10' fill='white'/>");
    near(mm2(&art.shapes(&wide(100)).print), 4800.0, 0.001);
    let only = art.shapes(&How { inverted: true, ..wide(100) });
    near(mm2(&only.print), 200.0, 0.001);
    // A logo for dark ground is all light, and all of it is meant.
    near(mm2(&svg("<rect width='100' height='50' fill='#eee'/>").shapes(&wide(100)).print), 5000.0, 0.001);
}

#[test]
fn clips_groups_turns_and_dashes_count() {
    let art = svg("<clipPath id='c'><rect x='0' y='0' width='50' height='50'/></clipPath><g clip-path='url(#c)'><rect width='100' height='50'/></g>\
        <g transform='translate(100 0) rotate(90)'><rect width='50' height='10'/></g>");
    near(mm2(&art.shapes(&wide(100)).print), 2500.0 + 500.0, 0.001);
    let art = svg("<path d='M0 5H100' stroke='black' stroke-width='10' stroke-dasharray='10 10'/><path d='M0 49H100' stroke='black' stroke-width='2'/>");
    near(mm2(&art.shapes(&wide(100)).print), 5.0 * 100.0 + 200.0, 0.01);
}

#[test]
fn layers_of_a_drawing_go_where_their_names_say() {
    let art = svg("<g id='g1' inkscape:label='F.Cu'><rect width='10' height='10'/></g><g id='F.Mask'><rect width='20' height='10'/></g>\
        <g id='edge' inkscape:label='Edge.Cuts'><rect width='100' height='50'/></g><rect x='50' width='30' height='10'/>");
    let s = art.shapes(&wide(100));
    for (set, area) in [(&s.copper, 100.0), (&s.open, 200.0), (&s.edge, 5000.0), (&s.print, 300.0)] { near(mm2(set), area, 0.001); }
}

#[test]
fn a_picture_is_cut_between_its_points() {
    // A disc with soft edges, as programs draw it.
    let soft = |x: u32, y: u32| {
        let far = (f64::from(x) + 0.5 - 50.0).hypot(f64::from(y) + 0.5 - 50.0);
        let v = ((far - 30.0 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
        [v, v, v, 255]
    };
    let s = picture(100, 100, soft).shapes(&wide(10));
    near(mm2(&s.print), std::f64::consts::PI * 9.0, 0.01);
    assert_eq!(s.print.polygons.len(), 1);
    // Few corners are left, and none is far from the circle.
    assert!(s.count() < 200, "{}", s.count());
    for p in &s.print.polygons[0].outline {
        assert!((f64::from(p.x).hypot(f64::from(p.y)) - 3e6).abs() < 5e4, "{p:?}");
    }
    // What is clear is not dark, though its colour is black.
    let clear = picture(40, 40, |x, _| [0, 0, 0, if x < 20 { 255 } else { 0 }]);
    near(mm2(&clear.shapes(&wide(40)).print), 800.0, 0.05);
    near(mm2(&clear.shapes(&How { inverted: true, dark: Some(0.5), ..wide(40) }).print) + 1.0, 1.0, 0.01);
}

#[test]
fn dots_are_as_large_as_the_grey_is_dark() {
    for (grey, least, most) in [(240u8, 0.0, 0.001), (190, 0.04, 0.35), (128, 0.3, 0.75), (30, 0.7, 1.0)] {
        let s = picture(50, 50, |_, _| [grey, grey, grey, 255]).shapes(&How { dots: true, ..wide(20) });
        let part = mm2(&s.print) / 400.0;
        // A dot that no factory prints is left out.
        assert!((least..=most).contains(&part), "{grey}: {part}");
    }
}

#[test]
fn colours_become_what_a_board_can_show() {
    let Palette([print, gold, covered, mask, board]) = Palette::default();
    // Five stripes in just these colours, and nothing in a sixth.
    let stripes = [print, gold, covered, mask, board];
    let color = |x: u32, _: u32| stripes.get(x as usize / 10).map_or([0; 4], |c| [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]);
    let s = picture(60, 20, color).shapes(&How { what: As::Colors, ..wide(60) });
    for (set, area) in [(&s.print, 200.0), (&s.copper, 400.0), (&s.open, 400.0)] { near(mm2(set), area, 0.02); }
    assert!(s.copper.contains(pt(-15 * MM, 0)) && s.open.contains(pt(-15 * MM, 0)), "gold is copper without mask");
    assert!(s.copper.contains(pt(-5 * MM, 0)) && !s.open.contains(pt(-5 * MM, 0)));
    assert!(!s.copper.contains(pt(15 * MM, 0)) && s.open.contains(pt(15 * MM, 0)));
}

#[test]
fn bare_copper_has_no_mask_above() {
    let s = svg("<rect width='100' height='50'/>").shapes(&How { what: As::Bare, ..wide(10) });
    assert_eq!(s.copper, s.open);
    near(mm2(&s.copper), 50.0, 0.001);
}

#[test]
fn what_is_too_fine_is_told() {
    let lines = |width: f64| {
        let all: String = (0..10).map(|i| format!("<rect y='{}' width='100' height='{width}'/>", i * 5)).collect();
        svg(&all).shapes(&wide(100)).too_fine()
    };
    assert!(lines(0.05) > 0.95 && lines(0.5) < 0.05);
}

#[test]
fn files_that_are_nothing_say_so() {
    assert_eq!(Art::read(b"hello").err(), Some(Unread::Unknown));
    assert!(matches!(Art::read(b"<svg xmlns='http://www.w3.org/2000/svg'><g>").err(), Some(Unread::Damaged(_))));
    assert_eq!(Art::read(b"<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>").err(), Some(Unread::Empty));
}

#[test]
fn it_is_one_thing_on_the_board() {
    let text = "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (1 \"F.Mask\" user) (3 \"B.Mask\" user) (25 \"Edge.Cuts\" user))
        (gr_rect (start 10 10) (end 50 40) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))";
    let mut board = Board::parse(text).unwrap();
    // The left half has a hole, so front and back can be told apart.
    let shapes = svg("<path fill-rule='evenodd' d='M0 0H100V50H0Z M10 10H40V40H10Z'/>").shapes(&wide(20));
    let at = ecad_art::middle_of(&board);
    assert_eq!(at, pt(30 * MM, 25 * MM));
    for is_back in [false, true] {
        board.edit("Logo", |e| add(e, &shapes, "Lo\"go", at, is_back)).unwrap();
    }
    assert_eq!(board.footprints.len(), 2);
    let read = Board::parse(board.doc.write(ecad_sexpr::Style::default())).unwrap();
    for (f, layer) in read.footprints.iter().zip(["F.SilkS", "B.SilkS"]) {
        assert!(f.has_attribute("exclude_from_bom") && f.has_attribute("board_only") && f.has_attribute("exclude_from_pos_files"));
        assert!(f.shapes.iter().all(|s| s.layers.iter().all(|l| l.name() == layer)), "{layer}");
    }
    assert!(footprint(&shapes, "a").contains("(fill yes)"));
}

#[test]
fn a_code_holds_its_text_in_light_cells() {
    let kind = Kind::Qr(Correction::Medium);
    let width = least_width(kind, "https://example.org/board").unwrap();
    let light = code(kind, "https://example.org/board", width, true).unwrap();
    let dark = code(kind, "https://example.org/board", width, false).unwrap();
    // Both together are the whole square.
    let mut both = light.print.clone();
    both.union(&dark.print);
    near(mm2(&both), (f64::from(width) / 1e6).powi(2), 0.001);
    let mut shared = light.print.clone();
    shared.intersect(&dark.print);
    assert!(mm2(&shared) < 1e-3);
    // The corner is the frame, and the corner of the code is dark.
    let cell = f64::from(width) / 33.0;
    let place = |x: f64, y: f64| pt((-f64::from(width) / 2.0 + x * cell) as i32, (-f64::from(width) / 2.0 + y * cell) as i32);
    if (f64::from(width) / f64::from(ecad_art::FINEST * 2)) as i32 == 33 {
        assert!(light.print.contains(place(1.0, 1.0)) && dark.print.contains(place(4.5, 4.5)));
    }
    assert!(code(Kind::Code39, "ä", width, true).is_none());
}

#[test]
fn a_label_leaves_its_words_free() {
    let label = |ends| Label { ends, ..Label::new("GND") }.art().map(|a| a.shapes(&wide(10)));
    // Without a font on this computer there is nothing to write with.
    let Ok(words) = label(None) else { return };
    let boxed = label(Some([End::Square, End::Pointed])).unwrap();
    assert!(mm2(&words.print) > 1.0);
    let holes: usize = boxed.print.polygons.iter().map(|p| p.holes.len()).sum();
    assert!(holes >= 3, "each letter is a hole: {holes}");
    // The point at the right reaches further than its corners.
    let b = boxed.print.bounds();
    let far = boxed.print.polygons.iter().flat_map(|p| &p.outline).max_by_key(|p| p.x).unwrap();
    assert!((far.y - (b.min.y + b.max.y) / 2).abs() < 200_000 && b.min.x < far.x);
    assert_eq!(Label::new(" ").art().err(), Some(Unread::Empty));
    let _: Pt = far.to_owned();
}

#[test]
fn a_code_stays_a_code_on_the_board() {
    let text = "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (25 \"Edge.Cuts\" user)))";
    let mut board = Board::parse(text).unwrap();
    let words = "a \"b\" \\ c";
    for (kind, is_back) in [(Kind::Qr(Correction::Medium), false), (Kind::Code128, true)] {
        let code = Code { kind, text: words.to_owned(), width: 15 * MM, on_dark: true };
        board.edit("Code", |e| code.add(e, pt(50 * MM, 50 * MM), is_back)).unwrap();
        let own = code.shapes().unwrap();
        let read = Board::parse(board.doc.write(ecad_sexpr::Style::default())).unwrap();
        let b = read.barcodes.iter().find(|b| b.kind == kind).unwrap();
        assert_eq!(b.text.text, words);
        // What the factory gets covers the same places as what was shown here.
        let mut area = ecad_fab::gerber::barcode_area(&read, b, None, 5_000);
        area.shift(pt(-50 * MM, -50 * MM));
        if is_back {
            // Seen through the board, its back is mirrored.
            area.map(|p| pt(-p.x, p.y));
        }
        area.xor(&own.print);
        assert!(mm2(&area) < 0.03 * mm2(&own.print), "{kind:?}: {} of {}", mm2(&area), mm2(&own.print));
    }
    let long = Code { kind: Kind::MicroQr(Correction::Low), text: "x".repeat(99), width: 15 * MM, on_dark: true };
    assert!(long.shapes().is_none());
}

#[test]
fn the_small_picture_shows_the_areas() {
    let s = svg("<path fill-rule='evenodd' d='M0 0H100V50H0Z M25 10H75V40H25Z'/>").shapes(&How { what: As::Bare, ..wide(20) });
    let palette = Palette::default();
    let all = rows(&s, &palette, 5.0, [100, 50]);
    let area = |seen| all.iter().filter(|r| r.color == palette.color(seen)).map(|r| f64::from(r.to - r.from)).sum::<f64>() / 25.0;
    near(area(Seen::Bare), 200.0 - 10.0 * 6.0, 0.01);
    assert_eq!(all.iter().filter(|r| r.y == 25 && r.color == palette.color(Seen::Bare)).count(), 2);
    assert_eq!(all.iter().filter(|r| r.y == 2 && r.color == palette.color(Seen::Bare)).count(), 1);
}

#[test]
fn it_goes_to_the_closest_free_place() {
    // A round board of 40 mm, with a part in its middle and a track to the right of it.
    let text = "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (25 \"Edge.Cuts\" user) (31 \"F.CrtYd\" user))
        (gr_circle (center 50 50) (end 70 50) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))
        (segment (start 58 30) (end 58 70) (width 0.5) (layer \"F.Cu\") (net \"A\"))
        (footprint \"Part\" (layer \"F.Cu\") (at 50 50)
            (fp_rect (start -5 -5) (end 5 5) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))
            (pad \"1\" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers \"*.Cu\" \"*.Mask\") (net \"A\"))))";
    let board = Board::parse(text).unwrap();
    let middle = pt(50 * MM, 50 * MM);
    let needs = Needs { size: [8 * MM, 4 * MM], is_back: false, no_tracks: true, room: 200_000 };
    let place = |needs| free_place(&board, &needs, middle).unwrap();
    let far = |p: Pt| f64::from(p.x - middle.x).hypot(f64::from(p.y - middle.y)) / 1e6;
    // Above or below the part, as the track is in the way at the right.
    let front = place(needs);
    assert!((7.0..8.0).contains(&far(front)) && (front.x - middle.x).abs() < 4 * MM, "{front:?}");
    // On the back only the pad is in the way.
    let back = place(Needs { is_back: true, ..needs });
    assert!((3.0..4.0).contains(&far(back)), "{back:?}");
    // It stays on the board, though the box around the board has free corners.
    let near = free_place(&board, &needs, pt(66 * MM, 34 * MM)).unwrap();
    assert!(far(near) + 4.0 < 20.0, "{near:?}");
    // Nothing that large is free.
    assert_eq!(free_place(&board, &Needs { size: [30 * MM, 30 * MM], ..needs }, middle), None);
}
