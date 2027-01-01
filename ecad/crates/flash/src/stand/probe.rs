//! A probe that isn't there, for `probe-rs`: it has two wires, or four, and a board at their end.

use super::{board::Board, tap::Tap, wire::Wire};
use bitvec::vec::BitVec;
use probe_rs::architecture::arm::{ArmCommunicationInterface, ArmDebugInterface, ArmError, DapProbe};
use probe_rs::architecture::arm::sequences::ArmDebugSequence;
use probe_rs::architecture::riscv::communication_interface::{RiscvError, RiscvInterfaceBuilder};
use probe_rs::architecture::riscv::dtm::jtag_dtm::JtagDtmBuilder;
use probe_rs::probe::{
    AutoImplementJtagAccess, DebugProbe, DebugProbeError, IoSequenceItem, JtagAccess, JtagDriverState, RawJtagIo, RawSwdIo, SwdSettings,
    WireProtocol,
};
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A board that the probe and who looks at it share.
pub type Shared = Arc<Mutex<Board>>;

pub fn lock(board: &Shared) -> MutexGuard<'_, Board> {
    board.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct StandInProbe {
    board: Shared,
    wire: Wire,
    tap: Tap,
    protocol: WireProtocol,
    speed: u32,
    settings: SwdSettings,
    state: JtagDriverState,
    caught: BitVec,
}

impl fmt::Debug for StandInProbe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StandInProbe")
    }
}

fn lost() -> DebugProbeError {
    DebugProbeError::Usb(io::Error::new(io::ErrorKind::NotConnected, "the cable is gone"))
}

impl StandInProbe {
    pub fn new(board: Shared) -> StandInProbe {
        let (wire, tap) = {
            let board = lock(&board);
            (Wire::new(&board), Tap::new(&board))
        };
        StandInProbe {
            board,
            wire,
            tap,
            protocol: WireProtocol::Swd,
            speed: 1000,
            settings: SwdSettings::default(),
            state: JtagDriverState::default(),
            caught: BitVec::new(),
        }
    }
}

impl RawSwdIo for StandInProbe {
    fn swd_io<S: IntoIterator<Item = IoSequenceItem>>(&mut self, items: S) -> Result<Vec<bool>, DebugProbeError> {
        let mut board = lock(&self.board);
        if !board.send() {
            return Err(lost());
        }
        board.wait_for_computer();
        let clock = |item| match item {
            IoSequenceItem::Output(bit) => self.wire.clock(Some(bit), &mut board),
            IoSequenceItem::Input => self.wire.clock(None, &mut board),
        };
        Ok(items.into_iter().map(clock).collect())
    }

    /// The pins as CMSIS-DAP counts them: the seventh is the reset of the chip, low while it is pressed.
    fn swj_pins(&mut self, out: u32, which: u32, _: u32) -> Result<u32, DebugProbeError> {
        if which >> 7 & 1 != 0 && out >> 7 & 1 != 0 {
            lock(&self.board).reset();
        }
        Ok(out | 0x7F)
    }

    fn swd_settings(&self) -> &SwdSettings {
        &self.settings
    }
}

impl RawJtagIo for StandInProbe {
    fn state_mut(&mut self) -> &mut JtagDriverState {
        &mut self.state
    }

    fn state(&self) -> &JtagDriverState {
        &self.state
    }

    fn shift_bit(&mut self, tms: bool, tdi: bool, capture: bool) -> Result<(), DebugProbeError> {
        self.state.state.update(tms);
        let out = self.tap.clock(tms, tdi, &mut lock(&self.board));
        if capture {
            self.caught.push(out);
        }
        Ok(())
    }

    fn read_captured_bits(&mut self) -> Result<BitVec, DebugProbeError> {
        let mut board = lock(&self.board);
        if !board.send() {
            return Err(lost());
        }
        board.wait_for_computer();
        Ok(std::mem::take(&mut self.caught))
    }
}

impl AutoImplementJtagAccess for StandInProbe {}
impl DapProbe for StandInProbe {}

impl DebugProbe for StandInProbe {
    fn get_name(&self) -> &str {
        "Stand-in"
    }

    fn speed_khz(&self) -> u32 {
        self.speed
    }

    fn set_speed(&mut self, speed: u32) -> Result<u32, DebugProbeError> {
        self.speed = speed;
        Ok(speed)
    }

    fn attach(&mut self) -> Result<(), DebugProbeError> {
        Ok(())
    }

    fn detach(&mut self) -> Result<(), probe_rs::Error> {
        Ok(())
    }

    fn target_reset(&mut self) -> Result<(), DebugProbeError> {
        lock(&self.board).reset();
        Ok(())
    }

    fn target_reset_assert(&mut self) -> Result<(), DebugProbeError> {
        Ok(())
    }

    fn target_reset_deassert(&mut self) -> Result<(), DebugProbeError> {
        self.target_reset()
    }

    fn select_protocol(&mut self, protocol: WireProtocol) -> Result<(), DebugProbeError> {
        self.protocol = protocol;
        Ok(())
    }

    fn active_protocol(&self) -> Option<WireProtocol> {
        Some(self.protocol)
    }

    fn into_probe(self: Box<Self>) -> Box<dyn DebugProbe> {
        self
    }

    fn try_as_dap_probe(&mut self) -> Option<&mut dyn DapProbe> {
        Some(self)
    }

    fn try_as_jtag_probe(&mut self) -> Option<&mut dyn JtagAccess> {
        Some(self)
    }

    fn has_arm_interface(&self) -> bool {
        true
    }

    fn try_get_arm_debug_interface<'probe>(
        self: Box<Self>,
        sequence: Arc<dyn ArmDebugSequence>,
    ) -> Result<Box<dyn ArmDebugInterface + 'probe>, (Box<dyn DebugProbe>, ArmError)> {
        Ok(ArmCommunicationInterface::create(self, sequence, true))
    }

    fn has_riscv_interface(&self) -> bool {
        true
    }

    fn try_get_riscv_interface_builder<'probe>(&'probe mut self) -> Result<Box<dyn RiscvInterfaceBuilder<'probe> + 'probe>, RiscvError> {
        Ok(Box::new(JtagDtmBuilder::new(self)))
    }
}
