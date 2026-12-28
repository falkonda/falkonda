//! What a screen counts on: a frame of a drag asks for no memory, and everything can be handed to another thread.
#![allow(unsafe_code)] // Only an allocator of our own can count what is asked for, and that is an unsafe trait. The crate has none.

mod common;
use common::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local! { static ASKED: Cell<usize> = const { Cell::new(0) }; }
fn count() { let _ = ASKED.try_with(|n| n.set(n.get() + 1)); }

// SAFETY: every call goes on to the allocator of the system as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { count(); unsafe { System.alloc(l) } }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { count(); unsafe { System.alloc_zeroed(l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { count(); unsafe { System.realloc(p, l, n) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static COUNTING: Counting = Counting;

fn asked(f: impl FnOnce()) -> usize { let n = ASKED.get(); f(); ASKED.get() - n }

/// Goes round a circle twice. Only the first frame may ask for memory.
fn pull(name: &str, s: &Sketch, mut d: Drag, from: Point2, r: f64) -> usize {
    let mut s = s.clone();
    let way = |i: usize| { let u = i as f64 / 60.0 * std::f64::consts::TAU; from + at(r * u.sin(), r * (1.0 - u.cos())) };
    d.step(&mut s, way(0));
    for i in 1..=120 {
        let n = asked(|| { d.step(&mut s, way(i)); });
        assert_eq!(n, 0, "{name}: frame {i} asked for memory {n} times");
    }
    120
}

/// Pulls at everything there is.
fn pull_all(name: &str, s: &Sketch, r: f64) -> usize {
    let mut frames = 0;
    for p in s.used() { if p != PointId::ORIGIN { frames += pull(&format!("{name} {p}, {r} mm"), s, Drag::point(p), pt(s, p), r); } }
    for e in s.entities() {
        let Some(from) = s.piece(e.id).map(|p| p.at(0.3).0) else { continue }; // a dot is a point, that was done
        frames += pull(&format!("{name} {}, {r} mm", e.id), s, Drag::entity(e.id, from), from, r);
    }
    frames
}

/// Small pulls, and big ones that run into limits: arcs that close, lines and circles that vanish.
#[test]
fn a_frame_asks_for_no_memory() {
    assert!(asked(|| drop(vec![1, 2, 3])) == 1, "nothing is counted");
    let frames: usize = loose_shapes().iter().map(|(name, s, _, _)| pull_all(name, s, 7.0) + pull_all(name, s, 50.0)).sum();
    println!("{frames} frames without asking for memory");
}

#[test]
fn nor_in_random_sketches() {
    let (mut r, mut frames) = (Rnd(5150), 0);
    for i in 0..40 {
        let s = random_sketch(&mut r, 8, 0.6);
        let p = r.pick(&s.used()).unwrap();
        let e = r.pick(s.entities()).unwrap().id;
        let from = s.piece(e).unwrap().at(0.4).0;
        for far in [5.0, 60.0] { frames += pull(&format!("sketch {i} {p}, {far} mm\n{}", s.to_text()), &s, Drag::point(p), pt(&s, p), far) + pull(&format!("sketch {i} {e}, {far} mm\n{}", s.to_text()), &s, Drag::entity(e, from), from, far); }
    }
    println!("{frames} frames without asking for memory");
}

/// What clashes stays out of a drag. Finding that out needs no memory either.
#[test]
fn nor_in_a_broken_sketch() {
    let mut s = sample();
    let k = K::Dia(s.entities()[0].id);
    s.tie(k.value(1.2 * s.measure(&k).unwrap())).unwrap();
    assert!(!s.clone().solve().ok);
    println!("{} frames without asking for memory", pull_all("broken", &s, 7.0));
}

#[test]
fn everything_can_go_to_another_thread() {
    fn can<T: Send + Sync>() {}
    can::<(Sketch, Drawn, Constraint, Ask, Refusal, State, Solved, Added, Made, Trimmed)>();
    can::<(Drag, Follow, GuessJob, WaysJob, Guess, Way, Names)>();
    can::<(Regions, Region, Outline, Side, Gap, Piece, Snap, Pen, Placed, Hold)>();
}
