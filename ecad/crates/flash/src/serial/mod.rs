//! The ways over a serial port: a real one, one that the chip makes out of its USB plug, or a stand-in. What each chip
//! has burnt in or brings along to take a program this way speaks a language of its own, one file each.

mod esp;
mod stk;
mod stm;

pub use esp::Esp;
pub use stk::Stk;
pub use stm::Stm;

use crate::trouble::{Done, Trouble};
use serialport::{ClearBuffer, ErrorKind, Parity, SerialPort, SerialPortType};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// What the ways need from a port.
pub trait Line: Send {
    fn send(&mut self, bytes: &[u8]) -> Done<()>;

    /// So many bytes, or fewer if they don't come in time.
    fn get(&mut self, count: usize, most: Duration) -> Done<Vec<u8>>;

    /// The two lines that many boards use for a reset. True is pulled to ground.
    fn pull(&mut self, dtr: bool, rts: bool) -> Done<()>;

    fn set(&mut self, baud: u32, is_even: bool) -> Done<()>;

    /// Throws away what has come and nobody has read.
    fn clear(&mut self) -> Done<()>;

    fn pause(&mut self, time: Duration);
}

/// A port as the computer lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Port {
    /// What it is opened by: `/dev/ttyUSB0`, `COM3`.
    pub path: String,
    /// What its plug says it is.
    pub product: Option<String>,
    /// Maker and kind of the plug.
    pub ids: Option<(u16, u16)>,
    pub number: Option<String>,
}

impl Port {
    /// In words, without its path.
    pub fn name(&self) -> String {
        match (&self.product, self.ids) {
            (_, Some((0x303A, 0x1001))) => "USB plug of the ESP32".to_owned(),
            (Some(p), _) => p.clone(),
            (None, Some((0x1A86, _))) => "USB to serial, CH340".to_owned(),
            (None, Some((0x10C4, _))) => "USB to serial, CP210x".to_owned(),
            (None, Some((0x0403, _))) => "USB to serial, FTDI".to_owned(),
            (None, Some(_)) => "USB to serial".to_owned(),
            (None, None) => "Serial port".to_owned(),
        }
    }
}

/// All ports with a plug behind them. Those that are soldered into the computer come last, if anything can be there.
pub fn ports() -> Vec<Port> {
    let mut all: Vec<Port> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        // A Mac lists each twice. The other one waits for somebody to call.
        .filter(|p| !p.port_name.starts_with("/dev/tty."))
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(u) => Some(Port {
                path: p.port_name,
                product: u.product.filter(|n| !n.is_empty()),
                ids: Some((u.vid, u.pid)),
                number: u.serial_number,
            }),
            // Linux lists many that nothing is behind, and a radio is no board.
            SerialPortType::BluetoothPort => None,
            _ if cfg!(windows) => Some(Port { path: p.port_name, product: None, ids: None, number: None }),
            _ => None,
        })
        .collect();
    all.sort_by_key(|p| (p.ids.is_none(), p.path.clone()));
    all
}

/// A port of the computer.
pub struct Real {
    port: Box<dyn SerialPort>,
    path: String,
}

impl Real {
    pub fn open(path: &str, baud: u32) -> Done<Real> {
        let port = serialport::new(path, baud).timeout(Duration::from_millis(20)).open().map_err(|e| trouble(&e, path))?;
        Ok(Real { port, path: path.to_owned() })
    }

    fn wrong(&self) -> impl Fn(serialport::Error) -> Trouble + use<> {
        let path = self.path.clone();
        move |e| trouble(&e, &path)
    }
}

/// What a port says, in our words.
pub(crate) fn trouble(error: &serialport::Error, path: &str) -> Trouble {
    let what = format!("port {path}");
    let text = error.description.to_lowercase();
    match error.kind() {
        _ if text.contains("busy") || cfg!(windows) && text.contains("denied") => Trouble::Taken(what),
        ErrorKind::NoDevice => Trouble::Gone(what),
        ErrorKind::Io(kind) => crate::probe::from_io(&std::io::Error::new(kind, error.description.clone()), &what),
        _ => Trouble::Said(format!("{what}: {error}")),
    }
}

impl Line for Real {
    fn send(&mut self, bytes: &[u8]) -> Done<()> {
        let done = self.port.write_all(bytes).and_then(|()| self.port.flush());
        done.map_err(|e| crate::probe::from_io(&e, &format!("port {}", self.path)))
    }

    fn get(&mut self, count: usize, most: Duration) -> Done<Vec<u8>> {
        let until = Instant::now() + most;
        let mut all = vec![0; count];
        let mut here = 0;
        while here < count {
            match self.port.read(&mut all[here..]) {
                Ok(0) => return Err(Trouble::Gone(format!("port {}", self.path))),
                Ok(n) => here += n,
                Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => {}
                Err(e) => return Err(crate::probe::from_io(&e, &format!("port {}", self.path))),
            }
            if Instant::now() > until {
                break;
            }
        }
        all.truncate(here);
        Ok(all)
    }

    fn pull(&mut self, dtr: bool, rts: bool) -> Done<()> {
        self.port.write_data_terminal_ready(dtr).map_err(self.wrong())?;
        self.port.write_request_to_send(rts).map_err(self.wrong())
    }

    fn set(&mut self, baud: u32, is_even: bool) -> Done<()> {
        self.port.set_baud_rate(baud).map_err(self.wrong())?;
        self.port.set_parity(if is_even { Parity::Even } else { Parity::None }).map_err(self.wrong())
    }

    fn clear(&mut self) -> Done<()> {
        self.port.clear(ClearBuffer::Input).map_err(self.wrong())
    }

    fn pause(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}
