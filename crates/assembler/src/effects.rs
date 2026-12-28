//! What each instruction reads and what it changes.
//!
//! The processor consists of *parts*: `A` to `L`, each flag, the halves of
//! `IX` and `IY`, and so on. Memory, ports and the state of the interrupts
//! count as one part each. A set of parts is a number with one bit for each,
//! so `HL` is `H | L`, and "do they overlap?" is one `&`.
//!
//! | Instruction | Reads | Changes |
//! |---|---|---|
//! | `ADD HL,DE` | `H L D E` | `H L`, carry, other flags |
//! | `INC B` | `B` | `B`, all flags but the carry |
//! | `LD A,(IX+1)` | `IX`, memory | `A` |
//! | `PUSH BC` | `B C SP` | `SP`, memory |
//! | `OR A` | `A` | all flags, but not `A` |
//!
//! *Reads* means that the result depends on it. So `XOR A` reads nothing: `A`
//! is always 0 afterwards. *Changes* means that it can be different
//! afterwards. A `CALL Z` does not always change `SP`, but it can.
//!
//! What a called routine does is not in the table, and neither is where a
//! jump goes. The register `R` counts all instructions; only `LD R,A` is
//! listed as changing it.

use crate::instruction::encode;
use crate::lexer::{Token, read_tokens};
use crate::messages::{MessageKind, Problem};
use crate::operand::{
    ByteRegister, Condition, IndexRegister, Operand, RegisterPair,
};
use crate::statement::parse_operands;

/// The register `A`.
pub const A: u64 = 1;
/// The register `B`.
pub const B: u64 = 1 << 1;
/// The register `C`.
pub const C: u64 = 1 << 2;
/// The register `D`.
pub const D: u64 = 1 << 3;
/// The register `E`.
pub const E: u64 = 1 << 4;
/// The register `H`.
pub const H: u64 = 1 << 5;
/// The register `L`.
pub const L: u64 = 1 << 6;
/// The carry.
pub const CARRY: u64 = 1 << 7;
/// Whether the result was 0.
pub const ZERO: u64 = 1 << 8;
/// The upper bit of the result.
pub const SIGN: u64 = 1 << 9;
/// Parity or overflow.
pub const PARITY: u64 = 1 << 10;
/// The flags that no jump can test. `DAA` uses them.
pub const OTHER_FLAGS: u64 = 1 << 11;
/// All flags.
pub const F: u64 = CARRY | ZERO | SIGN | PARITY | OTHER_FLAGS;
/// The upper half of `IX`.
pub const IXH: u64 = 1 << 12;
/// The lower half of `IX`.
pub const IXL: u64 = 1 << 13;
/// The upper half of `IY`.
pub const IYH: u64 = 1 << 14;
/// The lower half of `IY`.
pub const IYL: u64 = 1 << 15;
/// The lower half of `SP`.
pub const SP: u64 = 1 << 16;
/// The register `I`.
pub const INTERRUPT_PAGE: u64 = 1 << 17;
/// The register `R`.
pub const REFRESH: u64 = 1 << 18;
/// Whether interrupts are allowed, and their mode.
pub const INTERRUPTS: u64 = 1 << 19;
/// Everything in memory.
pub const MEMORY: u64 = 1 << 20;
/// Everything behind `IN` and `OUT`.
pub const PORTS: u64 = 1 << 21;
/// How far the second set, `A'` to `L'` and `F'`, is behind the first one.
pub const SECOND: u32 = 32;

/// All flags but the carry.
const F_WITHOUT_CARRY: u64 = F & !CARRY;
/// The registers that `EXX` exchanges.
const EXCHANGED: u64 = B | C | D | E | H | L;

/// Effects are what an instruction reads and changes, two sets of parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
    /// What the result depends on.
    pub reads: u64,
    /// What can be different afterwards.
    pub changes: u64,
}

/// Find the effects of an instruction in a text.
///
/// # Arguments
/// * `text` - The instruction, such as `LD A,(IX+1)`, without a label. Names
///   of constants and targets do not have to exist.
///
/// # Returns
/// Its effects.
///
/// # Errors
/// Fails if this is no instruction of the Z80.
pub fn find_effects(text: &str) -> Result<Effects, Problem> {
    let tokens = read_tokens(text.as_bytes())?;
    let build_problem = || {
        MessageKind::UnknownInstruction
            .describe(format!("the Z80 has no instruction {text}"))
    };
    let Some((Token::Name(name), rest)) = tokens.split_first() else {
        return Err(build_problem());
    };
    let name = name.to_ascii_uppercase();
    let operands = parse_operands(rest)?;
    // Only the encoder decides what exists, so nothing is said twice.
    if encode(&name, &operands).is_none() {
        return Err(build_problem());
    }
    let (reads, changes) = match &operands[..] {
        [] => list_plain_effects(&name),
        operands => list_operand_effects(&name, operands),
    };
    Ok(Effects { reads, changes })
}

/// List the effects of an instruction without operands.
///
/// # Arguments
/// * `name` - Its name, which exists.
///
/// # Returns
/// What it reads, and what it changes.
fn list_plain_effects(name: &str) -> (u64, u64) {
    const BC: u64 = B | C;
    const DE: u64 = D | E;
    const HL: u64 = H | L;
    const FIRST: u64 = A | F;
    match name {
        "RLCA" | "RRCA" => (A, A | CARRY | OTHER_FLAGS),
        "RLA" | "RRA" => (A | CARRY, A | CARRY | OTHER_FLAGS),
        "DAA" => (A | CARRY | OTHER_FLAGS, FIRST),
        "CPL" => (A, A | OTHER_FLAGS),
        "NEG" => (A, FIRST),
        "SCF" => (0, CARRY | OTHER_FLAGS),
        "CCF" => (CARRY, CARRY | OTHER_FLAGS),
        "RET" => (SP | MEMORY, SP),
        "RETN" | "RETI" => (SP | MEMORY | INTERRUPTS, SP | INTERRUPTS),
        "EXX" => {
            let both = EXCHANGED | EXCHANGED << SECOND;
            (both, both)
        }
        "DI" | "EI" => (0, INTERRUPTS),
        "RRD" | "RLD" => (A | HL | MEMORY, A | MEMORY | F_WITHOUT_CARRY),
        "LDI" | "LDD" | "LDIR" | "LDDR" => (
            BC | DE | HL | MEMORY,
            BC | DE | HL | MEMORY | PARITY | OTHER_FLAGS,
        ),
        "CPI" | "CPD" | "CPIR" | "CPDR" => {
            (A | BC | HL | MEMORY, BC | HL | F_WITHOUT_CARRY)
        }
        "INI" | "IND" | "INIR" | "INDR" => {
            (BC | HL | PORTS, B | HL | MEMORY | F)
        }
        "OUTI" | "OUTD" | "OTIR" | "OTDR" => {
            (BC | HL | MEMORY, B | HL | PORTS | F)
        }
        // NOP and HALT.
        _ => (0, 0),
    }
}

/// List the effects of an instruction with operands.
///
/// # Arguments
/// * `name` - Its name.
/// * `operands` - Its operands. The Z80 has this combination.
///
/// # Returns
/// What it reads, and what it changes.
fn list_operand_effects(name: &str, operands: &[Operand]) -> (u64, u64) {
    let first = &operands[0];
    let last = operands.last().unwrap_or(first);
    // What is needed to find something in memory is always read.
    let addresses = operands
        .iter()
        .fold(0, |sum, operand| sum | operand.get_address());
    let (first_part, last_part) = (first.get_parts(), last.get_parts());
    let (reads, changes) = match name {
        // It is the same afterwards.
        "LD" if first == last => (0, 0),
        "LD" => match last {
            // These two are the only LD with flags.
            Operand::InterruptRegister | Operand::RefreshRegister => {
                (last_part | INTERRUPTS, A | F_WITHOUT_CARRY)
            }
            _ => (last_part, first_part),
        },
        "PUSH" => (first_part | SP, SP | MEMORY),
        "POP" => (SP | MEMORY, first_part | SP),
        "EX" => (first_part | last_part, first_part | last_part),
        "ADD" | "ADC" | "SUB" | "SBC" | "AND" | "XOR" | "OR" | "CP" => {
            list_arithmetic_effects(name, operands)
        }
        "INC" | "DEC" => match first {
            Operand::Pair(_) | Operand::Index(_) => (first_part, first_part),
            _ => (first_part, first_part | F_WITHOUT_CARRY),
        },
        "JP" | "JR" | "DJNZ" | "CALL" | "RET" | "RST" => {
            let test = first.get_condition().map_or(0, get_flag);
            match name {
                "DJNZ" => (B, B),
                "CALL" | "RST" => (test | SP, SP | MEMORY),
                "RET" => (test | SP | MEMORY, SP),
                // JP (HL) goes to HL, and nothing in memory is read.
                "JP" if test == 0 => (first_part & !MEMORY | addresses, 0),
                _ => (test, 0),
            }
        }
        "IM" => (0, INTERRUPTS),
        "IN" => match last {
            // A is the upper half of the port.
            Operand::Memory(_) => (A | PORTS, A),
            _ => (PORTS, first_part | F_WITHOUT_CARRY),
        },
        "OUT" => match first {
            Operand::Memory(_) => (A, PORTS),
            _ => (last_part, PORTS),
        },
        "BIT" => (last_part, F_WITHOUT_CARRY),
        // Behind (IX+d) there can be a register that gets a copy.
        "RES" | "SET" => {
            let changed = operands[1].get_parts();
            (changed, changed | last_part)
        }
        // Shifts.
        _ => {
            let carry = if matches!(name, "RL" | "RR") {
                CARRY
            } else {
                0
            };
            (first_part | carry, first_part | last_part | F)
        }
    };
    (reads | addresses, changes)
}

/// List the effects of a calculation.
///
/// # Arguments
/// * `name` - Its name.
/// * `operands` - One or two operands. With one, the other is `A`.
///
/// # Returns
/// What it reads, and what it changes.
fn list_arithmetic_effects(name: &str, operands: &[Operand]) -> (u64, u64) {
    let (target, source) = match operands {
        [target, source] => (target.get_parts(), source.get_parts()),
        [source] => (A, source.get_parts()),
        _ => (0, 0),
    };
    let carry = if matches!(name, "ADC" | "SBC") {
        CARRY
    } else {
        0
    };
    let is_byte = target == A;
    let flags = if !is_byte && name == "ADD" {
        CARRY | OTHER_FLAGS
    } else {
        F
    };
    match name {
        // A value with itself: always the same result, or none.
        "SUB" | "XOR" if source == target => (0, target | flags),
        // The result is 0 or -1, and the carry stays as it was.
        "SBC" if source == target => (CARRY, target | F_WITHOUT_CARRY),
        "CP" if source == target => (0, flags),
        "AND" | "OR" if source == target => (target, flags),
        "CP" => (target | source, flags),
        _ => (target | source | carry, target | flags),
    }
}

/// Get the flag that a condition asks.
///
/// # Arguments
/// * `condition` - The condition.
///
/// # Returns
/// The flag.
fn get_flag(condition: Condition) -> u64 {
    match condition {
        Condition::NotZero | Condition::Zero => ZERO,
        Condition::NoCarry | Condition::Carry => CARRY,
        Condition::ParityOdd | Condition::ParityEven => PARITY,
        Condition::Positive | Condition::Negative => SIGN,
    }
}

impl Operand {
    /// Get what the operand consists of.
    ///
    /// # Returns
    /// The parts. 0 for a number or a condition.
    fn get_parts(&self) -> u64 {
        match self {
            Self::Byte(register) => register.get_part(),
            Self::IndexHalf(index, half) => {
                index.get_parts()
                    & match half {
                        ByteRegister::H => IXH | IYH,
                        _ => IXL | IYL,
                    }
            }
            Self::Pair(pair) => pair.get_parts(),
            Self::Index(index) => index.get_parts(),
            Self::SecondAccumulator => (A | F) << SECOND,
            Self::InterruptRegister => INTERRUPT_PAGE,
            Self::RefreshRegister => REFRESH,
            Self::PairMemory(_) | Self::IndexMemory(..) | Self::Memory(_) => {
                MEMORY
            }
            // IN F,(C) only sets the flags, as each IN with (C) does.
            Self::Flags | Self::PortC | Self::Condition(_) | Self::Value(_) => {
                0
            }
        }
    }

    /// Get what is needed to find the operand.
    ///
    /// # Returns
    /// The parts of its address.
    fn get_address(&self) -> u64 {
        match self {
            Self::PairMemory(pair) => pair.get_parts(),
            Self::IndexMemory(index, _) => index.get_parts(),
            Self::PortC => B | C,
            _ => 0,
        }
    }
}

impl ByteRegister {
    /// Get the part that the register is.
    ///
    /// # Returns
    /// The part.
    fn get_part(self) -> u64 {
        match self {
            Self::A => A,
            Self::B => B,
            Self::C => C,
            Self::D => D,
            Self::E => E,
            Self::H => H,
            Self::L => L,
        }
    }
}

impl RegisterPair {
    /// Get what the pair consists of.
    ///
    /// # Returns
    /// The parts.
    fn get_parts(self) -> u64 {
        match self {
            Self::Bc => B | C,
            Self::De => D | E,
            Self::Hl => H | L,
            Self::Sp => SP,
            Self::Af => A | F,
        }
    }
}

impl IndexRegister {
    /// Get what the register consists of.
    ///
    /// # Returns
    /// The parts.
    fn get_parts(self) -> u64 {
        match self {
            Self::Ix => IXH | IXL,
            Self::Iy => IYH | IYL,
        }
    }
}
