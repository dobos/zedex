//! Machine code of all instructions.

use crate::expression::Expression;
use crate::messages::{MessageKind, Problem};
use crate::operand::{
    ByteRegister, Condition, IndexRegister, Operand, RegisterPair,
};

/// A part of an instruction or of data is one or more bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A byte that is already known.
    Code(u8),
    /// A byte or word that is calculated when all names are known.
    Value(ValueKind, Expression),
}

/// A value kind tells how a value becomes bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    /// One byte, with or without a sign.
    Byte,
    /// Two bytes, low byte first.
    Word,
    /// The offset in `(IX+5)`.
    Offset,
    /// The target of a relative jump, stored as a distance.
    Distance,
    /// The number of a bit, added to this code.
    BitNumber(u8),
    /// The address of `RST`, added to the code.
    Restart,
    /// The number of `IM`, which selects the code.
    InterruptMode,
    /// The 0 in `OUT (C),0`, which is part of the code.
    Zero,
}

/// Instructions without operands.
const PLAIN_INSTRUCTIONS: [(&str, &[u8]); 35] = [
    ("NOP", &[0x00]),
    ("RLCA", &[0x07]),
    ("RRCA", &[0x0F]),
    ("RLA", &[0x17]),
    ("RRA", &[0x1F]),
    ("DAA", &[0x27]),
    ("CPL", &[0x2F]),
    ("SCF", &[0x37]),
    ("CCF", &[0x3F]),
    ("HALT", &[0x76]),
    ("RET", &[0xC9]),
    ("EXX", &[0xD9]),
    ("DI", &[0xF3]),
    ("EI", &[0xFB]),
    ("NEG", &[0xED, 0x44]),
    ("RETN", &[0xED, 0x45]),
    ("RETI", &[0xED, 0x4D]),
    ("RRD", &[0xED, 0x67]),
    ("RLD", &[0xED, 0x6F]),
    ("LDI", &[0xED, 0xA0]),
    ("CPI", &[0xED, 0xA1]),
    ("INI", &[0xED, 0xA2]),
    ("OUTI", &[0xED, 0xA3]),
    ("LDD", &[0xED, 0xA8]),
    ("CPD", &[0xED, 0xA9]),
    ("IND", &[0xED, 0xAA]),
    ("OUTD", &[0xED, 0xAB]),
    ("LDIR", &[0xED, 0xB0]),
    ("CPIR", &[0xED, 0xB1]),
    ("INIR", &[0xED, 0xB2]),
    ("OTIR", &[0xED, 0xB3]),
    ("LDDR", &[0xED, 0xB8]),
    ("CPDR", &[0xED, 0xB9]),
    ("INDR", &[0xED, 0xBA]),
    ("OTDR", &[0xED, 0xBB]),
];

/// Instructions that have operands.
const OPERAND_INSTRUCTIONS: [&str; 34] = [
    "LD", "PUSH", "POP", "EX", "ADD", "ADC", "SUB", "SBC", "AND", "XOR", "OR",
    "CP", "INC", "DEC", "JP", "JR", "DJNZ", "CALL", "RET", "RST", "IM", "IN",
    "OUT", "RLC", "RRC", "RL", "RR", "SLA", "SRA", "SLL", "SRL", "BIT", "RES",
    "SET",
];

/// Check whether an instruction exists.
///
/// # Arguments
/// * `name` - Name in upper case.
///
/// # Returns
/// True if it exists with some operands.
pub fn is_instruction(name: &str) -> bool {
    OPERAND_INSTRUCTIONS.contains(&name) || find_plain(name).is_some()
}

/// Find the code of an instruction without operands.
///
/// # Arguments
/// * `name` - Name in upper case.
///
/// # Returns
/// The code, or nothing if there is no such instruction.
fn find_plain(name: &str) -> Option<&'static [u8]> {
    PLAIN_INSTRUCTIONS
        .iter()
        .find(|(text, _)| *text == name)
        .map(|(_, code)| *code)
}

impl ByteRegister {
    /// Get the number of the register in an instruction.
    ///
    /// # Returns
    /// The number, 0 to 7 without 6, which stands for `(HL)`.
    fn get_code(self) -> u8 {
        match self {
            Self::B => 0,
            Self::C => 1,
            Self::D => 2,
            Self::E => 3,
            Self::H => 4,
            Self::L => 5,
            Self::A => 7,
        }
    }
}

impl RegisterPair {
    /// Get the number of the pair in most instructions.
    ///
    /// # Returns
    /// The number, or nothing for `AF`, which only `PUSH` and `POP` know.
    fn get_code(self) -> Option<u8> {
        match self {
            Self::Bc => Some(0),
            Self::De => Some(1),
            Self::Hl => Some(2),
            Self::Sp => Some(3),
            Self::Af => None,
        }
    }

    /// Get the number of the pair in `PUSH` and `POP`.
    ///
    /// # Returns
    /// The number, or nothing for `SP`.
    fn get_stack_code(self) -> Option<u8> {
        match self {
            Self::Af => Some(3),
            Self::Sp => None,
            _ => self.get_code(),
        }
    }
}

impl IndexRegister {
    /// Get the byte that replaces `HL` by this register.
    ///
    /// # Returns
    /// The first byte of the instruction.
    fn get_prefix(self) -> u8 {
        match self {
            Self::Ix => 0xDD,
            Self::Iy => 0xFD,
        }
    }
}

impl Condition {
    /// Get the number of the condition in an instruction.
    ///
    /// # Returns
    /// The number, 0 to 7.
    fn get_code(self) -> u8 {
        match self {
            Self::NotZero => 0,
            Self::Zero => 1,
            Self::NoCarry => 2,
            Self::Carry => 3,
            Self::ParityOdd => 4,
            Self::ParityEven => 5,
            Self::Positive => 6,
            Self::Negative => 7,
        }
    }
}

/// Code of `(HL)` where instructions have the number of a register.
const MEMORY_CODE: u8 = 6;

/// A byte source is a register or memory that most 8-bit instructions accept.
struct ByteSource {
    /// First byte for `IX` or `IY`.
    prefix: Option<u8>,
    /// Number of the register, or `MEMORY_CODE`.
    code: u8,
    /// Offset for `IX` or `IY`.
    offset: Option<Expression>,
}

impl ByteSource {
    /// Create a byte source from an operand.
    ///
    /// # Arguments
    /// * `operand` - The operand.
    ///
    /// # Returns
    /// The source, or nothing if the operand is something else.
    fn from_operand(operand: &Operand) -> Option<Self> {
        let (prefix, code, offset) = match operand {
            Operand::Byte(register) => (None, register.get_code(), None),
            Operand::IndexHalf(index, half) => {
                (Some(index.get_prefix()), half.get_code(), None)
            }
            Operand::PairMemory(RegisterPair::Hl) => (None, MEMORY_CODE, None),
            Operand::IndexMemory(index, offset) => {
                let offset = offset.clone().unwrap_or(Expression::Number(0));
                (Some(index.get_prefix()), MEMORY_CODE, Some(offset))
            }
            _ => return None,
        };
        Some(Self {
            prefix,
            code,
            offset,
        })
    }

    /// Build an instruction with this source.
    ///
    /// # Arguments
    /// * `opcode` - Its code, already with the number of the register.
    ///
    /// # Returns
    /// The parts of the instruction.
    fn build(self, opcode: u8) -> Vec<Part> {
        let mut parts: Vec<Part> =
            self.prefix.map(Part::Code).into_iter().collect();
        parts.push(Part::Code(opcode));
        let offset = self.offset;
        parts.extend(offset.map(|value| Part::Value(ValueKind::Offset, value)));
        parts
    }
}

/// Build an instruction from fixed bytes.
///
/// # Arguments
/// * `code` - The bytes.
///
/// # Returns
/// The parts of the instruction.
fn build_code(code: &[u8]) -> Vec<Part> {
    code.iter().map(|byte| Part::Code(*byte)).collect()
}

/// Build an instruction from fixed bytes and a value behind them.
///
/// # Arguments
/// * `code` - The bytes.
/// * `kind` - How the value is stored.
/// * `value` - The value.
///
/// # Returns
/// The parts of the instruction.
fn build_with_value(
    code: &[u8],
    kind: ValueKind,
    value: &Expression,
) -> Vec<Part> {
    let mut parts = build_code(code);
    parts.push(Part::Value(kind, value.clone()));
    parts
}

/// Translate an instruction into machine code.
///
/// # Arguments
/// * `name` - Name in upper case.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
pub fn encode(name: &str, operands: &[Operand]) -> Option<Vec<Part>> {
    if operands.is_empty() {
        return find_plain(name).map(build_code);
    }
    match name {
        "LD" => encode_load(operands),
        "PUSH" => encode_stack(0xC5, operands),
        "POP" => encode_stack(0xC1, operands),
        "EX" => encode_exchange(operands),
        "ADD" | "ADC" | "SBC" => encode_pair_arithmetic(name, operands)
            .or_else(|| encode_arithmetic(name, operands)),
        "SUB" | "AND" | "XOR" | "OR" | "CP" => {
            encode_arithmetic(name, operands)
        }
        "INC" => encode_count(0x04, 0x03, operands),
        "DEC" => encode_count(0x05, 0x0B, operands),
        "JP" | "JR" | "DJNZ" | "CALL" | "RET" | "RST" => {
            encode_jump(name, operands)
        }
        "IM" => match operands {
            [Operand::Value(mode)] => {
                let kind = ValueKind::InterruptMode;
                Some(build_with_value(&[0xED], kind, mode))
            }
            _ => None,
        },
        "IN" | "OUT" => encode_port(name, operands),
        "BIT" | "RES" | "SET" => encode_bit(name, operands),
        _ => encode_shift(name, operands),
    }
}

/// Translate `LD`.
///
/// # Arguments
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_load(operands: &[Operand]) -> Option<Vec<Part>> {
    use Operand as O;
    use RegisterPair as P;
    const A: Operand = Operand::Byte(ByteRegister::A);
    let [target, source] = operands else {
        return None;
    };
    let word = |code: &[u8], value| {
        Some(build_with_value(code, ValueKind::Word, value))
    };
    match (target, source) {
        (&A, O::InterruptRegister) => Some(build_code(&[0xED, 0x57])),
        (&A, O::RefreshRegister) => Some(build_code(&[0xED, 0x5F])),
        (O::InterruptRegister, &A) => Some(build_code(&[0xED, 0x47])),
        (O::RefreshRegister, &A) => Some(build_code(&[0xED, 0x4F])),

        (&A, O::PairMemory(P::Bc)) => Some(build_code(&[0x0A])),
        (&A, O::PairMemory(P::De)) => Some(build_code(&[0x1A])),
        (O::PairMemory(P::Bc), &A) => Some(build_code(&[0x02])),
        (O::PairMemory(P::De), &A) => Some(build_code(&[0x12])),
        (&A, O::Memory(address)) => word(&[0x3A], address),
        (O::Memory(address), &A) => word(&[0x32], address),

        (O::Pair(P::Hl), O::Memory(address)) => word(&[0x2A], address),
        (O::Memory(address), O::Pair(P::Hl)) => word(&[0x22], address),
        (O::Pair(pair), O::Memory(address)) => {
            word(&[0xED, 0x4B | pair.get_code()? << 4], address)
        }
        (O::Memory(address), O::Pair(pair)) => {
            word(&[0xED, 0x43 | pair.get_code()? << 4], address)
        }
        (O::Pair(pair), O::Value(value)) => {
            word(&[0x01 | pair.get_code()? << 4], value)
        }
        (O::Pair(P::Sp), O::Pair(P::Hl)) => Some(build_code(&[0xF9])),

        (O::Index(index), O::Value(value)) => {
            word(&[index.get_prefix(), 0x21], value)
        }
        (O::Index(index), O::Memory(address)) => {
            word(&[index.get_prefix(), 0x2A], address)
        }
        (O::Memory(address), O::Index(index)) => {
            word(&[index.get_prefix(), 0x22], address)
        }
        (O::Pair(P::Sp), O::Index(index)) => {
            Some(build_code(&[index.get_prefix(), 0xF9]))
        }

        (_, O::Value(value)) => {
            let target = ByteSource::from_operand(target)?;
            let opcode = 0x06 | target.code << 3;
            let mut parts = target.build(opcode);
            parts.push(Part::Value(ValueKind::Byte, value.clone()));
            Some(parts)
        }
        _ => encode_byte_load(target, source),
    }
}

/// Translate `LD` between registers, or between a register and `(HL)`.
///
/// # Arguments
/// * `target` - The first operand.
/// * `source` - The second operand.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
///
/// # Details
/// `DD` in front changes `H` and `L` on both sides, or `(HL)` alone if there
/// is one. So `LD IXH,L` and `LD IXH,(HL)` do not exist, but `LD H,(IX+1)`
/// does.
fn encode_byte_load(target: &Operand, source: &Operand) -> Option<Vec<Part>> {
    let target = ByteSource::from_operand(target)?;
    let source = ByteSource::from_operand(source)?;
    let opcode = 0x40 | target.code << 3 | source.code;
    let is_half = |side: &ByteSource| matches!(side.code, 4 | 5);
    match (target.code == MEMORY_CODE, source.code == MEMORY_CODE) {
        (true, true) => None,
        (true, false) if source.prefix.is_none() => Some(target.build(opcode)),
        (false, true) if target.prefix.is_none() => Some(source.build(opcode)),
        (false, false) if target.prefix == source.prefix => {
            Some(target.build(opcode))
        }
        (false, false) if source.prefix.is_none() && !is_half(&source) => {
            Some(target.build(opcode))
        }
        (false, false) if target.prefix.is_none() && !is_half(&target) => {
            Some(source.build(opcode))
        }
        _ => None,
    }
}

/// Translate `PUSH` or `POP`.
///
/// # Arguments
/// * `code` - Code of the instruction for `BC`.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_stack(code: u8, operands: &[Operand]) -> Option<Vec<Part>> {
    match operands {
        [Operand::Pair(pair)] => {
            Some(build_code(&[code | pair.get_stack_code()? << 4]))
        }
        [Operand::Index(index)] => {
            Some(build_code(&[index.get_prefix(), code | 0x20]))
        }
        _ => None,
    }
}

/// Translate `EX`.
///
/// # Arguments
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_exchange(operands: &[Operand]) -> Option<Vec<Part>> {
    use Operand as O;
    use RegisterPair as P;
    match operands {
        [O::Pair(P::Af), O::SecondAccumulator] => Some(build_code(&[0x08])),
        [O::Pair(P::De), O::Pair(P::Hl)] => Some(build_code(&[0xEB])),
        [O::PairMemory(P::Sp), O::Pair(P::Hl)] => Some(build_code(&[0xE3])),
        [O::PairMemory(P::Sp), O::Index(index)] => {
            Some(build_code(&[index.get_prefix(), 0xE3]))
        }
        _ => None,
    }
}

/// Translate `ADD`, `ADC` or `SBC` with 16 bits.
///
/// # Arguments
/// * `name` - The instruction.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_pair_arithmetic(
    name: &str,
    operands: &[Operand],
) -> Option<Vec<Part>> {
    use Operand as O;
    match (name, operands) {
        ("ADD", [O::Pair(RegisterPair::Hl), O::Pair(pair)]) => {
            Some(build_code(&[0x09 | pair.get_code()? << 4]))
        }
        ("ADC", [O::Pair(RegisterPair::Hl), O::Pair(pair)]) => {
            Some(build_code(&[0xED, 0x4A | pair.get_code()? << 4]))
        }
        ("SBC", [O::Pair(RegisterPair::Hl), O::Pair(pair)]) => {
            Some(build_code(&[0xED, 0x42 | pair.get_code()? << 4]))
        }
        ("ADD", [O::Index(index), O::Index(source)]) if index == source => {
            Some(build_code(&[index.get_prefix(), 0x29]))
        }
        ("ADD", [O::Index(index), O::Pair(pair)])
            if *pair != RegisterPair::Hl =>
        {
            let code = 0x09 | pair.get_code()? << 4;
            Some(build_code(&[index.get_prefix(), code]))
        }
        _ => None,
    }
}

/// Translate 8-bit arithmetic and logic.
///
/// # Arguments
/// * `name` - The instruction.
/// * `operands` - The operands. `A` in front can be left out or added.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_arithmetic(name: &str, operands: &[Operand]) -> Option<Vec<Part>> {
    let number = match name {
        "ADD" => 0,
        "ADC" => 1,
        "SUB" => 2,
        "SBC" => 3,
        "AND" => 4,
        "XOR" => 5,
        "OR" => 6,
        "CP" => 7,
        _ => return None,
    };
    let source = match operands {
        [source] | [Operand::Byte(ByteRegister::A), source] => source,
        _ => return None,
    };
    if let Operand::Value(value) = source {
        let code = 0xC6 | number << 3;
        return Some(build_with_value(&[code], ValueKind::Byte, value));
    }
    let source = ByteSource::from_operand(source)?;
    let opcode = 0x80 | number << 3 | source.code;
    Some(source.build(opcode))
}

/// Translate `INC` or `DEC`.
///
/// # Arguments
/// * `byte_code` - Code of the instruction for `B`.
/// * `pair_code` - Code of the instruction for `BC`.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_count(
    byte_code: u8,
    pair_code: u8,
    operands: &[Operand],
) -> Option<Vec<Part>> {
    match operands {
        [Operand::Pair(pair)] => {
            Some(build_code(&[pair_code | pair.get_code()? << 4]))
        }
        [Operand::Index(index)] => {
            Some(build_code(&[index.get_prefix(), pair_code | 0x20]))
        }
        [operand] => {
            let source = ByteSource::from_operand(operand)?;
            let opcode = byte_code | source.code << 3;
            Some(source.build(opcode))
        }
        _ => None,
    }
}

/// Translate jumps, calls and returns.
///
/// # Arguments
/// * `name` - The instruction.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_jump(name: &str, operands: &[Operand]) -> Option<Vec<Part>> {
    use Operand as O;
    use RegisterPair as P;
    let build =
        |code, kind, value| Some(build_with_value(&[code], kind, value));
    match (name, operands) {
        ("JP", [O::PairMemory(P::Hl) | O::Pair(P::Hl)]) => {
            Some(build_code(&[0xE9]))
        }
        ("JP", [O::IndexMemory(index, None) | O::Index(index)]) => {
            Some(build_code(&[index.get_prefix(), 0xE9]))
        }
        ("JP", [O::Value(target)]) => build(0xC3, ValueKind::Word, target),
        ("CALL", [O::Value(target)]) => build(0xCD, ValueKind::Word, target),
        ("JR", [O::Value(target)]) => build(0x18, ValueKind::Distance, target),
        ("DJNZ", [O::Value(target)]) => {
            build(0x10, ValueKind::Distance, target)
        }
        ("RST", [O::Value(target)]) => {
            Some(vec![Part::Value(ValueKind::Restart, target.clone())])
        }
        ("RET", [condition]) => {
            let condition = condition.get_condition()?.get_code();
            Some(build_code(&[0xC0 | condition << 3]))
        }
        (_, [condition, O::Value(target)]) => {
            let condition = condition.get_condition()?.get_code();
            match name {
                "JP" => build(0xC2 | condition << 3, ValueKind::Word, target),
                "CALL" => build(0xC4 | condition << 3, ValueKind::Word, target),
                "JR" if condition < 4 => {
                    build(0x20 | condition << 3, ValueKind::Distance, target)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Translate `IN` or `OUT`.
///
/// # Arguments
/// * `name` - The instruction.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_port(name: &str, operands: &[Operand]) -> Option<Vec<Part>> {
    use Operand as O;
    const A: Operand = Operand::Byte(ByteRegister::A);
    match (name, operands) {
        ("IN", [A, O::Memory(port)]) => {
            Some(build_with_value(&[0xDB], ValueKind::Byte, port))
        }
        ("OUT", [O::Memory(port), A]) => {
            Some(build_with_value(&[0xD3], ValueKind::Byte, port))
        }
        ("IN", [O::Byte(register), O::PortC]) => {
            Some(build_code(&[0xED, 0x40 | register.get_code() << 3]))
        }
        ("OUT", [O::PortC, O::Byte(register)]) => {
            Some(build_code(&[0xED, 0x41 | register.get_code() << 3]))
        }
        ("IN", [O::Flags, O::PortC]) => Some(build_code(&[0xED, 0x70])),
        ("OUT", [O::PortC, O::Value(value)]) => {
            Some(build_with_value(&[0xED], ValueKind::Zero, value))
        }
        _ => None,
    }
}

/// Translate shifts and rotations.
///
/// # Arguments
/// * `name` - The instruction.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_shift(name: &str, operands: &[Operand]) -> Option<Vec<Part>> {
    let names = ["RLC", "RRC", "RL", "RR", "SLA", "SRA", "SLL", "SRL"];
    let number = names.iter().position(|text| *text == name)?;
    encode_prefixed(operands, |code| Part::Code((number as u8) << 3 | code))
}

/// Translate `BIT`, `RES` or `SET`.
///
/// # Arguments
/// * `name` - The instruction.
/// * `operands` - The operands.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_bit(name: &str, operands: &[Operand]) -> Option<Vec<Part>> {
    let base = match name {
        "BIT" if operands.len() == 2 => 0x40,
        "RES" => 0x80,
        "SET" => 0xC0,
        _ => return None,
    };
    let (Operand::Value(bit), operands) = operands.split_first()? else {
        return None;
    };
    encode_prefixed(operands, |code| {
        Part::Value(ValueKind::BitNumber(base | code), bit.clone())
    })
}

/// Build an instruction that begins with `CB`.
///
/// # Arguments
/// * `operands` - A register or memory. Behind `(IX+d)` there can be a
///   register that receives a copy of the result.
/// * `build_opcode` - Function that builds the last byte from the number of
///   the register.
///
/// # Returns
/// The parts, or nothing if the Z80 has no such combination.
fn encode_prefixed(
    operands: &[Operand],
    build_opcode: impl Fn(u8) -> Part,
) -> Option<Vec<Part>> {
    let (operand, copy) = operands.split_first()?;
    let source = ByteSource::from_operand(operand)?;
    let code = match copy {
        [] => source.code,
        [Operand::Byte(register)] if source.offset.is_some() => {
            register.get_code()
        }
        _ => return None,
    };
    match (source.prefix, source.offset) {
        (None, _) => Some(vec![Part::Code(0xCB), build_opcode(code)]),
        (Some(prefix), Some(offset)) => Some(vec![
            Part::Code(prefix),
            Part::Code(0xCB),
            Part::Value(ValueKind::Offset, offset),
            build_opcode(code),
        ]),
        (Some(_), None) => None,
    }
}

impl Part {
    /// Get the size.
    ///
    /// # Returns
    /// The number of bytes.
    pub fn get_size(&self) -> usize {
        match self {
            Self::Value(ValueKind::Word, _) => 2,
            _ => 1,
        }
    }
}

impl ValueKind {
    /// Turn a value into bytes.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// The bytes.
    ///
    /// # Errors
    /// Fails if the value does not fit.
    pub fn encode_value(
        self,
        value: i32,
        address: i32,
    ) -> Result<Vec<u8>, Problem> {
        let check = |first: i32, last: i32, what: &str| {
            if (first..=last).contains(&value) {
                return Ok(value);
            }
            Err(MessageKind::ValueOutOfRange
                .describe(format!("{value} is not {what}, {first} to {last}")))
        };
        let byte = match self {
            Self::Word => {
                let value = check(-0x8000, 0xFFFF, "a word")?;
                return Ok((value as u16).to_le_bytes().to_vec());
            }
            Self::Byte => check(-0x80, 0xFF, "a byte")? as u8,
            Self::Offset => check(-0x80, 0x7F, "a possible offset")? as u8,
            Self::Distance => {
                // The CPU counts from the end of the instruction.
                let distance = value - (address + 2);
                i8::try_from(distance).map_err(|_| {
                    MessageKind::JumpTooFar.describe(format!(
                        "the jump is too far: {distance} bytes, possible \
                         are -128 to 127"
                    ))
                })? as u8
            }
            Self::BitNumber(code) => {
                code | (check(0, 7, "the number of a bit")? as u8) << 3
            }
            Self::Restart => match value {
                0..=0x38 if value % 8 == 0 => 0xC7 | value as u8,
                _ => {
                    return Err(MessageKind::WrongRestart.describe(format!(
                        "RST cannot call 0x{value:X}, only 0, 8, 0x10 to \
                         0x38 in steps of 8"
                    )));
                }
            },
            Self::InterruptMode => {
                [0x46, 0x56, 0x5E][check(0, 2, "an interrupt mode")? as usize]
            }
            Self::Zero => match value {
                0 => 0x71,
                _ => {
                    return Err(MessageKind::WrongPortValue
                        .describe("OUT (C) can only send 0"));
                }
            },
        };
        Ok(vec![byte])
    }
}
