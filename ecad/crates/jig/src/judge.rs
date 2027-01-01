//! What the test frame knows and how it judges. The program on the Pico and the one that writes its table share this
//! file, so it uses nothing but the core of Rust, and whole numbers: a Pico has no others in hardware.

/// Where the table lies in the flash, counted from its beginning.
pub const PLACE: u32 = 0x4_0000;
pub const MAGIC: [u8; 4] = *b"FKF1";
/// How long its head and each of its rows are.
pub const HEAD: usize = 64;
pub const ROW: usize = 64;
pub const NAME: usize = 36;
/// So many channels have the multiplexers of one frame.
pub const MOST: usize = 256;
/// The first two channels are for the frame itself: a reference of 2.5 V, and ground.
pub const REFERENCE: u16 = 0;
pub const GROUND: u16 = 1;
pub const REFERENCE_UV: i64 = 2_500_000;

/// It counts for good or bad. Otherwise it is only told.
pub const JUDGED: u8 = 1;
/// It is looked at before the power comes, for a short.
pub const BEFORE: u8 = 2;
/// The board gets its power here.
pub const FEED: u8 = 4;

/// One net: at a channel, all in microvolts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub channel: u16,
    pub flags: u8,
    /// What the converter may see on a good board.
    pub low: i32,
    pub high: i32,
    /// From what the converter sees to what the net has: times this by 1000, and plus that.
    pub scale: i32,
    pub shift: i32,
    /// The least that it sees before the power comes, if nothing is shorted.
    pub open: i32,
    pub name: [u8; NAME],
}

fn word(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Row {
    pub fn read(b: &[u8]) -> Row {
        let mut name = [0; NAME];
        name.copy_from_slice(&b[24..24 + NAME]);
        Row {
            channel: u16::from_le_bytes([b[0], b[1]]), flags: b[2],
            low: word(b, 4), high: word(b, 8), scale: word(b, 12), shift: word(b, 16), open: word(b, 20), name,
        }
    }

    pub fn write(&self) -> [u8; ROW] {
        let mut out = [0; ROW];
        out[0..2].copy_from_slice(&self.channel.to_le_bytes());
        out[2] = self.flags;
        for (k, v) in [self.low, self.high, self.scale, self.shift, self.open].into_iter().enumerate() {
            out[4 + 4 * k..8 + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
        out[24..24 + NAME].copy_from_slice(&self.name);
        out
    }

    pub fn title(&self) -> &str {
        let end = self.name.iter().position(|b| *b == 0).unwrap_or(NAME);
        core::str::from_utf8(&self.name[..end]).unwrap_or("?")
    }

    /// What the net has, in millivolts.
    pub fn millivolts(&self, seen: i32) -> i32 {
        ((i64::from(seen) * i64::from(self.scale) / 1000 + i64::from(self.shift)) / 1000) as i32
    }

    pub fn is_right(&self, seen: i32) -> bool {
        (self.low..=self.high).contains(&seen)
    }
}

/// The table: how many rows, how long the board needs until it is at rest, and its name.
pub struct Table<'a> {
    bytes: &'a [u8],
    pub rows: usize,
    pub settles: u32,
    pub muxes: usize,
}

impl<'a> Table<'a> {
    pub fn read(bytes: &'a [u8]) -> Option<Table<'a>> {
        let rows = usize::from(u16::from_le_bytes([*bytes.get(4)?, *bytes.get(5)?]));
        let good = bytes[..4] == MAGIC && rows <= MOST && bytes.len() >= HEAD + rows * ROW;
        good.then(|| Table { bytes, rows, settles: word(bytes, 8) as u32, muxes: usize::from(bytes[6]).min(16) })
    }

    pub fn name(&self) -> &str {
        let name = &self.bytes[16..HEAD];
        let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
        core::str::from_utf8(&name[..end]).unwrap_or("?")
    }

    pub fn row(&self, i: usize) -> Row {
        Row::read(&self.bytes[HEAD + i * ROW..][..ROW])
    }
}

/// What stands behind a raw value of the converter, in microvolts: measured against the reference and the ground that hang on
/// their own channels, as the 3.3 V of a Pico are not exact. Sixteenths of a step.
pub fn microvolts(raw: i32, ground: i32, reference: i32) -> i32 {
    let wide = i64::from((reference - ground).max(1));
    (i64::from(raw - ground) * REFERENCE_UV / wide) as i32
}

/// Whether the reference is there at all: 2.5 of about 3.3 V, and ground near zero. Sixteenths of a step.
pub fn is_wired(ground: i32, reference: i32) -> bool {
    (16 * 2700..16 * 3500).contains(&reference) && ground < 16 * 60
}

/// The middle one, which a spike doesn't move.
pub fn median(all: &mut [u16]) -> u16 {
    all.sort_unstable();
    all[all.len() / 2]
}
