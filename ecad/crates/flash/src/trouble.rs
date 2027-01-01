//! What can go wrong between the computer and the chip, each with a sentence that says what to do.

use std::fmt;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// The program or the file is the fault, in words of its own.
    Program(String),
    /// A file can't be read or written.
    File { path: String, why: String },
    /// The probe, port or device isn't there any more.
    Gone(String),
    /// Somebody else holds it.
    Taken(String),
    /// The computer doesn't let this user reach it.
    Forbidden(String),
    /// The probe or port is there, and no chip answers. What to look at.
    Silent(&'static str),
    /// Another chip than the one on the board.
    Other { wanted: String, found: String },
    /// Its maker or its last owner has closed it. Whether it opens if everything on it is erased.
    Locked { chip: String, opens: bool },
    /// The cable was lost after the first byte was erased.
    Cut(String),
    /// A piece of flash isn't empty after it was erased, or takes nothing.
    Worn { at: u32 },
    /// What was read back is something else.
    Differs { at: u32, wanted: u8, found: u8 },
    /// It doesn't fit.
    TooLarge { bytes: usize, room: usize },
    /// This way can't read what is on the chip.
    CantRead(&'static str),
    /// Somebody pressed stop, before or after something was erased.
    Stopped { is_half: bool },
    /// It didn't get ready in time.
    Slow(&'static str),
    /// It begins anew as another device, which has to be found first.
    Again,
    /// MicroPython didn't take the files.
    Files(String),
    /// Anything else, as the library says it.
    Said(String),
}

impl Trouble {
    /// Whether the chip has half a program now.
    pub fn is_half(&self) -> bool {
        matches!(self, Trouble::Cut(_) | Trouble::Worn { .. } | Trouble::Differs { .. } | Trouble::Stopped { is_half: true })
    }

    /// The same once something was erased or written already.
    pub(crate) fn amid(self) -> Trouble {
        match self {
            Trouble::Gone(what) => Trouble::Cut(what),
            Trouble::Silent(_) | Trouble::Slow(_) => Trouble::Cut("chip".to_owned()),
            Trouble::Stopped { .. } => Trouble::Stopped { is_half: true },
            other => other,
        }
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Trouble::*;
        match self {
            Program(why) => f.write_str(why),
            File { path, why } => write!(f, "{path}: {why}."),
            Gone(what) => write!(f, "The {what} is gone. Plug it in again and try once more. Nothing was changed on the chip."),
            Taken(what) => write!(f, "Another program uses the {what}. Close it there, for example its serial monitor, and try again."),
            Forbidden(what) => {
                write!(f, "This computer doesn't let you use the {what}. ")?;
                f.write_str(if cfg!(target_os = "linux") {
                    "Linux opens probes and ports only by a rule. Run this once in a terminal, then plug it in again: \
                     ecad flash rules | sudo tee /etc/udev/rules.d/69-falkonda.rules"
                } else {
                    "Look if its driver is installed. The guide says how."
                })
            }
            Silent(look) => write!(f, "No chip answers. {look}"),
            Other { wanted, found } => {
                write!(f, "This is another chip: the board has {wanted}, and {found} answers. Nothing was written.")
            }
            Locked { chip, opens: true } => write!(
                f,
                "The {chip} is locked, so that nobody reads what is on it. It can be opened, but that erases everything on it for good."
            ),
            Locked { chip, opens: false } => {
                write!(f, "The {chip} is locked for good. Nobody can put another program onto it this way.")
            }
            Cut(what) => write!(
                f,
                "The {what} was lost while it was written. Only a part of the program is on the chip now, so it won't run. \
                 Nothing is broken: connect it again and write once more."
            ),
            Worn { at } => write!(
                f,
                "The flash doesn't take what is written at {at:#010x}. Try again with a shorter cable. If it stays like that, \
                 the chip is worn out or broken."
            ),
            Differs { at, wanted, found } => write!(
                f,
                "What was read back is wrong: at {at:#010x} there is {found:#04x} and not {wanted:#04x}. \
                 Try again with a shorter cable or a lower speed."
            ),
            TooLarge { bytes, room } => write!(f, "The program has {bytes} bytes, and the chip on the board only holds {room}."),
            CantRead(why) => write!(f, "What is on the chip can't be read this way. {why}"),
            Stopped { is_half: false } => f.write_str("Stopped. Nothing was changed on the chip."),
            Stopped { is_half: true } => {
                f.write_str("Stopped in the middle. Only a part of the program is on the chip now. Write once more.")
            }
            Slow(what) => write!(f, "{what} takes too long. Take the power off the board, connect it again and try once more."),
            Again => f.write_str("The chip is open and empty now. It comes back in a moment: then click once more."),
            Files(why) => write!(f, "MicroPython is on the chip, but it didn't take the files: {}. Choose its serial port and try again.", why.trim_end_matches('.')),
            Said(what) => write!(f, "It didn't work: {}.", what.trim_end_matches('.')),
        }
    }
}

impl std::error::Error for Trouble {}

pub type Done<T> = Result<T, Trouble>;
