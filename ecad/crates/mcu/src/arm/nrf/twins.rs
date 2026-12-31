//! What a program says over its serial port and over USB. MicroPython says each word over both, and nobody wants
//! to read it twice.

use std::collections::VecDeque;

/// So much of one of them may be ahead of the other, and so much alike means that they are the same.
const AHEAD: usize = 4096;
const ALIKE: usize = 64;

#[derive(Clone, Debug, Default)]
pub(super) struct Twins {
    /// What only one of them has said yet, and whether that was USB.
    ahead: VecDeque<u8>,
    is_usb: bool,
    /// What was left out as the other had said it.
    left_out: Vec<u8>,
    /// They say different things.
    are_two: bool,
}

impl Twins {
    /// Gives what is new in what one of them says.
    pub fn hear(&mut self, is_usb: bool, said: Vec<u8>) -> Vec<u8> {
        let mut out = Vec::new();
        for byte in said {
            if self.are_two {
                out.push(byte);
            } else if self.ahead.is_empty() || self.is_usb == is_usb {
                self.is_usb = is_usb;
                self.ahead.push_back(byte);
                self.are_two = self.ahead.len() > AHEAD;
                out.push(byte);
            } else if self.ahead.front() == Some(&byte) {
                self.ahead.pop_front();
                if self.left_out.len() < ALIKE {
                    self.left_out.push(byte);
                }
            } else {
                self.are_two = true;
                if self.left_out.len() < ALIKE {
                    out.append(&mut self.left_out);
                }
                out.push(byte);
            }
        }
        out
    }
}

#[test]
fn what_is_said_twice_is_heard_once() {
    let mut t = Twins::default();
    let mut all = Vec::new();
    for (is_usb, said) in [(false, "hel"), (true, "he"), (true, "llo"), (false, "lo\n"), (true, "\n")] {
        all.extend(t.hear(is_usb, said.into()));
    }
    assert_eq!(all, b"hello\n");
}

#[test]
fn two_that_differ_are_heard_both() {
    let mut t = Twins::default();
    assert_eq!(t.hear(false, b"volts 3".to_vec()), b"volts 3");
    assert_eq!(t.hear(true, b"vol".to_vec()), b"");
    assert_eq!(t.hear(true, b"ume".to_vec()), b"volume");
    assert_eq!(t.hear(false, b" and 4".to_vec()), b" and 4");
}
