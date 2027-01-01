//! Listens for debuggers, one door for each processor. Only this computer can knock: it listens at 127.0.0.1.

use crate::eyes::Eyes;
use crate::session::Session;
use ecad_bench::{Family, Live};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// The first door. Programs such as OpenOCD use the same one, so that settings fit.
pub const FIRST: u16 = 3333;
/// Doors above the first one that are tried if that is taken.
const TRIES: u16 = 50;
/// A debugger asks many small things in a row. For so long it is waited for the next one.
const SOON: Duration = Duration::from_millis(2);

/// The door of a processor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Port {
    pub part: u32,
    pub number: u16,
    /// A debugger is there.
    pub is_joined: bool,
    /// Its program stands, and the debugger says when it goes on.
    pub stands: bool,
}

struct Door {
    part: u32,
    number: u16,
    listener: TcpListener,
    joined: Option<(TcpStream, Session)>,
}

/// Waits for debuggers, and does what they say.
pub struct Debugger {
    doors: Vec<Door>,
}

impl Debugger {
    /// Listens for debuggers of all processors on the board, from a port on. Another one is taken if that isn't free,
    /// but only if `first` is [`FIRST`].
    pub fn open(live: &Live, first: u16) -> Result<Debugger, String> {
        let mut doors = Vec::new();
        let mut next = first;
        for own in live.processors() {
            let most = if first == FIRST { FIRST + TRIES } else { first.saturating_add(doors.len() as u16) };
            let listener = loop {
                match TcpListener::bind((Ipv4Addr::LOCALHOST, next)) {
                    Ok(listener) => break listener,
                    Err(_) if next < most => next += 1,
                    Err(e) => return Err(format!("Nobody can listen at port {next}: {e}.")),
                }
            };
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            let number = listener.local_addr().map_err(|e| e.to_string())?.port();
            doors.push(Door { part: own.part, number, listener, joined: None });
            next = next.saturating_add(u16::from(next != 0));
        }
        if doors.is_empty() {
            return Err("No processor on this board can run its program here.".to_owned());
        }
        Ok(Debugger { doors })
    }

    pub fn ports(&self) -> impl Iterator<Item = Port> {
        self.doors.iter().map(|d| {
            let (part, number) = (d.part, d.number);
            let stands = d.joined.as_ref().is_some_and(|(_, s)| !s.is_running);
            Port { part, number, is_joined: d.joined.is_some(), stands }
        })
    }

    /// Whether the board stands until a debugger says something else.
    pub fn holds(&self) -> bool {
        self.ports().any(|p| p.stands)
    }

    /// Answers the debuggers, for so long at most while the board stands, and only once while it runs. To be called
    /// between two [`Live::run`], and instead of them while the board stands.
    pub fn serve(&mut self, live: &mut Live, eyes: &mut Eyes, most: Duration) {
        let begun = Instant::now();
        let mut last = begun;
        loop {
            let held = self.holds();
            let mut is_busy = false;
            for door in &mut self.doors {
                is_busy |= door.serve(live, eyes);
            }
            // Once the last one lets it go, or is gone, the board goes on.
            if held && !self.holds() {
                live.go_on();
            }
            if live.stands().is_empty() || !self.holds() || begun.elapsed() >= most {
                return;
            }
            if is_busy {
                last = Instant::now();
            } else {
                let is_soon = last.elapsed() < SOON;
                std::thread::sleep(if is_soon { Duration::from_micros(50) } else { Duration::from_millis(1) });
            }
        }
    }

    /// Lets go of all debuggers and listens no more.
    pub fn close(mut self, live: &mut Live, eyes: &Eyes) {
        let held = self.holds();
        for (_, mut session) in self.doors.iter_mut().filter_map(|d| d.joined.take()) {
            session.leave(live, eyes);
        }
        if held {
            live.go_on();
        }
    }
}

impl Door {
    /// Answers what was asked. False if there was nothing to do.
    fn serve(&mut self, live: &mut Live, eyes: &mut Eyes) -> bool {
        let mut is_busy = false;
        if let Ok((stream, _)) = self.listener.accept() {
            // One at a time. Who comes second is told so by a closed door.
            let can_look = live.core(self.part).is_some_and(|c| c.family() != (Family::Xtensa, false));
            let is_ready = stream.set_nonblocking(true).is_ok() && stream.set_nodelay(true).is_ok();
            if self.joined.is_none() && can_look && is_ready {
                self.joined = Some((stream, Session::new(self.part, live)));
                is_busy = true;
            }
        }
        let Some((stream, session)) = &mut self.joined else { return is_busy };
        session.looks(live, eyes);
        let mut is_open = true;
        let mut bytes = [0; 4096];
        loop {
            match stream.read(&mut bytes) {
                Ok(0) => is_open = false,
                Ok(count) => {
                    is_busy = true;
                    session.hear(&bytes[..count], live, eyes);
                    continue;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => is_open = false,
            }
            break;
        }
        while !session.out.is_empty() && is_open {
            match stream.write(&session.out) {
                Ok(count) => drop(session.out.drain(..count)),
                // It doesn't read for now. The rest waits.
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => is_open = false,
            }
        }
        if !is_open || session.is_over {
            session.leave(live, eyes);
            self.joined = None;
        }
        is_busy
    }
}
