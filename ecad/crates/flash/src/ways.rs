//! What is plugged into the computer and could lead to the chip: probes, serial ports, USB plugs, drives, or a stand-in.

use crate::link::{Found, Link, Look, Piece, Tell};
use crate::load::Load;
use crate::probe::Arm;
use crate::serial::{self, Esp, Line, Port, Stk, Stm};
use crate::stand::{End, Shared, StandInJtag, StandInPlug, StandInPort, StandInProbe, lock};
use crate::trouble::{Done, Trouble};
use crate::usb::{self, Device, Dfu, Drive, Pico, Risc};
use ecad_mcu::{Chip, EspModel};
use probe_rs::probe::list::Lister;
use probe_rs::probe::{DebugProbeInfo, Probe, WireProtocol};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How one gets to the chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    Swd,
    Jtag,
    /// By the loader that listens at its serial port.
    Serial,
    /// By a programmer that is at a serial port itself.
    Programmer,
    /// By its own USB plug.
    Usb,
}

#[derive(Clone)]
enum At {
    Probe(DebugProbeInfo),
    Port(Port),
    /// The port of a program that runs. It goes into its loader if it is asked to.
    Running(Port),
    Device(Device),
    Drive(PathBuf),
    StandIn(Shared),
}

/// One way to the chip.
#[derive(Clone)]
pub struct Way {
    pub how: How,
    /// What somebody reads on the thing that is plugged in.
    pub name: String,
    /// The same as long as the thing stays the same, also after it was unplugged.
    pub key: String,
    at: At,
}

const ESPRESSIF_RISC: [EspModel; 3] = [EspModel::C6, EspModel::C3, EspModel::H2];

fn has_probe(chip: &Chip) -> bool {
    matches!(chip, Chip::Stm32(_) | Chip::Nrf(_) | Chip::Pico)
}

/// The ways that are there now for this chip, the likely one first. With a stand-in only its own.
pub fn ways(chip: &Chip, stand_in: Option<&Shared>) -> Vec<Way> {
    let way = |how, name: String, key: String, at| Way { how, name, key: format!("{how:?} {key}"), at };
    if let Some(board) = stand_in {
        let all: &[How] = match chip {
            Chip::Avr(_) => &[How::Serial, How::Programmer],
            Chip::Stm32(c) if c.is_big() => &[How::Swd, How::Jtag, How::Serial, How::Usb],
            Chip::Stm32(_) => &[How::Swd, How::Jtag, How::Serial],
            Chip::Nrf(_) => &[How::Swd],
            Chip::Pico => &[How::Usb, How::Swd],
            Chip::Esp(_) => &[How::Usb],
        };
        let one = |how: &How| way(*how, "Stand-in, no real board".to_owned(), "stand-in".to_owned(), At::StandIn(board.clone()));
        return all.iter().map(one).collect();
    }
    let mut all = Vec::new();
    if has_probe(chip) {
        for p in Lister::new().list_all() {
            let key = format!("{:04x}:{:04x} {}", p.vendor_id, p.product_id, p.serial_number.as_deref().unwrap_or(""));
            all.push(way(How::Swd, p.identifier.clone(), key.clone(), At::Probe(p.clone())));
            if matches!(chip, Chip::Stm32(_)) {
                all.push(way(How::Jtag, p.identifier.clone(), key, At::Probe(p)));
            }
        }
    }
    if matches!(chip, Chip::Pico) || matches!(chip, Chip::Stm32(c) if c.is_big()) {
        let wanted = if matches!(chip, Chip::Pico) { usb::PICO } else { usb::DFU };
        for d in usb::devices().into_iter().filter(|d| d.ids == wanted) {
            let key = d.number.clone().unwrap_or_default();
            // Whoever is plugged in and waits for a program is meant.
            all.insert(0, way(How::Usb, d.name.clone(), key, At::Device(d)));
        }
    }
    if matches!(chip, Chip::Pico) {
        let drives = usb::drives().into_iter().map(|d| way(How::Usb, format!("RP2040 as the drive {}", d.display()), "drive".to_owned(), At::Drive(d)));
        all.extend(drives);
    }
    for p in serial::ports() {
        let is_known = |vendor: u16| p.ids.is_some_and(|i| i.0 == vendor);
        let (name, key) = (format!("{} ({})", p.name(), p.path), p.path.clone());
        match chip {
            Chip::Pico => {
                // 2E8A is the maker of the chip, and its programs say so unless somebody gave them another number.
                if is_known(0x2E8A) {
                    all.push(way(How::Usb, name, key, At::Running(p)));
                }
            }
            Chip::Nrf(_) => {}
            Chip::Esp(_) => {
                let how = if is_known(0x303A) { How::Usb } else { How::Serial };
                let place = if how == How::Usb { 0 } else { all.len() };
                all.insert(place, way(how, name, key, At::Port(p)));
            }
            Chip::Stm32(_) => all.push(way(How::Serial, name, key, At::Port(p))),
            Chip::Avr(_) => {
                all.push(way(How::Serial, name.clone(), key.clone(), At::Port(p.clone())));
                all.push(way(How::Programmer, name, key, At::Port(p)));
            }
        }
    }
    // The likely way to an AVR at each port before the others.
    all.sort_by_key(|w| w.how == How::Programmer);
    all
}

impl Way {
    pub fn is_stand_in(&self) -> bool {
        matches!(self.at, At::StandIn(_))
    }

    /// How, in words.
    pub fn says(&self) -> &'static str {
        match self.how {
            How::Swd => "SWD",
            How::Jtag => "JTAG",
            How::Serial => "serial port",
            How::Programmer => "Arduino as programmer (ISP)",
            How::Usb => "its USB plug",
        }
    }

    /// Whether what is on the chip can be read this way.
    pub fn can_read(&self) -> bool {
        !matches!(self.at, At::Drive(_))
    }

    /// Whether one can look into the chip this way while its program runs.
    pub fn can_look(&self, chip: &Chip) -> bool {
        match (self.how, chip) {
            (How::Swd | How::Jtag, _) => true,
            (How::Usb, Chip::Esp(c)) => ESPRESSIF_RISC.contains(&c.model),
            _ => false,
        }
    }

    /// What has to be wired or pressed before, if anything.
    pub fn needs(&self, chip: &Chip) -> &'static str {
        match (self.how, chip) {
            (How::Swd, Chip::Pico) => "Connect SWDIO, SWCLK and GND of the probe with the board, and give the board its own power.",
            (How::Swd, _) => "Connect SWDIO, SWCLK, GND and, if there is one, the reset pin with the probe, and give the board its own power.",
            (How::Jtag, _) => "Connect TMS, TCK, TDI, TDO and GND with the probe, and give the board its own power.",
            (How::Serial, Chip::Stm32(_)) => "Connect TX and RX of the adapter with PA10 and PA9 and GND with GND. Set BOOT0 to high, then press reset.",
            (How::Serial, Chip::Avr(_)) => "This needs the loader of an Arduino on the chip. A new chip from the factory has none: use an Arduino as programmer for it.",
            (How::Programmer, _) => "Put the sketch ArduinoISP on an Arduino, and connect its pins 10 to 13 and GND with RESET, MOSI, MISO, SCK and GND of the board.",
            (How::Serial, Chip::Esp(_)) => "If it doesn't answer, hold BOOT, press reset, and let go of BOOT.",
            (How::Usb, Chip::Esp(_)) => "If it doesn't answer, hold BOOT while you plug it in.",
            (How::Usb, Chip::Pico) => "If it doesn't answer, hold BOOTSEL while you plug it in.",
            (How::Usb, _) => "Hold BOOT0 high while you plug it in, for most boards a button of this name.",
            _ => "",
        }
    }

    /// Connects, and looks who answers. Chips that need it are brought into their loader, so a program may stop.
    pub fn open(&self, chip: &Chip) -> Done<Box<dyn Link>> {
        let again = |device: &Device| -> Done<Box<dyn Link>> {
            let plug = Box::new(usb::Real::open(device, if matches!(chip, Chip::Pico) { 0xFF } else { 0xFE })?);
            Ok(if matches!(chip, Chip::Pico) { Box::new(Pico::open(plug, chip)?) } else { Box::new(Dfu::open(plug, chip)?) })
        };
        Ok(match (&self.at, self.how) {
            (At::Probe(_), _) | (At::StandIn(_), How::Swd | How::Jtag) => Box::new(self.arm(chip, true)?),
            (At::Port(p), _) if matches!(chip, Chip::Esp(_)) => Box::new(Esp::open(&p.path, p.ids, chip)?),
            (At::Port(p), how) => by_line(Box::new(serial::Real::open(&p.path, 115_200)?), chip, how)?,
            (At::Device(d), _) => again(d)?,
            (At::Drive(d), _) => Box::new(Drive::open(d, chip)?),
            (At::Running(p), _) => {
                usb::touch(&p.path)?;
                let until = Instant::now() + Duration::from_secs(6);
                loop {
                    std::thread::sleep(Duration::from_millis(200));
                    if let Some(device) = usb::devices().iter().find(|d| d.ids == usb::PICO) {
                        match again(device) {
                            // The system may still be at it, or keep it for itself. Then there is the drive.
                            Err(e) if Instant::now() > until => break Err(e),
                            Err(_) => {}
                            done => break done,
                        }
                    }
                    if let Some(drive) = usb::drives().first() {
                        break Ok(Box::new(Drive::open(drive, chip)?) as Box<dyn Link>);
                    }
                    if Instant::now() > until {
                        break Err(Trouble::Silent("Its program doesn't listen. Hold BOOTSEL while you plug it in, and try again."));
                    }
                }?
            }
            (At::StandIn(board), How::Usb) => match chip {
                Chip::Esp(_) => stand_in_esp(board, chip)?,
                Chip::Pico => Box::new(Pico::open(Box::new(StandInPlug::new(board.clone())), chip)?),
                _ => Box::new(Dfu::open(Box::new(StandInPlug::new(board.clone())), chip)?),
            },
            (At::StandIn(board), how) => {
                let end = if how == How::Programmer { End::Programmer } else { End::Loader };
                by_line(Box::new(StandInPort::new(board.clone(), end)), chip, how)?
            }
        })
    }

    fn arm(&self, chip: &Chip, may_reset: bool) -> Done<Arm> {
        let protocol = if self.how == How::Jtag { WireProtocol::Jtag } else { WireProtocol::Swd };
        let probe = || match &self.at {
            At::Probe(p) => p.open().map_err(|e| crate::probe::trouble(&e)),
            At::StandIn(board) => Ok(Probe::new(StandInProbe::new(board.clone()))),
            _ => Err(Trouble::Said("this is no probe".to_owned())),
        };
        match Arm::open(probe()?, chip, protocol) {
            // Its program may sleep, or use the pins for something else.
            Err(Trouble::Silent(_)) if may_reset => Arm::open_in_reset(probe()?, chip, protocol),
            done => done,
        }
    }

    /// Opens it only to look, while the program runs on.
    pub fn watch(&self, chip: &Chip) -> Done<Watcher> {
        Ok(match (&self.at, self.how) {
            (At::Probe(_) | At::StandIn(_), How::Swd | How::Jtag) => Watcher(Eyes::Arm(Box::new(self.arm(chip, false)?)), self.stand_in()),
            (At::StandIn(board), How::Usb) if self.can_look(chip) => {
                Watcher(Eyes::Risc(Risc::open(Box::new(StandInJtag::new(board.clone())))?), self.stand_in())
            }
            (At::Port(p), How::Usb) if self.can_look(chip) => {
                let all = usb::devices();
                let own = all.iter().filter(|d| d.ids == usb::ESPRESSIF);
                let same = |d: &&Device| p.number.is_none() || d.number.is_none() || d.number == p.number;
                let device = own.clone().find(same).or_else(|| own.clone().next()).ok_or_else(|| Trouble::Gone("USB plug".to_owned()))?;
                Watcher(Eyes::Risc(Risc::open(Box::new(usb::Real::open(device, 0xFF)?))?), None)
            }
            _ => return Err(Trouble::CantRead(match chip {
                Chip::Avr(_) => "An AVR shows nothing of itself while its program runs. Let the program write to its serial port what you want to know.",
                Chip::Esp(_) => "This ESP32 shows nothing of itself this way while its program runs. Let the program write to its serial port what you want to know.",
                _ => "For a look while the program runs you need a probe at SWDIO and SWCLK.",
            })),
        })
    }

    fn stand_in(&self) -> Option<Shared> {
        if let At::StandIn(board) = &self.at { Some(board.clone()) } else { None }
    }

    /// The port at which its program can be heard, if it is the one it was written by.
    pub fn port(&self) -> Option<Talk> {
        match &self.at {
            At::Port(p) | At::Running(p) if self.how != How::Programmer => Some(Talk { name: format!("{} ({})", p.name(), p.path), at: Some(p.path.clone()), board: None }),
            At::StandIn(board) => Some(Talk { name: "Stand-in".to_owned(), at: None, board: Some(board.clone()) }),
            _ => None,
        }
    }
}

fn by_line(line: Box<dyn Line>, chip: &Chip, how: How) -> Done<Box<dyn Link>> {
    Ok(match (chip, how) {
        (Chip::Stm32(_), _) => Box::new(Stm::open(line, chip)?),
        (_, How::Programmer) => Box::new(Stk::open_isp(line, chip)?),
        _ => Box::new(Stk::open(line, chip)?),
    })
}

#[cfg(unix)]
fn stand_in_esp(board: &Shared, chip: &Chip) -> Done<Box<dyn Link>> {
    use crate::stand::StandInEsp;
    use serialport::SerialPort;
    let (far, near, pressed) = StandInEsp::open(board).map_err(|e| serial::trouble(&e, "stand-in"))?;
    let path = near.name().unwrap_or_default();
    Ok(Box::new(Held { link: Esp::with(near, &path, None, chip, Some(pressed))?, _far: far }))
}

#[cfg(not(unix))]
fn stand_in_esp(_: &Shared, _: &Chip) -> Done<Box<dyn Link>> {
    Err(Trouble::Said("there is no stand-in for an ESP32 on this system".to_owned()))
}

/// A way whose other end has to stay as long as it does.
#[cfg(unix)]
struct Held<T> {
    link: Esp,
    _far: T,
}

#[cfg(unix)]
impl<T> Link for Held<T> {
    fn found(&self) -> &Found {
        self.link.found()
    }

    fn read(&mut self, tell: Tell) -> Done<Vec<Piece>> {
        self.link.read(tell)
    }

    fn write(&mut self, load: &Load, tell: Tell) -> Done<()> {
        self.link.write(load, tell)
    }

    fn start(&mut self) -> Done<()> {
        self.link.start()
    }

    fn unlock(&mut self, tell: Tell) -> Done<()> {
        self.link.unlock(tell)
    }
}

enum Eyes {
    Arm(Box<Arm>),
    Risc(Risc),
}

/// Looks into a chip whose program runs on.
pub struct Watcher(Eyes, Option<Shared>);

impl Look for Watcher {
    fn peek(&mut self, at: u32, count: u32) -> Done<Vec<u8>> {
        if let Some(board) = &self.1 {
            lock(board).live();
        }
        match &mut self.0 {
            Eyes::Arm(a) => a.peek(at, count),
            Eyes::Risc(r) => r.peek(at, count),
        }
    }
}

/// A serial port to talk with the program.
#[derive(Clone)]
pub struct Talk {
    pub name: String,
    at: Option<String>,
    board: Option<Shared>,
}

/// Every port that is there, or that of the stand-in.
pub fn talks(stand_in: Option<&Shared>) -> Vec<Talk> {
    match stand_in {
        Some(board) => vec![Talk { name: "Stand-in".to_owned(), at: None, board: Some(board.clone()) }],
        None => {
            let one = |p: Port| Talk { name: format!("{} ({})", p.name(), p.path), at: Some(p.path), board: None };
            serial::ports().into_iter().map(one).collect()
        }
    }
}

impl Talk {
    /// What tells it from others.
    pub fn key(&self) -> &str {
        self.at.as_deref().unwrap_or("stand-in")
    }

    pub fn open(&self, baud: u32) -> Done<Box<dyn Line>> {
        if let Some(board) = &self.board {
            return Ok(Box::new(StandInPort::new(board.clone(), End::Loader)));
        }
        let mut line = serial::Real::open(self.key(), baud)?;
        // Both, as most programs do. Only one of them would hold an ESP32 in its reset or its loader, and without the
        // first a program with a port of its own says nothing.
        line.pull(true, true)?;
        Ok(Box::new(line))
    }
}
