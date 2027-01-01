//! What goes on beside the window: the text at a serial port, and the look into a chip, each in a thread of its own.

use crate::inside::{State, pins, shows_pins};
use crate::link::Look;
use crate::trouble::{Done, Trouble};
use crate::stand::Shared;
use crate::ways::{Talk, Way, ways};
use ecad_mcu::Chip;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Wakes whoever shows it.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// So much text is kept.
const MOST: usize = 200_000;
/// While a board starts anew its USB port is gone for a moment.
const PAUSE: Duration = Duration::from_millis(300);

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What came over a port.
#[derive(Clone, Default, Debug)]
pub struct Heard {
    /// Without what only moves the cursor of a terminal.
    pub text: String,
    /// Grows with each piece, so that one sees at once whether there is more.
    pub count: u64,
    /// Why nothing comes now.
    pub trouble: Option<Trouble>,
}

/// A serial port that is listened to until this ends.
pub struct Monitor {
    pub talk: Talk,
    pub baud: u32,
    heard: Arc<Mutex<Heard>>,
    // None only while it ends.
    to: Option<Sender<Vec<u8>>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Monitor {
    /// Whoever writes a program next needs the port, so this waits until it is free.
    fn drop(&mut self) {
        self.to = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Monitor {
    pub fn open(talk: Talk, baud: u32, wake: Wake) -> Monitor {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let (to, asked) = channel();
        let (own, shared) = (talk.clone(), heard.clone());
        let thread = std::thread::spawn(move || listen(&own, baud, &asked, &shared, &wake));
        Monitor { talk, baud, heard, to: Some(to), thread: Some(thread) }
    }

    pub fn heard(&self) -> MutexGuard<'_, Heard> {
        lock(&self.heard)
    }

    pub fn say(&self, bytes: Vec<u8>) {
        if let Some(to) = &self.to {
            let _ = to.send(bytes);
        }
    }
}

fn listen(talk: &Talk, baud: u32, asked: &Receiver<Vec<u8>>, heard: &Mutex<Heard>, wake: &Wake) {
    let mut plain = Plain::default();
    loop {
        let trouble = match talk.open(baud) {
            Ok(mut line) => {
                if lock(heard).trouble.take().is_some() {
                    wake();
                }
                loop {
                    match asked.try_recv() {
                        Err(TryRecvError::Disconnected) => return,
                        Ok(bytes) => {
                            if let Err(e) = line.send(&bytes) {
                                break e;
                            }
                        }
                        Err(TryRecvError::Empty) => {}
                    }
                    match line.get(4096, Duration::from_millis(40)) {
                        Ok(bytes) if bytes.is_empty() => {}
                        Ok(bytes) => {
                            let mut h = lock(heard);
                            plain.add(&bytes, &mut h.text);
                            if h.text.len() > MOST {
                                let cut = h.text.len() - MOST / 2;
                                let cut = h.text[cut..].find('\n').map_or(h.text.len(), |k| cut + k + 1);
                                h.text.drain(..cut);
                            }
                            h.count += 1;
                            drop(h);
                            wake();
                        }
                        Err(e) => break e,
                    }
                }
            }
            Err(e) => e,
        };
        if lock(heard).trouble.replace(trouble.clone()) != Some(trouble) {
            wake();
        }
        // Until it is there again.
        match asked.recv_timeout(PAUSE) {
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            _ => continue,
        }
    }
}

/// Makes plain text of what was meant for a terminal.
#[derive(Default)]
struct Plain {
    /// A letter of several bytes that isn't whole.
    left: Vec<u8>,
    /// Within an order to the terminal, and whether it is one of the long ones.
    order: Option<bool>,
}

impl Plain {
    fn add(&mut self, bytes: &[u8], out: &mut String) {
        self.left.extend(bytes);
        let all = std::mem::take(&mut self.left);
        let mut rest = &all[..];
        loop {
            match std::str::from_utf8(rest) {
                Ok(good) => return self.letters(good, out),
                Err(e) => {
                    let (good, bad) = rest.split_at(e.valid_up_to());
                    self.letters(std::str::from_utf8(good).unwrap_or(""), out);
                    let Some(count) = e.error_len() else {
                        self.left = bad.to_vec();
                        return;
                    };
                    self.letters("\u{FFFD}", out);
                    rest = &bad[count..];
                }
            }
        }
    }

    fn letters(&mut self, text: &str, out: &mut String) {
        for c in text.chars() {
            match (self.order, c) {
                (Some(false), '[') => self.order = Some(true),
                (Some(false), _) | (Some(true), '@'..='~') => self.order = None,
                (Some(true), _) => {}
                (None, '\x1B') => self.order = Some(false),
                (None, '\x08') => drop(out.pop()),
                (None, c) if c == '\n' || c == '\t' || !c.is_control() => out.push(c),
                _ => {}
            }
        }
    }
}

/// Looks again and again what is plugged in, until this ends.
pub struct Scan {
    found: Arc<Mutex<Option<Vec<Way>>>>,
    talks: Arc<Mutex<Vec<Talk>>>,
    _to: Sender<()>,
}

impl Scan {
    pub fn open(chip: &Chip, stand_in: Option<Shared>, wake: Wake) -> Scan {
        let found = <Arc<Mutex<Option<Vec<Way>>>>>::default();
        let (to, asked) = channel::<()>();
        let talks = <Arc<Mutex<Vec<Talk>>>>::default();
        let (chip, shared, heard) = (*chip, found.clone(), talks.clone());
        std::thread::spawn(move || {
            loop {
                let all = ways(&chip, stand_in.as_ref());
                let ports = crate::ways::talks(stand_in.as_ref());
                let names = |t: &[Talk]| t.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
                let is_other = names(&std::mem::replace(&mut *lock(&heard), ports.clone())) != names(&ports);
                let keys = |w: &[Way]| w.iter().map(|w| w.key.clone()).collect::<Vec<_>>();
                let old = lock(&shared).replace(all.clone());
                if is_other || old.is_none_or(|o| keys(&o) != keys(&all)) {
                    wake();
                }
                if is_over(&asked, if stand_in.is_some() { Duration::from_secs(3600) } else { Duration::from_millis(1500) }) {
                    return;
                }
            }
        });
        Scan { found, talks, _to: to }
    }

    /// The serial ports that were there then.
    pub fn talks(&self) -> Vec<Talk> {
        lock(&self.talks).clone()
    }

    /// None until it has looked once.
    pub fn found(&self) -> Option<Vec<Way>> {
        lock(&self.found).clone()
    }
}

/// What a look into the chip gave.
#[derive(Clone, Default, Debug)]
pub struct Seen {
    pub pins: Vec<State>,
    /// For each place that was asked for, in the same order.
    pub bytes: Vec<Option<Vec<u8>>>,
    /// How often it has looked so far.
    pub count: u64,
    pub trouble: Option<Trouble>,
}

/// Looks into a chip again and again until this ends. Its program runs on.
pub struct Watch {
    pub key: String,
    seen: Arc<Mutex<Seen>>,
    places: Arc<Mutex<Vec<(u32, u32)>>>,
    to: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.to = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Watch {
    /// `each` lies between two looks.
    pub fn open(way: &Way, chip: &Chip, each: Duration, wake: Wake) -> Watch {
        let (seen, places) = <(Arc<Mutex<Seen>>, Arc<Mutex<Vec<(u32, u32)>>>)>::default();
        let (to, asked) = channel::<()>();
        let (way_, chip, shared, wanted) = (way.clone(), *chip, seen.clone(), places.clone());
        let thread = std::thread::spawn(move || {
            loop {
                let trouble = match way_.watch(&chip) {
                    Ok(mut eyes) => loop {
                        let begun = Instant::now();
                        let asks = lock(&wanted).clone();
                        match look(&chip, &mut eyes, &asks) {
                            Ok((pins, bytes)) => {
                                let mut s = lock(&shared);
                                let is_new = s.pins != pins || s.bytes != bytes || s.trouble.is_some() || s.count == 0;
                                *s = Seen { pins, bytes, count: s.count + 1, trouble: None };
                                drop(s);
                                if is_new {
                                    wake();
                                }
                            }
                            Err(e) => break e,
                        }
                        if is_over(&asked, each.saturating_sub(begun.elapsed())) {
                            return;
                        }
                    },
                    Err(e) => e,
                };
                let is_final = matches!(trouble, Trouble::CantRead(_) | Trouble::Other { .. } | Trouble::Locked { .. });
                lock(&shared).trouble = Some(trouble);
                wake();
                if is_over(&asked, if is_final { Duration::from_secs(3600) } else { Duration::from_secs(1) }) {
                    return;
                }
            }
        });
        Watch { key: way.key.clone(), seen, places, to: Some(to), thread: Some(thread) }
    }

    /// Which pieces of its memory it shall read from now on, each an address and a number of bytes.
    pub fn ask(&self, places: Vec<(u32, u32)>) {
        *lock(&self.places) = places;
    }

    pub fn seen(&self) -> MutexGuard<'_, Seen> {
        lock(&self.seen)
    }
}

fn is_over(asked: &Receiver<()>, most: Duration) -> bool {
    matches!(asked.recv_timeout(most), Err(std::sync::mpsc::RecvTimeoutError::Disconnected))
}

type Sight = (Vec<State>, Vec<Option<Vec<u8>>>);

fn look(chip: &Chip, eyes: &mut dyn Look, asks: &[(u32, u32)]) -> Done<Sight> {
    let pins = if shows_pins(chip) { pins(chip, eyes)? } else { Vec::new() };
    let mut out = Vec::with_capacity(asks.len());
    for &(at, count) in asks {
        out.push(match eyes.peek(at, count) {
            Ok(bytes) => Some(bytes),
            // Nothing is there. That is no reason to stop.
            Err(Trouble::Said(_)) => None,
            Err(e) => return Err(e),
        });
    }
    Ok((pins, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_for_terminals_reads_as_text() {
        let (mut plain, mut out) = (Plain::default(), String::new());
        for piece in [&b"\x1B[0;32mI (20) boot: \xC3"[..], b"\xA4\x1B[0", b"m\r\nab\x08c\x00\xFF!"] {
            plain.add(piece, &mut out);
        }
        assert_eq!(out, "I (20) boot: ä\nac\u{FFFD}!");
    }
}
