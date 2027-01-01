//! The Spectrum +3 without its disk drive.
//!
//! The ROM finds no drive and calls the machine a +2A then, which has the same
//! board. So one model is enough for both.

use super::Model;
use super::spectrum128::{Board, CLOCK_RATE, build_board};
use crate::target::platform::spectrum::device::ula::ULA_PLUS3;

/// The board of the +2A and +3.
const BOARD: Board = Board {
    rom_count: 4,
    is_bank_contended: |number| number >= 4,
    ula: ULA_PLUS3,
};

/// The Spectrum +3, and the +2A.
pub const SPECTRUM_PLUS3: Model = Model {
    program: "spectrum_plus3",
    title: "Spectrum +3",
    clock_rate: CLOCK_RATE,
    frame_length: ULA_PLUS3.frame_length,
    rom_count: BOARD.rom_count,
    has_extensions: false,
    builder: |rom, setup| build_board(&BOARD, rom, setup),
};
