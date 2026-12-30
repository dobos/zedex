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
    pub fn new(cycles: u32) -> Self {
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
