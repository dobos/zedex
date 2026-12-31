//! What the tape drive has to know about a ROM.
//!
//! Copying the bytes is the same for all ROMs. Only the addresses and the
//! header of a file are different, so each ROM has a small type
//! in `rom`.

use crate::machine::Machine;

/// A header tells what a file on a tape is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Kind of the file in words, such as `Bytes`.
    pub kind: &'static str,
    /// Name without the spaces at its end. Empty if any name will do.
    pub name: String,
    /// Length of the data block that follows.
    pub size: u16,
}

/// A ROM profile knows the tape routines of a ROM.
///
/// Both routines take the kind of block in A, the address in IX and the
/// length in DE. For loading, carry is set to load the block and clear to
/// compare it with the memory.
pub trait RomProfile: Send {
    /// Get the routine that reads a block.
    ///
    /// # Returns
    /// Its address.
    fn get_load_address(&self) -> u16;

    /// Get the routine that writes a block.
    ///
    /// # Returns
    /// Its address.
    fn get_save_address(&self) -> u16;

    /// Get the place where both routines end.
    ///
    /// # Returns
    /// Its address. The ROM restores the border there, switches the
    /// interrupts on and returns, with carry set if all went well.
    fn get_end_address(&self) -> u16;

    /// Check whether this ROM is in the memory.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Returns
    /// True if both routines are there.
    fn is_present(&self, machine: &Machine) -> bool;

    /// Find the file that BASIC is looking for.
    ///
    /// # Arguments
    /// * `machine` - The machine, at the start of the load routine.
    ///
    /// # Returns
    /// Its header without the size, which is 0. Nothing if the block is not
    /// a header that BASIC wants.
    fn find_wanted_header(&self, machine: &Machine) -> Option<Header>;

    /// Read the header that is about to be saved.
    ///
    /// # Arguments
    /// * `machine` - The machine, at the start of the save routine.
    ///
    /// # Returns
    /// The header, or nothing if the block is another one.
    fn read_saved_header(&self, machine: &Machine) -> Option<Header>;
}
