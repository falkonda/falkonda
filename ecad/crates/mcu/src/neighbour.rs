//! Those near a chip who show themselves over Bluetooth, and whom it may join: the quick half of a sensor, or of another
//! board. What they offer is up to those who use this.

use crate::central::{Address, GAP, Shown, duration};
use crate::talk::Talk;

/// They show themselves ten times a second, on all three channels one after the other, and up to 10 ms later than that
/// so that two of them don't always do it at once.
const EVERY: u64 = 100_000;
const LATER: u64 = 10_000;
const NEXT: u64 = 700;
/// They give up after so many microseconds in which they hear nothing.
const PATIENCE: u64 = 4_000_000;

/// What a chip did with one of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Joined,
    /// By the number of the standard.
    Left(u8),
    Said(Vec<u8>),
}

#[derive(Clone, Debug)]
struct Link {
    who: Address,
    access: u32,
    talk: Talk,
    heard: u64,
    is_leaving: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Neighbours {
    pub shown: Vec<Shown>,
    links: Vec<Link>,
    did: Vec<(Address, Did)>,
}

fn head(kind: u8, is_random: bool, size: usize) -> [u8; 2] {
    [kind | u8::from(is_random) << 6, size as u8]
}

/// A number that looks drawn, for a moment of somebody.
fn drawn(who: Address, k: u64) -> u64 {
    let who = who.iter().fold(0, |n, b| n << 8 | u64::from(*b));
    let n = (who ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    n ^ n >> 32
}

impl Neighbours {
    pub fn take_did(&mut self) -> Vec<(Address, Did)> {
        std::mem::take(&mut self.did)
    }

    pub fn answer(&mut self, who: Address, message: &[u8]) {
        if let Some(link) = self.links.iter_mut().find(|l| l.who == who) {
            link.talk.say(message);
        }
    }

    pub fn leave(&mut self, who: Address) {
        if let Some(link) = self.links.iter_mut().find(|l| l.who == who && !l.is_leaving) {
            link.is_leaving = true;
            link.talk.control(vec![0x02, 0x13]);
        }
    }

    /// Gives up links that went silent.
    pub fn look(&mut self, now: u64) {
        let is_gone = |l: &Link| now > l.heard + PATIENCE;
        let gone: Vec<Address> = self.links.iter().filter(|l| is_gone(l)).map(|l| l.who).collect();
        gone.into_iter().for_each(|who| self.end(who, 0x08));
    }

    fn end(&mut self, who: Address, why: u8) {
        self.links.retain(|l| l.who != who);
        self.did.push((who, Did::Left(why)));
    }

    /// The first that one hears on a channel between two moments, and when it began.
    pub fn next(&self, channel: u8, from: u64, until: u64) -> Option<(u64, Vec<u8>)> {
        let later = u64::from(channel.checked_sub(37)?) * NEXT;
        let free = self.shown.iter().filter(|s| !self.links.iter().any(|l| l.who == s.who));
        let next = |s: &Shown| {
            let moment = |k: u64| k * EVERY + later + drawn(s.who, 0) % EVERY + drawn(s.who, k + 1) % LATER;
            let first = (from / EVERY).saturating_sub(3);
            (first..).map(moment).find(|at| *at >= from).unwrap_or(u64::MAX)
        };
        let (at, s) = free.map(|s| (next(s), s)).min_by_key(|n| n.0).filter(|n| n.0 <= until)?;
        let kind = if s.is_open { 0 } else if s.adds.is_empty() { 2 } else { 6 };
        Some((at, [&head(kind, s.is_random, 6 + s.says.len())[..], &s.who, &s.says].concat()))
    }

    /// The answer of one who is asked for more.
    pub fn more(&self, who: Address) -> Option<Vec<u8>> {
        let s = self.shown.iter().find(|s| s.who == who)?;
        Some([&head(4, s.is_random, 6 + s.adds.len())[..], &s.who, &s.adds].concat())
    }

    /// The chip asks one of them to be joined, with a message that ended just now.
    pub fn join(&mut self, wish: &[u8], now: u64) {
        let who = |k: usize| wish.get(k..k + 6).and_then(|b| b.first_chunk().copied());
        let (Some(who), Some(access)) = (who(8), wish.get(14..18).and_then(|b| b.first_chunk())) else { return };
        if self.shown.iter().any(|s| s.who == who && s.is_open) {
            let access = u32::from_le_bytes(*access);
            self.links.push(Link { who, access, talk: Talk::new(), heard: now, is_leaving: false });
            self.did.push((who, Did::Joined));
        }
    }

    /// The chip said something to one that it has joined. Gives the answer, and how much later it begins.
    pub fn hear(&mut self, access: u32, message: &[u8], now: u64) -> Option<Vec<u8>> {
        let link = self.links.iter_mut().find(|l| l.access == access)?;
        link.heard = now;
        let who = link.who;
        let took = link.talk.take(message);
        if link.is_leaving && took.went.is_some_and(|w| w[0] == 2) {
            self.end(who, 0x16);
            return None;
        }
        self.did.extend(took.whole.map(|w| (who, Did::Said(w))));
        if let Some(control) = took.control {
            match control[0] {
                2 => {
                    // It confirms the goodbye, and is gone.
                    let last = link.talk.speak();
                    self.end(who, control.get(1).copied().unwrap_or(0x13));
                    return Some(last);
                }
                // The chip sets the times and channels, and chooses its speed: the one that all have.
                0x00 | 0x01 | 0x18 => {}
                0x0F => link.talk.control([&[0x10], &control[1..]].concat()),
                0x16 => link.talk.control(vec![0x17, 1, 1]),
                0x07 | 0x09 | 0x0D | 0x11 | 0x13 | 0x15 => {}
                _ if link.talk.answer(&control) => {}
                other => link.talk.control(vec![0x07, other]),
            }
        }
        Some(link.talk.speak())
    }
}

/// When the answer to a message that ended at a moment has come whole.
pub(crate) fn answered(ends: u64, answer: &[u8]) -> u64 {
    ends + GAP + duration(answer)
}
