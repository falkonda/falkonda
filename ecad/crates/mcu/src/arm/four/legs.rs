//! What each pin of an STM32F4 can be given to. The table is `data/stm32f4.pins`, written by the example `legs`.

use crate::arm::model::Kind;
use std::sync::LazyLock;

/// Ports A to H.
pub const PORTS: usize = 8;
pub const PINS: usize = PORTS * 16;

/// What one of the parts does at a pin. The parts have the numbers of the data sheet, less one.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Role {
    #[default]
    None,
    /// A channel of a timer, and whether it is the opposite one.
    Wave(u8, u8, bool),
    Send(u8),
    Hear(u8),
    Clock(u8),
    Out(u8),
    In(u8),
    /// The pin that chooses the one at the other end.
    Choose(u8),
    WireClock(u8),
    WireLine(u8),
    Usb,
}

const TEXT: &str = include_str!("../../../data/stm32f4.pins");
const KINDS: [Kind; 10] = [
    Kind::F401,
    Kind::F405,
    Kind::F407,
    Kind::F410,
    Kind::F411,
    Kind::F412,
    Kind::F413,
    Kind::F427,
    Kind::F446,
    Kind::F469,
];

type Table = Vec<[Role; 16]>;

static TABLES: LazyLock<Vec<Table>> =
    LazyLock::new(|| (0..KINDS.len()).map(|k| TEXT.lines().fold(vec![[Role::None; 16]; PINS], |t, l| add(t, l, k))).collect());

fn add(mut table: Table, line: &str, kind: usize) -> Table {
    if let Some((pin, function, role)) = read(line, kind)
        && let Some(place) = table.get_mut(pin).and_then(|p| p.get_mut(function))
    {
        *place = role;
    }
    table
}

/// The pin, the number of the function, and what that is, if this kind of chip has it.
fn read(line: &str, kind: usize) -> Option<(usize, usize, Role)> {
    let mut words = line.split(' ');
    let (pin, function, role, kinds) = (words.next()?, words.next()?, words.next()?, words.next()?);
    if u32::from_str_radix(kinds, 16).ok()? >> kind & 1 == 0 {
        return None;
    }
    let port = usize::from(pin.bytes().next()?.checked_sub(b'A')?);
    let pin = port * 16 + pin.get(1..)?.parse::<usize>().ok()?;
    let (what, rest) = role.split_at(1);
    let number = |text: &str| text.parse::<u8>().ok()?.checked_sub(1);
    let role = match what {
        "T" => {
            let (timer, channel) = rest.split_once('.')?;
            Role::Wave(number(timer)?, number(channel.trim_end_matches('N'))?, channel.ends_with('N'))
        }
        "S" => Role::Send(number(rest)?),
        "R" => Role::Hear(number(rest)?),
        "K" => Role::Clock(number(rest)?),
        "O" => Role::Out(number(rest)?),
        "I" => Role::In(number(rest)?),
        "C" => Role::Choose(number(rest)?),
        "W" => Role::WireClock(number(rest)?),
        "L" => Role::WireLine(number(rest)?),
        _ => Role::Usb,
    };
    Some((pin, function.parse().ok()?, role))
}

/// What a pin does with this function.
pub fn role(kind: Kind, pin: usize, function: usize) -> Role {
    let k = KINDS.iter().position(|k| *k == kind).unwrap_or(0);
    TABLES[k][pin][function]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_that_of_the_data_sheets() {
        assert_eq!(role(Kind::F411, 0, 1), Role::Wave(1, 0, false));
        assert_eq!(role(Kind::F411, 7, 1), Role::Wave(0, 0, true));
        assert_eq!(role(Kind::F411, 16 + 3, 9), Role::WireLine(1));
        assert_eq!(role(Kind::F446, 16 + 3, 4), Role::WireLine(1));
        assert_eq!(role(Kind::F446, 16 + 3, 9), Role::None);
        assert_eq!(role(Kind::F401, 12, 10), Role::Usb);
        assert_eq!(role(Kind::F405, 32 + 6, 8), Role::Send(5));
        for line in TEXT.lines() {
            assert!((0..KINDS.len()).any(|k| read(line, k).is_some()), "{line}");
        }
    }
}
