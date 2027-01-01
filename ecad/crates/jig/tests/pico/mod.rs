//! The frame on a table: the real program in a simulated Pico, with multiplexers, dividers, relay and reference around it.

use ecad_jig::{Channel, Tester, reference};
use ecad_mcu::{Chip, Core, Pin, Source, Stop, read};

pub struct Table<'a> {
    tester: &'a Tester,
    core: Core,
}

impl Table<'_> {
    pub fn new(tester: &Tester) -> Table<'_> {
        let program = read(&tester.uf2()).unwrap();
        let mut core = Chip::of("RP2040").unwrap().start(&program, Some(12e6)).unwrap();
        // The button isn't pressed.
        core.set_level(1, true);
        core.watch((1 << 30) - 1);
        let mut t = Table { tester, core };
        t.run(0.6, &|_, _, _| 0.0);
        t
    }

    fn run(&mut self, seconds: f64, volts: &dyn Fn(&Channel, bool, bool) -> f64) {
        let end = self.core.now() + seconds;
        loop {
            match self.core.run(end) {
                Stop::Time => return,
                Stop::Sample(source, _) => {
                    assert_eq!(source, Source::Pin(0));
                    let high = |p: usize| self.core.pin(p) == Pin::High;
                    let chosen: Vec<u16> = (0..16).filter(|m| !high(6 + m)).map(|m| m as u16).collect();
                    assert_eq!(chosen.len(), 1, "one multiplexer at a time");
                    let channel = chosen[0] * 16 + (0..4).map(|b| u16::from(high(2 + b)) << b).sum::<u16>();
                    let seen = match channel {
                        0 => reference(),
                        1 => 0.0,
                        n => {
                            let c = self.tester.channels.iter().find(|c| c.channel == n).expect("only what is wired is measured");
                            self.tester.divider.sees(volts(c, high(0), high(28)))
                        }
                    };
                    self.core.give((seen / 3.3).clamp(0.0, 1.0));
                }
                Stop::Pins | Stop::Power => {}
                other => panic!("{other:?}"),
            }
        }
    }

    /// One press of the button. `volts` tells what a net has: with power, and with the little current before it.
    /// Whether the green lamp shines then, and what the USB port says.
    pub fn press(&mut self, volts: &dyn Fn(&Channel, bool, bool) -> f64) -> (bool, String) {
        self.core.said();
        self.core.set_level(1, false);
        self.run(0.05, volts);
        self.core.set_level(1, true);
        let mut all = String::new();
        for _ in 0..200 {
            self.run(0.05, volts);
            all += &String::from_utf8_lossy(&self.core.said());
            let [green, red] = [22, 27].map(|p| self.core.pin(p) == Pin::High);
            if green || red {
                self.run(0.3, volts);
                all += &String::from_utf8_lossy(&self.core.said());
                assert!(green != red && self.core.pin(0) != Pin::High && self.core.pin(28) != Pin::High, "the power is off after a test");
                return (green, all);
            }
        }
        panic!("no lamp after ten seconds: {all}");
    }
}
