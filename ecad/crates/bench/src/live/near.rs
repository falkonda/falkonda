//! Boards with Bluetooth on a running board: beside each chip that uses it lies a phone, which finds it, joins it,
//! and reads, writes and listens to what it offers.

use super::Live;
use ecad_air::handset::Handset;
pub use ecad_air::Address;
pub use ecad_air::handset::{Near, Service, Stage, Value};

/// What somebody does with the phone. Values are named by the places of their service and of themselves.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Tap {
    Join(Address),
    Leave,
    Read(usize, usize),
    Write(usize, usize, Vec<u8>),
    Listen(usize, usize, bool),
}

/// The phone beside a chip.
#[derive(Clone, Debug)]
pub struct Phone {
    pub part: u32,
    pub hand: Handset,
}

/// All of them, by the chips.
#[derive(Default)]
pub(super) struct Phones(Vec<Phone>);

impl Live {
    /// The phones beside the chips that use Bluetooth, or did.
    pub fn phones(&self) -> &[Phone] {
        &self.phones.0
    }

    /// Does something with the phone beside a chip. False if there is none.
    pub fn tap(&mut self, part: u32, tap: Tap) -> bool {
        let Some(phone) = self.phones.0.iter_mut().find(|p| p.part == part) else { return false };
        let hand = &mut phone.hand;
        match tap {
            Tap::Join(who) => hand.join(who),
            Tap::Leave => hand.leave(),
            Tap::Read(s, v) => hand.read(s, v),
            Tap::Write(s, v, bytes) => hand.write(s, v, bytes),
            Tap::Listen(s, v, is_told) => hand.listen(s, v, is_told),
        }
        true
    }

    /// Carries what chips and phones said to each other.
    pub(super) fn carry_near(&mut self) {
        let now = self.time();
        for brain in &mut self.host.world.brains {
            let known = self.phones.0.iter().position(|p| p.part == brain.part);
            let k = match known {
                Some(k) => k,
                None if brain.is_near() => {
                    let mut hand = Handset::default();
                    hand.look();
                    self.phones.0.push(Phone { part: brain.part, hand });
                    self.phones.0.len() - 1
                }
                None => continue,
            };
            let hand = &mut self.phones.0[k].hand;
            for told in brain.told_near(now) {
                hand.hear(told, now);
            }
            for ask in hand.go_on(now) {
                brain.ask_near(now, ask);
            }
        }
    }
}

impl Phone {
    /// Whether it is joined with the chip and has looked what it offers.
    pub fn is_ready(&self) -> bool {
        matches!(self.hand.stage(), Some(Stage::Ready(_)))
    }
}

/// Text with `\n`, `\r`, `\t` and bytes such as `\x03` in it.
pub fn typed(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(k) = rest.find('\\') {
        out.extend(rest[..k].bytes());
        rest = &rest[k + 1..];
        let byte = |from: &str| u8::from_str_radix(from.get(1..3)?, 16).ok();
        let (new, used) = match rest.bytes().next() {
            Some(b'n') => (b'\n', 1),
            Some(b'r') => (b'\r', 1),
            Some(b't') => (b'\t', 1),
            Some(b'\\') => (b'\\', 1),
            Some(b'x') if byte(rest).is_some() => (byte(rest).unwrap_or(0), 3),
            _ => (b'\\', 0),
        };
        out.push(new);
        rest = &rest[used..];
    }
    out.extend(rest.bytes());
    out
}
