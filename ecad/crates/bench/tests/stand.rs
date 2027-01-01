//! A board that stands still when a debugger or somebody else wants it, and goes on as if nothing had been.

mod common;
#[path = "common/swing.rs"]
mod swing;
#[path = "common/table.rs"]
mod table;

use ecad_bench::{Halt, Stopped, When};
use swing::{ADD, SEEN, left, swing};
use table::Table;

const FRAME: f64 = 1.0 / 60.0;
const FRAMES: u32 = 9;

fn processor(t: &Table) -> u32 {
    t.live.processors()[0].part
}

/// Runs the usual time, and lets somebody look whenever it stands still. Gives how often that was.
fn run(t: &mut Table, mut look: impl FnMut(&mut Table, usize)) -> usize {
    let mut count = 0;
    for _ in 0..FRAMES {
        let before = t.live.time();
        t.run(FRAME);
        while !t.live.stands().is_empty() {
            count += 1;
            look(t, count);
            t.live.go_on();
            t.run(FRAME);
        }
        assert!((t.live.time() - before - FRAME).abs() < 1e-9);
    }
    count
}

fn stops_change_nothing(is_risc: bool) {
    let mut t = swing(is_risc);
    t.live.watch(&[t.net("/RC"), t.net("/OUT")]);
    run(&mut t, |_, _| panic!());
    let (plain, curve) = (left(&mut t, is_risc), t.live.seen());
    assert!(plain.seen[0] > 100, "{plain:?}");

    let (out, rc) = ("/OUT", "/RC");
    let mut t = swing(is_risc);
    let part = processor(&t);
    t.live.watch(&[t.net(rc), t.net(out)]);
    t.live.debug(part, true);
    let add = ADD[usize::from(is_risc)];
    t.live.core(part).unwrap().probe_mut().stop_at(vec![add]);
    let mut last = 0.0;
    let count = run(&mut t, |t, k| {
        assert!(t.live.time() >= last);
        last = t.live.time();
        let [Stopped::Program { part, core: 0, halt }] = *t.live.stands() else { panic!("{:?}", t.live.stands()) };
        let volts = t.volts("/RC");
        let core = t.live.core(part).unwrap();
        assert_eq!(core.place(0) == add, halt == Halt::Place, "{halt:?}");
        let seen = core.peek(0, SEEN[usize::from(is_risc)], 4).unwrap();
        let seen = u32::from_le_bytes(seen.try_into().unwrap());
        if halt == Halt::Place {
            // The pin has just been seen to change, and the board stands at that very moment.
            assert!(volts > 0.9 && volts < 2.4, "{volts}");
        }
        // Some steps after each stop, and no stops at all for a while.
        if k % 3 != 0 {
            core.step(0, (0, 0));
        }
        assert!(seen < 10_000, "{seen:x} {halt:?} {k} {:x}", core.place(0));
    });
    assert!(count >= 200, "{count}");
    assert_eq!(left(&mut t, is_risc), plain);
    assert_eq!(t.live.seen(), curve);
}

#[test]
fn stops_change_nothing_on_an_stm32() {
    stops_change_nothing(false);
}

#[test]
fn stops_change_nothing_on_an_esp32() {
    stops_change_nothing(true);
}

/// It stands at the moment when a voltage gets to a level, at a net of the circuit and at one between digital pins, and
/// that changes nothing.
#[test]
fn voltages_make_it_stand_still() {
    for (is_risc, level) in [(false, 1.5), (true, 1.7)] {
        let mut t = swing(is_risc);
        run(&mut t, |_, _| panic!());
        let plain = left(&mut t, is_risc);

        let mut t = swing(is_risc);
        let (rc, out) = (t.net("/RC"), t.net("/OUT"));
        let above = t.live.look_for(rc, When::Above(level)).unwrap();
        let falls = t.live.look_for(out, When::Falls).unwrap();
        let mut counts = [0; 2];
        run(&mut t, |t, _| {
            let [Stopped::Eye(id)] = *t.live.stands() else { panic!("{:?}", t.live.stands()) };
            if id == above {
                counts[0] += 1;
                assert!((t.volts("/RC") - level).abs() < 1e-6, "{}", t.volts("/RC"));
            } else {
                assert_eq!(id, falls);
                counts[1] += 1;
                let [ran] = t.live.ran(Some(t.net("/OUT")))[..] else { panic!() };
                assert_eq!(ran.at, FALLS[usize::from(is_risc)], "{:x}", ran.at);
            }
        });
        assert!(counts[0] > 40 && counts[1] > 40, "{counts:?}");
        assert_eq!(left(&mut t, is_risc), plain);
    }
}

/// The instruction that lets the pin fall.
const FALLS: [u32; 2] = [0x0800_010A, 0x4038_00E0];
