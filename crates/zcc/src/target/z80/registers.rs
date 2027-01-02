//! The registers of the Z80, and which values can be in them.
//!
//! The general part of the compiler only has the names from the source. It asks
//! here what they mean:
//!
//! | What | Where |
//! |---|---|
//! | a number with 8 bits, a character | 8 bits |
//! | a number with 16 bits, an address | 16 bits |
//! | a `bool` | 8 bits, or a flag |
//! | the copy of a struct | on the stack, never in a register |
//!
//! Each register consists of parts, one bit for each, as in the table of
//! effects of `zasm`. So `H` and `HL` have a part in common, and a set of
//! registers is a number.

use zasm::target::z80::effects::{
    A, B, C, CARRY, D, E, F, H, IXH, IXL, IYH, IYL, L, PARITY, SECOND, SIGN,
    SP, ZERO,
};

use crate::messages::MessageKind;
use crate::target::{Cargo, RegisterExamples, RegisterFault};

/// What messages show as examples.
pub const REGISTER_EXAMPLES: RegisterExamples = RegisterExamples {
    register: "[register(HL)]",
    returns: "[returns(DE)]",
    destroys: "[destroys(AF, BC)]",
    restores: "[restores(BC, DE)]",
};

/// Where a result is that has no `[returns]`: one with 8 bits, and one with
/// 16.
const RESULT_REGISTERS: [&str; 2] = ["A", "HL"];

/// What every function keeps, so no promise names it: `IX` leads to the local
/// variables, `IY` belongs to the ROM, and `SP` to the stack. Who needs one of
/// them saves it, except for `IX` and `IY` with an argument or a result: then
/// the caller does.
const KEPT_PARTS: u64 = IXH | IXL | IYH | IYL | SP;

/// All registers with their names.
const REGISTERS: [Register; 39] = [
    build("A", Width::Byte, Usage::Free, A),
    build("B", Width::Byte, Usage::Free, B),
    build("C", Width::Byte, Usage::Free, C),
    build("D", Width::Byte, Usage::Free, D),
    build("E", Width::Byte, Usage::Free, E),
    build("H", Width::Byte, Usage::Free, H),
    build("L", Width::Byte, Usage::Free, L),
    build("BC", Width::Word, Usage::Free, B | C),
    build("DE", Width::Word, Usage::Free, D | E),
    build("HL", Width::Word, Usage::Free, H | L),
    build("IX", Width::Word, Usage::Special, IXH | IXL),
    build("IY", Width::Word, Usage::Special, IYH | IYL),
    build("IXH", Width::Byte, Usage::Special, IXH),
    build("IXL", Width::Byte, Usage::Special, IXL),
    build("IYH", Width::Byte, Usage::Special, IYH),
    build("IYL", Width::Byte, Usage::Special, IYL),
    build("CARRY", Width::Flag, Usage::Special, CARRY),
    build("ZERO", Width::Flag, Usage::Special, ZERO),
    build("SIGN", Width::Flag, Usage::Special, SIGN),
    build("PARITY", Width::Flag, Usage::Special, PARITY),
    build_empty("F", Usage::Listed, F),
    build_empty("AF", Usage::Listed, A | F),
    build_empty("SP", Usage::Fixed, SP),
    build("A_", Width::Byte, Usage::Special, A << SECOND),
    build("B_", Width::Byte, Usage::Special, B << SECOND),
    build("C_", Width::Byte, Usage::Special, C << SECOND),
    build("D_", Width::Byte, Usage::Special, D << SECOND),
    build("E_", Width::Byte, Usage::Special, E << SECOND),
    build("H_", Width::Byte, Usage::Special, H << SECOND),
    build("L_", Width::Byte, Usage::Special, L << SECOND),
    build("BC_", Width::Word, Usage::Special, (B | C) << SECOND),
    build("DE_", Width::Word, Usage::Special, (D | E) << SECOND),
    build("HL_", Width::Word, Usage::Special, (H | L) << SECOND),
    build("CARRY_", Width::Flag, Usage::Special, CARRY << SECOND),
    build("ZERO_", Width::Flag, Usage::Special, ZERO << SECOND),
    build("SIGN_", Width::Flag, Usage::Special, SIGN << SECOND),
    build("PARITY_", Width::Flag, Usage::Special, PARITY << SECOND),
    build_empty("F_", Usage::Listed, F << SECOND),
    build_empty("AF_", Usage::Listed, (A | F) << SECOND),
];

/// A register is a place in the processor that can have a value.
#[derive(Debug, PartialEq, Eq)]
pub struct Register {
    /// How the source writes it.
    name: &'static str,
    /// How much it holds. Nothing if no value of ZC fits.
    width: Option<Width>,
    /// Who can use it.
    usage: Usage,
    /// The parts of the processor that it consists of, one bit for each.
    /// Registers with a common part cannot be used at the same time.
    pub(super) parts: u64,
}

impl Register {
    /// Get the name.
    ///
    /// # Returns
    /// How the source writes it.
    pub fn get_name(&self) -> &'static str {
        self.name
    }

    /// Check whether another register shares something with this one.
    ///
    /// # Arguments
    /// * `other` - The other one.
    ///
    /// # Returns
    /// True for `H` and `HL`, and for a register with itself.
    pub fn has_common_part(&self, other: &Self) -> bool {
        self.parts & other.parts != 0
    }

    /// Check whether a result is here if the source says nothing.
    ///
    /// # Returns
    /// True for the one with 8 bits and for the one with 16.
    pub fn is_usual_result(&self) -> bool {
        RESULT_REGISTERS.contains(&self.name)
    }

    /// Check whether a value can be in this register.
    ///
    /// # Arguments
    /// * `owner` - What the value is, in words.
    /// * `cargo` - What it needs.
    /// * `is_foreign` - Whether the code is not from the compiler, so that all
    ///   registers are possible.
    ///
    /// # Errors
    /// Fails with the reason why it cannot be there.
    pub fn check_cargo(
        &self,
        owner: &str,
        cargo: Cargo,
        is_foreign: bool,
    ) -> Result<(), RegisterFault> {
        let name = self.name;
        let widths = find_widths(cargo);
        let text = match (self.usage, self.width) {
            (Usage::Fixed, _) => format!("{name} always has to stay as it was"),
            _ if widths.is_empty() => {
                format!("{owner} is copied in memory, no register is possible")
            }
            (Usage::Listed, _) | (_, None) => {
                format!("{name} cannot have a value, it has the flags in it")
            }
            (_, Some(width)) if !widths.contains(&width) => format!(
                "{owner} needs {}, but {name} is {}",
                describe_width(widths[0]),
                describe_width(width)
            ),
            (Usage::Special, _) if !is_foreign => format!(
                "{name} is only possible for extern and naked functions, the \
                 compiler does not use it for values"
            ),
            _ => return Ok(()),
        };
        let kind = MessageKind::WrongRegister;
        Err(RegisterFault { kind, text })
    }

    /// Check whether a promise can name this register.
    ///
    /// # Errors
    /// Fails if every function keeps it anyway.
    pub fn check_promised(&self) -> Result<(), RegisterFault> {
        if self.parts & KEPT_PARTS == 0 {
            return Ok(());
        }
        let text = format!(
            "every function has to keep {}, so no promise names it; who needs \
             it saves it first",
            self.name
        );
        let kind = MessageKind::WrongRegister;
        Err(RegisterFault { kind, text })
    }
}

/// A width is how much a register holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    /// True or false.
    Flag,
    /// 8 bits.
    Byte,
    /// 16 bits.
    Word,
}

/// A usage says who can use a register for a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Usage {
    /// Every function.
    Free,
    /// Only functions whose code is not from the compiler: `extern` and
    /// `naked`. The compiler needs these itself, or they are slow.
    Special,
    /// Nobody. It can only be in a promise.
    Listed,
    /// Nobody, and it can never change.
    Fixed,
}

/// Build a register that can have a value.
///
/// # Arguments
/// * `name` - Its name.
/// * `width` - How much it holds.
/// * `usage` - Who can use it.
/// * `parts` - What it consists of.
///
/// # Returns
/// The register.
const fn build(
    name: &'static str,
    width: Width,
    usage: Usage,
    parts: u64,
) -> Register {
    Register {
        name,
        width: Some(width),
        usage,
        parts,
    }
}

/// Build a register that never has a value of its own.
///
/// # Arguments
/// * `name` - Its name.
/// * `usage` - Who can use it.
/// * `parts` - What it consists of.
///
/// # Returns
/// The register.
const fn build_empty(name: &'static str, usage: Usage, parts: u64) -> Register {
    Register {
        name,
        width: None,
        usage,
        parts,
    }
}

/// Find a register by its name.
///
/// # Arguments
/// * `name` - The name, in capitals.
///
/// # Returns
/// The register, or nothing if there is none.
pub fn find_register(name: &str) -> Option<&'static Register> {
    list_registers().find(|register| register.name == name)
}

/// List all registers.
///
/// # Returns
/// The registers, the usual ones first.
pub fn list_registers() -> impl Iterator<Item = &'static Register> {
    const { &REGISTERS }.iter()
}

/// Read the name of a register in the source.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// The register.
///
/// # Errors
/// Fails if there is none, with help for whoever wrote it.
pub fn read_register(name: &str) -> Result<&'static Register, RegisterFault> {
    if let Some(register) = find_register(name) {
        return Ok(register);
    }
    let capitals = name.to_uppercase();
    let text = if find_register(&capitals).is_some() {
        format!("registers have capitals: {capitals}")
    } else {
        let names = list_registers()
            .filter(|register| register.usage == Usage::Free)
            .map(|register| register.name);
        format!(
            "there is no register {name}; the usual ones are {}",
            names.collect::<Vec<_>>().join(", ")
        )
    };
    let kind = MessageKind::UnknownRegister;
    Err(RegisterFault { kind, text })
}

/// Find the register for a result if the source says nothing.
///
/// # Arguments
/// * `cargo` - What the result needs.
///
/// # Returns
/// The register. Nothing for a copy in memory.
pub fn find_usual_result(cargo: Cargo) -> Option<&'static Register> {
    let [byte, word] = RESULT_REGISTERS;
    match find_widths(cargo).first()? {
        Width::Byte | Width::Flag => find_register(byte),
        Width::Word => find_register(word),
    }
}

/// Get the parts of all registers that can be in a promise.
///
/// # Returns
/// The parts.
pub(super) fn get_promised_parts() -> u64 {
    list_registers().fold(0, |all, next| all | next.parts) & !KEPT_PARTS
}

/// Find the register that describes a set of parts best.
///
/// # Arguments
/// * `parts` - The set.
///
/// # Returns
/// A usual register that is completely in it, and a pair instead of its half:
/// `BC` and not only `B`. Nothing if there is none.
pub(super) fn find_largest(parts: u64) -> Option<&'static Register> {
    let is_inside = |register: &&Register| register.parts & !parts == 0;
    // The usual ones are first in the list.
    let first = list_registers().find(is_inside)?;
    list_registers()
        .filter(is_inside)
        .filter(|register| register.has_common_part(first))
        .max_by_key(|register| register.parts.count_ones())
}

/// Find the largest register that a part belongs to.
///
/// # Arguments
/// * `part` - One part of the processor, or all flags.
///
/// # Returns
/// The name, such as `BC` for the part `B`.
pub(super) fn find_largest_owner(part: u64) -> &'static str {
    let owners = list_registers().filter(|found| found.parts & part == part);
    let owner = owners.max_by_key(|register| register.parts.count_ones());
    owner.map_or("a register", |register| register.name)
}

/// Find out how much a register has to hold for a value.
///
/// # Arguments
/// * `cargo` - What the value needs.
///
/// # Returns
/// The widths that are possible, the usual one first. None for something that
/// is copied in memory.
fn find_widths(cargo: Cargo) -> &'static [Width] {
    match cargo {
        Cargo::Truth => &[Width::Byte, Width::Flag],
        Cargo::Number(1) => &[Width::Byte],
        Cargo::Number(_) | Cargo::Address => &[Width::Word],
        Cargo::Copy => &[],
    }
}

/// Describe how much a register holds.
///
/// # Arguments
/// * `width` - The width.
///
/// # Returns
/// Words for a message.
fn describe_width(width: Width) -> &'static str {
    match width {
        Width::Flag => "a flag for a bool",
        Width::Byte => "8 bits",
        Width::Word => "16 bits",
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_registers.rs"]
mod tests;
