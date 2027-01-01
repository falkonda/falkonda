//! Chips with Bluetooth on a running board. Beside each that uses it lies a phone, which finds it, joins it, and
//! reads, writes and listens to what it offers. Beside each that looks for others lies a sensor. And the chips find,
//! join and hear each other.

use super::Live;
use ecad_air::handset::Handset;
use ecad_air::sensor::Gadget;
use ecad_mcu::{Ask, Did, Shown, Told};
pub use ecad_air::Address;
use ecad_air::handset::Kind;
pub use ecad_air::handset::{Nearby, Service, Stage, Value};
pub use ecad_air::sensor::Adjust;

/// Seconds after which a chip that doesn't show itself any more isn't found by the others.
const GONE: f64 = 2.0;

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

/// The sensor beside a chip that looks for others.
#[derive(Clone, Debug)]
pub struct Beside {
    pub part: u32,
    pub gadget: Gadget,
    /// Whether it shows itself now.
    pub is_near: bool,
}

/// A chip that another one has joined.
#[derive(Clone, Debug)]
struct Pair {
    /// The one that has joined, and the one that was found, with its address.
    from: u32,
    to: u32,
    who: Address,
    /// The other one knows it, too. Until then what is said to it waits.
    is_joined: bool,
    waits: Vec<Vec<u8>>,
}

/// All that is near the chips.
#[derive(Default)]
pub(super) struct Phones {
    phones: Vec<Phone>,
    sensors: Vec<Beside>,
    /// How the chips showed themselves, and when last.
    shown: Vec<(u32, Shown, f64)>,
    pairs: Vec<Pair>,
}

impl Live {
    /// The phones beside the chips that show themselves over Bluetooth, or did. One that only looks for others needs none.
    pub fn phones(&self) -> impl Iterator<Item = &Phone> {
        let near = &self.phones;
        let has_shown = |p: &Phone| near.shown.iter().any(|s| s.0 == p.part);
        near.phones.iter().filter(move |p| has_shown(p) || !near.sensors.iter().any(|s| s.part == p.part))
    }

    /// Does something with the phone beside a chip. False if there is none.
    pub fn tap(&mut self, part: u32, tap: Tap) -> bool {
        let Some(phone) = self.phones.phones.iter_mut().find(|p| p.part == part) else { return false };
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

    /// The sensors beside the chips that look for others over Bluetooth, or did.
    pub fn sensors(&self) -> &[Beside] {
        &self.phones.sensors
    }

    /// Changes the sensor beside a chip. False if there is none.
    pub fn change_sensor(&mut self, part: u32, change: Adjust) -> bool {
        self.touch();
        let Some(beside) = self.phones.sensors.iter_mut().find(|s| s.part == part) else { return false };
        let ask = beside.gadget.change(change);
        let now = self.time();
        if let Some(ask) = ask
            && let Some(brain) = self.host.world.brains.iter_mut().find(|b| b.part == part)
        {
            brain.ask_near(now, ask);
        }
        true
    }

    /// Which chip has joined another one over Bluetooth, as from and to.
    pub fn joined_chips(&self) -> Vec<(u32, u32)> {
        self.phones.pairs.iter().filter(|p| p.is_joined).map(|p| (p.from, p.to)).collect()
    }

    /// Carries what chips and phones said to each other.
    pub(super) fn carry_near(&mut self) {
        let now = self.time();
        let near = &mut self.phones;
        let brains = &mut self.host.world.brains;
        // What each is asked to do in the end, by its part.
        let mut asks: Vec<(u32, Ask)> = Vec::new();
        for brain in brains.iter_mut() {
            let part = brain.part;
            if brain.is_near() && !near.phones.iter().any(|p| p.part == part) {
                let mut hand = Handset::default();
                hand.look();
                near.phones.push(Phone { part, hand });
            }
            if near.phones.iter().any(|p| p.part == part) {
                for told in brain.told_near(now) {
                    near.hear(part, told, now, &mut asks);
                }
            }
            if !near.sensors.iter().any(|s| s.part == part)
                && let Some(numbers) = brain.sought()
            {
                let names: Vec<Kind> = numbers.iter().filter_map(|n| Kind::read(n)).collect();
                near.sensors.push(Beside { part, gadget: Gadget::new(part as u8, &names, now), is_near: false });
            }
        }
        for phone in &mut near.phones {
            asks.extend(phone.hand.go_on(now).into_iter().map(|ask| (phone.part, ask)));
        }
        for beside in &mut near.sensors {
            // Those that have joined it are not found by others, but it still knows them.
            let is_taken = |part: u32| near.pairs.iter().any(|p| p.to == part && p.from != beside.part);
            let others = near.shown.iter().filter(|s| s.0 != beside.part);
            // Where another chip can be joined, the program is probably meant for that one.
            beside.is_near = beside.gadget.is_near.unwrap_or(!others.clone().any(|s| s.1.is_open));
            let others = others.filter(|s| s.2 + GONE > now && !is_taken(s.0));
            let mut shown: Vec<Shown> = others.map(|s| s.1.clone()).collect();
            if beside.is_near {
                beside.gadget.go_on(now);
                shown.push(beside.gadget.sensor.shown());
            }
            asks.push((beside.part, Ask::Near(shown)));
        }
        for (part, ask) in asks {
            if let Some(brain) = brains.iter_mut().find(|b| b.part == part) {
                brain.ask_near(now, ask);
            }
        }
    }
}

impl Phones {
    /// A chip told something.
    fn hear(&mut self, part: u32, told: Told, now: f64, asks: &mut Vec<(u32, Ask)>) {
        match &told {
            Told::Shows(shown) => {
                match self.shown.iter_mut().find(|s| s.0 == part) {
                    Some(own) => (own.1, own.2) = (shown.clone(), now),
                    None => self.shown.push((part, shown.clone(), now)),
                }
            }
            Told::Did(who, did) => {
                if let Some(beside) = self.sensors.iter_mut().find(|s| s.part == part && s.gadget.sensor.who == *who) {
                    asks.extend(beside.gadget.hear(did).map(|ask| (part, ask)));
                } else {
                    self.did(part, *who, did, asks);
                }
                return;
            }
            _ => {}
        }
        // The one who has joined it is another chip and not the phone.
        if let Some(k) = self.pairs.iter().position(|p| p.to == part) {
            let pair = &mut self.pairs[k];
            match told {
                Told::Joined(_) => {
                    pair.is_joined = true;
                    asks.extend(pair.waits.drain(..).map(|w| (part, Ask::Say(w))));
                    return;
                }
                Told::Says(message) => return asks.push((pair.from, Ask::Answer(pair.who, message))),
                Told::Gone(_) => {
                    asks.push((pair.from, Ask::Drop(pair.who)));
                    self.pairs.remove(k);
                    return;
                }
                _ => {}
            }
        }
        if let Some(phone) = self.phones.iter_mut().find(|p| p.part == part) {
            phone.hand.hear(told, now);
        }
    }

    /// A chip did something with another one that it had found.
    fn did(&mut self, from: u32, who: Address, did: &Did, asks: &mut Vec<(u32, Ask)>) {
        let known = self.pairs.iter().position(|p| p.from == from && p.who == who);
        match (did, known) {
            (Did::Joined, _) => {
                let Some(to) = self.shown.iter().find(|s| s.1.who == who).map(|s| s.0) else { return };
                asks.push((to, Ask::Join(who)));
                self.pairs.push(Pair { from, to, who, is_joined: false, waits: Vec::new() });
            }
            (Did::Said(message), Some(k)) => {
                let pair = &mut self.pairs[k];
                if pair.is_joined {
                    asks.push((pair.to, Ask::Say(message.clone())));
                } else {
                    pair.waits.push(message.clone());
                }
            }
            (Did::Left(_), Some(k)) => {
                let pair = self.pairs.remove(k);
                asks.push((pair.to, Ask::Leave));
            }
            _ => {}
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
