//! How long instructions take.

use std::fmt;
use std::ops::Add;

/// A time is the number of T-states of one or more instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    /// The usual time, or that of a jump, call or repetition that happens.
    pub long: u32,
    /// The time if it does not happen. Otherwise the same.
    pub short: u32,
}

impl Time {
    /// Create a time that is always the same.
    ///
    /// # Arguments
    /// * `cycles` - The T-states.
    ///
    /// # Returns
    /// The time.
    fn new(cycles: u32) -> Self {
        Self {
            long: cycles,
            short: cycles,
        }
    }
}

impl Add for Time {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            long: self.long + other.long,
            short: self.short + other.short,
        }
    }
}

impl fmt::Display for Time {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.long == self.short {
            write!(formatter, "{}", self.long)
        } else {
            write!(formatter, "{}/{}", self.long, self.short)
        }
    }
}

/// Time of each instruction without a prefix, if a jump happens.
#[rustfmt::skip]
const BASIC_TIMES: [u8; 0x100] = [
     4, 10,  7,  6,  4,  4,  7,  4,  4, 11,  7,  6,  4,  4,  7,  4,
    13, 10,  7,  6,  4,  4,  7,  4, 12, 11,  7,  6,  4,  4,  7,  4,
    12, 10, 16,  6,  4,  4,  7,  4, 12, 11, 16,  6,  4,  4,  7,  4,
    12, 10, 13,  6, 11, 11, 10,  4, 12, 11, 13,  6,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
     7,  7,  7,  7,  7,  7,  4,  7,  4,  4,  4,  4,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
     4,  4,  4,  4,  4,  4,  7,  4,  4,  4,  4,  4,  4,  4,  7,  4,
    11, 10, 10, 10, 17, 11,  7, 11, 11, 10, 10,  4, 17, 17,  7, 11,
    11, 10, 10, 11, 17, 11,  7, 11, 11,  4, 10, 11, 17,  4,  7, 11,
    11, 10, 10, 19, 17, 11,  7, 11, 11,  4, 10,  4, 17,  4,  7, 11,
    11, 10, 10,  4, 17, 11,  7, 11, 11,  6, 10,  4, 17,  4,  7, 11,
];

/// Measure an instruction.
///
/// # Arguments
/// * `code` - Its bytes.
///
/// # Returns
/// The time without contention.
pub fn measure_time(code: &[u8]) -> Time {
    match *code {
        [0xCB, opcode, ..] => Time::new(match opcode {
            _ if opcode & 0x07 != 6 => 8,
            0x40..=0x7F => 12,
            _ => 15,
        }),
        [0xED, opcode, ..] => measure_extended_instruction(opcode),
        // All of these use the memory, whatever register they name.
        [0xDD | 0xFD, 0xCB, _, opcode, ..] => Time::new(match opcode {
            0x40..=0x7F => 20,
            _ => 23,
        }),
        [0xDD | 0xFD, opcode, ..] => {
            let extra = match opcode {
                0x36 => 9,
                0x34 | 0x35 => 12,
                0x70..=0x75 | 0x77 => 12,
                0x40..=0xBF if opcode & 0x07 == 6 && opcode != 0x76 => 12,
                _ => 4,
            };
            measure_basic_instruction(opcode) + Time::new(extra)
        }
        [opcode, ..] => measure_basic_instruction(opcode),
        [] => Time::new(0),
    }
}

/// Measure an instruction without a prefix.
///
/// # Arguments
/// * `opcode` - Its first byte.
///
/// # Returns
/// The time.
fn measure_basic_instruction(opcode: u8) -> Time {
    let long = u32::from(BASIC_TIMES[usize::from(opcode)]);
    let short = match opcode {
        // DJNZ and JR with a condition.
        0x10 | 0x20 | 0x28 | 0x30 | 0x38 => long - 5,
        // RET with a condition.
        0xC0.. if opcode & 0x07 == 0 => long - 6,
        // CALL with a condition.
        0xC0.. if opcode & 0x07 == 4 => long - 7,
        _ => long,
    };
    Time { long, short }
}

/// Measure an instruction that begins with `ED`.
///
/// # Arguments
/// * `opcode` - Its second byte.
///
/// # Returns
/// The time.
fn measure_extended_instruction(opcode: u8) -> Time {
    Time::new(match opcode {
        0xB0..=0xBF if opcode & 0x04 == 0 => {
            return Time {
                long: 21,
                short: 16,
            };
        }
        0xA0..=0xAF if opcode & 0x04 == 0 => 16,
        0x47 | 0x4F | 0x57 | 0x5F => 9,
        0x67 | 0x6F => 18,
        0x40..=0x7F => match opcode & 0x07 {
            0 | 1 => 12,
            2 => 15,
            3 => 20,
            5 => 14,
            _ => 8,
        },
        _ => 8,
    })
}
