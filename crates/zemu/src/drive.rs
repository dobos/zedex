//! Tapes and disks that are served without their signals.
//!
//! A program reads and writes such media through routines of its ROM. A drive
//! watches these routines and does their work: it copies the bytes between
//! the memory and a file, and lets the program go on at their end. The ROM
//! itself is not changed.
//!
//! If a medium is missing, the drive makes a request, and the machine stands
//! still until someone has inserted a medium or lets it go on without.

use crate::machine::Machine;

/// A drive watches routines of the ROM and does their work.
pub trait Drive: Send {
    /// List the addresses of these routines.
    ///
    /// # Returns
    /// The addresses. They are asked for once.
    fn list_addresses(&self) -> Vec<u16>;

    /// Do the work of the routine at PC.
    ///
    /// # Arguments
    /// * `machine` - The machine. PC is one of the addresses above.
    ///
    /// # Returns
    /// What the drive did. If it served the routine, PC and the other
    /// registers are as at the end of the routine.
    fn handle_address(&mut self, machine: &mut Machine) -> DriveAnswer;
}

/// A drive answer tells what a drive did at an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriveAnswer {
    /// Nothing: there is other code at this address, or the drive is off.
    NotMine,
    /// All the work of the routine.
    Served,
    /// Nothing yet, because a medium is needed.
    Waiting(Request),
}

/// A drive action is what a program wants to do with a medium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveAction {
    /// Read it into memory.
    Load,
    /// Compare it with the memory.
    Compare,
    /// Write to it.
    Save,
}

/// A request asks the user for a medium.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Which drive needs it, such as `tape`.
    pub drive: String,
    /// What the program wants to do.
    pub action: DriveAction,
    /// What is loaded or saved, such as `Bytes: level2`.
    pub description: String,
    /// Why the drive cannot serve it, such as `no tape is inserted`.
    pub reason: String,
    /// A name for the file, if the program has one.
    pub name: Option<String>,
}

impl Request {
    /// Describe the request to the user.
    ///
    /// # Returns
    /// One line of text, without a line end.
    pub fn describe(&self) -> String {
        let drive = &self.drive;
        let action = match self.action {
            DriveAction::Load => format!("load from {drive}"),
            DriveAction::Compare => format!("compare with {drive}"),
            DriveAction::Save => format!("save to {drive}"),
        };
        format!(
            "the program wants to {action}: {}; {}",
            self.description, self.reason
        )
    }
}
