//! The ways over a USB plug of the chip itself: what is burnt into an RP2040 and into an STM32F4 takes programs that way.

mod dfu;
mod drive;
mod pico;
mod risc;

pub use dfu::Dfu;
pub use drive::{Drive, drives};
pub use risc::Risc;
pub use pico::{Pico, touch};

use crate::trouble::{Done, Trouble};
use nusb::transfer::{Buffer, Bulk, ControlIn, ControlOut, ControlType, In, Out, Recipient, TransferError};
use nusb::{Endpoint, Interface, MaybeFuture};
use std::time::Duration;

/// Who a question without an endpoint is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Class,
    Vendor,
}

/// What the ways need from one interface of a device.
pub trait Plug: Send {
    /// A question to the interface.
    fn ask(&mut self, kind: Kind, what: u8, value: u16, count: u16) -> Done<Vec<u8>>;

    fn tell(&mut self, kind: Kind, what: u8, value: u16, bytes: &[u8]) -> Done<()>;

    fn send(&mut self, bytes: &[u8], most: Duration) -> Done<()>;

    /// At most so many bytes, or none if only the end of something was told.
    fn get(&mut self, count: usize, most: Duration) -> Done<Vec<u8>>;

    /// Takes away that one of the two directions is blocked after something was refused.
    fn clear(&mut self) -> Done<()>;

    /// What the interface is called.
    fn name(&self) -> String;
}

/// A device that can take a program this way.
#[derive(Clone, Debug)]
pub struct Device {
    pub ids: (u16, u16),
    pub name: String,
    pub number: Option<String>,
    info: nusb::DeviceInfo,
}

pub const PICO: (u16, u16) = (0x2E8A, 0x0003);
pub const DFU: (u16, u16) = (0x0483, 0xDF11);
pub const ESPRESSIF: (u16, u16) = (0x303A, 0x1001);

/// All of them that are plugged in now.
pub fn devices() -> Vec<Device> {
    let Ok(all) = nusb::list_devices().wait() else { return Vec::new() };
    all.filter_map(|info| {
        let ids = (info.vendor_id(), info.product_id());
        let name = match ids {
            PICO => "RP2040 in its loader",
            DFU => "STM32 in its loader",
            ESPRESSIF => "ESP32 with its own plug",
            _ => return None,
        };
        Some(Device { ids, name: name.to_owned(), number: info.serial_number().map(str::to_owned), info })
    })
    .collect()
}

/// An interface of a real device.
pub struct Real {
    interface: Interface,
    input: Option<Endpoint<Bulk, In>>,
    output: Option<Endpoint<Bulk, Out>>,
    what: String,
    name: String,
}

impl Real {
    /// The one of this class, in the first of its forms.
    pub fn open(device: &Device, class: u8) -> Done<Real> {
        let what = "USB cable".to_owned();
        let wrong = |e: nusb::Error| {
            use nusb::ErrorKind::*;
            match e.kind() {
                Disconnected => Trouble::Gone(what.clone()),
                Busy => Trouble::Taken(device.name.clone()),
                PermissionDenied | Unsupported => Trouble::Forbidden(device.name.clone()),
                _ => Trouble::Said(format!("{}: {e}", device.name)),
            }
        };
        let open = device.info.open().wait().map_err(wrong)?;
        let (mut number, mut ends, mut text) = (None, (None, None), None);
        if let Ok(all) = open.active_configuration() {
            for form in all.interface_alt_settings().filter(|i| i.class() == class && i.alternate_setting() == 0) {
                use nusb::descriptors::TransferType;
                let bulk = form.endpoints().filter(|e| e.transfer_type() == TransferType::Bulk).map(|e| e.address());
                let (ins, outs): (Vec<u8>, Vec<u8>) = bulk.partition(|a| a & 0x80 != 0);
                number = Some(form.interface_number());
                ends = (ins.first().copied(), outs.first().copied());
                text = form.string_index();
            }
        }
        let Some(number) = number else { return Err(Trouble::Said(format!("the {} doesn't offer this way", device.name))) };
        let second = Duration::from_secs(1);
        let name = text.and_then(|k| open.get_string_descriptor(k, 0x0409, second).wait().ok()).unwrap_or_default();
        let interface = open.detach_and_claim_interface(number).wait().map_err(wrong)?;
        let input = ends.0.map(|a| interface.endpoint(a)).transpose().map_err(wrong)?;
        let output = ends.1.map(|a| interface.endpoint(a)).transpose().map_err(wrong)?;
        Ok(Real { interface, input, output, what, name })
    }

    fn wrong(&self, e: TransferError) -> Trouble {
        match e {
            TransferError::Cancelled => Trouble::Slow("The chip"),
            TransferError::Disconnected | TransferError::Fault => Trouble::Gone(self.what.clone()),
            TransferError::Stall => Trouble::Said("the chip refuses it".to_owned()),
            e => Trouble::Said(e.to_string()),
        }
    }
}

const SOON: Duration = Duration::from_secs(2);

fn kind(kind: Kind) -> ControlType {
    match kind {
        Kind::Class => ControlType::Class,
        Kind::Vendor => ControlType::Vendor,
    }
}

impl Plug for Real {
    fn ask(&mut self, of: Kind, request: u8, value: u16, length: u16) -> Done<Vec<u8>> {
        let index = self.interface.interface_number().into();
        let what = ControlIn { control_type: kind(of), recipient: Recipient::Interface, request, value, index, length };
        self.interface.control_in(what, SOON).wait().map_err(|e| self.wrong(e))
    }

    fn tell(&mut self, of: Kind, request: u8, value: u16, data: &[u8]) -> Done<()> {
        let index = self.interface.interface_number().into();
        let what = ControlOut { control_type: kind(of), recipient: Recipient::Interface, request, value, index, data };
        self.interface.control_out(what, SOON).wait().map_err(|e| self.wrong(e))
    }

    fn send(&mut self, bytes: &[u8], most: Duration) -> Done<()> {
        let Some(end) = &mut self.output else { return Err(Trouble::Said("there is no way in".to_owned())) };
        let done = end.transfer_blocking(Buffer::from(bytes.to_vec()), most).status;
        done.map_err(|e| self.wrong(e))
    }

    fn get(&mut self, count: usize, most: Duration) -> Done<Vec<u8>> {
        let Some(end) = &mut self.input else { return Err(Trouble::Said("there is no way out".to_owned())) };
        // Only whole packets may be asked for.
        let size = count.max(1).next_multiple_of(end.max_packet_size());
        let mut buffer = Buffer::new(size);
        buffer.set_requested_len(size);
        let done = end.transfer_blocking(buffer, most);
        done.status.map_err(|e| self.wrong(e))?;
        Ok(done.buffer.into_vec())
    }

    fn clear(&mut self) -> Done<()> {
        if let Some(e) = &mut self.input {
            let _ = e.clear_halt().wait();
        }
        if let Some(e) = &mut self.output {
            let _ = e.clear_halt().wait();
        }
        Ok(())
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}
