//! Areas of memory with a limit.

use crate::messages::{MessageKind, Problem};
use std::path::{Path, PathBuf};

/// Size of the memory of a Z80.
pub const MEMORY_SIZE: i32 = 0x10000;

/// A section is an area of memory that is filled from its start.
///
/// The first section has no name. It is the whole memory, for programs that
/// use only `org`.
pub struct Section {
    /// The name, or an empty text.
    pub name: String,
    /// The first address.
    pub start: i32,
    /// The address behind the last one that is allowed.
    pub limit: i32,
    /// True for variables, which get addresses but no bytes.
    pub is_reserved: bool,
    /// Name of its own file, for parts that are loaded later.
    pub file: Option<String>,
    /// Address of the next byte.
    pub address: i32,
    /// The address behind the last byte so far.
    pub end: i32,
    /// The line that went beyond the limit first.
    pub overflow: Option<(PathBuf, usize)>,
}

impl Default for Section {
    fn default() -> Self {
        Self::new(String::new(), 0, MEMORY_SIZE)
    }
}

impl Section {
    /// Create a section for code that is part of the main file.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `start` - The first address.
    /// * `size` - The largest size.
    ///
    /// # Returns
    /// The section, still empty.
    pub fn new(name: String, start: i32, size: i32) -> Self {
        Self {
            name,
            start,
            limit: start + size,
            is_reserved: false,
            file: None,
            address: start,
            end: start,
            overflow: None,
        }
    }

    /// Move the address behind new bytes.
    ///
    /// # Arguments
    /// * `size` - The number of bytes.
    /// * `path` - The file with the line that needs them.
    /// * `line` - The line.
    ///
    /// # Details
    /// Going beyond the limit is only noted here, so that the message can
    /// tell how much is missing in the end.
    pub fn advance(&mut self, size: usize, path: &Path, line: usize) {
        self.address = self.address.saturating_add(size as i32);
        self.end = self.end.max(self.address);
        if size > 0 && self.address > self.limit && self.overflow.is_none() {
            self.overflow = Some((path.to_path_buf(), line));
        }
    }

    /// Continue at another address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Errors
    /// Fails if the address does not belong to the section.
    pub fn set_address(&mut self, address: i32) -> Result<(), Problem> {
        if !(0..MEMORY_SIZE).contains(&address) {
            return Err(MessageKind::NotAddress
                .describe(format!("{address} is not an address")));
        }
        if !(self.start..self.limit).contains(&address) {
            return Err(MessageKind::AddressOutsideSection.describe(format!(
                "0x{address:04X} is outside of section {}, 0x{:04X} to \
                 0x{:04X}",
                self.name,
                self.start,
                self.limit - 1
            )));
        }
        self.address = address;
        Ok(())
    }

    /// Describe that the section is too small.
    ///
    /// # Returns
    /// The message.
    pub fn describe_overflow(&self) -> Problem {
        if self.name.is_empty() {
            return MessageKind::SectionFull
                .describe("this goes beyond address 0xFFFF");
        }
        MessageKind::SectionFull.describe(format!(
            "section {} is full: it has room for {} bytes, but needs {}",
            self.name,
            self.limit - self.start,
            self.end - self.start
        ))
    }
}
