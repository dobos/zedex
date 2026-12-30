//! What a debugger can know about a register, whatever the processor is.
//!
//! The list itself belongs to the processor and comes from `target`. A
//! console or an editor goes through this list and needs no register names of
//! its own.

use crate::target::{Cpu, REGISTERS, Registers};

/// A flag is one bit of a register that has a name of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flag {
    /// The name as it is shown.
    pub name: &'static str,
    /// The register with only this bit set.
    pub bit: u8,
}

impl Flag {
    /// Name a bit.
    ///
    /// # Arguments
    /// * `name` - The name as it is shown.
    /// * `bit` - The register with only this bit set.
    ///
    /// # Returns
    /// The flag.
    pub const fn new(name: &'static str, bit: u8) -> Self {
        Self { name, bit }
    }

    /// Check whether the flag is set.
    ///
    /// # Arguments
    /// * `value` - Value of its register.
    ///
    /// # Returns
    /// True if it is set.
    pub fn is_set(self, value: u16) -> bool {
        value & u16::from(self.bit) != 0
    }
}

/// A register kind tells what a register holds, and so how to show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterKind {
    /// A byte.
    Byte,
    /// A byte that often is a character.
    Character,
    /// A byte that consists of these flags. The highest bit comes first.
    Flags(&'static [Flag]),
    /// A word, which can be an address.
    Word,
    /// A word that consists of two bytes with names of their own. The high
    /// one comes first.
    Pair(&'static [&'static str]),
    /// The address of the next instruction.
    Code,
    /// A choice, as a number from 0 to this one.
    Setting(u16),
}

/// A register is something in the processor that a user can see and change.
#[derive(Clone, Copy, Debug)]
pub struct Register {
    /// The name in lower case.
    pub name: &'static str,
    /// What it holds.
    pub kind: RegisterKind,
    /// Gets the value.
    pub(crate) read: fn(&Registers) -> u16,
    /// Sets the value, which must not be too large.
    pub(crate) write: fn(&mut Registers, u16),
}

/// A register group has registers that are shown together.
#[derive(Clone, Copy, Debug)]
pub struct RegisterGroup {
    /// The title above them.
    pub title: &'static str,
    /// Names of the registers.
    pub names: &'static [&'static str],
}

impl Register {
    /// Read the register.
    ///
    /// # Arguments
    /// * `registers` - The registers of the CPU, now or at an earlier time.
    ///
    /// # Returns
    /// The value.
    pub fn read(&self, registers: &Registers) -> u16 {
        (self.read)(registers)
    }

    /// Change the register.
    ///
    /// # Arguments
    /// * `cpu` - The CPU.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if the register can hold the value.
    ///
    /// # Details
    /// If it is the address of the next instruction, the CPU starts there as
    /// if it were a new program. It no longer waits for an interrupt, for
    /// example.
    pub fn write(&self, cpu: &mut Cpu, value: u16) -> bool {
        if value > self.get_maximum() {
            return false;
        }
        match self.kind {
            RegisterKind::Code => cpu.restart_at(value),
            _ => (self.write)(&mut cpu.registers, value),
        }
        true
    }

    /// Get the largest value that the register can hold.
    ///
    /// # Returns
    /// The value.
    pub fn get_maximum(&self) -> u16 {
        match self.kind {
            RegisterKind::Byte
            | RegisterKind::Character
            | RegisterKind::Flags(_) => 0xFF,
            RegisterKind::Word | RegisterKind::Pair(_) | RegisterKind::Code => {
                0xFFFF
            }
            RegisterKind::Setting(maximum) => maximum,
        }
    }
}

/// Find a register.
///
/// # Arguments
/// * `name` - Its name. Small and capital letters are the same.
///
/// # Returns
/// The register, or nothing if there is none with this name.
pub fn find_register(name: &str) -> Option<&'static Register> {
    REGISTERS
        .iter()
        .find(|register| register.name.eq_ignore_ascii_case(name))
}

/// Read a register by its name.
///
/// # Arguments
/// * `registers` - The registers of the CPU, now or at an earlier time.
/// * `name` - Its name. Small and capital letters are the same.
///
/// # Returns
/// The value, or nothing if there is no such register.
pub fn read_register(registers: &Registers, name: &str) -> Option<u16> {
    find_register(name).map(|register| register.read(registers))
}
