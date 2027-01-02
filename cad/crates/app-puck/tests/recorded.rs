//! What real 3D mice sent, recorded by others, and what becomes of it. Nobody here has one. Each line is one report.
//! - SpaceNavigator (046d:c626) and SpaceMouse Wireless (256f:c62e): the recordings in the tests of `spacemouse` by Johan Nyman
//!   (github.com/nytamin/spacemouse, MIT licence), who also wrote down what the hand did.
//!   The two reports of its button are from the description of the same model by AndunHH (github.com/AndunHH/spacemouse, SpaceNavigator.md).
//! - SpaceMouse Enterprise (256f:c633): the captures in the description of its protocol by lordbagel42
//!   (github.com/lordbagel42/spacemouse-enterprise-re).
use app_puck::devices::{Format, lookup, with_axes};
use app_puck::{Axes, Event, read};

pub fn bytes(s: &str) -> Vec<u8> { s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect() }

/// One report for each time it is read, as the system does it.
struct Tape(std::vec::IntoIter<Vec<u8>>, Option<std::io::ErrorKind>);
impl std::io::Read for Tape {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        match (self.0.next(), self.1) { (Some(r), _) => { b[..r.len()].copy_from_slice(&r); Ok(r.len()) } (None, Some(e)) => Err(e.into()), (None, None) => Ok(0) }
    }
}
/// `long` is how Windows hands them over: each as long as the longest one.
fn play(ids: (u16, u16), tape: &str, long: bool) -> Vec<Event> {
    let m = lookup(ids.0, ids.1).unwrap();
    let all: Vec<Vec<u8>> = tape.lines().map(|l| { let mut b = bytes(l); if long { b.resize(b.len().max(13), 0); } b }).collect();
    let mut out = vec![];
    // pulling the plug is an error at the next report
    assert!(read(Tape(all.into_iter(), Some(std::io::ErrorKind::Other)), m.format, &mut |e| { out.push(e); true }));
    out
}
fn moves(l: &[Event]) -> Vec<[f64; 6]> {
    let mut v: Vec<[f64; 6]> = l.iter().filter_map(|e| if let Event::Motion(a) = e { Some(a.0.map(|x| (x * 350.0).round() + 0.0)) } else { None }).collect();
    v.dedup();
    v
}
const REST: [f64; 6] = [0.0; 6];

const NAVIGATOR: &str = include_str!("tapes/navigator.txt");
const WIRELESS: &str = include_str!("tapes/wireless.txt");
const ENTERPRISE: &str = include_str!("tapes/enterprise.txt");

#[test]
fn a_space_navigator() {
    for long in [false, true] {
        let l = play((0x046d, 0xc626), NAVIGATOR, long);
        // pushed down, let go, twisted clockwise, let go
        assert_eq!(moves(&l), [REST, [0.0, -52.0, 0.0, 0.0, 0.0, 0.0], REST, [0.0, 0.0, 0.0, 0.0, -45.0, 0.0], REST], "{long}");
        assert_eq!(l.iter().filter(|e| matches!(e, Event::Button { .. })).collect::<Vec<_>>(), [&Event::Button { number: 1, pressed: true }, &Event::Button { number: 1, pressed: false }]);
    }
}
#[test]
fn a_space_mouse_wireless_that_is_unplugged_while_it_is_twisted() {
    for long in [false, true] {
        let l = play((0x256f, 0xc62e), WIRELESS, long);
        // the last one is not in the recording: nothing goes on turning
        assert_eq!(moves(&l), [REST, [0.0, -25.0, 0.0, 0.0, 0.0, 0.0], REST, [0.0, 0.0, 0.0, 0.0, -48.0, 0.0], REST], "{long}");
        assert_eq!(l.last(), Some(&Event::Motion(Axes::default())));
    }
}
#[test]
fn a_space_mouse_enterprise() {
    for long in [false, true] {
        let l = play((0x256f, 0xc633), ENTERPRISE, long);
        assert_eq!(moves(&l), [[-10.0, -50.0, 0.0, -84.0, -19.0, 235.0], REST]);
        // button 13 comes twice, in the map and in the list, and counts once; 77 is only in the list
        let b = |number, pressed| Event::Button { number, pressed };
        assert_eq!(l.iter().filter(|e| matches!(e, Event::Button { .. })).cloned().collect::<Vec<_>>(), [b(13, true), b(13, false), b(77, true), b(77, false)]);
    }
}
#[test]
fn one_that_nobody_knows_is_understood() {
    let m = with_axes(0x1234, 0x5678, true).unwrap();
    assert_eq!((m.format, with_axes(0x1234, 0x5678, false), with_axes(0x256f, 0xc650, true)), (Format::Unknown, None, None));
    for tape in [NAVIGATOR, WIRELESS] {
        for long in [false, true] {
            let all: Vec<Vec<u8>> = tape.lines().map(|l| { let mut b = bytes(l); if long { b.resize(b.len().max(13), 0); } b }).collect();
            let mut out = vec![];
            read(Tape(all.into_iter(), None), m.format, &mut |e| { out.push(e); true });
            let v = moves(&out);
            assert!(v.len() == 5 && v[1][1] < 0.0 && v[3][4] < 0.0, "{v:?}");
        }
    }
}
/// Whatever comes in, nothing falls over, and after the plug is pulled nothing moves and nothing is held.
#[test]
fn nonsense_does_no_harm() {
    let mut s = 9u64;
    let mut dice = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
    for _ in 0..20_000 {
        let all: Vec<Vec<u8>> = (0..dice() % 12).map(|_| { let n = dice() % 40 + 1; let mut b: Vec<u8> = (0..n).map(|_| dice() as u8).collect(); if dice() % 4 > 0 { b[0] = [1, 2, 3, 0x1c][dice() as usize % 4]; } b }).collect();
        let f = [Format::Separate, Format::Combined, Format::Unknown][dice() as usize % 3];
        let (mut at, mut held) = (Axes::default(), std::collections::BTreeSet::new());
        read(Tape(all.into_iter(), None), f, &mut |e| { match e { Event::Motion(a) => { assert!(a.0.iter().all(|v| (-1.0..=1.0).contains(v))); at = a; } Event::Button { number, pressed } => assert!(if pressed { held.insert(number) } else { held.remove(&number) }), _ => {} } true });
        assert!(at.rests() && held.is_empty());
    }
}
