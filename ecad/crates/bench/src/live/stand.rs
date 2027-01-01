//! The board stands still: because a program got to where a debugger wants to look, because a voltage did what somebody
//! waits for, or because somebody says so. Its time stands then, too. Nothing of that changes what happens: after going
//! on all is, to the last bit, as if it had never stood.

use super::Live;
use super::brain::Brain;
use super::ports::{Scale, Sense};
use super::world::World;
use ecad_board::NetId;
use ecad_mcu::{Core, Halt};

/// Why the board stands still.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stopped {
    /// A program: that of a part, in which of its processors, and why.
    Program { part: u32, core: usize, halt: Halt },
    /// A voltage did what somebody waits for, by the number that [`Live::look_for`] gave.
    Eye(u32),
    /// [`Live::pause`].
    Hand,
}

/// What a voltage has to do so that the board stands still.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum When {
    /// It goes through half of the supply there.
    Falls,
    Rises,
    /// It gets below or above so many volts.
    Below(f64),
    Above(f64),
}

/// A level, from ground.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Against {
    Volts(f64),
    /// Half of the voltage at this node.
    Half(usize),
}

/// Somebody waits for a voltage to get over a level, or below it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Eye {
    pub id: u32,
    pub node: usize,
    pub rises: bool,
    pub against: Against,
}

impl Eye {
    /// How far the voltage is behind the level. Below zero it isn't there yet.
    pub fn behind(&self, volts: &dyn Fn(usize) -> f64) -> f64 {
        let level = match self.against {
            Against::Volts(volts) => volts,
            Against::Half(supply) => volts(supply) / 2.0,
        };
        let over = volts(self.node) - level;
        if self.rises { over } else { -over }
    }
}

/// An instruction that ran on a processor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ran {
    pub part: u32,
    pub core: usize,
    pub at: u32,
}

impl Live {
    /// Why the board stands still. Empty while it runs.
    pub fn stands(&self) -> &[Stopped] {
        &self.host.world.stands
    }

    /// Lets the board stand still, until [`Live::go_on`]. [`Live::run`] does nothing as long.
    pub fn pause(&mut self) {
        if self.stands().is_empty() {
            self.host.world.stands.push(Stopped::Hand);
        }
    }

    /// Goes on with the next [`Live::run`].
    pub fn go_on(&mut self) {
        self.host.world.stands.clear();
    }

    /// From now on a processor can be stopped, and says what it ran. That makes it a little slower.
    pub fn debug(&mut self, part: u32, is_on: bool) {
        if let Some(core) = self.core(part) {
            let probe = core.probe_mut();
            probe.is_on = is_on;
            if !is_on {
                probe.stop_at(Vec::new());
                probe.run();
                core.watch_memory(Vec::new());
            }
        }
    }

    /// A processor as it is now, to look at it, or to say where it should stop. None without a program.
    pub fn core(&mut self, part: u32) -> Option<&mut Core> {
        let now = self.time();
        self.brain(part)?.here(now)
    }

    /// A processor as it is now, to change something in it that the board may see.
    pub fn core_to_change(&mut self, part: u32) -> Option<&mut Core> {
        self.touch();
        self.core(part)
    }

    /// Lets a program begin anew at once, as the button for that does.
    pub fn restart(&mut self, part: u32) -> Result<(), String> {
        self.touch();
        let now = self.time();
        let Some(i) = self.host.world.brains.iter().position(|b| b.part == part) else {
            return Err("There is no processor that could run a program here.".to_owned());
        };
        let changes = self.host.world.brains[i].restart(now)?;
        for (output, drive) in changes {
            self.host.world.drive(output, drive);
        }
        self.host.world.pass_on(i);
        Ok(())
    }

    /// Where a debugger may write a program to: the begin of its flash, and how many bytes. None if the file of the
    /// program is needed for that.
    pub fn flash(&self, part: u32) -> Option<(u32, u32)> {
        self.host.world.brains.iter().find(|b| b.part == part)?.chip.flash()
    }

    fn brain(&mut self, part: u32) -> Option<&mut Brain> {
        self.host.world.brains.iter_mut().find(|b| b.part == part)
    }

    /// The board stands still as soon as the voltage of a net does this. Gives the number of it. If a program runs, it
    /// can be asked from then on what it [ran](Live::ran) last.
    pub fn look_for(&mut self, net: NetId, when: When) -> Result<u32, String> {
        let node = self.nets.get(net.0 as usize).copied().flatten();
        let node = node.filter(|n| *n > 0).ok_or("Nothing is simulated at this net.")?;
        let world = &self.host.world;
        let half = || {
            let supply = supply_of(world, node).ok_or("No chip looks at this net, so nobody knows what is high there. Give a voltage.")?;
            Ok::<_, String>(Against::Half(supply))
        };
        let (rises, against) = match when {
            When::Falls => (false, half()?),
            When::Rises => (true, half()?),
            When::Below(volts) => (false, Against::Volts(volts)),
            When::Above(volts) => (true, Against::Volts(volts)),
        };
        let id = world.eyes.iter().map(|e| e.id + 1).max().unwrap_or(0).max(self.eyes);
        self.eyes = id + 1;
        self.host.look_for(Eye { id, node, rises, against });
        let parts: Vec<u32> = self.host.world.brains.iter().map(|b| b.part).collect();
        for part in parts {
            if let Some(core) = self.core(part) {
                core.probe_mut().is_on = true;
            }
        }
        Ok(id)
    }

    pub fn look_away(&mut self, id: u32) {
        self.host.world.look_away(id);
    }

    /// What the programs on the board ran last, if they can be stopped. Of a program that switched this net itself
    /// that is the instruction that did it, and it comes first.
    pub fn ran(&mut self, net: Option<NetId>) -> Vec<Ran> {
        let node = net.and_then(|n| self.nets.get(n.0 as usize).copied().flatten());
        let now = self.time();
        let (mut first, mut rest) = (Vec::new(), Vec::new());
        for b in &mut self.host.world.brains {
            let part = b.part;
            let moved = node.and_then(|n| b.moved_by(n));
            let Some(core) = b.here(now).filter(|c| c.probe().is_on) else { continue };
            if let Some(at) = moved {
                first.push(Ran { part, core: core.probe().last(), at });
                continue;
            }
            rest.extend((0..core.count()).map(|k| Ran { part, core: k, at: core.probe().ran(k) }));
        }
        first.append(&mut rest);
        first
    }
}

/// The supply of somebody who looks at a node, or drives it.
fn supply_of(world: &World, node: usize) -> Option<usize> {
    let scale = |s: &Sense| match s.scale {
        Scale::Of(supply) if s.node == node => Some(supply),
        _ => None,
    };
    let brains = world.brains.iter().flat_map(|b| b.joints.iter().map(|j| &j.sense).chain(b.reset.iter()));
    let devices = world.devices.iter().flat_map(|d| d.pins.iter().flatten());
    brains.chain(world.senses()).chain(devices).find_map(scale)
}
