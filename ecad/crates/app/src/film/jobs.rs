//! The pictures of the jobs that are no tools: what the app does then, as one would see it.

use super::{At, Stage, THIN, TRACK, WIRE, bend, ink, laminate, layer, mix, on_way, pulled, soft};
use crate::app::Command;
use crate::jobs::Does;
use crate::theme::{self, Color};
use ecad_board::Layer;
use ecad_scene::Ink;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

type Draw = fn(&mut Stage);

/// Seconds, words and what draws it.
pub(super) fn film(does: Does) -> Option<(f32, &'static str, Draw)> {
    let command = match does {
        Does::PlaceAll => {
            return Some((3.4, "Every part finds its place. You can move each one after.", place));
        }
        Does::PlaceSome => return Some((3.2, "Only what you selected moves.", place_one)),
        Does::Run(command) => command,
    };
    Some(match command {
        Command::Arrange => {
            (3.4, "Every part finds its place. You can move each one after.", place)
        }
        Command::Whole => (4.6, "Parts, tracks and a last check, one after the other.", whole),
        Command::Update => (3.4, "What is new on the page comes to the board.", update),
        Command::Usual => (3.4, "Each symbol gets the pads that most people take.", usual),
        Command::Keep => (3.8, "This one stays. The others arrange themselves around it.", keep),
        Command::Repeat => (4.0, "One is finished, and the others become like it.", repeat),
        Command::Compare => (4.2, "Several finished boards. You pick one.", compare),
        Command::Route => (3.4, "Every thin line becomes a track.", route),
        Command::Wanted => (
            4.4,
            "Click a pad and say how wide, or on which layer. Routing then follows it.",
            wanted,
        ),
        Command::Rules => (4.4, "Type another width, and every new track goes by it.", rules),
        Command::Flex => (4.2, "Film between two rigid boards. It bends where you say.", flexible),
        Command::Pair => (3.6, "Both lines go side by side, with the right gap.", pair),
        Command::RoundOff => (3.4, "Side by side they bend around one middle.", round_off),
        Command::SquareOff => (3.4, "The arcs become corners again.", square_off),
        Command::Fill => (3.0, "The copper makes room for what has moved.", fill),
        Command::FillSome => (3.0, "Only this area makes room again.", fill),
        Command::Teardrops => (3.4, "The track gets wider where it meets a pad.", teardrops),
        Command::KeepDrawings => (3.2, "What you drew becomes an area without copper.", keep_drawings),
        Command::Logo => (3.4, "What is dark in the picture becomes print, or copper that shines.", logo),
        Command::BoxedLabel => (3.4, "Type what it says, and it stands in a box beside the plug.", boxed),
        Command::Barcode => (3.4, "Type a link. A phone that looks at the board opens it.", code),
        Command::Model3d => (3.2, "A screw or a display from a file stands on the board.", model),
        Command::Slot => (3.4, "Click where the mill goes in and where it comes out.", slot),
        Command::SquareEnds => (3.0, "The end gets corners, exactly where the track ends.", square_ends),
        Command::BareTracks => (3.0, "The solder mask over the track goes, and the copper lies open.", bare_tracks),
        Command::Dsn => (3.0, "The parts and what has to be joined go into a file for the other program.", router_out),
        Command::Ses => (3.0, "The tracks of the other program come onto the board.", router_back),
        Command::PushAside => (3.2, "What lies on the selected part goes to the nearest free place.", push_aside),
        Command::Array => (3.6, "Say how wide, and all of them stand on one circle.", array),
        Command::KeyLayout => (3.6, "Drop the file of the layout, and each switch finds its key.", key_layout),
        Command::ToGrid => (3.2, "Parts a little beside the grid go to its next point.", to_grid),
        Command::TurnView => (3.4, "By a quarter, for your eyes only. The board stays as it is.", turn_view),
        Command::Catch => (3.8, "How wide the grid is, and whether the pointer goes to it and to pads.", catch),
        Command::NextLoose => (3.4, "Goes from one gap to the next.", next_loose),
        Command::Loose => (3.6, "The thin lines show what still has to be joined.", loose),
        Command::Check => (3.2, "Each mistake is marked, and says what is wrong.", check),
        Command::Repair => (3.6, "What can be put right by itself is moved a little.", repair),
        Command::Signals => (
            4.4,
            "Clocks that ring, the resistor that calms them, and what is too loud for a radio.",
            signals,
        ),
        Command::Returns => {
            (4.8, "It comes back below the track, or goes around a gap there.", returns)
        }
        Command::Pairs => (5.2, "In a bend the outer line falls behind. Teeth right there put them side by side again.", pairs),
        Command::What => (3.4, "Point at something and ask why it is like that.", what),
        Command::Space => (4.0, "Turn it with the mouse.", space),
        Command::Live => (4.6, "Press its buttons and see what happens.", live),
        Command::Simulate => (3.6, "The brighter, the hotter.", heat),
        Command::Differs => (3.8, "Both versions run, and it says what is different.", versions),
        Command::FirstOn => (4.4, "Measure where it says. If it is wrong, it names the part.", first_on),
        Command::Encase => (4.2, "An opening that is off, and what is too tall for the lid, get a mark.", encase),
        Command::Cycle => (4.8, "Plugged in, it jumps. Unplugged for a moment, it doesn't get low enough to start anew.", cycling),
        Command::Shocks => (4.8, "A spark breaks the chip, unless a diode at the plug leads it away.", shocks),
        Command::Conducted => (4.8, "The noise on the cable goes below the red line once a filter is at the plug.", conducted),
        Command::Misuse => (4.8, "The battery is put in the wrong way round. A transistor of a few cents keeps the chip alive.", misuse),
        Command::Broken => (4.6, "One part after the other breaks, and the list says what happens then.", broken),
        Command::Cracks => (4.6, "Say where the board is used. The joint that cracks first stands on top, with what helps.", cracks),
        Command::Ages => (4.4, "The shortest line goes first. It says what would help.", ages),
        Command::Battery => (4.6, "The board sleeps and wakes, and its battery empties. The bars say by what.", battery),
        Command::Exact => (4.4, "How far off the number can be, and how much less with a better part.", exact),
        Command::Plots => (3.8, "Click a wire to see its voltage.", plots),
        Command::Measured => (4.4, "What you measured goes over the simulation, and it says why it differs.", measured),
        Command::Analyzer => (3.8, "How well an antenna takes its frequency.", analyzer),
        Command::Make => (3.8, "One file for each layer, all in one folder.", make),
        Command::Pins => (3.6, "Each net starts where its part is, so fewer of them cross.", compare),
        Command::SwapGates => (3.8, "Two gates change places, and their tracks no longer cross.", swap),
        Command::Product => (4.0, "A plug of one board, then the plug it goes to on the other.", product),
        Command::Probes => (3.6, "Needles touch every net of the finished board at once.", probes),
        Command::Balance => (3.2, "Dots fill what is bare, so that the copper lies evenly.", balance),
        Command::Backdrill => (3.6, "A wider drill takes away the end that the signal doesn't use.", backdrill),
        Command::Cost => (4.0, "Small holes become usual ones where there is room, and the price goes down.", cost),
        Command::Many => (4.0, "The factory makes them together, and you break them apart.", make),
        Command::Drawings => (4.2, "They are there by themselves. Add what is missing.", drawings),
        Command::Names => (3.8, "Where parts crowd, only the names one looks for are left.", printed),
        Command::ForCase => (4.0, "One file that every mechanical program opens.", space),
        Command::Remarks => (4.2, "Click the place, say what it is, and somebody answers.", remarks),
        Command::Review => (4.0, "Tick each point. If the design changes, you are told to look again.", review),
        Command::Turning => (4.0, "They click the picture and turn the board, with nothing to install but a PDF reader.", space),
        Command::Gltf => (4.0, "Blender opens it, and each part can be moved.", space),
        Command::BoardView => (4.0, "Hold a probe to a pin, and the file says its net and where else it is.", first_on),
        Command::Etch => (3.8, "Ink covers the tracks, and the bath takes the rest of the copper away.", etch),
        Command::Mill => (4.0, "The bit goes around each track, and what is left are the tracks.", mill),
        Command::Photo => (4.0, "Three pictures, with nothing behind the board.", space),
        Command::Pinout => (3.5, "Each pin gets a label with what it is called.", pinout),
        Command::Stencil => (3.5, "The plate goes over the board, and paste comes only on the pads.", stencil),
        Command::Share => (4.4, "Send the file, or put it on a website. A click finds a net on the sheets and on the board.", signal),
        Command::Print => (3.4, "On paper, or as a PDF.", print),
        Command::Variants => (4.2, "One board, once with all parts and once with fewer.", variants),
        Command::Around => (3.8, "The parts that its maker wants beside it.", around),
        Command::NumberPages => (3.2, "Pages count up as they lie in each other.", number_pages),
        Command::DefinePair => (3.2, "Two wires get names that belong together, and are laid side by side.", name_pair),
        Command::LabelPins => (3.4, "Labels with the names of the pins come out of a chip, one after the other.", label_pins),
        Command::NetTie => (3.2, "Two grounds stay apart, and meet at just one place.", net_tie),
        Command::Feed => (3.6, "One connector for all supplies and ground.", feed),
        Command::Blocks => {
            (4.4, "Select a circuit, keep it as a block, and place it again.", blocks)
        }
        Command::Loops => (4.6, "One that swings, and the same with other parts at its amplifier.", loops),
        Command::Coils => (4.4, "Say what it must do, or pull a side. The values follow at once.", coils),
        Command::Supplies => (4.2, "Say what goes in and out, choose one, and it is on the page.", supplies),
        Command::Listed => (4.4, "Tick what it shall have. The circuit is drawn, and the board made.", listed),
        Command::Number => (2.8, "Every part gets a number of its own.", number),
        Command::Tidy => (3.0, "The same circuit, easier to read.", tidy),
        Command::Signal => (3.6, "Lights the way of a signal, through all it passes.", signal),
        Command::MakePart => (4.0, "Drop the PDF, and the pins are read from it.", make_part),
        Command::DrawSymbol => (3.8, "Pins, box and lines, drawn by hand.", draw_symbol),
        Command::DrawFootprint => (3.8, "Pads, holes and print, drawn by hand.", draw_footprint),
        Command::AddParts => (3.6, "Choose the files, or drop them on the window.", add_parts),
        Command::Soldering => (4.4, "Click a value, and all its places light up. Tick what is done.", soldering),
        Command::Program => (4.2, "Each pin becomes a line of the program, and the lamp blinks.", program),
        Command::Buy => (4.2, "Each part with its price, from the shop that has it.", buy),
        Command::Give => (3.8, "Your part goes into the collection, and all can find it.", packs),
        Command::Packs => (3.8, "A pack holds many parts in one file.", packs),
        Command::Team => (4.4, "One puts a part into the folder, and the others have it.", team),
        Command::NewerParts => (3.8, "The library has a newer one, and the design takes it in.", newer_part),
        _ => return None,
    })
}

/// Paper is white and print is dark, whatever the colours of the window are.
const PAPER: Color = Color::hex(0xF4F1EA);
const PRINT: Color = Color::hex(0x1A1A19);
const BOARD: [At; 2] = [[8.0, 8.0], [128.0, 88.0]];
/// Where the parts of a small board belong, and how they are turned.
const PLACES: [(At, f32); 5] = [
    ([66.0, 46.0], 0.0),
    ([32.0, 24.0], 0.0),
    ([32.0, 68.0], 0.0),
    ([106.0, 30.0], FRAC_PI_2),
    ([100.0, 74.0], 0.0),
];

fn front() -> Color {
    layer(Layer::F_CU)
}

fn good() -> Color {
    ink(Ink::Wire)
}

/// A shape with four corners, filled by lines from one side to the other.
fn area(s: &mut Stage, [a, b, c, d]: [At; 4], color: Color) {
    let long = |p: At, q: At| (p[0] - q[0]).hypot(p[1] - q[1]);
    let n = (long(a, b).max(long(d, c)) / 0.8).ceil().max(1.0);
    for i in 0..=n as usize {
        let t = i as f32 / n;
        s.line(&[mix(a, b, t), mix(d, c, t)], 1.1, color);
    }
}

fn board(s: &mut Stage, [a, b]: [At; 2]) {
    s.field(a, b, 0.0, laminate());
    s.ring(&pulled(a, b), 1.6, layer(Layer::EDGE));
}

/// A chip on a board, with three pads at each side.
fn chip(s: &mut Stage, [x, y]: At) {
    s.ring(&pulled([x - 9.0, y - 11.0], [x + 9.0, y + 11.0]), 1.2, layer(Layer::F_SILK));
    for (side, dy) in [-1.0, 1.0].into_iter().flat_map(|k| [-7.0, 0.0, 7.0].map(|d| (k, d))) {
        let x = x + side * 13.0;
        s.field([x - 3.0, y + dy - 2.0], [x + 3.0, y + dy + 2.0], 0.5, front());
    }
}

/// The first one is a chip, the others have two pads.
fn put(s: &mut Stage, i: usize, p: At) {
    match i {
        0 => chip(s, p),
        _ => _ = s.part(p, PLACES[i].1, false),
    }
}

/// The connections of that board.
fn nets() -> [Vec<At>; 5] {
    [
        [[42.0, 24.0], [48.0, 24.0], [53.0, 39.0]].into(),
        [[42.0, 68.0], [48.0, 60.0], [53.0, 53.0]].into(),
        [[79.0, 39.0], [94.0, 39.0], [106.0, 40.0]].into(),
        [[79.0, 53.0], [84.0, 58.0], [90.0, 74.0]].into(),
        [[22.0, 24.0], [22.0, 68.0]].into(),
    ]
}

/// The beginning of a line, as long as this part of it.
fn begun(points: &[At], part: f32) -> Vec<At> {
    let long = |p: &[At]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
    let mut left = points.windows(2).map(long).sum::<f32>() * part.clamp(0.0, 1.0);
    let mut out = vec![points[0]];
    for pair in points.windows(2) {
        let own = long(pair);
        if own >= left {
            out.push(mix(pair[0], pair[1], if own > 0.0 { left / own } else { 0.0 }));
            break;
        }
        out.push(pair[1]);
        left -= own;
    }
    out
}

/// A green sign that all is well.
fn tick(s: &mut Stage, [x, y]: At, near: f32) {
    if near > 0.0 {
        s.dot([x, y], 11.0 * near, good().mix(Color::hex(0), 0.25));
        let points = [[x - 5.0, y], [x - 1.5, y + 4.0], [x + 5.0, y - 4.5]];
        s.line(&begun(&points, near), 2.2, PAPER);
    }
}

/// An arrow to the right.
fn arrow(s: &mut Stage, [x, y]: At, near: f32) {
    let c = theme::QUIET.fade(near);
    s.line(&[[x - 8.0, y], [x + 8.0, y]], 1.6, c);
    s.line(&[[x + 3.0, y - 5.0], [x + 8.0, y], [x + 3.0, y + 5.0]], 1.6, c);
}

/// Something that is said, on a sheet of its own.
fn note(s: &mut Stage, a: At, b: At, near: f32) {
    s.field(a, b, 2.0, theme::PANEL.fade(near));
    s.ring(&pulled(a, b), 0.8, theme::CONTROL.fade(near));
}

/// A sheet of paper with a folded corner.
fn sheet(s: &mut Stage, [x, y]: At, [w, h]: At, name: &str) {
    s.field([x, y], [x + w, y + h], 1.5, PAPER);
    s.ring(&pulled([x, y], [x + w, y + h]), 0.8, PRINT.fade(0.6));
    s.field([x + w - 7.0, y], [x + w, y + 7.0], 0.0, PRINT.fade(0.4));
    if !name.is_empty() {
        s.words([x + 4.0, y + h - 8.0], name, 9.0, PRINT);
    }
}

/// How the parts come from their heap beside the board, the chip first.
fn arrives(s: &Stage, i: usize) -> At {
    let from = [146.0, 20.0 + 14.0 * i as f32];
    mix(from, PLACES[i].0, s.since(0.3 + 0.4 * i as f32, 0.7))
}

fn place(s: &mut Stage) {
    board(s, BOARD);
    let done = s.since(2.7, 0.3);
    for net in nets() {
        s.line(&[net[0], net[net.len() - 1]], THIN, theme::QUIET.fade(done));
    }
    for i in 0..PLACES.len() {
        let p = arrives(s, i);
        put(s, i, p);
    }
}

fn place_one(s: &mut Stage) {
    board(s, BOARD);
    let (far, to) = ([106.0, 72.0], PLACES[1].0);
    let p = mix(far, to, s.since(1.7, 0.8));
    if s.t > 0.8 && s.t < 2.7 {
        s.dot(p, 17.0, theme::TEXT.fade(0.18));
    }
    s.line(&[[p[0] + 10.0, p[1]], [53.0, 39.0]], THIN, theme::QUIET);
    for i in [0, 2, 3] {
        put(s, i, PLACES[i].0);
    }
    put(s, 1, p);
    s.hand(&[(0.1, [66.0, 82.0]), (0.7, far)], &[0.8]);
}

fn whole(s: &mut Stage) {
    board(s, BOARD);
    for (i, net) in nets().iter().enumerate() {
        let part = s.since(2.5 + 0.22 * i as f32, 0.4);
        if part > 0.0 {
            s.line(&begun(net, part), 2.6, front());
        }
    }
    for i in 0..PLACES.len() {
        let from = [146.0, 20.0 + 14.0 * i as f32];
        let p = mix(from, PLACES[i].0, s.since(0.2 + 0.3 * i as f32, 0.6));
        put(s, i, p);
    }
    let near = s.since(4.0, 0.4);
    tick(s, [114.0, 54.0], near);
}

fn update(s: &mut Stage) {
    s.line(&[[68.0, 8.0], [68.0, 88.0]], 0.8, theme::CONTROL);
    board(s, [[76.0, 14.0], [130.0, 82.0]]);
    s.part([32.0, 28.0], 0.0, true);
    s.part([104.0, 30.0], 0.0, false);
    if s.t > 0.8 {
        let green = good();
        s.line(&[[50.0, 28.0], [56.0, 28.0], [56.0, 66.0], [50.0, 66.0]], WIRE + 0.4, green);
        s.part([32.0, 66.0], 0.0, true);
    }
    let gone = s.since(1.7, 0.9);
    if gone > 0.0 {
        s.part(mix([32.0, 66.0], [104.0, 62.0], gone), 0.0, false);
    }
    let near = s.since(2.7, 0.3);
    s.line(&[[114.0, 30.0], [114.0, 62.0]], THIN, theme::QUIET.fade(near));
    s.key([34.0, 48.0], "F8", 1.5);
}

fn usual(s: &mut Stage) {
    for (i, y) in [24.0, 70.0].into_iter().enumerate() {
        let from = 0.5 + 1.1 * i as f32;
        s.part([30.0, y], 0.0, true);
        let near = s.since(from, 0.3);
        arrow(s, [68.0, y], near);
        if s.t > from + 0.4 {
            s.part([104.0, y], 0.0, false);
            let name = ["0603", "0805"][i];
            s.words([92.0, y + 15.0], name, 9.0, theme::QUIET);
        }
    }
}

fn keep(s: &mut Stage) {
    board(s, BOARD);
    let own = [30.0, 68.0];
    let gone = s.since(1.9, 1.0);
    let others = [
        (0, [36.0, 34.0], [76.0, 40.0]),
        (1, [62.0, 72.0], [36.0, 26.0]),
        (3, [82.0, 34.0], PLACES[3].0),
    ];
    for (i, from, to) in others {
        put(s, i, mix(from, to, gone));
    }
    put(s, 2, own);
    if s.t > 1.3 {
        s.ring(&pulled([15.0, 57.0], [45.0, 79.0]), 1.4, theme::TEXT);
        // A lock.
        s.arc([45.0, 55.5], 3.0, PI, TAU, 1.4, theme::TEXT);
        s.field([40.5, 55.5], [49.5, 62.0], 1.0, theme::TEXT);
    }
    s.key([98.0, 74.0], "Shift K", 1.2);
    s.hand(&[(0.1, [70.0, 86.0]), (0.7, own)], &[0.8]);
}

/// A small chip with two parts beside it, and its tracks.
fn stage_of_two(s: &mut Stage, [x, y]: At, parts: [At; 3], has_tracks: bool) {
    let at = |p: At| [x + p[0], y + p[1]];
    let [chip, first, second] = parts.map(at);
    if has_tracks {
        s.line(&bend([chip[0] + 7.0, chip[1] - 5.0], [first[0] - 5.0, first[1]]), TRACK, front());
        s.line(&bend([chip[0] + 7.0, chip[1] + 5.0], [second[0] - 5.0, second[1]]), TRACK, front());
    }
    s.ring(&pulled([chip[0] - 5.0, chip[1] - 8.0], [chip[0] + 5.0, chip[1] + 8.0]), 1.2, layer(Layer::F_SILK));
    for (dx, dy) in [(-8.0, -5.0), (-8.0, 5.0), (8.0, -5.0), (8.0, 5.0)] {
        s.field([chip[0] + dx - 2.5, chip[1] + dy - 1.7], [chip[0] + dx + 2.5, chip[1] + dy + 1.7], 0.5, front());
    }
    for [px, py] in [first, second] {
        s.ring(&pulled([px - 9.0, py - 4.5], [px + 9.0, py + 4.5]), 1.0, layer(Layer::F_SILK));
        for dx in [-5.0, 5.0] {
            s.field([px + dx - 2.5, py - 2.5], [px + dx + 2.5, py + 2.5], 0.5, front());
        }
    }
}

fn repeat(s: &mut Stage) {
    board(s, BOARD);
    let done: [At; 3] = [[0.0, 0.0], [26.0, -8.0], [26.0, 8.0]];
    let (first, second) = ([30.0, 28.0], [30.0, 66.0]);
    // The parts of the other one lie about until they get the same places.
    let loose: [At; 3] = [[6.0, 2.0], [40.0, 4.0], [52.0, -10.0]];
    let near = s.since(1.6, 0.9);
    let own = [0, 1, 2].map(|i| mix(loose[i], done[i], near));
    stage_of_two(s, first, done, true);
    stage_of_two(s, second, own, s.t > 2.6);
    if s.t > 0.9 && s.t < 2.7 {
        s.ring(&pulled([16.0, 13.0], [68.0, 43.0]), 1.2, theme::TEXT);
    }
    s.hand(&[(0.1, [88.0, 84.0]), (0.8, first)], &[0.9]);
}

fn printed(s: &mut Stage) {
    board(s, BOARD);
    let letters = layer(Layer::F_SILK);
    // A chip and a plug keep their names.
    s.field([26.0, 34.0], [50.0, 62.0], 1.0, theme::CONTROL);
    s.words([31.0, 29.0], "U1", 9.0, letters);
    s.field([104.0, 32.0], [122.0, 64.0], 1.0, theme::CONTROL);
    s.words([107.0, 27.0], "J1", 9.0, letters);
    let gone = s.since(1.7, 0.6);
    for i in 0..6 {
        let [x, y] = [64.0 + 13.0 * (i % 3) as f32, 38.0 + 20.0 * (i / 3) as f32];
        s.field([x, y], [x + 3.0, y + 5.0], 0.0, front());
        s.field([x + 5.0, y], [x + 8.0, y + 5.0], 0.0, front());
        s.words([x - 1.0, y - 5.0 + 2.0 * (i % 2) as f32], &format!("R{}", i + 1), 9.0, letters.fade(1.0 - gone));
    }
}

fn compare(s: &mut Stage) {
    let sizes = [[26.0, 30.0], [36.0, 40.0], [38.0, 54.0]];
    let picked = s.t > 3.0;
    for (i, [w, h]) in sizes.into_iter().enumerate() {
        let near = s.since(0.3 + 0.6 * i as f32, 0.4);
        if near <= 0.0 {
            continue;
        }
        let x = [21.0, 65.0, 112.0][i];
        let (a, b) = ([x - w / 2.0, 42.0 - h / 2.0], [x + w / 2.0, 42.0 + h / 2.0]);
        if picked && i == 0 {
            s.field([a[0] - 4.0, a[1] - 4.0], [b[0] + 4.0, b[1] + 4.0], 2.0, theme::TEXT.fade(0.3));
        }
        board(s, [a, b]);
        s.field([x - 6.0, 36.0], [x + 6.0, 48.0], 1.0, theme::CONTROL);
        for d in [-1.0, 1.0] {
            let y = 42.0 + d * (h / 2.0 - 5.0);
            s.field([x - 7.0, y - 1.5], [x - 3.0, y + 1.5], 0.0, front());
            s.field([x + 3.0, y - 1.5], [x + 7.0, y + 1.5], 0.0, front());
        }
        let color = if picked && i == 0 { theme::TEXT } else { theme::QUIET };
        s.words([x - 14.0, 82.0], ["Small", "Cheap", " Cool"][i], 10.0, color);
    }
    s.hand(&[(2.0, [96.0, 90.0]), (2.8, [21.0, 42.0])], &[3.0]);
}

/// Two halves of a chip whose lines cross, until the halves change their letters.
fn swap(s: &mut Stage) {
    board(s, BOARD);
    let done = s.since(1.8, 0.7);
    s.field([58.0, 22.0], [84.0, 66.0], 2.0, theme::CONTROL);
    let ends = [[24.0, 32.0], [24.0, 56.0]];
    let gates = [[58.0, 32.0], [58.0, 56.0]];
    for i in 0..2 {
        let (from, to) = (gates[1 - i], gates[i]);
        let at = [58.0, from[1] + (to[1] - from[1]) * done];
        let color = if done > 0.0 { front() } else { theme::QUIET };
        s.line(&[ends[i], at], if done > 0.0 { 2.6 } else { THIN }, color);
        s.field([ends[i][0] - 3.0, ends[i][1] - 3.0], [ends[i][0] + 3.0, ends[i][1] + 3.0], 1.0, front());
        s.field([at[0] - 2.0, at[1] - 3.0], [at[0] + 5.0, at[1] + 3.0], 0.0, front());
        s.words([67.0, at[1] + 4.0], ["B", "A"][i], 10.0, theme::TEXT);
    }
}

fn route(s: &mut Stage) {
    board(s, BOARD);
    for (i, net) in nets().iter().enumerate() {
        let part = s.since(0.6 + 0.45 * i as f32, 0.6);
        if part < 1.0 {
            s.line(&[net[0], net[net.len() - 1]], THIN, theme::QUIET);
        }
        if part > 0.0 {
            s.line(&begun(net, part), 2.6, front());
        }
    }
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
}

fn wanted(s: &mut Stage) {
    let (a, b) = ([20.0, 14.0], [116.0, 36.0]);
    let grown = s.since(3.1, 0.9);
    if grown < 1.0 {
        s.line(&[a, b], THIN, if s.t > 0.8 { theme::TEXT } else { theme::QUIET });
    }
    if grown > 0.0 {
        s.line(&begun(&bend(a, b), grown), 7.0, front());
    }
    s.pad(a, front());
    s.pad(b, front());
    if s.t > 1.0 {
        s.words([16.0, 77.0], "Width", 11.0, theme::QUIET);
        s.typing([52.0, 68.0], 62.0, "1.5 mm", 1.6);
    }
    s.key([100.0, 57.0], "Enter", 2.6);
    s.hand(&[(0.1, [70.0, 60.0]), (0.7, a)], &[0.8]);
}

/// Two tracks get wider as the number in the field changes.
fn rules(s: &mut Stage) {
    let grown = s.since(3.0, 0.7);
    for (a, b) in [([20.0, 14.0], [116.0, 30.0]), ([20.0, 32.0], [116.0, 48.0])] {
        s.line(&bend(a, b), 2.5 + 3.5 * grown, front());
        s.pad(a, front());
        s.pad(b, front());
    }
    s.words([16.0, 77.0], "Track width", 11.0, theme::QUIET);
    if s.t > 1.0 {
        s.typing([78.0, 68.0], 50.0, "0.4 mm", 1.4);
    } else {
        s.typing([78.0, 68.0], 50.0, "0.2 mm", 0.0);
    }
    s.key([100.0, 57.0], "Enter", 2.5);
    s.hand(&[(0.1, [60.0, 50.0]), (0.7, [96.0, 74.0])], &[0.9]);
}

/// Seen from the side: two rigid boards with film between them, which is then folded.
fn flexible(s: &mut Stage) {
    let far = s.since(1.4, 1.4);
    let far = far * far * (3.0 - 2.0 * far);
    let film = layer(Layer::F_MASK);
    let (from, round, angle) = ([62.0, 64.0], 14.0, FRAC_PI_2 * far);
    let long = round * FRAC_PI_2;
    // As long as it is flat the bend is a straight piece of the same length.
    let bent: Vec<At> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            match angle * t {
                turn if angle > 0.01 => {
                    let r = long / angle;
                    [from[0] + r * turn.sin(), from[1] - r * (1.0 - turn.cos())]
                }
                _ => [from[0] + long * t, from[1]],
            }
        })
        .collect();
    let way = [angle.cos(), -angle.sin()];
    let end = bent[16];
    let on = |far: f32| [end[0] + way[0] * far, end[1] + way[1] * far];
    s.line(&[[14.0, 64.0], from], 2.0, film);
    s.line(&bent, 2.0, film);
    s.line(&[end, on(34.0)], 2.0, film);
    s.line(&[[12.0, 64.0], [46.0, 64.0]], 8.0, laminate());
    s.line(&[on(10.0), on(42.0)], 8.0, laminate());
    // What stands on them goes along.
    let up = [way[1], -way[0]];
    let part = |at: At, long: At, up: At| [[at[0] + up[0] * 8.0, at[1] + up[1] * 8.0], [at[0] + up[0] * 8.0 + long[0] * 14.0, at[1] + up[1] * 8.0 + long[1] * 14.0]];
    s.line(&part([22.0, 64.0], [1.0, 0.0], [0.0, -1.0]), 7.0, ink(Ink::Body));
    s.line(&part(on(18.0), way, up), 7.0, ink(Ink::Body));
}

fn pair(s: &mut Stage) {
    let way = [(0.1, [60.0, 84.0]), (0.7, [18.0, 30.0]), (0.9, [18.0, 30.0]), (2.6, [118.0, 66.0])];
    let hand = on_way(&way, s.t);
    for d in [-6.0, 6.0] {
        s.pad([18.0, 30.0 + d], front());
        s.pad([118.0, 66.0 + d], front());
    }
    if s.t > 0.8 {
        // Together after the pads, and apart again before the others.
        let x = hand[0];
        let down = |x: f32| (30.0 + (x - 52.0).clamp(0.0, 36.0)).min(66.0);
        for d in [-1.0, 1.0] {
            let near = 3.4 * d;
            let mut points: Vec<At> =
                vec![[18.0, 30.0 + 6.0 * d], [22.0, 30.0 + 6.0 * d], [25.0, 30.0 + near]];
            // A line that goes down is shifted along, so that the gap stays.
            let shift = -1.4 * d;
            points.extend([[52.0 + shift, 30.0 + near], [88.0 + shift, 66.0 + near]]);
            points.retain(|p| p[0] < x);
            if s.t > 2.6 {
                points.extend([
                    [111.0, 66.0 + near],
                    [114.0, 66.0 + 6.0 * d],
                    [118.0, 66.0 + 6.0 * d],
                ]);
            } else {
                points.push([x, down(x - shift) + near]);
            }
            s.line(&points, 2.6, front());
        }
    }
    s.hand(&way, &[0.8, 2.6]);
}

/// Four tracks around two corners, from sharp to as round as this, up to 1.
fn turned(s: &mut Stage, round: f32) {
    board(s, BOARD);
    for i in 0..4 {
        let off = i as f32 * 7.0;
        // The one on the inside comes first.
        let way = [[24.0, 60.0 - off], [58.0, 60.0 - off], [84.0 - off * 0.42, 34.0 - off * 0.58], [84.0 - off * 0.42, 18.0]];
        let mut line = vec![way[0]];
        for w in way.windows(3) {
            let cut = (6.0 + off * 0.41) * round;
            let near = |p: At, q: At| {
                let far = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
                mix(p, q, (cut / far).min(0.5))
            };
            let (a, b) = (near(w[1], w[0]), near(w[1], w[2]));
            line.extend((0..=8).map(|k| k as f32 / 8.0).map(|t| mix(mix(a, w[1], t), mix(w[1], b, t), t)));
        }
        line.push(way[3]);
        s.line(&line, 3.0, front());
    }
}

fn round_off(s: &mut Stage) {
    turned(s, s.since(1.0, 0.8));
}

fn square_off(s: &mut Stage) {
    turned(s, 1.0 - s.since(1.0, 0.8));
}

fn fill(s: &mut Stage) {
    let new = s.since(1.4, 0.4);
    let (old_y, y) = (32.0, 62.0);
    let copper = front().mix(theme::GROUND, 0.45);
    s.field(BOARD[0], BOARD[1], 0.0, copper);
    // The gap is still where the track was.
    for (y, near) in [(old_y, 1.0 - new), (y, new)] {
        s.field([20.0, y - 6.5], [116.0, y + 6.5], 6.0, copper.mix(theme::GROUND, near));
    }
    s.line(&[[28.0, y], [108.0, y]], TRACK, front().mix(theme::TEXT, 0.25));
    s.pad([28.0, y], front().mix(theme::TEXT, 0.25));
    s.pad([108.0, y], front().mix(theme::TEXT, 0.25));
    s.ring(&pulled(BOARD[0], BOARD[1]), 1.6, layer(Layer::EDGE));
}

fn teardrops(s: &mut Stage) {
    s.field(BOARD[0], BOARD[1], 0.0, laminate());
    let (y, r, near) = (52.0, 13.0, s.since(1.2, 0.7));
    let ends = [[34.0, y], [106.0, y]];
    for (x, side) in [(ends[0][0], 1.0), (ends[1][0], -1.0)] {
        // Slices, as a stage has no triangles.
        for i in 0..24 {
            let t = i as f32 / 24.0;
            let half = 2.5 + (r - 3.0) * (1.0 - t);
            let (a, b) = (x + side * 26.0 * t, x + side * 26.0 * (t + 0.05));
            s.field([a.min(b), y - half], [a.max(b), y + half], 0.0, front().fade(near));
        }
    }
    s.line(&ends, TRACK, front());
    for at in ends {
        s.arc(at, r - 3.0, 0.0, TAU, 6.0, front());
    }
    s.ring(&pulled(BOARD[0], BOARD[1]), 1.6, layer(Layer::EDGE));
}

fn keep_drawings(s: &mut Stage) {
    let done = s.since(1.4, 0.4);
    let hole = [[46.0, 28.0], [90.0, 28.0], [90.0, 66.0], [46.0, 66.0]];
    // The copper around it, and that inside until it is kept free.
    let copper = front().fade(0.5);
    for (a, b) in [([8.0, 8.0], [128.0, 28.0]), ([8.0, 66.0], [128.0, 88.0]), ([8.0, 28.0], [46.0, 66.0]), ([90.0, 28.0], [128.0, 66.0])] {
        s.field(a, b, 0.0, copper);
    }
    s.field(hole[0], hole[2], 0.0, front().fade(0.5 * (1.0 - done)));
    s.ring(&hole, 1.8, if done > 0.0 { front() } else { theme::TEXT });
    if done > 0.0 {
        s.line(&[hole[0], hole[2]], 1.0, front().fade(done));
        s.line(&[hole[1], hole[3]], 1.0, front().fade(done));
    }
}

fn model(s: &mut Stage) {
    board(s, BOARD);
    // A screw from above comes down to its place.
    let near = s.since(0.6, 0.8);
    let at = [68.0, 48.0];
    s.field([at[0] - 9.0, at[1] - 9.0], [at[0] + 9.0, at[1] + 9.0], 9.0, theme::FIELD);
    if near > 0.0 {
        let r = 30.0 - 12.0 * near;
        let head = theme::QUIET.fade(near);
        s.field([at[0] - r, at[1] - r], [at[0] + r, at[1] + r], r, head);
        s.line(&[[at[0] - r * 0.6, at[1]], [at[0] + r * 0.6, at[1]]], 3.0, theme::FIELD.fade(near));
        s.line(&[[at[0], at[1] - r * 0.6], [at[0], at[1] + r * 0.6]], 3.0, theme::FIELD.fade(near));
    }
}

fn logo(s: &mut Stage) {
    board(s, BOARD);
    let near = s.since(0.8, 0.8);
    let shown = layer(Layer::F_SILK).fade(near);
    let (a, b) = ([68.0, 62.0], [68.0, 34.0]);
    // A tree out of three triangles.
    for (i, wide) in [22.0f32, 17.0, 11.0].into_iter().enumerate() {
        let y = a[1] - 9.0 * i as f32;
        for step in 0..8 {
            let part = step as f32 / 8.0;
            let half = wide * (1.0 - part);
            s.line(&[[68.0 - half, y - 12.0 * part], [68.0 + half, y - 12.0 * part]], 2.0, shown);
        }
    }
    s.line(&[[a[0], a[1]], [b[0], a[1] + 8.0]], 5.0, shown);
}

fn boxed(s: &mut Stage) {
    board(s, BOARD);
    let near = s.since(0.6, 0.6);
    let shown = layer(Layer::F_SILK).fade(near);
    s.field([40.0, 38.0], [96.0, 58.0], 10.0, shown);
    let dark = theme::BOARD.fade(near);
    // The letters 5 V are left free in it.
    s.line(&[[62.0, 42.5], [55.0, 42.5], [55.0, 47.0], [60.0, 47.0], [62.0, 49.5], [60.0, 53.0], [55.0, 53.0]], 2.2, dark);
    s.line(&[[70.0, 42.5], [75.0, 53.5], [80.0, 42.5]], 2.2, dark);
}

fn code(s: &mut Stage) {
    board(s, BOARD);
    let near = s.since(0.6, 0.8);
    let shown = layer(Layer::F_SILK).fade(near);
    s.field([44.0, 24.0], [92.0, 72.0], 0.0, shown);
    let dark = theme::BOARD.fade(near);
    let cells = ecad_barcode::encode(ecad_barcode::Kind::Qr(Default::default()), "falkonda");
    let Some(cells) = cells else { return };
    let cell = 40.0 / cells.width as f32;
    for b in cells.blocks() {
        let at = |x: usize, y: usize| [48.0 + x as f32 * cell, 28.0 + y as f32 * cell];
        s.field(at(b.x.0, b.y.0), at(b.x.1, b.y.1), 0.0, dark);
    }
}

fn slot(s: &mut Stage) {
    board(s, BOARD);
    let (a, b) = ([68.0, 24.0], [68.0, 72.0]);
    let way = [(0.1, [100.0, 40.0]), (0.6, a), (0.9, a), (1.9, b)];
    let at = if s.t > 0.8 { mix(a, b, s.since(0.9, 1.0)) } else { a };
    if s.t > 0.8 {
        s.line(&[a, at], 12.0, layer(Layer::EDGE));
        s.line(&[a, at], 9.0, theme::FIELD);
    }
    for y in [34.0, 62.0] {
        s.field([26.0, y - 6.0], [44.0, y + 6.0], 1.5, front());
        s.field([92.0, y - 6.0], [110.0, y + 6.0], 1.5, front());
    }
    s.hand(&way, &[0.7, 2.0]);
}

fn square_ends(s: &mut Stage) {
    s.field(BOARD[0], BOARD[1], 0.0, laminate());
    let (end, half) = (92.0, 12.0);
    let near = s.since(1.2, 0.5);
    s.line(&[[8.0 + half, 48.0], [end - half, 48.0]], 2.0 * half, front());
    s.field([8.0, 48.0 - half], [30.0, 48.0 + half], 0.0, front());
    s.field([end - half, 48.0 - half], [end, 48.0 + half], 0.0, front().fade(near));
    s.line(&[[end, 20.0], [end, 76.0]], THIN, theme::TEXT.fade(0.6));
    s.ring(&pulled(BOARD[0], BOARD[1]), 1.6, layer(Layer::EDGE));
}

fn stencil(s: &mut Stage) {
    let pads = [[34.0, 34.0], [34.0, 48.0], [34.0, 62.0], [72.0, 34.0], [72.0, 48.0], [72.0, 62.0]];
    let small = |p: [f32; 2], r: f32| ([p[0] - r * 1.6, p[1] - r], [p[0] + r * 1.6, p[1] + r]);
    s.field([16.0, 18.0], [92.0, 78.0], 0.0, laminate());
    for p in pads {
        let (a, b) = small(p, 3.4);
        s.field(a, b, 0.0, front());
    }
    let down = s.since(0.5, 0.8);
    let shift = 40.0 * (1.0 - down);
    let plate = theme::TEXT.fade(0.35 * down.max(0.3));
    s.field([10.0 + shift, 12.0], [98.0 + shift, 84.0], 2.0, plate);
    for (i, p) in pads.into_iter().enumerate() {
        let paste = s.since(1.5 + 0.12 * i as f32, 0.25);
        let (a, b) = small(p, 3.0);
        s.field(a, b, 0.0, Color::hex(0xB9BEC4).fade(paste));
    }
}

fn routers(s: &mut Stage, done: f32) {
    s.field([8.0, 20.0], [68.0, 76.0], 0.0, laminate());
    s.field([92.0, 30.0], [124.0, 66.0], 2.0, theme::PANEL_EDGE);
    for (i, y) in [32.0, 48.0, 64.0].into_iter().enumerate() {
        let there = (done * 3.0 - i as f32).clamp(0.0, 1.0);
        s.line(&[[18.0, y], [18.0 + 40.0 * there, y]], WIRE, front());
        for x in [18.0, 58.0] {
            s.field([x - 4.0, y - 4.0], [x + 4.0, y + 4.0], 0.0, front());
        }
    }
}

fn router_out(s: &mut Stage) {
    routers(s, 0.0);
    let x = 70.0 + 20.0 * s.since(0.7, 1.2);
    s.line(&[[70.0, 48.0], [x, 48.0]], WIRE, good());
}

fn router_back(s: &mut Stage) {
    let x = 90.0 - 20.0 * s.since(0.4, 0.8);
    routers(s, s.since(1.2, 1.2));
    s.line(&[[90.0, 48.0], [x, 48.0]], WIRE, good());
}

fn pinout(s: &mut Stage) {
    s.field([10.0, 12.0], [66.0, 84.0], 0.0, laminate());
    let colors = [0xB92B27, 0x3A3F46, 0x1F62A6, 0x1F62A6].map(Color::hex);
    for (i, color) in colors.into_iter().enumerate() {
        let y = 24.0 + 16.0 * i as f32;
        let there = s.since(0.6 + 0.35 * i as f32, 0.4);
        s.dot([56.0, y], 3.4, front());
        s.line(&[[56.0, y], [56.0 + 24.0 * there, y]], THIN, theme::TEXT.fade(there));
        s.field([80.0, y - 5.0], [80.0 + 26.0 * there, y + 5.0], 3.0, color.fade(there));
    }
}

fn bare_tracks(s: &mut Stage) {
    s.field(BOARD[0], BOARD[1], 0.0, laminate());
    let way = [[14.0, 60.0], [44.0, 60.0], [64.0, 40.0], [106.0, 40.0]];
    let open = s.since(1.1, 0.8);
    s.line(&way, 9.0, front().fade(0.55));
    s.line(&way, 9.0, layer(Layer::F_MASK).fade(0.5 * open));
    s.line(&way, 7.0, Color::hex(0xDBAE61).fade(open));
    s.ring(&pulled(BOARD[0], BOARD[1]), 1.6, layer(Layer::EDGE));
}

/// Points of a grid, 20 apart.
fn points(s: &mut Stage) {
    for i in 0..6 {
        for j in 0..4 {
            let at = [18.0 + 20.0 * i as f32, 18.0 + 20.0 * j as f32];
            s.field([at[0] - 0.8, at[1] - 0.8], [at[0] + 0.8, at[1] + 0.8], 0.8, theme::QUIET);
        }
    }
}

fn to_grid(s: &mut Stage) {
    board(s, BOARD);
    points(s);
    let there = s.since(1.3, 0.6);
    for (from, to) in [([44.0, 41.0], [38.0, 38.0]), ([71.0, 63.0], [78.0, 58.0]), ([103.0, 34.0], [98.0, 38.0])] {
        put(s, 1, mix(from, to, there));
    }
}

fn turn_view(s: &mut Stage) {
    let by = s.since(1.4, 0.8) * FRAC_PI_2;
    let (sin, cos) = by.sin_cos();
    let at = |p: At| {
        let (x, y) = (0.62 * (p[0] - 68.0), 0.62 * (p[1] - 48.0));
        [68.0 + x * cos - y * sin, 48.0 + x * sin + y * cos]
    };
    let [a, b] = BOARD;
    area(s, [at(a), at([b[0], a[1]]), at(b), at([a[0], b[1]])], laminate());
    for net in nets() {
        s.line(&net.iter().map(|p| at(*p)).collect::<Vec<_>>(), 1.8, front());
    }
    for (p, _) in PLACES {
        let [l, r] = [[p[0] - 10.0, p[1] - 6.0], [p[0] + 10.0, p[1] + 6.0]];
        s.ring(&pulled(l, r).map(at), 1.2, layer(Layer::F_SILK));
    }
    s.key([118.0, 82.0], "Alt R", 1.0);
}

fn catch(s: &mut Stage) {
    board(s, BOARD);
    points(s);
    let pad = [104.0, 63.0];
    s.arc(pad, 6.0, 0.0, TAU, 5.0, front());
    // From point to point, and into the pad beside them.
    let way = [[38.0, 38.0], [58.0, 38.0], [78.0, 58.0], pad];
    let legs = [0.6, 1.3, 2.0].map(|t| s.since(t, 0.25));
    let mut line = vec![way[0]];
    for (i, leg) in legs.iter().enumerate().filter(|(_, l)| **l > 0.0) {
        line.push(mix(way[i], way[i + 1], *leg));
    }
    s.line(&line, TRACK, front());
    s.hand(&[(0.6, way[0]), (0.9, way[1]), (1.3, way[1]), (1.6, way[2]), (2.0, way[2]), (2.4, pad)], &[2.6]);
}

fn next_loose(s: &mut Stage) {
    board(s, BOARD);
    let all = nets();
    let open = [0, 3];
    for (i, net) in all.iter().enumerate() {
        match open.contains(&i) {
            true => s.line(&[net[0], net[net.len() - 1]], THIN + 0.3, theme::TEXT),
            false => s.line(net, 2.6, front()),
        }
    }
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
    let middle = |i: usize| mix(all[i][0], all[i][all[i].len() - 1], 0.5);
    let at = mix(middle(0), middle(3), s.since(1.9, 0.5));
    let near = s.since(0.5, 0.4);
    if near > 0.0 {
        s.arc(at, 16.0 + 20.0 * (1.0 - near), 0.0, TAU, 1.8, theme::WARNING.fade(near));
    }
}

fn loose(s: &mut Stage) {
    board(s, BOARD);
    let near = 1.0 - s.since(0.9, 0.2) + s.since(2.5, 0.2);
    for net in nets() {
        s.line(&[net[0], net[net.len() - 1]], THIN, theme::TEXT.fade(near));
    }
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
}

/// Two tracks, the lower one bent to go around the upper one's via by so much.
fn close_tracks(s: &mut Stage, apart: f32) {
    let c = front();
    s.line(&[[-4.0, 30.0], [66.0, 30.0]], TRACK, c);
    s.dot([66.0, 30.0], 8.0, c);
    s.dot([66.0, 30.0], 3.4, theme::GROUND);
    let y = 46.0;
    let (d, long) = (apart, apart.abs());
    s.line(
        &[[-4.0, y], [44.0 - long, y], [44.0, y + d], [88.0, y + d], [88.0 + long, y], [140.0, y]],
        TRACK,
        c,
    );
}

fn check(s: &mut Stage) {
    close_tracks(s, -4.0);
    let near = s.since(0.8, 0.4);
    if near > 0.0 {
        s.arc([66.0, 39.0], 13.0 + 26.0 * (1.0 - near), 0.0, TAU, 2.0, theme::ERROR.fade(near));
    }
    if s.t > 1.5 {
        note(s, [22.0, 64.0], [114.0, 86.0], 1.0);
        s.field([22.0, 64.0], [24.5, 86.0], 0.0, theme::ERROR);
        s.words([31.0, 75.0], "Too close: 0.1 mm", 10.0, theme::TEXT);
    }
}

fn repair(s: &mut Stage) {
    let gone = s.since(1.3, 0.7);
    close_tracks(s, -4.0 + 14.0 * gone);
    if s.t < 1.5 {
        s.arc([66.0, 39.0], 13.0, 0.0, TAU, 2.0, theme::ERROR);
    }
    let near = s.since(2.4, 0.4);
    tick(s, [66.0, 78.0], near);
}

fn signals(s: &mut Stage) {
    // An edge that rings, and the same one with a resistor.
    let edge = |x: f32, calm: bool| {
        let t = x / 100.0;
        let off = if calm { (-14.0 * t).exp() } else { (-5.0 * t).exp() * (36.0 * t).cos() };
        44.0 - 22.0 * (1.0 - off)
    };
    s.line(&[[12.0, 22.0], [126.0, 22.0]], 0.7, theme::CONTROL);
    let drawn = |to: f32, calm: bool| -> Vec<At> {
        let n = (to * 76.0) as usize;
        (0..=n).map(|i| [16.0 + 1.4 * i as f32, edge(1.4 * i as f32, calm)]).collect()
    };
    let (first, second) = (s.since(0.3, 1.0), s.since(1.6, 0.8));
    if second > 0.0 {
        s.line(&drawn(second, true), 1.6, good());
    }
    if first > 0.0 {
        s.line(&drawn(first, false), 1.6, theme::TEXT);
    }
    // Its overtones against the limit.
    s.line(&[[12.0, 64.0], [70.0, 64.0], [70.0, 58.0], [126.0, 58.0]], 1.4, theme::ERROR);
    s.line(&[[12.0, 88.0], [126.0, 88.0]], 0.7, theme::CONTROL);
    let grown = s.since(2.6, 0.7);
    for (i, h) in [20.0, 28.0, 17.0, 21.0, 12.0, 15.0, 8.0, 10.0].into_iter().enumerate() {
        if grown <= 0.0 {
            break;
        }
        let x = 20.0 + 14.0 * i as f32;
        let color = if i == 1 && s.t > 3.3 { theme::ERROR } else { theme::TEXT };
        s.line(&[[x, 88.0], [x, 88.0 - h * grown]], 1.8, color);
    }
}

/// The place that a part of a way is behind of.
fn along(way: &[At], part: f32) -> At {
    let far = |w: &[At]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    let mut left = part * way.windows(2).map(far).sum::<f32>();
    for w in way.windows(2) {
        let l = far(w);
        if left <= l {
            return mix(w[0], w[1], left / l.max(1e-6));
        }
        left -= l;
    }
    way[way.len() - 1]
}

/// Two signals side by side: one falls behind in a bend, until the other line gets teeth there.
fn pairs(s: &mut Stage) {
    let is_even = s.t > 2.6;
    let outer: &[At] = &[[12.0, 22.0], [92.0, 22.0], [114.0, 44.0], [114.0, 92.0]];
    let plain: &[At] = &[[12.0, 34.0], [87.0, 34.0], [102.0, 49.0], [102.0, 92.0]];
    let teeth: &[At] = &[
        [12.0, 34.0], [44.0, 34.0], [47.0, 41.0], [53.0, 41.0], [56.0, 34.0], [62.0, 34.0], [65.0, 41.0], [71.0, 41.0],
        [74.0, 34.0], [87.0, 34.0], [102.0, 49.0], [102.0, 92.0],
    ];
    let inner = if is_even { teeth } else { plain };
    s.line(outer, 4.0, front().fade(0.75));
    s.line(inner, 4.0, front().fade(0.75));
    let long = |w: &[At]| w.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f32>();
    for i in 0..4 {
        let far = (s.t * 46.0 + i as f32 * 41.0) % 164.0;
        for (way, is_outer) in [(outer, true), (inner, false)] {
            if far > long(way) {
                continue;
            }
            // The outer one is behind from the bend on.
            let is_late = is_outer && !is_even && far > 92.0;
            s.dot(along(way, far / long(way)), 3.0, if is_late { theme::WARNING } else { theme::TEXT });
        }
    }
}

/// A current and its way back, first around a gap in the ground, then without one.
fn returns(s: &mut Stage) {
    let is_whole = s.t > 2.6;
    let ground = layer(Layer::B_CU);
    s.field([10.0, 10.0], [130.0, 92.0], 3.0, ground.fade(0.28));
    if !is_whole {
        s.field([66.0, 10.0], [74.0, 70.0], 0.0, theme::GROUND);
    }
    let (a, b) = ([22.0, 30.0], [118.0, 30.0]);
    let around = [b, [82.0, 34.0], [78.0, 72.0], [70.0, 79.0], [62.0, 72.0], [58.0, 34.0], a];
    let back: &[At] = if is_whole { &[b, a] } else { &around };
    s.line(back, 9.0, ground.fade(0.45));
    s.line(&[a, b], 3.0, front());
    s.pad(a, front());
    s.pad(b, front());
    for i in 0..9 {
        let part = (s.t / 2.4 + i as f32 / 9.0).fract();
        if i % 2 == 0 {
            s.dot(along(&[a, b], part), 1.9, theme::TEXT);
        }
        let mut p = along(back, part);
        p[1] += if is_whole { 7.0 } else { 0.0 };
        s.dot(p, 1.7, ground.mix(theme::TEXT, 0.45));
    }
}

fn what(s: &mut Stage) {
    let (a, b) = ([18.0, 20.0], [118.0, 44.0]);
    s.line(&bend(a, b), 6.0, front());
    s.pad(a, front());
    s.pad(b, front());
    let near = s.since(1.5, 0.3);
    if near > 0.0 {
        note(s, [20.0, 58.0], [122.0, 90.0], near);
        s.words([26.0, 67.0], "1.5 mm wide, as it", 10.0, theme::TEXT.fade(near));
        s.words([26.0, 80.0], "carries 2 A", 10.0, theme::TEXT.fade(near));
    }
    s.key([98.0, 22.0], "?", 1.2);
    s.hand(&[(0.1, [70.0, 86.0]), (0.8, [62.0, 20.0])], &[]);
}

fn space(s: &mut Stage) {
    // Once around by half a turn, seen from above at a slant.
    let turn = -0.5 + 2.6 * soft((s.t - 0.6) / 2.8);
    let (sin, cos) = turn.sin_cos();
    let see = |[x, y, z]: [f32; 3]| {
        let (u, v) = (x * cos - y * sin, x * sin + y * cos);
        [68.0 + u, 52.0 + 0.55 * v - 0.84 * z]
    };
    let slab = |s: &mut Stage, m: At, [w, d]: At, [low, high]: At, top: Color, side: Color| {
        let ring = [[-w, -d], [w, -d], [w, d], [-w, d]].map(|c| [m[0] + c[0], m[1] + c[1]]);
        for i in 0..4 {
            let (p, q) = (ring[i], ring[(i + 1) % 4]);
            // Only the sides that look to the front.
            let out = [(p[0] + q[0]) / 2.0 - m[0], (p[1] + q[1]) / 2.0 - m[1]];
            if out[0] * sin + out[1] * cos > 0.0 {
                let wall =
                    [[p[0], p[1], high], [q[0], q[1], high], [q[0], q[1], low], [p[0], p[1], low]];
                area(s, wall.map(see), side);
            }
        }
        area(s, ring.map(|c| see([c[0], c[1], high])), top);
    };
    let (green, dark) = (Color::hex(0x1F6B4A), Color::hex(0x8A7A4A));
    slab(s, [0.0, 0.0], [46.0, 30.0], [0.0, 3.0], green, dark);
    let mut parts = [
        ([-8.0, 2.0], [13.0, 13.0], 6.0, 0x2B2B2E),
        ([28.0, -14.0], [7.0, 5.0], 9.0, 0xC8C8C8),
        ([-34.0, 16.0], [5.0, 3.5], 4.0, 0xB08A55),
        ([28.0, 16.0], [5.0, 3.5], 4.0, 0xB08A55),
    ];
    // Those behind come first.
    let far = |m: &At| m[0] * sin + m[1] * cos;
    parts.sort_by(|a, b| far(&a.0).total_cmp(&far(&b.0)));
    for (m, half, high, color) in parts {
        let top = Color::hex(color);
        slab(s, m, half, [3.0, 3.0 + high], top, top.mix(Color::hex(0), 0.35));
    }
    s.hand(
        &[(0.1, [116.0, 92.0]), (0.5, [104.0, 82.0]), (0.7, [104.0, 82.0]), (3.4, [36.0, 84.0])],
        &[0.6],
    );
}

fn live(s: &mut Stage) {
    board(s, BOARD);
    let (button, light) = ([36.0, 54.0], [100.0, 40.0]);
    let is_down = (1.0..2.2).contains(&s.t) || s.t > 3.2;
    let lit = if is_down { 1.0 } else { 0.0 };
    s.line(&[[46.0, 54.0], [74.0, 54.0], [88.0, 40.0]], 2.6, front());
    // What flows.
    if is_down {
        for i in 0..5 {
            let part = (s.t * 0.7 + 0.2 * i as f32).fract();
            let way = [[46.0, 54.0], [74.0, 54.0], [88.0, 40.0]];
            let p = begun(&way, part);
            s.dot(p[p.len() - 1], 1.8, theme::TEXT);
        }
    }
    s.field(
        [button[0] - 10.0, button[1] - 10.0],
        [button[0] + 10.0, button[1] + 10.0],
        1.5,
        theme::QUIET,
    );
    s.dot(button, if is_down { 5.2 } else { 6.5 }, Color::hex(0x202024));
    for i in (1..=6).rev() {
        s.dot(light, 5.0 + 3.6 * i as f32, Color::hex(0x5DFF7A).fade(0.09 * lit));
    }
    let own = Color::hex(0x2F6B3B).mix(Color::hex(0xB8FFC4), lit);
    s.field([light[0] - 8.0, light[1] - 5.0], [light[0] + 8.0, light[1] + 5.0], 1.0, own);
    s.words([88.0, 74.0], if is_down { "3.3 V" } else { "0 V" }, 11.0, theme::TEXT);
    s.hand(&[(0.1, [70.0, 84.0]), (0.8, button)], &[1.0, 3.2]);
}

fn heat(s: &mut Stage) {
    board(s, BOARD);
    let warm = s.since(0.4, 2.0);
    let (hot, mild) = (Color::hex(0xFFD35A), Color::hex(0xD0402A));
    for i in (1..=14).rev() {
        let far = i as f32 / 14.0;
        s.dot(PLACES[0].0, 34.0 * far * (0.4 + 0.6 * warm), hot.mix(mild, far).fade(0.13 * warm));
    }
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
    let degrees = 25.0 + 43.0 * warm;
    s.words([52.0, 78.0], &format!("{degrees:.0} °C"), 11.0, theme::TEXT);
}

/// The same board twice, and one of them stays cooler.
fn versions(s: &mut Stage) {
    let warm = s.since(0.4, 1.6);
    let (hot, mild) = (Color::hex(0xFFD35A), Color::hex(0xD0402A));
    for (x, name, most) in [(36.0, "Before", 43.0), (100.0, "Now", 19.0)] {
        board(s, [[x - 26.0, 18.0], [x + 26.0, 62.0]]);
        let size = 20.0 * most / 43.0 * (0.4 + 0.6 * warm);
        for i in (1..=10).rev() {
            let far = i as f32 / 10.0;
            s.dot([x, 40.0], size * far, hot.mix(mild, far).fade(0.15 * warm));
        }
        s.field([x - 6.0, 34.0], [x + 6.0, 46.0], 1.0, theme::CONTROL);
        s.words([x - 14.0, 10.0], name, 9.0, theme::QUIET);
        s.words([x - 14.0, 74.0], &format!("{:.0} °C", 25.0 + most * warm), 11.0, theme::TEXT);
    }
    if s.t > 2.4 {
        s.words([42.0, 88.0], "24 °C cooler", 10.0, theme::TEXT);
    }
}

/// The two tips of a meter find a voltage that is wrong, and the part that is the cause lights up.
/// A sign on the board, and what somebody says there.
fn remarks(s: &mut Stage) {
    board(s, BOARD);
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
    let [x, y] = PLACES[0].0;
    if s.t > 0.9 {
        s.dot([x, y - 14.0], 6.0, theme::TEXT);
        s.words([x - 2.5, y - 14.0], "1", 9.0, theme::INK);
        note(s, [20.0, 58.0], [120.0, 94.0], s.since(0.9, 0.3));
        let typed = s.typed("Too close to the edge?", 1.2).to_owned();
        s.words([25.0, 68.0], &typed, 9.0, theme::TEXT);
        s.words([25.0, 84.0], "Moved it 2 mm", 9.0, theme::QUIET.fade(s.since(2.9, 0.4)));
    }
    s.hand(&[(0.1, [110.0, 86.0]), (0.7, [x, y - 14.0])], &[0.8]);
}

/// Points that get their ticks, one after the other.
fn review(s: &mut Stage) {
    for (i, words) in ["Plugs are at the edge", "Holes fit the case", "Parts can be bought"].into_iter().enumerate() {
        let y = 24.0 + 24.0 * i as f32;
        s.ring(&pulled([16.0, y - 5.0], [26.0, y + 5.0]), 1.0, theme::CONTROL);
        let near = s.since(0.7 + 0.9 * i as f32, 0.3);
        if near > 0.0 {
            s.line(&[[18.0, y], [20.5, y + 3.0], [25.0, y - 4.0]], 1.6, theme::TEXT.fade(near));
        }
        s.words([34.0, y], words, 9.0, theme::TEXT);
    }
    let at = |i: usize| [21.0, 26.0 + 24.0 * i as f32];
    s.hand(&[(0.1, [90.0, 88.0]), (0.6, at(0)), (0.8, at(0)), (1.5, at(1)), (1.7, at(1)), (2.4, at(2))], &[0.7, 1.6, 2.5]);
}

fn first_on(s: &mut Stage) {
    board(s, BOARD);
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
    let down = s.since(0.4, 0.8);
    let away = 26.0 * (1.0 - down);
    let [a, b] = [PLACES[1].0, PLACES[2].0];
    s.dot([a[0], a[1] - away], 5.0, Color::hex(0xE5484D));
    s.dot([b[0], b[1] - away], 5.0, Color::hex(0x101214));
    if s.t > 1.4 {
        s.words([20.0, 80.0], "0.9 V", 12.0, theme::ERROR);
        s.words([64.0, 80.0], "should be 3.3 V", 9.0, theme::QUIET);
    }
    let found = s.since(2.4, 0.5);
    s.dot(PLACES[0].0, 11.0, theme::ERROR.fade(0.55 * found));
}

/// A spectrum on a cable, the limit above which it is too loud, and a coil that brings it below.
fn conducted(s: &mut Stage) {
    s.field([10.0, 8.0], [126.0, 64.0], 2.0, theme::GROUND);
    let quiet = s.since(2.6, 0.7);
    s.line(&[[10.0, 30.0], [44.0, 40.0], [78.0, 40.0], [78.0, 36.0], [126.0, 36.0]], 1.8, theme::ERROR);
    let heights = [44.0, 38.0, 33.0, 24.0, 20.0, 23.0, 16.0, 12.0, 14.0, 9.0];
    for (i, high) in heights.into_iter().enumerate() {
        let x = 18.0 + 11.0 * i as f32;
        let up = s.since(0.3 + 0.08 * i as f32, 0.3);
        let high = high * up * (1.0 - quiet * (0.35 + 0.045 * i as f32));
        s.line(&[[x, 64.0], [x, 64.0 - high]], 2.2, if quiet > 0.5 { good() } else { theme::TEXT });
    }
    // The plug at the left, the converter at the right, and the filter between them.
    s.line(&[[18.0, 84.0], [112.0, 84.0]], 2.0, front());
    s.field([8.0, 74.0], [20.0, 94.0], 2.0, theme::CONTROL);
    chip(s, [114.0, 84.0]);
    let there = s.since(2.0, 0.4);
    s.field([54.0, 77.0], [72.0, 91.0], 2.0, Color::hex(0x44506B).fade(there));
    s.line(&[[40.0, 84.0], [40.0, 94.0]], 2.0, front().fade(there));
    s.dot([40.0, 88.0], 4.0, good().fade(there));
}

fn shocks(s: &mut Stage) {
    // Twice the same spark: once into the chip, once past it through a diode to ground.
    board(s, [[14.0, 8.0], [128.0, 88.0]]);
    s.line(&[[26.0, 50.0], [95.0, 50.0]], 2.0, front());
    s.field([8.0, 38.0], [26.0, 62.0], 2.0, theme::CONTROL);
    chip(s, [107.0, 50.0]);
    let is_saved = s.t > 2.3;
    let start = if is_saved { 2.9 } else { 0.5 };
    if is_saved {
        let there = s.since(2.3, 0.4);
        s.line(&[[40.0, 50.0], [40.0, 80.0]], 2.0, front().fade(there));
        s.dot([40.0, 62.0], 6.0, good().fade(there));
    }
    let near = 1.0 - s.since(start + 0.9, 0.4);
    let flash = s.since(start, 0.15) * near;
    let bolt = Color::hex(0xF5C542).fade(flash);
    s.line(&[[4.0, 8.0], [15.0, 18.0], [9.0, 24.0], [18.0, 38.0]], 2.4, bolt);
    let runs = s.since(start + 0.15, 0.5);
    let end = if is_saved { 40.0 } else { 92.0 };
    s.line(&[[26.0, 50.0], [26.0 + (end - 26.0) * runs, 50.0]], 3.4, bolt);
    if is_saved {
        s.line(&[[40.0, 50.0], [40.0, 50.0 + 30.0 * s.since(start + 0.4, 0.3)]], 3.4, bolt);
        s.words([90.0, 78.0], "bears it", 9.0, theme::QUIET.fade(s.since(start + 0.9, 0.3)));
    } else {
        let gone = s.since(start + 0.6, 0.3);
        s.dot([107.0, 50.0], 17.0, theme::ERROR.fade(0.6 * gone));
        s.words([95.0, 78.0], "15 A", 11.0, theme::ERROR.fade(gone));
    }
}

/// Twice the same battery the wrong way round: once the chip dies, once a transistor at the plug stays closed.
fn misuse(s: &mut Stage) {
    board(s, [[44.0, 20.0], [128.0, 80.0]]);
    let is_saved = s.t > 2.5;
    let start = if is_saved { 2.9 } else { 0.3 };
    // The battery comes from the left, with plus where minus belongs.
    let x = -34.0 * (1.0 - s.since(start, 0.5));
    s.field([8.0 + x, 38.0], [36.0 + x, 62.0], 2.0, theme::CONTROL);
    s.field([36.0 + x, 42.0], [40.0 + x, 48.0], 1.0, theme::QUIET);
    s.field([36.0 + x, 52.0], [40.0 + x, 58.0], 1.0, theme::QUIET);
    s.words([28.0 + x, 45.0], "-", 12.0, theme::TEXT);
    s.words([28.0 + x, 55.0], "+", 12.0, theme::TEXT);
    s.line(&[[44.0, 45.0], [96.0, 45.0]], 2.0, front());
    s.line(&[[44.0, 55.0], [96.0, 55.0]], 2.0, front());
    chip(s, [107.0, 50.0]);
    let runs = s.since(start + 0.6, 0.4);
    if is_saved {
        let there = s.since(2.5, 0.3);
        s.field([60.0, 39.0], [72.0, 51.0], 2.0, Color::hex(0x44506B).fade(there));
        s.line(&[[44.0, 45.0], [44.0 + 15.0 * runs, 45.0]], 3.4, theme::ERROR.fade(runs));
        s.dot([66.0, 45.0], 4.0, good().fade(s.since(start + 1.0, 0.3)));
        s.words([95.0, 72.0], "survives", 9.0, theme::QUIET.fade(s.since(start + 1.1, 0.3)));
    } else {
        let near = 1.0 - s.since(2.2, 0.3);
        s.line(&[[44.0, 45.0], [44.0 + 50.0 * runs, 45.0]], 3.4, theme::ERROR.fade(runs * near));
        s.dot([107.0, 50.0], 17.0, theme::ERROR.fade(0.6 * s.since(start + 1.0, 0.3) * near));
    }
}

/// One part after the other gets a cross, and a line says what comes of it.
fn encase(s: &mut Stage) {
    // A case cut open, seen from the side: the board comes in, and its plug is not where the opening is.
    let down = 1.0 - s.since(0.3, 0.9);
    let y = -46.0 * down;
    let wall = theme::TEXT;
    s.line(&[[14.0, 34.0], [14.0, 88.0], [122.0, 88.0], [122.0, 70.0]], 2.4, wall);
    s.line(&[[122.0, 54.0], [122.0, 34.0]], 2.4, wall);
    for x in [34.0, 102.0] {
        s.line(&[[x, 88.0], [x, 80.0]], 2.4, wall);
    }
    let green = Color::hex(0x1F6B4A);
    area(s, [[20.0, 75.0 + y], [116.0, 75.0 + y], [116.0, 79.0 + y], [20.0, 79.0 + y]], green);
    area(s, [[98.0, 65.0 + y], [120.0, 65.0 + y], [120.0, 75.0 + y], [98.0, 75.0 + y]], theme::QUIET);
    area(s, [[40.0, 38.0 + y], [54.0, 38.0 + y], [54.0, 75.0 + y], [40.0, 75.0 + y]], Color::hex(0x44506B));
    area(s, [[66.0, 69.0 + y], [86.0, 69.0 + y], [86.0, 75.0 + y], [66.0, 75.0 + y]], Color::hex(0x2B2B2E));
    // The lid closes, and meets the tall part.
    let lid = 12.0 + 30.0 * s.since(1.4, 0.6);
    s.line(&[[12.0, lid], [124.0, lid]], 2.4, wall);
    for (from, at, words) in [(2.1, [47.0, 42.0], "too tall"), (2.9, [121.0, 66.0], "0.5 mm off")] {
        let lit = s.since(from, 0.3);
        if lit > 0.0 {
            s.dot(at, 11.0, theme::ERROR.fade(0.35 * lit));
            s.dot(at, 3.0, theme::ERROR.fade(lit));
            let gone = if from < 2.5 { s.since(2.8, 0.2) } else { 0.0 };
            s.words([68.0, 100.0], words, 12.0, theme::ERROR.fade(lit * (1.0 - gone)));
        }
    }
}

fn broken(s: &mut Stage) {
    board(s, BOARD);
    for (i, p) in PLACES.iter().enumerate() {
        put(s, i, p.0);
    }
    let all = [(0, "dies", theme::ERROR), (1, "212 °C", theme::ERROR), (2, "goes on", theme::QUIET)];
    for (i, (part, words, color)) in all.into_iter().enumerate() {
        let from = 0.4 + 1.3 * i as f32;
        let (now, gone) = (s.since(from, 0.3), s.since(from + 1.1, 0.2));
        let lit = if i == 2 { now } else { now * (1.0 - gone) };
        if lit <= 0.0 {
            continue;
        }
        let [x, y] = PLACES[part].0;
        s.dot([x, y], 11.0, color.fade(0.35 * lit));
        for [a, b] in [[-6.0, 6.0], [6.0, -6.0]] {
            s.line(&[[x + a, y - 6.0], [x + b, y + 6.0]], 2.0, theme::TEXT.fade(lit));
        }
        s.words([42.0, 88.0], words, 12.0, color.fade(lit));
    }
}

/// A board swings, and the joint of the part in its middle cracks.
fn cracks(s: &mut Stage) {
    let now = s.since(0.3, 3.0);
    let swing = 9.0 * (now * 38.0).sin() * (1.0 - now * 0.35);
    let at = |x: f32| [x, 58.0 - swing * (std::f32::consts::PI * (x - 16.0) / 108.0).sin()];
    let board: Vec<At> = (0..=27).map(|i| at(16.0 + 4.0 * i as f32)).collect();
    s.line(&board, 4.0, theme::CONTROL);
    for x in [16.0, 124.0] {
        s.line(&[[x, 50.0], [x, 74.0]], 3.0, theme::QUIET);
    }
    let is_cracked = now >= 0.75;
    let high = at(70.0)[1] - 10.0;
    s.line(&[[52.0, high], [88.0, high]], 10.0, theme::QUIET);
    for x in [54.0, 86.0] {
        let color = if is_cracked && x > 80.0 { theme::ERROR } else { good() };
        s.line(&[[x, high + 5.0], [x, at(x)[1] - 2.0]], 4.0, color);
    }
    if is_cracked {
        s.line(&[[92.0, high - 2.0], [95.0, high + 3.0], [91.0, high + 6.0], [95.0, high + 11.0]], 1.6, theme::ERROR);
        s.words([58.0, 26.0], "9 months", 9.0, theme::ERROR);
    }
}

/// A line for each part grows, year after year, until it is worn out.
fn ages(s: &mut Stage) {
    let years = s.since(0.4, 3.0);
    for (i, (name, lasts, words)) in [("Fan", 0.3, "4 years"), ("Relay", 0.62, "9 years"), ("Battery", 0.7, "10 years")].into_iter().enumerate() {
        let y = 22.0 + 28.0 * i as f32;
        s.words([14.0, y - 6.0], name, 9.0, theme::QUIET);
        s.line(&[[14.0, y + 4.0], [126.0, y + 4.0]], 1.0, theme::CONTROL);
        let is_gone = years >= lasts;
        let color = if is_gone && i == 0 { theme::ERROR } else { good() };
        let part = years.min(lasts).max(0.01);
        s.line(&[[14.0, y + 4.0], [14.0 + 112.0 * part, y + 4.0]], 3.0, color);
        if is_gone {
            s.words([88.0, y - 6.0], words, 9.0, if i == 0 { theme::ERROR } else { theme::TEXT });
        }
    }
}

/// A battery that empties in steps, each time the board wakes, and what took it.
fn battery(s: &mut Stage) {
    let time = s.since(0.3, 3.4);
    // Three times awake: the level falls then, and hardly in between.
    let gone: f32 = (0..3).map(|k| ((time - 0.12 - 0.3 * k as f32) / 0.08).clamp(0.0, 1.0)).sum::<f32>() / 3.0;
    s.line(&[[14.0, 16.0], [54.0, 16.0], [54.0, 36.0], [14.0, 36.0], [14.0, 16.0]], 1.4, theme::TEXT);
    s.line(&[[58.0, 22.0], [58.0, 30.0]], 2.4, theme::TEXT);
    let full = 34.0 * (1.0 - 0.75 * gone);
    s.line(&[[17.0, 26.0], [17.0 + full, 26.0]], 12.0, if gone > 0.9 { theme::WARNING } else { good() });
    let mut wave = vec![[68.0, 34.0]];
    for k in 0..3 {
        let x = 68.0 + 58.0 * (0.12 + 0.3 * k as f32);
        wave.extend([[x, 34.0], [x, 18.0], [x + 5.0, 18.0], [x + 5.0, 34.0]]);
    }
    wave.push([126.0, 34.0]);
    let until = 68.0 + 58.0 * time;
    wave.retain(|p| p[0] <= until);
    let level = wave.last().map_or(34.0, |p| p[1]);
    wave.push([until, level]);
    s.line(&wave, 1.6, theme::TRACES[0].on(theme::GROUND));
    for (i, (name, part)) in [("Processor", 0.8), ("Lamp", 0.3), ("Regulator", 0.12)].into_iter().enumerate() {
        let y = 52.0 + 16.0 * i as f32;
        s.words([14.0, y - 4.0], name, 8.0, theme::QUIET);
        let long = (62.0 * part * gone).max(0.5);
        s.line(&[[64.0, y], [64.0 + long, y]], 3.0, if i == 0 { theme::WARNING } else { theme::QUIET });
    }
}

/// The supply of a board: it jumps at the plug, falls slowly, and comes back before it is low.
fn cycling(s: &mut Stage) {
    let wide = 112.0 * s.since(0.3, 3.8);
    // What the chip bears, and below what it starts anew.
    s.line(&[[14.0, 26.0], [126.0, 26.0]], 0.8, theme::ERROR.fade(0.7));
    s.line(&[[14.0, 72.0], [126.0, 72.0]], 0.8, theme::TEXT.fade(0.3));
    s.words([98.0, 75.0], "Reset", 7.0, theme::QUIET);
    let high = |x: f32| match x {
        x if x < 8.0 => 84.0,
        x if x < 50.0 => 38.0 - 24.0 * (-(x - 8.0) / 7.0).exp() * ((x - 8.0) / 2.2).cos().abs(),
        x if x < 82.0 => 64.0 - 26.0 * (-(x - 50.0) / 10.0).exp(),
        _ => 38.0,
    };
    let all: Vec<[f32; 2]> = (0..=wide as usize).map(|x| [14.0 + x as f32, high(x as f32)]).collect();
    s.line(&all, WIRE + 0.4, good());
    if wide > 78.0 {
        s.line(&[[80.0, 64.0], [80.0, 71.0]], 1.2, theme::WARNING);
    }
}

fn exact(s: &mut Stage) {
    // A scale with the number, and around it how far off it can be. Then the part with the longest line is replaced.
    let wide = s.since(0.3, 0.9) * (1.0 - 0.72 * s.since(2.4, 0.9));
    s.line(&[[14.0, 30.0], [126.0, 30.0]], 1.0, theme::CONTROL);
    for i in 0..=8 {
        let x = 14.0 + 14.0 * i as f32;
        s.line(&[[x, 30.0], [x, if i % 4 == 0 { 22.0 } else { 26.0 }]], 1.0, theme::QUIET);
    }
    if wide > 0.0 {
        s.line(&[[70.0 - 44.0 * wide, 30.0], [70.0 + 44.0 * wide, 30.0]], 4.0, good());
    }
    s.line(&[[70.0, 18.0], [70.0, 36.0]], 1.6, theme::TEXT);
    for (i, (name, part, after)) in [("Reference", 1.0, 0.1), ("Resistor", 0.3, 0.3), ("Amplifier", 0.16, 0.16)].into_iter().enumerate() {
        let y = 54.0 + 20.0 * i as f32;
        s.words([14.0, y - 4.0], name, 9.0, theme::QUIET);
        let now = (part + (after - part) * s.since(2.4, 0.9)) * s.since(0.5 + 0.2 * i as f32, 0.7);
        s.line(&[[68.0, y], [68.0 + 58.0 * now.max(0.01), y]], 3.0, if i == 0 && s.since(2.4, 0.9) < 1.0 { theme::WARNING } else { good() });
    }
}

fn plots(s: &mut Stage) {
    // A wire with a resistor in it, and below what goes in and what comes out.
    s.line(&[[12.0, 24.0], [46.0, 24.0]], 1.6, good());
    s.line(&[[74.0, 24.0], [126.0, 24.0]], 1.6, good());
    s.line(&[[46.0, 18.0], [74.0, 18.0], [74.0, 30.0], [46.0, 30.0], [46.0, 18.0]], 1.4, theme::TEXT);
    s.line(&[[12.0, 44.0], [12.0, 90.0], [126.0, 90.0]], 0.8, theme::CONTROL);
    let wave = |high: f32, late: f32, part: f32| -> Vec<At> {
        let n = ((112.0 * part) as usize).max(1);
        (0..=n).map(|i| [13.0 + i as f32, 67.0 - high * (0.11 * i as f32 - late).sin()]).collect()
    };
    for (from, high, late, color) in [(0.9, 19.0, 0.0, theme::TRACES[0]), (2.2, 9.0, 0.9, theme::TRACES[1])] {
        let part = s.since(from, 0.9);
        if part > 0.0 {
            s.line(&wave(high, late, part), 1.8, color.on(theme::GROUND));
        }
    }
    s.hand(&[(0.1, [64.0, 58.0]), (0.6, [28.0, 25.0]), (1.4, [28.0, 25.0]), (2.0, [104.0, 25.0])], &[0.8, 2.1]);
}

/// The simulated curve lies there, the measured one comes and slides over it, and where they differ words come.
fn measured(s: &mut Stage) {
    s.line(&[[12.0, 12.0], [12.0, 88.0], [128.0, 88.0]], 0.8, theme::CONTROL);
    let curve = |slow: f32, by: f32| -> Vec<At> {
        (0..=110).map(|i| {
            let turn = (i as f32 / 44.0).fract() * 44.0;
            let up = if turn < 24.0 { 1.0 - (-turn / slow).exp() } else { (-(turn - 24.0) / 0.8).exp() };
            [14.0 + i as f32 + by, 78.0 - 46.0 * up]
        }).collect()
    };
    s.line(&curve(1.5, 0.0), 1.6, good());
    let there = s.since(0.6, 0.4);
    if there > 0.0 {
        let by = 26.0 * (1.0 - s.since(1.3, 0.9));
        let real: Vec<At> = curve(6.0, by).into_iter().filter(|p| p[0] < 126.0).collect();
        s.line(&real, 1.8, theme::TEXT.fade(there));
    }
    s.words([70.0, 18.0], "220 pF more", 10.0, theme::TEXT.fade(s.since(2.6, 0.3)));
}

fn analyzer(s: &mut Stage) {
    // The antenna, and waves that leave it.
    let mut points = vec![[14.0, 84.0], [14.0, 24.0]];
    for i in 0..3 {
        let x = 14.0 + 10.0 * i as f32;
        points.extend([[x, 20.0], [x + 5.0, 20.0], [x + 5.0, 40.0], [x + 10.0, 40.0]]);
    }
    s.line(&points, 2.6, front());
    // What comes back is least where it fits.
    let (left, low) = (58.0, 82.0);
    s.line(&[[left, 14.0], [left, low], [130.0, low]], 0.8, theme::CONTROL);
    let fits = s.since(2.0, 0.9);
    let curve = |deep: f32, at: f32| -> Vec<At> {
        let y = |x: f32| 22.0 + deep / (1.0 + ((x - at) / 7.0).powi(2));
        (0..=66).map(|i| [left + 3.0 + i as f32, y(left + 3.0 + i as f32)]).collect()
    };
    s.field([91.0, 14.0], [101.0, low], 0.0, theme::QUIET.fade(0.3));
    let part = s.since(0.3, 1.2);
    if part > 0.0 {
        let all = curve(18.0 + 36.0 * fits, 112.0 - 16.0 * fits);
        let n = ((all.len() as f32 * part) as usize).max(2);
        s.line(&all[..n], 1.8, theme::TEXT.mix(good(), fits));
    }
    s.words([82.0, 90.0], "2.4 GHz", 8.0, theme::QUIET);
}

fn make(s: &mut Stage) {
    let apart = s.since(0.5, 0.9);
    let gone = s.since(2.2, 0.8);
    let colors = [front(), layer(Layer::F_MASK), layer(Layer::F_SILK), layer(Layer::EDGE)];
    // A folder at the right, with the sheets on their way into it.
    let folder = [104.0, 52.0];
    let c = theme::QUIET;
    s.field([84.0, 36.0], [100.0, 44.0], 1.5, c);
    s.field([84.0, 40.0], [128.0, 74.0], 1.5, c);
    for (i, color) in colors.into_iter().enumerate() {
        let i = i as f32;
        let own = [38.0 + (i - 1.5) * 3.0 * apart, 50.0 + (i - 1.5) * 13.0 * apart];
        let [x, y] = mix(own, folder, gone);
        let k = 1.0 - 0.6 * gone;
        let form = [[-18.0, 8.0], [6.0, -8.0], [26.0, -2.0], [2.0, 14.0]];
        let form = form.map(|p| [x + p[0] * k, y + p[1] * k]);
        area(s, form, color.mix(theme::GROUND, 0.25));
        s.ring(&form, 0.8, theme::GROUND);
    }
    s.field([84.0, 50.0], [128.0, 74.0], 1.5, c.mix(theme::TEXT, 0.3));
    let near = s.since(3.1, 0.4);
    tick(s, [118.0, 78.0], near);
}

fn print(s: &mut Stage) {
    let out = 46.0 * s.since(0.6, 1.8);
    // The paper comes from below the machine, so what is still inside is covered by it.
    let y = 40.0 + out - 46.0;
    s.field([42.0, y], [94.0, y + 46.0], 0.0, PAPER);
    let dark = PRINT;
    s.ring(&pulled([42.0, y], [94.0, y + 46.0]), 0.8, dark.fade(0.6));
    s.ring(&pulled([48.0, y + 8.0], [64.0, y + 22.0]), 1.2, dark);
    s.line(&[[64.0, y + 15.0], [82.0, y + 15.0], [82.0, y + 34.0], [54.0, y + 34.0]], 1.2, dark);
    s.dot([82.0, y + 24.0], 3.0, dark);
    s.field([0.0, 0.0], [136.0, 40.0], 0.0, theme::GROUND);
    s.field([26.0, 16.0], [110.0, 42.0], 3.0, theme::QUIET);
    s.field([36.0, 36.0], [100.0, 40.0], 1.0, theme::GROUND);
    s.dot([100.0, 25.0], 2.4, good());
}

/// Dots appear row by row where a layer is bare.
fn balance(s: &mut Stage) {
    s.field([12.0, 10.0], [124.0, 78.0], 2.0, laminate());
    s.line(&[[18.0, 20.0], [44.0, 20.0], [52.0, 28.0], [118.0, 28.0]], 2.4, front());
    s.line(&[[18.0, 28.0], [40.0, 28.0], [48.0, 36.0], [48.0, 72.0]], 2.4, front());
    s.field([18.0, 40.0], [40.0, 72.0], 1.5, front());
    for (i, y) in [38.0, 46.0, 54.0, 62.0, 70.0].into_iter().enumerate() {
        let lit = s.since(0.5 + 0.35 * i as f32, 0.3);
        for x in 0..8 {
            s.dot([58.0 + 8.0 * x as f32, y], 2.4, front().fade(lit));
        }
    }
}

/// A cut through a board: a wide drill comes from below and takes the lower half of a hole away.
fn backdrill(s: &mut Stage) {
    let deep = s.since(0.6, 1.0);
    let out = s.since(1.9, 0.8);
    s.field([12.0, 20.0], [124.0, 64.0], 1.0, laminate());
    let long = 44.0 - 24.0 * deep;
    // The copper of the hole, a wire to it on the top and one that leaves it inside.
    for x in [58.0, 72.0] {
        s.field([x, 20.0], [x + 4.0, 20.0 + long], 0.0, front());
    }
    s.field([16.0, 18.0], [62.0, 21.0], 0.5, front());
    s.field([72.0, 33.0], [120.0, 36.0], 0.5, front());
    s.field([62.0, 18.0], [72.0, 64.0], 0.0, theme::GROUND);
    // What the drill took away.
    s.field([54.0, 64.0 - 24.0 * deep], [80.0, 64.0], 0.0, theme::GROUND);
    let tip = 66.0 - 26.0 * deep + 26.0 * out;
    s.field([55.0, tip], [79.0, 88.0], 1.0, theme::QUIET);
}

/// A frame of needles goes up to the board, and one net after the other is fine.
fn probes(s: &mut Stage) {
    let up = 14.0 * s.since(0.6, 0.8);
    s.field([12.0, 30.0], [124.0, 36.0], 1.0, laminate());
    let places = [24.0, 44.0, 64.0, 84.0, 104.0];
    for x in places {
        s.field([x - 5.0, 36.0], [x + 5.0, 38.5], 0.5, front());
    }
    s.field([12.0, 74.0 - up], [124.0, 82.0 - up], 1.5, theme::CONTROL);
    for (i, x) in places.into_iter().enumerate() {
        s.line(&[[x, 74.0 - up], [x, 56.0 - up]], 2.2, theme::QUIET);
        s.line(&[[x, 56.0 - up], [x, 53.0 - up]], 1.0, theme::TEXT);
        let ok = s.since(1.6 + 0.25 * i as f32, 0.2);
        s.line(&begun(&[[x - 4.0, 19.0], [x - 1.0, 22.0], [x + 5.0, 14.0]], ok), 1.6, theme::TEXT);
    }
}

/// A drawing of a board, to which a size and a note come.
fn drawings(s: &mut Stage) {
    sheet(s, [10.0, 8.0], [116.0, 80.0], "");
    let dark = PRINT;
    s.ring(&pulled([34.0, 24.0], [84.0, 58.0]), 1.4, dark);
    for at in [[40.0, 30.0], [78.0, 30.0], [40.0, 52.0], [78.0, 52.0]] {
        s.ring(&pulled([at[0] - 2.0, at[1] - 2.0], [at[0] + 2.0, at[1] + 2.0]), 0.8, dark);
    }
    // The table with the layers.
    for i in 0..4 {
        let y = 20.0 + 5.0 * i as f32;
        s.line(&[[96.0, y], [120.0, y]], 0.8, dark.fade(0.6));
    }
    let size = s.since(0.8, 0.8);
    s.line(&begun(&[[40.0, 54.0], [40.0, 74.0]], size), 0.6, dark);
    s.line(&begun(&[[78.0, 54.0], [78.0, 74.0]], size), 0.6, dark);
    let across = s.since(1.5, 0.6);
    s.line(&begun(&[[40.0, 71.5], [78.0, 71.5]], across), 0.8, dark);
    if across >= 1.0 {
        s.words([54.0, 65.0], "38", 7.0, dark);
    }
    let arrow = s.since(2.4, 0.6);
    s.line(&begun(&[[98.0, 60.0], [80.0, 52.5]], arrow), 0.8, dark);
    if arrow > 0.0 {
        s.words([99.0, 56.0], "M3", 8.0, dark.fade(arrow));
    }
}

fn variants(s: &mut Stage) {
    board(s, [[8.0, 8.0], [128.0, 70.0]]);
    let few = s.since(1.4, 0.4) - s.since(3.2, 0.4);
    chip(s, [44.0, 38.0]);
    for (i, p) in [[84.0, 24.0], [84.0, 52.0], [112.0, 38.0]].into_iter().enumerate() {
        s.part(p, if i == 2 { FRAC_PI_2 } else { 0.0 }, false);
        // Where nothing is fitted, only the empty pads are left.
        if i > 0 && few < 1.0 {
            let c = Color::hex(0xB08A55).fade(1.0 - few);
            let [w, h] = if i == 2 { [4.0, 11.0] } else { [11.0, 4.0] };
            s.field([p[0] - w, p[1] - h], [p[0] + w, p[1] + h], 1.0, c);
        } else if i == 0 {
            s.field(
                [p[0] - 11.0, p[1] - 4.0],
                [p[0] + 11.0, p[1] + 4.0],
                1.0,
                Color::hex(0xB08A55),
            );
        }
    }
    let is_few = few > 0.5;
    for (name, x, is_on) in [("Full", 30.0, !is_few), ("Lite", 78.0, is_few)] {
        if is_on {
            note(s, [x - 6.0, 75.0], [x + 34.0, 91.0], 1.0);
        }
        s.words([x + 4.0, 83.0], name, 11.0, if is_on { theme::TEXT } else { theme::QUIET });
    }
}

fn around(s: &mut Stage) {
    s.chip([46.0, 26.0], [90.0, 74.0]);
    s.pin([106.0, 38.0], -16.0);
    s.pin([30.0, 62.0], 16.0);
    s.words([70.0, 38.0], "VCC", 9.0, ink(Ink::PinName));
    s.words([50.0, 62.0], "RST", 9.0, ink(Ink::PinName));
    let (green, body) = (good(), ink(Ink::Body));
    let near = s.since(0.9, 0.5);
    if near > 0.0 {
        // A capacitor from the supply to ground.
        let c = body.fade(near);
        s.line(&[[106.0, 38.0], [120.0, 38.0], [120.0, 50.0]], WIRE + 0.4, green.fade(near));
        s.line(&[[120.0, 24.0], [120.0, 38.0]], WIRE + 0.4, green.fade(near));
        s.line(&[[113.0, 50.0], [127.0, 50.0]], 2.0, c);
        s.line(&[[113.0, 54.0], [127.0, 54.0]], 2.0, c);
        if near >= 1.0 {
            s.line(&[[120.0, 54.0], [120.0, 60.0]], WIRE, body);
            s.ground([120.0, 60.0]);
        }
        s.words([108.0, 18.0], "3V3", 9.0, ink(Ink::LocalLabel).fade(near));
    }
    if s.t > 2.1 {
        // A resistor that keeps the other pin up.
        s.part([18.0, 34.0], FRAC_PI_2, true);
        s.line(&[[30.0, 62.0], [18.0, 62.0], [18.0, 52.0]], WIRE + 0.4, green);
        s.words([10.0, 10.0], "3V3", 9.0, ink(Ink::LocalLabel));
    }
}

/// A chip, and the connector that brings its power in.
fn number_pages(s: &mut Stage) {
    for (i, (x, old)) in [(14.0, "1"), (54.0, "7"), (94.0, "4")].into_iter().enumerate() {
        s.field([x, 22.0], [x + 28.0, 74.0], 2.0, theme::QUIET.fade(0.25));
        let since = s.since(0.8 + 0.4 * i as f32, 0.3);
        let (words, color) = if since > 0.0 { (["1", "2", "3"][i], good()) } else { (old, theme::QUIET) };
        s.words([x + 14.0, 48.0], words, 16.0, color);
    }
}

fn push_aside(s: &mut Stage) {
    board(s, BOARD);
    let near = s.since(0.6, 0.6);
    let x = 22.0 + 24.0 * near;
    let (b, c) = ((x + 27.0).max(62.0), (x + 54.0).max(88.0));
    for (x, color) in [(b, front()), (c, front()), (x, good())] {
        s.field([x - 12.0, 34.0], [x + 12.0, 62.0], 2.0, color);
    }
}

fn array(s: &mut Stage) {
    board(s, BOARD);
    let near = s.since(0.7, 1.0);
    for i in 0..8 {
        let turn = i as f32 * TAU / 8.0;
        let to = [68.0 + 27.0 * turn.sin(), 48.0 - 27.0 * turn.cos()];
        let [x, y] = mix([20.0 + 13.7 * i as f32, 76.0], to, near);
        s.field([x - 4.5, y - 4.5], [x + 4.5, y + 4.5], 1.5, front());
    }
}

/// A plate of copper with ink on it goes into the bath, and only what the ink covers stays.
fn etch(s: &mut Stage) {
    board(s, BOARD);
    let gone = s.since(1.4, 1.6);
    s.field([14.0, 14.0], [122.0, 82.0], 1.0, front().fade(0.9 * (1.0 - gone)));
    let inked = s.since(0.3, 0.7);
    let way = [[30.0, 30.0], [62.0, 30.0], [84.0, 52.0], [106.0, 52.0]];
    let other = [[30.0, 66.0], [64.0, 66.0], [106.0, 66.0]];
    let paint = if gone < 1.0 { PRINT.fade(inked) } else { front() };
    for line in [&way[..], &other[..]] {
        s.line(line, 4.0, paint);
        for end in [line[0], line[line.len() - 1]] {
            s.dot(end, 6.0, paint);
            s.dot(end, 1.2, if gone < 1.0 { PAPER.fade(inked) } else { laminate() });
        }
    }
}

fn mill(s: &mut Stage) {
    board(s, BOARD);
    s.field([14.0, 14.0], [122.0, 82.0], 1.0, front().fade(0.45));
    let way = [[30.0, 30.0], [106.0, 30.0], [106.0, 44.0], [66.0, 44.0], [66.0, 66.0], [30.0, 66.0], [30.0, 30.0]];
    s.line(&[[38.0, 37.0], [98.0, 37.0]], 6.0, front());
    s.line(&[[48.0, 37.0], [48.0, 58.0]], 10.0, front());
    let timed: Vec<(f32, At)> = way.iter().enumerate().map(|(i, p)| (0.4 + 0.45 * i as f32, *p)).collect();
    let at = on_way(&timed, s.t);
    let mut done: Vec<At> = timed.iter().filter(|w| w.0 <= s.t).map(|w| w.1).collect();
    done.push(at);
    s.line(&done, 3.0, laminate());
    s.field([at[0] - 3.0, at[1] - 3.0], [at[0] + 3.0, at[1] + 3.0], 3.0, theme::TEXT);
}

fn key_layout(s: &mut Stage) {
    board(s, BOARD);
    let near = s.since(0.7, 1.0);
    // Three rows, each a little further to the right, and a long key below.
    for i in 0..13 {
        let (row, n) = (i / 4, i % 4);
        let wide = if row == 3 { 24.0 } else { 7.0 };
        let to = if row == 3 { [68.0, 76.0] } else { [34.0 + 5.0 * row as f32 + 18.0 * n as f32, 22.0 + 18.0 * row as f32] };
        let from = [20.0 + 8.0 * i as f32, 48.0];
        let [x, y] = mix(from, to, near);
        let w = 3.5 + (wide - 3.5) * near;
        s.field([x - w, y - 7.0], [x + w, y + 7.0], 2.0, front());
    }
}

fn name_pair(s: &mut Stage) {
    let green = good();
    s.line(&[[14.0, 34.0], [122.0, 34.0]], WIRE + 0.4, green);
    s.line(&[[14.0, 62.0], [122.0, 62.0]], WIRE + 0.4, green);
    for (at, y, name) in [(0.8, 34.0, "USB_P"), (1.5, 62.0, "USB_N")] {
        let there = s.since(at, 0.4);
        if there > 0.0 {
            s.words([68.0, y - 8.0], name, 10.0, theme::TEXT.fade(there));
        }
    }
}

fn net_tie(s: &mut Stage) {
    // Two areas of ground with a gap, and the one place where they meet.
    let (back, front) = (front(), front().fade(0.55));
    s.field([10.0, 14.0], [64.0, 82.0], 2.0, front);
    s.field([72.0, 14.0], [126.0, 82.0], 2.0, front);
    let near = s.since(1.0, 0.5);
    if near > 0.0 {
        s.field([58.0, 43.0], [78.0, 53.0], 4.0, back.fade(near));
    }
    let round = s.since(1.8, 0.4);
    if round > 0.0 {
        s.arc([68.0, 48.0], 16.0, 0.0, TAU, 1.6, theme::TEXT.fade(round));
    }
}

fn feed(s: &mut Stage) {
    s.chip([70.0, 26.0], [112.0, 74.0]);
    s.words([80.0, 38.0], "VCC", 9.0, ink(Ink::PinName));
    s.words([80.0, 66.0], "GND", 9.0, ink(Ink::PinName));
    let (green, body) = (good(), ink(Ink::Body));
    let near = s.since(0.8, 0.5);
    if near > 0.0 {
        let c = body.fade(near);
        let (a, b) = ([14.0, 38.0], [28.0, 68.0]);
        s.line(&[a, [b[0], a[1]], b, [a[0], b[1]], a], 1.6, c);
        s.line(&[[18.0, 46.0], [28.0, 46.0]], 1.6, c);
        s.line(&[[18.0, 60.0], [28.0, 60.0]], 1.6, c);
    }
    let up = s.since(1.4, 0.5);
    if up > 0.0 {
        s.line(&[[28.0, 46.0], [28.0 + 42.0 * up, 46.0]], WIRE + 0.4, green);
    }
    let down = s.since(2.0, 0.5);
    if down > 0.0 {
        s.line(&[[28.0, 60.0], [28.0 + 42.0 * down, 60.0]], WIRE + 0.4, green);
    }
    if down >= 1.0 {
        s.line(&[[48.0, 60.0], [48.0, 74.0]], WIRE + 0.4, green);
        s.ground([48.0, 74.0]);
    }
}

/// Two parts that belong together.
fn circuit(s: &mut Stage, [x, y]: At) {
    s.part([x + 20.0, y + 10.0], 0.0, true);
    s.line(&[[x + 38.0, y + 10.0], [x + 46.0, y + 10.0], [x + 46.0, y + 16.0]], WIRE + 0.4, good());
    s.ground([x + 46.0, y + 16.0]);
}

fn loops(s: &mut Stage) {
    s.line(&[[8.0, 30.0], [122.0, 30.0]], 0.6, theme::TEXT.fade(0.25));
    s.line(&[[8.0, 72.0], [122.0, 72.0]], 0.6, theme::TEXT.fade(0.25));
    // The load jumps at the left. The first swings on, the second comes back at once.
    let wave = |zero: f32, slow: f32, dies: f32, to: f32| -> Vec<[f32; 2]> {
        let end = (100.0 * to) as usize;
        (0..=end).map(|i| i as f32).map(|x| [14.0 + x, zero + 15.0 * (x / slow).sin() * (-x / dies).exp()]).collect()
    };
    s.line(&wave(30.0, 3.4, 160.0, (s.t / 1.8).min(1.0)), WIRE + 0.4, theme::ERROR);
    if s.t > 2.2 {
        s.line(&wave(72.0, 9.0, 12.0, ((s.t - 2.2) / 1.6).min(1.0)), WIRE + 0.4, good());
    }
}

fn coils(s: &mut Stage) {
    // The right side is pulled, and the value follows.
    let wide = 56.0 + 26.0 * s.since(1.6, 1.4);
    let (left, top, low) = (8.0, 18.0, 78.0);
    let front = theme::surface(ecad_scene::Surface::Layer(ecad_board::Layer::F_CU));
    for i in 0..5 {
        let near = s.since(0.15 * i as f32, 0.3);
        if near > 0.0 {
            let by = 5.0 * i as f32;
            let (x, y) = ([left + by, left + wide - by], [top + by, low - by]);
            s.line(&[[x[0], y[0] + 5.0], [x[0], y[1]], [x[1], y[1]], [x[1], y[0]], [x[0] + 5.0, y[0]]], 2.2, front.fade(near));
        }
    }
    let henries = 4.7 + 5.3 * s.since(1.6, 1.4);
    s.words([left, 6.0], &format!("{henries:.1} \u{b5}H"), 9.0, theme::TEXT);
    s.hand(&[(0.9, [112.0, 84.0]), (1.5, [left + 56.0, 48.0]), (1.6, [left + 56.0, 48.0]), (3.0, [left + 82.0, 48.0])], &[1.6]);
}

fn supplies(s: &mut Stage) {
    let said = "12 V to 5 V, 3 A";
    let letters = ((s.t / 0.07) as usize).min(said.len());
    s.words([10.0, 14.0], &said[..letters], 9.0, theme::TEXT);
    // Three answers, as long bars where more is lost.
    for (i, lost) in [16.0, 26.0, 34.0].into_iter().enumerate() {
        let near = s.since(1.3 + 0.15 * i as f32, 0.4);
        if near > 0.0 {
            let (x, is_it) = (10.0 + 42.0 * i as f32, i == 0 && s.t > 2.3);
            s.field([x, 28.0], [x + 36.0, 52.0], 2.0, theme::TEXT.fade(if is_it { 0.25 } else { 0.08 } * near));
            s.line(&[[x + 4.0, 44.0], [x + 4.0 + lost * 0.8 * near, 44.0]], WIRE + 1.0, theme::TEXT.fade(near));
        }
    }
    let there = s.since(2.8, 0.5);
    if there > 0.0 {
        let body = ink(Ink::Body).fade(there);
        let (a, b) = ([48.0, 62.0], [92.0, 88.0]);
        s.line(&[a, [b[0], a[1]], b, [a[0], b[1]], a], 1.6, body);
        s.line(&[[30.0, 74.0], [48.0, 74.0]], WIRE + 0.4, good().fade(there));
        s.line(&[[92.0, 74.0], [110.0, 74.0]], WIRE + 0.4, good().fade(there));
    }
}

fn listed(s: &mut Stage) {
    for (i, wide) in [34.0, 26.0, 40.0].into_iter().enumerate() {
        let y = 14.0 + 13.0 * i as f32;
        s.line(&[[10.0, y - 3.0], [16.0, y - 3.0], [16.0, y + 3.0], [10.0, y + 3.0], [10.0, y - 3.0]], 1.0, theme::QUIET);
        s.line(&[[22.0, y], [22.0 + wide, y]], WIRE, theme::TEXT.fade(0.35));
        if s.t > 0.5 + 0.6 * i as f32 {
            s.line(&[[11.0, y], [13.0, y + 2.2], [16.6, y - 3.4]], 1.6, theme::TEXT);
        }
        // Each tick becomes a block.
        let there = s.since(0.8 + 0.6 * i as f32, 0.4);
        if there > 0.0 {
            let (a, b) = ([78.0, y - 5.0], [104.0, y + 5.0]);
            s.line(&[a, [b[0], a[1]], b, [a[0], b[1]], a], 1.4, ink(Ink::Body).fade(there));
            s.line(&[[104.0, y], [116.0, y]], WIRE, good().fade(there));
        }
    }
    let there = s.since(2.8, 0.6);
    if there > 0.0 {
        s.line(&[[116.0, 14.0], [116.0, 40.0]], WIRE, good().fade(there));
        s.field([40.0, 54.0], [100.0, 90.0], 2.0, front().fade(0.35 * there));
        for i in 0..4 {
            let x = 48.0 + 14.0 * i as f32;
            s.line(&[[x, 60.0], [x, 74.0], [x + 6.0, 80.0]], 2.0, front().fade(there));
        }
    }
}

fn blocks(s: &mut Stage) {
    let (a, b) = ([6.0, 8.0], [64.0, 48.0]);
    let way = [(0.1, [50.0, 80.0]), (0.6, a), (0.8, a), (1.5, b), (2.1, b), (3.2, [104.0, 74.0])];
    circuit(s, [8.0, 14.0]);
    if (0.7..2.0).contains(&s.t) {
        let hand = on_way(&way, s.t);
        s.field(a, hand, 0.0, theme::TEXT.fade(0.08));
        s.ring(&pulled(a, hand), 1.0, theme::TEXT);
    }
    if s.t > 2.1 {
        let [x, y] = on_way(&way, s.t);
        circuit(s, [x - 32.0, y - 20.0]);
    }
    s.hand(&way, &[0.7, 1.5, 3.3]);
}

fn number(s: &mut Stage) {
    for (i, (p, name)) in
        [([34.0, 30.0], "R1"), ([98.0, 30.0], "R2"), ([34.0, 72.0], "R3"), ([98.0, 72.0], "R4")]
            .into_iter()
            .enumerate()
    {
        s.part(p, 0.0, true);
        let from = 0.7 + 0.4 * i as f32;
        let (words, color) = match s.t > from {
            true => (name, ink(Ink::Reference).mix(theme::TEXT, 1.0 - s.since(from, 0.6))),
            false => ("R?", theme::QUIET),
        };
        s.words([p[0] - 7.0, p[1] - 13.0], words, 12.0, color);
    }
}

fn tidy(s: &mut Stage) {
    let gone = s.since(0.9, 1.1);
    let crooked = [([24.0, 60.0], 0.0), ([76.0, 22.0], 0.0), ([112.0, 78.0], 0.0)];
    let straight = [([26.0, 48.0], 0.0), ([68.0, 48.0], 0.0), ([110.0, 48.0], 0.0)];
    let ends: Vec<[At; 2]> = (0..3)
        .map(|i| s.part(mix(crooked[i].0, straight[i].0, gone), crooked[i].1, true))
        .collect();
    for i in 0..2 {
        let (a, b) = (ends[i][1], ends[i + 1][0]);
        let x = (a[0] + b[0]) / 2.0;
        s.line(&[a, [x, a[1]], [x, b[1]], b], WIRE + 0.4, good());
    }
}

fn signal(s: &mut Stage) {
    let way: [At; 6] =
        [[8.0, 26.0], [40.0, 26.0], [76.0, 26.0], [100.0, 26.0], [100.0, 70.0], [68.0, 70.0]];
    let green = good();
    s.line(&[way[0], way[1]], WIRE + 0.4, green);
    s.line(&way[2..], WIRE + 0.4, green);
    s.line(&[[8.0, 48.0], [128.0, 48.0]], WIRE + 0.4, green.mix(theme::GROUND, 0.5));
    let part = s.since(0.9, 2.0);
    if s.t > 0.9 {
        let lit = begun(&way, part);
        s.line(&lit, 3.0, theme::TEXT.fade(0.85));
        s.dot(lit[lit.len() - 1], 3.4, theme::TEXT);
    }
    s.part([58.0, 26.0], 0.0, true);
    s.chip([24.0, 58.0], [52.0, 84.0]);
    s.pin([68.0, 70.0], -16.0);
    s.hand(&[(0.1, [40.0, 88.0]), (0.7, [20.0, 26.0])], &[0.8]);
}

fn make_part(s: &mut Stage) {
    let way = [(0.2, [120.0, 86.0]), (1.2, [36.0, 44.0])];
    let [x, y] = on_way(&way, s.t);
    let read = s.since(1.6, 1.2);
    let (x, y) = (x - 22.0, y - 30.0);
    sheet(s, [x, y], [44.0, 58.0], "PDF");
    for i in 0..5 {
        let y = y + 12.0 + 6.0 * i as f32;
        s.line(&[[x + 6.0, y], [x + 34.0, y]], 1.4, PRINT.fade(0.5));
    }
    if (0.01..1.0).contains(&read) {
        let y = y + 6.0 + 34.0 * read;
        s.line(&[[x, y], [x + 44.0, y]], 1.6, good());
    }
    let near = s.since(2.0, 0.4);
    if near > 0.0 {
        s.chip([90.0, 20.0], [118.0, 72.0]);
        for i in 0..4 {
            if read > 0.2 * i as f32 + 0.3 {
                let y = 28.0 + 12.0 * i as f32;
                s.pin([80.0, y], 10.0);
                s.pin([128.0, y], -10.0);
            }
        }
    }
    if s.t < 1.5 {
        s.hand(&way, &[1.2]);
    }
}

fn draw_symbol(s: &mut Stage) {
    // One pin goes from the right to the left.
    let way = [(0.6, [112.0, 60.0]), (1.0, [112.0, 60.0]), (2.0, [24.0, 60.0])];
    s.chip([46.0, 18.0], [90.0, 78.0]);
    s.pin([30.0, 36.0], 16.0);
    s.pin([106.0, 36.0], -16.0);
    let [x, y] = on_way(&way, s.t);
    if x > 68.0 { s.pin([x - 6.0, y], -16.0) } else { s.pin([x + 6.0, y], 16.0) }
    s.hand(&way, &[1.0]);
}

fn draw_footprint(s: &mut Stage) {
    // A row of pads grows on the right, like the one on the left.
    let way = [(0.5, [112.0, 26.0]), (1.2, [112.0, 26.0]), (2.6, [112.0, 74.0])];
    s.ring(&[[44.0, 12.0], [92.0, 12.0], [92.0, 86.0], [44.0, 86.0]], 1.4, theme::QUIET);
    let copper = front();
    for (i, y) in [26.0_f32, 42.0, 58.0, 74.0].into_iter().enumerate() {
        s.field([20.0, y - 5.0], [36.0, y + 5.0], 1.0, copper);
        let new = s.since(1.0 + 0.45 * i as f32, 0.25);
        if new > 0.0 {
            s.field([100.0, y - 5.0], [100.0 + 16.0 * new, y + 5.0], 1.0, copper);
        }
    }
    s.hand(&way, &[1.0]);
}

fn add_parts(s: &mut Stage) {
    let way = [(0.2, [126.0, 90.0]), (1.3, [68.0, 48.0])];
    if s.t < 1.5 {
        s.ring(&pulled([5.0, 5.0], [131.0, 91.0]), 1.4, theme::TEXT.fade(s.since(0.5, 0.3)));
        let [x, y] = on_way(&way, s.t);
        sheet(s, [x - 16.0, y - 20.0], [32.0, 40.0], "ZIP");
        s.hand(&way, &[1.3]);
        return;
    }
    // Its symbol, and what goes on the board.
    let gone = s.since(1.6, 0.7);
    let p = mix([68.0, 48.0], [38.0, 46.0], gone);
    s.chip([p[0] - 14.0, p[1] - 20.0], [p[0] + 14.0, p[1] + 20.0]);
    for y in [-10.0, 0.0, 10.0] {
        s.pin([p[0] - 26.0, p[1] + y], 12.0);
        s.pin([p[0] + 26.0, p[1] + y], -12.0);
    }
    if gone > 0.3 {
        chip(s, mix([68.0, 48.0], [102.0, 46.0], gone));
    }
    let near = s.since(2.7, 0.4);
    tick(s, [70.0, 82.0], near);
}

/// Parts go from a list into two parcels, each to the shop that has them.
/// A line of the list is picked, its places light up, and each turns green once it is done.
fn soldering(s: &mut Stage) {
    for i in 0..3usize {
        let y = 22.0 + 20.0 * i as f32;
        if i == 1 && s.t > 0.8 {
            s.field([8.0, y - 7.0], [48.0, y + 7.0], 1.5, front().fade(0.3));
        }
        s.line(&[[12.0, y], [32.0 - 6.0 * (i % 2) as f32, y]], 2.4, theme::QUIET);
    }
    tick(s, [39.0, 42.0], s.since(3.3, 0.3));
    board(s, [[54.0, 10.0], [128.0, 76.0]]);
    let lit = s.since(0.8, 0.3);
    for (i, [x, y]) in [[66.0, 22.0], [90.0, 22.0], [114.0, 34.0], [70.0, 60.0], [94.0, 62.0], [112.0, 60.0]].into_iter().enumerate() {
        let is_one = i % 2 == 0;
        let done = s.since(1.6 + 0.3 * i as f32, 0.3);
        let color = if is_one { theme::QUIET.mix(front(), lit).mix(good(), done) } else { theme::QUIET };
        s.field([x - 5.0, y - 3.0], [x + 5.0, y + 3.0], 0.5, color);
    }
}

/// The pins of the processor become lines of a program.
fn program(s: &mut Stage) {
    s.field([66.0, 12.0], [130.0, 84.0], 1.0, theme::PANEL);
    s.field([18.0, 24.0], [48.0, 72.0], 1.5, theme::CONTROL);
    for (i, long) in [34.0, 46.0, 28.0, 40.0].into_iter().enumerate() {
        let y = 31.0 + 11.0 * i as f32;
        let lit = s.since(0.5 + 0.6 * i as f32, 0.4);
        s.line(&[[48.0, y], [56.0, y]], 2.4, theme::QUIET.mix(good(), lit));
        if lit > 0.0 {
            s.line(&[[74.0, y], [74.0 + long * lit, y]], 2.4, theme::TEXT);
        }
    }
    let is_on = s.t > 3.0 && (s.t * 2.5) as i32 % 2 == 1;
    s.field([29.0, 78.0], [37.0, 84.0], 1.0, if is_on { Color::hex(0xFF5A4F) } else { theme::CONTROL });
}

fn buy(s: &mut Stage) {
    for i in 0..4usize {
        let y = 20.0 + 17.0 * i as f32;
        s.field([10.0, y - 5.0], [18.0, y + 5.0], 0.5, front());
        s.line(&[[24.0, y], [48.0, y]], 2.4, theme::CONTROL);
        let known = s.since(0.5 + 0.3 * i as f32, 0.3);
        if known > 0.0 {
            s.line(&[[56.0, y], [56.0 + 14.0 * known, y]], 2.4, good());
        }
    }
    let side = Color::hex(0xB08A55);
    for (k, y) in [26.0, 66.0].into_iter().enumerate() {
        for i in (0..4usize).filter(|i| i % 2 == k) {
            let from = 1.9 + 0.3 * i as f32;
            let gone = s.since(from, 0.6);
            if s.t >= from && gone < 1.0 {
                let [x, y] = mix([14.0, 20.0 + 17.0 * i as f32], [112.0, y], gone);
                s.field([x - 4.0, y - 5.0], [x + 4.0, y + 5.0], 0.5, front());
            }
        }
        s.field([98.0, y - 13.0], [128.0, y + 13.0], 1.0, side);
        s.line(&[[113.0, y - 13.0], [113.0, y + 13.0]], 3.0, side.mix(Color::hex(0), 0.25));
        let is_full = s.since(3.5, 0.3);
        tick(s, [113.0, y], is_full);
    }
}

/// A folder between two people, each with a part.
fn team(s: &mut Stage) {
    let side = Color::hex(0xB08A55);
    let c = front();
    let chip = |s: &mut Stage, [x, y]: At| {
        s.field([x - 7.0, y - 6.0], [x + 7.0, y + 6.0], 1.0, theme::CONTROL);
        for d in [-4.0, 0.0, 4.0] {
            s.field([x - 10.0, y + d - 1.0], [x - 7.0, y + d + 1.0], 0.0, c);
            s.field([x + 7.0, y + d - 1.0], [x + 10.0, y + d + 1.0], 0.0, c);
        }
    };
    for x in [8.0, 96.0] {
        s.field([x, 14.0], [x + 32.0, 38.0], 1.5, theme::PANEL);
        s.line(&[[x + 16.0, 38.0], [x + 16.0, 43.0]], 2.0, theme::CONTROL);
        s.line(&[[x + 8.0, 43.0], [x + 24.0, 43.0]], 2.0, theme::CONTROL);
    }
    chip(s, [24.0, 26.0]);
    let there = s.since(0.8, 0.8);
    let back = s.since(2.2, 0.8);
    if there > 0.0 {
        chip(s, mix([24.0, 26.0], [68.0, 70.0], there));
    }
    if back > 0.0 {
        chip(s, mix([68.0, 70.0], [112.0, 26.0], back));
    }
    // The folder hides what is in it.
    s.field([50.0, 58.0], [66.0, 64.0], 1.0, side.mix(Color::hex(0), 0.2));
    s.field([50.0, 62.0], [86.0, 86.0], 1.5, side);
}

/// Two pads become larger, as in the library beside them.
fn newer_part(s: &mut Stage) {
    let c = front();
    let done = s.since(1.8, 0.6);
    let resistor = |s: &mut Stage, [x, y]: At, w: f32| {
        s.field([x - 10.0 - w, y - 7.0], [x - 5.0, y + 7.0], 0.5, c);
        s.field([x + 5.0, y - 7.0], [x + 10.0 + w, y + 7.0], 0.5, c);
    };
    s.field([8.0, 26.0], [52.0, 70.0], 1.5, theme::PANEL);
    resistor(s, [30.0, 48.0], 6.0);
    for y in [24.0, 48.0, 72.0] {
        resistor(s, [104.0, y], 6.0 * done);
    }
    let going = s.since(1.0, 0.8);
    if going > 0.0 && going < 1.0 {
        s.line(&[mix([54.0, 48.0], [80.0, 48.0], going), [54.0, 48.0]], 2.0, theme::TEXT);
    }
}

fn packs(s: &mut Stage) {
    let open = s.since(0.7, 0.5);
    for i in 0..8usize {
        let from = 1.1 + 0.2 * i as f32;
        let gone = s.since(from, 0.7);
        let to = [24.0 + 30.0 * (i % 4) as f32, 14.0 + 20.0 * (i / 4) as f32];
        let [x, y] = mix([68.0, 72.0], to, gone);
        if s.t < from {
            continue;
        }
        let c = front();
        match i % 3 {
            0 => {
                s.field([x - 6.0, y - 6.0], [x + 6.0, y + 6.0], 1.0, theme::CONTROL);
                for d in [-4.0, 0.0, 4.0] {
                    s.field([x - 9.0, y + d - 1.0], [x - 6.0, y + d + 1.0], 0.0, c);
                    s.field([x + 6.0, y + d - 1.0], [x + 9.0, y + d + 1.0], 0.0, c);
                }
            }
            1 => {
                s.field([x - 8.0, y - 4.0], [x - 3.0, y + 4.0], 0.5, c);
                s.field([x + 3.0, y - 4.0], [x + 8.0, y + 4.0], 0.5, c);
            }
            _ => s.pad([x, y], c),
        }
    }
    // The box hides those that are still inside.
    let side = Color::hex(0xB08A55);
    s.field([46.0, 62.0], [90.0, 90.0], 1.0, side);
    s.line(&[[68.0, 62.0], [68.0, 90.0]], 3.0, side.mix(Color::hex(0), 0.25));
    let up = 14.0 * open;
    s.line(&[[46.0, 62.0], [68.0 - 34.0 * open, 62.0 - up]], 2.6, side);
    s.line(&[[90.0, 62.0], [68.0 + 34.0 * open, 62.0 - up]], 2.6, side);
}

/// Two boards, and the cable from one plug to the other.
fn product(s: &mut Stage) {
    board(s, [[8.0, 16.0], [54.0, 80.0]]);
    board(s, [[92.0, 28.0], [130.0, 72.0]]);
    let (from, to) = ([46.0, 48.0], [100.0, 50.0]);
    let part = s.since(2.0, 0.7);
    if part > 0.0 {
        for dy in [-6.0, -2.0, 2.0, 6.0] {
            let way = [[from[0], from[1] + dy], [73.0, from[1] + dy], [73.0, to[1] + dy], [to[0], to[1] + dy]];
            s.line(&begun(&way, part), 1.6, good());
        }
    }
    for p in [from, to] {
        s.ring(&pulled([p[0] - 5.0, p[1] - 11.0], [p[0] + 5.0, p[1] + 11.0]), 1.2, layer(Layer::F_SILK));
        for dy in [-6.0, -2.0, 2.0, 6.0] {
            s.field([p[0] - 2.5, p[1] + dy - 1.2], [p[0] + 2.5, p[1] + dy + 1.2], 0.4, front());
        }
    }
    let near = s.since(3.0, 0.3);
    tick(s, [73.0, 24.0], near);
    s.hand(&[(0.1, [30.0, 86.0]), (0.8, from), (1.2, from), (1.8, to)], &[0.9, 1.9]);
}

fn label_pins(s: &mut Stage) {
    s.chip([14.0, 16.0], [58.0, 84.0]);
    let green = good();
    for (i, name) in ["SCK", "MOSI", "MISO", "CS"].iter().enumerate() {
        let y = 26.0 + 16.0 * i as f32;
        s.line(&[[58.0, y], [66.0, y]], WIRE, ink(Ink::PinName));
        let there = s.since(0.7 + 0.45 * i as f32, 0.35);
        if there > 0.0 {
            s.line(&[[66.0, y], [66.0 + 46.0 * there, y]], WIRE, green);
            s.words([74.0, y - 6.0], name, 9.0, theme::TEXT.fade(there));
        }
    }
}

fn cost(s: &mut Stage) {
    let more = s.since(0.8, 1.0);
    s.field([10.0, 16.0], [84.0, 78.0], 3.0, laminate());
    s.field([18.0, 45.0], [76.0, 49.0], 2.0, front());
    for (x, y) in [(26.0, 30.0), (47.0, 47.0), (68.0, 64.0), (26.0, 64.0), (68.0, 30.0)] {
        let (pad, hole) = (6.5 + 1.5 * more, 1.6 + 2.4 * more);
        s.field([x - pad, y - pad], [x + pad, y + pad], pad, front());
        s.field([x - hole, y - hole], [x + hole, y + hole], hole, theme::GROUND);
    }
    // What it costs.
    let less = s.since(1.8, 0.7);
    let high = 58.0 - 34.0 * less;
    s.field([100.0, 78.0 - high], [122.0, 78.0], 2.0, theme::QUIET);
}
