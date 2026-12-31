//! The other USB port of the ESP32-S3, with which a program can be any device. It shares its two pins with the
//! serial port of `usb.rs`, and the program chooses which of them is on the lines.

use super::super::model::Model;
use super::{HZ, Parts, due, s3, source};
use crate::otg::{Make, Usb};
use std::ops::Range;

/// Where its registers and its queues are.
pub const OTG: Range<u32> = 0x6008_0000..0x600C_0000;
/// Here the ESP32-S3 chooses which port the pins belong to, and lets the clock in.
const CHOICE: u32 = 0x6000_8120;
const CLOCK: u32 = 0x600C_0018;
const RESET: u32 = 0x600C_0020;
const BIT: u32 = 23;

pub fn port() -> Usb {
    Usb::new(Make::Esp, HZ / 1_000_000)
}

/// Whether this register, at its place in the ESP32-C3, chooses who has the pins.
pub fn is_chosen_by(at: u32) -> bool {
    [CHOICE, CLOCK, RESET].iter().any(|a| s3::as_c3(*a) == at)
}

impl Parts {

    /// Whether a computer has opened a serial port that the program made here.
    pub(super) fn has_otg_port(&self) -> bool {
        self.otg.as_ref().is_some_and(Usb::is_open)
    }

    pub(super) fn renew_otg(&mut self) {
        if let Some(otg) = &mut self.otg {
            otg.renew();
        }
    }

    /// Something has changed that the computer may see.
    pub(super) fn see_otg(&mut self, now: u64) {
        if self.otg.is_none() {
            return;
        }
        let own = |at: u32| self.own(s3::as_c3(at));
        let has_clock = own(CLOCK) >> BIT & 1 != 0 && own(RESET) >> BIT & 1 == 0;
        // The ESP32-S2 has no other one.
        let is_chosen = has_clock && (self.model() == Model::S2 || own(CHOICE) >> 19 & 3 == 3);
        let Some(otg) = &mut self.otg else { return };
        otg.has_computer = is_chosen;
        if !has_clock {
            otg.renew();
        }
        otg.stir(true, now);
        self.plan_otg();
    }

    fn plan_otg(&mut self) {
        let Some(otg) = &self.otg else { return };
        let (asks, next) = (otg.asks(), otg.next());
        self.raise(source::OTG, asks);
        self.set_due(due::OTG, next);
    }

    pub(super) fn otg_moves(&mut self, now: u64) {
        if let Some(otg) = &mut self.otg {
            otg.look(now);
        }
        self.plan_otg();
    }

    pub(super) fn read_otg(&mut self, k: u32, now: u64) -> u32 {
        let value = self.otg.as_mut().map_or(0, |otg| otg.read(k, now));
        self.plan_otg();
        value
    }

    pub(super) fn write_otg(&mut self, k: u32, value: u32, now: u64) {
        if let Some(otg) = &mut self.otg {
            otg.write(k, value);
        }
        self.see_otg(now);
    }

    /// What was said here goes the same way as that of the serial port on the same pins.
    pub(super) fn otg_says(&mut self) {
        let said = self.otg.as_mut().map(Usb::said).unwrap_or_default();
        self.usb_line(&said);
    }

    pub(super) fn type_to_otg(&mut self, bytes: &[u8], now: u64) {
        if let Some(otg) = &mut self.otg {
            otg.hear(bytes, now);
        }
        self.plan_otg();
    }
}
