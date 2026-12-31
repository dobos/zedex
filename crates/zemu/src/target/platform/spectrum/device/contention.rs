//! When the ULA makes the CPU wait.
//!
//! The ULA reads the screen from the memory chips that the CPU uses, too, and
//! stops the CPU meanwhile. The numbers are from the FAQ of
//! comp.sys.sinclair, see `docs/agent/plan/contention.md`.

use crate::device::contention::DelayTable;
use crate::target::platform::spectrum::screen::HEIGHT;

/// Delays while the ULA draws a line. They repeat every 8 T-states.
const DELAYS: [u8; 8] = [6, 5, 4, 3, 2, 1, 0, 0];
/// T-states of a line in which the ULA draws.
const DRAWING_LENGTH: usize = 128;

/// A frame timing tells when the ULA of a model draws.
pub struct FrameTiming {
    /// T-states from one frame to the next.
    pub frame_length: u64,
    /// T-states from one line to the next.
    pub line_length: usize,
    /// T-states from the interrupt to the first delay.
    pub first_delay: usize,
}

/// Build the table of the delays of a ULA.
///
/// # Arguments
/// * `timing` - When it draws.
///
/// # Returns
/// The table for all lines of a frame.
pub fn build_delay_table(timing: &FrameTiming) -> DelayTable {
    let mut delays = vec![0; timing.frame_length as usize];
    for line in 0..HEIGHT {
        let start = timing.first_delay + line * timing.line_length;
        let pattern = DELAYS.iter().cycle();
        let places = &mut delays[start..start + DRAWING_LENGTH];
        for (place, delay) in places.iter_mut().zip(pattern) {
            *place = *delay;
        }
    }
    DelayTable::new(delays, find_port_stops)
}

/// Find out when the ULA can stop a port access.
///
/// # Arguments
/// * `port` - All 16 bits of the port address.
///
/// # Returns
/// True for each T-state before which it can stop the CPU.
///
/// # Details
/// The ULA takes a port from `4000` to `7FFF` for its memory. Even ports are
/// its own, and it answers them only when it has time.
fn find_port_stops(port: u16) -> [bool; 4] {
    let is_like_memory = port & 0xC000 == 0x4000;
    let is_even = port & 1 == 0;
    match (is_like_memory, is_even) {
        (false, false) => [false; 4],
        (false, true) => [false, true, false, false],
        (true, true) => [true, true, false, false],
        (true, false) => [true; 4],
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/target/platform/spectrum/device/test_contention.rs"]
mod tests;
