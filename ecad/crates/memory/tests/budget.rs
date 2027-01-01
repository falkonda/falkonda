//! The time left over on a small board, and what a repair makes of it.

mod board;

use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_intent::Duty;
use ecad_memory::{Because, Bus, Options, Share, check, give, repair};
use ecad_rules::Rules;
use ecad_shape::Places;

fn made(longer: &[(&str, usize)]) -> Board {
    Board::parse(board::board(longer)).unwrap()
}

fn found(board: &Board, options: &Options) -> Bus {
    let advisor = Advisor::new(board, &Rules::load(board, &Places::new(board)));
    let mut all = check(&advisor, board, options, None);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn net(board: &Board, name: &str) -> NetId {
    NetId(board.nets.iter().position(|n| **n == *name).unwrap() as u32)
}

#[test]
fn finds_chip_and_speed_by_itself_and_all_is_green() {
    let board = made(&[]);
    let bus = found(&board, &Options::default());
    // The processor is the slower of the two.
    assert_eq!((bus.speed.rate, bus.speed.memory, bus.volts), (800.0, Some(1600.0), 1.35));
    assert!(matches!(bus.speed.because, Because::Controller(_)), "{:?}", bus.speed);
    assert_eq!(bus.lines.len(), 17 + 24, "{}", bus.verdict());
    assert!(bus.is_good(), "{}", bus.verdict());
    assert!(bus.lines.windows(2).all(|l| l[0].spare() <= l[1].spare()));
    for l in &bus.lines {
        let sum: f64 = l.shares.iter().map(|s| s.1).sum();
        assert!((sum - l.spare()).abs() < 1e-6, "{sum} {}", l.spare());
    }
    assert!(bus.feeds.iter().flatten().all(|f| f.capacitors == 6 && (0.001..0.1).contains(&f.dip)), "{:?}", bus.feeds);
    // Every chip leaves less at a higher speed.
    let fast = found(&board, &Options { speed: Some(1866.0), ..Options::default() });
    assert!(fast.lines[0].spare() < bus.lines[0].spare() - 50.0);
}

#[test]
fn a_line_that_is_too_long_is_red_and_gets_shorter() {
    let mut board = made(&[("DQ5", 13)]);
    let bus = found(&board, &Options::default());
    let bad: Vec<_> = bus.bad().collect();
    let long = net(&board, "/DQ5");
    assert!(!bad.is_empty() && bad.iter().all(|l| l.nets == [long] && l.is_late()), "{}", bus.verdict());
    // 20.8 mm on the outside are 115 to 135 ps more than the line beside it has.
    let late = |net: NetId| bus.lines.iter().find(|l| l.nets == [net]).unwrap().late;
    let more = late(long) - late(net(&board, "/DQ6"));
    assert!((110.0..138.0).contains(&more), "{more}");
    assert!((bad[0].share(Share::Length) + bad[0].late).abs() < 1e-6);
    let before = board.tracks.len();
    let done = repair(&mut board, &Options::default(), &[], None, false, |_| {}).unwrap();
    assert!(done.has_changed() && done.left.is_empty(), "{:?}", done.left);
    assert!(done.after[0].is_good(), "{}", done.after[0].verdict());
    // All others stay as they were.
    assert_eq!(done.changed.iter().map(|c| c.0).collect::<Vec<_>>(), [long]);
    assert!(done.changed[0].1 < -0.5, "{:?}", done.changed);
    assert!(board.undo().is_some());
    assert_eq!(board.tracks.len(), before);
}

#[test]
fn the_ways_inside_of_the_processor_count() {
    let mut board = made(&[]);
    let before = found(&board, &Options::default());
    assert!(!before.has_case && before.is_good());
    // The pad of DQ5 is the one with the number 7.
    let table: String = (0..38).map(|i| format!("{i},{}\n", if i == 7 { 195 } else { 35 })).collect();
    let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
    let given = give(&mut board, &advisor, &format!("Pin Number,Trace Delay (ps)\n{table}")).unwrap();
    assert_eq!((given.part, given.pads), (0, 38));
    let bus = found(&board, &Options::default());
    assert!(bus.has_case);
    let long = net(&board, "/DQ5");
    let late = |bus: &Bus| bus.lines.iter().find(|l| l.nets == [long]).unwrap().late;
    // 160 ps more, but for what the other impedance inside of the case does to the edge.
    assert!((late(&bus) - late(&before) - 160.0).abs() < 12.0, "{} {}", late(&bus), late(&before));
    assert!(bus.bad().next().is_some() && bus.bad().all(|l| l.nets == [long]), "{}", bus.verdict());
    assert!(board.undo().is_some());
    assert!(!found(&board, &Options::default()).has_case);
}

#[test]
fn what_is_green_is_left_alone() {
    let mut board = made(&[("DQ5", 2)]);
    let done = repair(&mut board, &Options::default(), &[], None, false, |_| {}).unwrap();
    assert!(!done.has_changed() && done.left.is_empty() && board.undo().is_none());
}

#[test]
fn half_a_clock_is_no_clock() {
    // The track of one line of the pair ends halfway.
    let text = board::board(&[]);
    let (before, after) = text.split_once(r#"(layer "F.Cu") (net "/CK#"))"#).unwrap();
    let (rest, track) = before.rsplit_once("(segment").unwrap();
    let cut = Board::parse(format!(r#"{rest}(segment{}(layer "F.Cu") (net "/CK#")){after}"#, track.replace("(end 40.0000", "(end 25.0000"))).unwrap();
    assert!(track.contains("(end 40.0000"), "{track}");
    let bus = found(&cut, &Options::default());
    let [(net, count)] = bus.blind[..] else { panic!("{:?}", bus.blind) };
    assert_eq!(&*cut.nets[net.0 as usize], "/CK#");
    assert!(count > 15 && !bus.is_good());
    assert!(bus.lines.iter().all(|l| l.duty != Duty::Command) && !bus.lines.is_empty());
}
