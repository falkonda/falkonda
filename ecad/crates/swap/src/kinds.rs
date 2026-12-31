//! Which chips have parts inside that do the same, by their names and those of their pins. Only what was looked up
//! is here: two channels that look alike may not be alike.

const MAKERS: &[&str] = &["", "SN", "CD", "MC", "MM", "DM", "M", "HD", "TC", "IDT", "PI", "QS", "NLV", "NL", "U"];
const FAMILIES: &[&str] = &[
    "", "L", "H", "S", "LS", "AS", "ALS", "F", "C", "HC", "HCT", "HCS", "HCU", "AC", "ACT", "ACQ", "AHC", "AHCT", "AHCU",
    "AHCV", "VHC", "VHCT", "V", "LV", "LVX", "LVC", "LVCH", "LVCR", "LVT", "LVTH", "LCX", "ALVC", "ALVCH", "ALVT", "AVC",
    "AVCH", "AUC", "AUP", "AXC", "AXCH", "LXC", "LXCH", "ABT", "ABTH", "BCT", "FCT", "CB", "CBT", "CBTLV", "CBTD", "GTL",
];

/// The number of a chip of the 74 or 4000 family, without the letters of its maker, its speed and its case:
/// `245` of `SN74LVC245APW`. The first number says how many lines it has, if the name tells.
pub fn logic(name: &str) -> Option<(Option<u32>, u32)> {
    let name = name.to_uppercase();
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let number = |s: &str| s.parse::<u32>().ok();
    for start in ["74", "54"] {
        let Some((maker, rest)) = name.split_once(start) else { continue };
        let mut rest = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let family = &name[maker.len() + 2..name.len() - rest.len()];
        // A MAX7400 is no gate.
        if !MAKERS.contains(&maker) || !FAMILIES.contains(&family) {
            continue;
        }
        let mut count = None;
        // `2G125`, `8T245` and `16T245` have the number of lines in front.
        let n = digits(rest);
        if let Some(more) = rest[n..].strip_prefix(['G', 'T'])
            && n > 0
            && digits(more) > 0
        {
            count = number(&rest[..n]);
            rest = more;
        }
        let n = digits(rest);
        if n >= 2 {
            return Some((count, number(&rest[..n])?));
        }
    }
    let rest = ["CD", "HEF", "HCF", "MC1", "TC", ""].iter().filter_map(|p| name.strip_prefix(p));
    let mut fits = rest.filter(|r| digits(r) == 4 && r.starts_with('4') && !r[4..].starts_with(['-', '_']));
    Some((None, number(&fits.next()?[..4])?))
}

/// Gates whose inputs all do the same.
const GATES: &[u32] = &[
    0, 2, 3, 8, 9, 10, 11, 20, 21, 27, 30, 32, 37, 38, 86, 132, 133, 136, 260, 266, 386, 4001, 4002, 4011, 4012, 4023,
    4025, 4030, 4068, 4070, 4071, 4072, 4073, 4075, 4077, 4078, 4081, 4082, 4093, 7266,
];
/// The same with one to three gates in a small case, where some numbers mean something else.
const SMALL_GATES: &[u32] = &[0, 2, 8, 9, 10, 11, 20, 27, 32, 38, 86, 132, 332, 386];

/// Chips with several gates, buffers or flip-flops that are drawn in one piece.
const ROWS: &[u32] = &[
    4, 5, 6, 7, 14, 17, 34, 125, 126, 173, 174, 175, 273, 374, 373, 377, 533, 534, 540, 541, 563, 564, 573, 574, 640,
    645, 2541, 3125, 3126, 3245, 4049, 4050, 4069,
];
/// These have two halves, each with a line of its own that switches it.
const HALVES: &[u32] = &[240, 241, 244, 3244, 3384];

/// How the channels of a chip can change places.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channels {
    No,
    All,
    /// Only within a block, which the names of the pins tell, as in `2A3`.
    Block,
    /// The same, but if the names don't tell, the first half and the second.
    Half,
}

pub fn channels(name: &str) -> Channels {
    let upper = name.to_uppercase();
    // Shifters between two voltages, transistors for lamps and relays, and what guards lines.
    const ALIKE: &[&str] = &[
        "TXS010", "TXB010", "NTS010", "NTB010", "LSF010", "ULN200", "ULN280", "ULN2003", "TBD62003", "TBD62083",
        "TBD62783", "UDN298",
    ];
    if ALIKE.iter().any(|a| upper.contains(a)) {
        return Channels::All;
    }
    match logic(name) {
        Some((_, 245)) if upper.contains("16245") => Channels::Block,
        Some((Some(16), 245)) => Channels::Block,
        Some((Some(4 | 8), 245)) => Channels::Half,
        Some((None, 245)) => Channels::All,
        Some((None, n)) if ROWS.contains(&n) || GATES.contains(&n) => Channels::All,
        Some((Some(1..=3), n)) if ROWS.contains(&n) || SMALL_GATES.contains(&n) => Channels::All,
        Some((None, n)) if HALVES.contains(&n) => Channels::Block,
        Some((None, 16240 | 16241 | 16244 | 16245 | 16373 | 16374 | 16540 | 16541)) => Channels::Block,
        _ => Channels::No,
    }
}

/// Whether all inputs of a gate do the same.
pub fn has_equal_inputs(name: &str) -> bool {
    match logic(name) {
        Some((None, n)) => GATES.contains(&n),
        Some((Some(1..=3), n)) => SMALL_GATES.contains(&n),
        _ => false,
    }
}

/// The name of a pin in pieces: the block in front or behind, what it does, and the number of its line. `2A3` is
/// (2, `A`, 3), `I0b` is (2, `I`, 0), and `1Y` is line 1.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Named {
    pub block: Option<u32>,
    pub stem: String,
    pub line: Option<u32>,
}

pub fn named(pin: &str) -> Named {
    let plain: String = pin.replace("~{", "~").replace('}', "").to_uppercase();
    let rest = plain.trim_start_matches(|c: char| c.is_ascii_digit());
    let mut block = plain[..plain.len() - rest.len()].parse().ok();
    let mut rest = rest.to_owned();
    // A letter behind the number is a block too.
    let last = rest.chars().last();
    if let Some(b @ ('A' | 'B')) = last
        && block.is_none()
        && rest.len() > 2
        && rest.chars().rev().nth(1).is_some_and(|c| c.is_ascii_digit())
    {
        block = Some(b as u32 - 'A' as u32 + 1);
        rest.pop();
    }
    let stem = rest.trim_end_matches(|c: char| c.is_ascii_digit());
    let mut line = rest[stem.len()..].parse().ok();
    if line.is_none() && block.is_some() {
        (line, block) = (block, None);
    }
    Named { block, stem: stem.to_owned(), line }
}

/// A pin of an FPGA that any slow signal can be on: its bank, and its pair with the side in it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Free {
    pub bank: String,
    pub pair: Option<(String, bool)>,
}

/// The makers whose names of pins are known, and with them the file that the program needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fpga {
    Xilinx,
    Ice40,
    Ecp5,
}

impl Fpga {
    pub fn of(name: &str) -> Option<Fpga> {
        let name = name.to_uppercase();
        let is = |starts: &[&str]| starts.iter().any(|s| name.starts_with(s));
        Some(match () {
            () if is(&["XC7", "XCZU", "XCKU", "XCVU", "XCAU", "XC6S"]) => Fpga::Xilinx,
            () if is(&["ICE40"]) => Fpga::Ice40,
            () if is(&["LFE5U"]) => Fpga::Ecp5,
            () => return None,
        })
    }

    /// Whether a pin has no job but to carry signals. Pins for clocks, for references and those that load the
    /// program could be used too, but whoever is on one may need just that.
    pub fn free(self, pin: &str) -> Option<Free> {
        let pin = pin.to_uppercase();
        match self {
            Fpga::Xilinx => {
                let mut words = pin.strip_prefix("IO_L")?.split('_');
                let first = words.next()?;
                let side = first.chars().last().filter(|c| "PN".contains(*c))?;
                let number = &first[..first.len() - 1];
                let mut rest: Vec<&str> = words.collect();
                let bank = rest.pop().filter(|b| b.parse::<u32>().is_ok())?;
                // `T1U` and `N6` say where it is, `AD4P` that it could measure too.
                let is_plain = |w: &&str| {
                    let is = |start: &str, ends: &[char]| {
                        w.strip_prefix(start).is_some_and(|n| n.trim_end_matches(ends).parse::<u32>().is_ok())
                    };
                    is("T", &['U', 'L']) || is("N", &[]) || is("AD", &['P', 'N'])
                };
                let fits = number.parse::<u32>().is_ok() && rest.iter().all(is_plain);
                fits.then(|| Free { bank: bank.to_owned(), pair: Some((number.to_owned(), side == 'P')) })
            }
            Fpga::Ice40 => {
                let (bank, rest) = pin.strip_prefix("IO")?.split_once('_')?;
                let number = rest.trim_end_matches(['A', 'B']);
                (["T", "B", "L", "R"].contains(&bank) && number.parse::<u32>().is_ok())
                    .then(|| Free { bank: bank.to_owned(), pair: None })
            }
            Fpga::Ecp5 => {
                let rest = pin.strip_prefix('P')?;
                let side = rest.chars().next().filter(|c| "TBLR".contains(*c))?;
                let row = rest[1..].strip_suffix(['A', 'B', 'C', 'D'])?;
                row.parse::<u32>().is_ok().then(|| Free { bank: side.to_string(), pair: None })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_chips() {
        let of = |n: &str| logic(n);
        assert_eq!(of("SN74LVC245APW"), Some((None, 245)));
        assert_eq!(of("74LS00"), Some((None, 0)));
        assert_eq!(of("SN74AXC8T245_UQFN"), Some((Some(8), 245)));
        assert_eq!(of("SN74LVCH16T245DGG"), Some((Some(16), 245)));
        assert_eq!(of("74LVC2G17GV"), Some((Some(2), 17)));
        assert_eq!(of("74AHC1G14"), Some((Some(1), 14)));
        assert_eq!(of("CD4081BE"), Some((None, 4081)));
        assert_eq!(of("4093"), Some((None, 4093)));
        assert_eq!(of("HEF4011BT"), Some((None, 4011)));
        for none in ["LM358", "STM32F103", "MAX7400", "R_Pack04", "1N4148", "4N35", "TL074"] {
            assert_eq!(of(none), None, "{none}");
        }
        assert!(has_equal_inputs("74HC00") && has_equal_inputs("74LVC1G08") && !has_equal_inputs("74LVC1G18"));
        assert!(!has_equal_inputs("74HC125") && !has_equal_inputs("LM358"));
    }

    #[test]
    fn channels_of_chips() {
        assert_eq!(channels("74LS245"), Channels::All);
        assert_eq!(channels("74HC244"), Channels::Block);
        assert_eq!(channels("SN74AXC8T245"), Channels::Half);
        assert_eq!(channels("SN74LVCH16T245DGG"), Channels::Block);
        assert_eq!(channels("TXS0108E"), Channels::All);
        assert_eq!(channels("ULN2003A"), Channels::All);
        // A shift register gives its lines out in order, and a counter too.
        for none in ["74HC595", "74HC165", "74HC163", "74HC138", "MCP23017", "SN74VMEH22501"] {
            assert_eq!(channels(none), Channels::No, "{none}");
        }
    }

    #[test]
    fn names_of_pins() {
        let of = |n: &str| {
            let n = named(n);
            (n.block, n.stem, n.line)
        };
        let s = |s: &str| s.to_owned();
        assert_eq!(of("A7"), (None, s("A"), Some(7)));
        assert_eq!(of("2A3"), (Some(2), s("A"), Some(3)));
        assert_eq!(of("I0b"), (Some(2), s("I"), Some(0)));
        assert_eq!(of("1Y"), (None, s("Y"), Some(1)));
        assert_eq!(of("~{OE}"), (None, s("~OE"), None));
        assert_eq!(of("VCC"), (None, s("VCC"), None));
    }

    #[test]
    fn pins_of_fpgas() {
        let x = |n: &str| Fpga::Xilinx.free(n);
        let pair = |bank: &str, n: &str, p| Some(Free { bank: bank.to_owned(), pair: Some((n.to_owned(), p)) });
        assert_eq!(x("IO_L10N_AD10N_44"), pair("44", "10", false));
        assert_eq!(x("IO_L3P_T0L_N4_AD15P_64"), pair("64", "3", true));
        assert_eq!(x("IO_L4P_T0_35"), pair("35", "4", true));
        for none in ["IO_L11N_T1U_N9_GC_64", "IO_L12P_T1_MRCC_34", "IO_L3P_T0_DQS_34", "IO_0_34", "VCCO_34", "IO_L1P_T0_D00_MOSI_14"] {
            assert_eq!(x(none), None, "{none}");
        }
        assert!(Fpga::Ice40.free("IOL_1A").is_some() && Fpga::Ice40.free("IOB_82_GBIN4").is_none());
        assert!(Fpga::Ecp5.free("PL11A").is_some() && Fpga::Ecp5.free("PCLKT0_0").is_none());
    }
}
