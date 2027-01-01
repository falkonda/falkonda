//! The way through a probe: SWD or JTAG, by the library `probe-rs`, which knows the probes that one can buy. What we do
//! with the chip behind it is our own, because what the library brings for writing comes from the makers of the chips.

mod arm;
mod burn;

pub use arm::Arm;

use crate::trouble::Trouble;
use probe_rs::architecture::arm::{ArmError, DapError};
use probe_rs::probe::DebugProbeError;
use std::error::Error;

pub(crate) const PROBE: &str = "probe";
const LOOK: &str = "Check that the board has its own power, and that SWDIO, SWCLK and GND go from the probe to the board.";

/// What went wrong, from the error below all others.
pub(crate) fn trouble(error: &(dyn Error + 'static)) -> Trouble {
    let mut next = Some(error);
    let mut is_silent = false;
    while let Some(e) = next {
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            return from_io(io, PROBE);
        }
        if let Some(DebugProbeError::Usb(io)) = e.downcast_ref() {
            return from_io(io, PROBE);
        }
        if let Some(DebugProbeError::TargetNotFound) = e.downcast_ref() {
            is_silent = true;
        }
        is_silent |= matches!(e.downcast_ref(), Some(ArmError::NoTargetResponse { .. } | ArmError::Dap(DapError::NoAcknowledge)));
        is_silent |= matches!(e.downcast_ref(), Some(DapError::NoAcknowledge));
        next = e.source();
    }
    if is_silent {
        return Trouble::Silent(LOOK);
    }
    // The lowest one says most.
    let mut last = error;
    while let Some(e) = last.source() {
        last = e;
    }
    Trouble::Said(last.to_string())
}

pub(crate) fn from_io(io: &std::io::Error, what: &str) -> Trouble {
    use std::io::ErrorKind::*;
    match io.kind() {
        PermissionDenied => Trouble::Forbidden(what.to_owned()),
        ResourceBusy => Trouble::Taken(what.to_owned()),
        NotFound | NotConnected | BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof => Trouble::Gone(what.to_owned()),
        // No such device, and an error on the wires of a device that was pulled out.
        _ if matches!(io.raw_os_error(), Some(5 | 6 | 19 | 71 | 108)) => Trouble::Gone(what.to_owned()),
        TimedOut => Trouble::Slow("The answer"),
        _ => Trouble::Said(format!("{what}: {io}")),
    }
}
