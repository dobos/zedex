//! Decoding opcodes into named instructions.
//!
//! This is the only place that knows the bit patterns of the Z80. Bits 6-7
//! of an opcode select a group, bits 3-5 (`middle`) and bits 0-2 (`low`)
//! select an operation, a register or a condition.

/// A byte register is one of the 8-bit registers named by opcodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ByteRegister {
    A,
    B,
    C,
    D,
    E,
    H,
    L,
}

/// An operand is a byte that an instruction reads or changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operand {
    /// A register.
    Register(ByteRegister),
    /// The byte at `(HL)`, `(IX+d)` or `(IY+d)`.
    Memory,
}

/// A register pair is one of the 16-bit registers named by opcodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RegisterPair {
    Af,
    Bc,
    De,
    /// HL, or IX or IY after a prefix.
    Hl,
    Sp,
}

/// A pointer tells where the address of a memory access comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointer {
    Bc,
    De,
    /// The word that follows the opcode.
    Immediate,
}

/// A condition decides whether a branch is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Condition {
    Always,
    NotZero,
    Zero,
    NoCarry,
    Carry,
    ParityOdd,
    ParityEven,
    Positive,
    Negative,
}

/// An accumulator operation combines A with a second byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccumulatorOperation {
    Add,
    AddWithCarry,
    Subtract,
    SubtractWithCarry,
    And,
    Xor,
    Or,
    Compare,
}

/// A shift operation moves the bits of a byte by one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShiftOperation {
    /// RLC: bit 7 moves to bit 0 and to carry.
    RotateLeft,
    /// RRC: bit 0 moves to bit 7 and to carry.
    RotateRight,
    /// RL: carry moves to bit 0, bit 7 to carry.
    RotateLeftThroughCarry,
    /// RR: carry moves to bit 7, bit 0 to carry.
    RotateRightThroughCarry,
    /// SLA: bit 0 becomes 0.
    ShiftLeft,
    /// SRA: bit 7 keeps its value.
    ShiftRightSigned,
    /// SLL: bit 0 becomes 1. Not documented by Zilog.
    ShiftLeftWithOne,
    /// SRL: bit 7 becomes 0.
    ShiftRight,
}

/// A bit operation is what an instruction with prefix `CB` does to a byte.
///
/// The masks have one bit set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BitOperation {
    Shift(ShiftOperation),
    /// BIT
    Test(u8),
    /// RES
    Reset(u8),
    /// SET
    Set(u8),
}

/// A block operation is the action a block instruction performs per byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockOperation {
    Copy,
    Search,
    Input,
    Output,
}

/// A direction tells how a block instruction moves through memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Up,
    Down,
}

/// An instruction is a decoded opcode without its operand bytes.
///
/// Opcodes after the prefix `CB` are decoded to a `BitOperation` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Instruction {
    /// NOP, and all opcodes without a meaning.
    DoNothing,
    /// HALT
    Halt,
    /// DI
    DisableInterrupts,
    /// EI
    EnableInterrupts,
    /// IM 0, IM 1, IM 2
    SetInterruptMode(u8),

    /// LD r,r'
    Load { target: Operand, source: Operand },
    /// LD r,n
    LoadImmediate(Operand),
    /// LD A,(BC) and similar
    LoadAccumulator(Pointer),
    /// LD (BC),A and similar
    StoreAccumulator(Pointer),
    /// LD A,I
    LoadFromInterruptRegister,
    /// LD A,R
    LoadFromRefreshRegister,
    /// LD I,A
    StoreInInterruptRegister,
    /// LD R,A
    StoreInRefreshRegister,

    /// LD rr,nn
    LoadPairImmediate(RegisterPair),
    /// LD rr,(nn)
    LoadPair(RegisterPair),
    /// LD (nn),rr
    StorePair(RegisterPair),
    /// LD SP,HL
    LoadStackPointer,
    /// PUSH rr
    Push(RegisterPair),
    /// POP rr
    Pop(RegisterPair),

    /// EX AF,AF'
    ExchangeAccumulators,
    /// EXX
    ExchangeRegisterSets,
    /// EX DE,HL
    ExchangeDeHl,
    /// EX (SP),HL
    ExchangeStackTop,

    /// ADD A,r and similar
    Combine(AccumulatorOperation, Operand),
    /// ADD A,n and similar
    CombineImmediate(AccumulatorOperation),
    /// INC r
    Increment(Operand),
    /// DEC r
    Decrement(Operand),
    /// RLCA, RRCA, RLA, RRA
    ShiftAccumulator(ShiftOperation),
    /// DAA
    AdjustDecimal,
    /// CPL
    Complement,
    /// NEG
    Negate,
    /// SCF
    SetCarry,
    /// CCF
    ComplementCarry,
    /// RLD
    RotateDigitsLeft,
    /// RRD
    RotateDigitsRight,

    /// INC rr
    IncrementPair(RegisterPair),
    /// DEC rr
    DecrementPair(RegisterPair),
    /// ADD HL,rr
    AddPair(RegisterPair),
    /// ADC HL,rr
    AddPairWithCarry(RegisterPair),
    /// SBC HL,rr
    SubtractPairWithCarry(RegisterPair),

    /// JP cc,nn
    Jump(Condition),
    /// JP (HL)
    JumpToIndex,
    /// JR cc,d
    JumpRelative(Condition),
    /// DJNZ d
    DecrementAndJump,
    /// CALL cc,nn
    Call(Condition),
    /// RET
    Return,
    /// RET cc. One T-state longer than `RET`.
    ReturnIf(Condition),
    /// RETN, RETI
    ReturnFromInterrupt,
    /// RST n
    Restart(u16),

    /// IN A,(n)
    InputImmediate,
    /// OUT (n),A
    OutputImmediate,
    /// IN r,(C). Without a register only the flags change.
    Input(Option<ByteRegister>),
    /// OUT (C),r. Without a register the value is 0.
    Output(Option<ByteRegister>),

    /// LDI, CPI, INI, OUTI and their variants
    Block {
        operation: BlockOperation,
        direction: Direction,
        is_repeated: bool,
    },
}

/// Instructions for all opcodes without a `CB` or `ED` prefix.
static BASIC_INSTRUCTIONS: [Instruction; 256] = {
    let mut table = [Instruction::DoNothing; 256];
    let mut opcode = 0;
    while opcode < 256 {
        table[opcode] = Instruction::decode_basic(opcode as u8);
        opcode += 1;
    }
    table
};

/// Instructions for all opcodes after the prefix `ED`.
static EXTENDED_INSTRUCTIONS: [Instruction; 256] = {
    let mut table = [Instruction::DoNothing; 256];
    let mut opcode = 0;
    while opcode < 256 {
        table[opcode] = Instruction::decode_extended(opcode as u8);
        opcode += 1;
    }
    table
};

impl Instruction {
    /// Find the instruction for an opcode without `CB` or `ED` prefix.
    ///
    /// # Arguments
    /// * `opcode` - The opcode. The CPU handles prefixes before this.
    ///
    /// # Returns
    /// The instruction.
    ///
    /// # Details
    /// The tables are filled by the compiler, so decoding costs one lookup.
    pub(crate) fn find_basic(opcode: u8) -> Self {
        BASIC_INSTRUCTIONS[usize::from(opcode)]
    }

    /// Find the instruction for an opcode after the prefix `ED`.
    ///
    /// # Arguments
    /// * `opcode` - The opcode after the prefix.
    ///
    /// # Returns
    /// The instruction.
    pub(crate) fn find_extended(opcode: u8) -> Self {
        EXTENDED_INSTRUCTIONS[usize::from(opcode)]
    }

    /// Decode an opcode that has no `CB` or `ED` prefix.
    ///
    /// # Arguments
    /// * `opcode` - The opcode. The CPU handles prefixes before this.
    ///
    /// # Returns
    /// The instruction.
    const fn decode_basic(opcode: u8) -> Self {
        let (middle, low) = split_opcode(opcode);
        match opcode >> 6 {
            0 => Self::decode_first_quarter(middle, low),
            1 if opcode == 0x76 => Self::Halt,
            1 => Self::Load {
                target: Operand::decode(middle),
                source: Operand::decode(low),
            },
            2 => Self::Combine(
                AccumulatorOperation::decode(middle),
                Operand::decode(low),
            ),
            _ => Self::decode_last_quarter(middle, low),
        }
    }

    /// Decode opcodes `00` to `3F`.
    ///
    /// # Arguments
    /// * `middle` - Bits 3 to 5 of the opcode.
    /// * `low` - Bits 0 to 2 of the opcode.
    ///
    /// # Returns
    /// The instruction.
    const fn decode_first_quarter(middle: u8, low: u8) -> Self {
        let pair = RegisterPair::decode(middle >> 1);
        let is_odd = middle & 1 != 0;
        match low {
            0 => match middle {
                0 => Self::DoNothing,
                1 => Self::ExchangeAccumulators,
                2 => Self::DecrementAndJump,
                3 => Self::JumpRelative(Condition::Always),
                _ => Self::JumpRelative(Condition::decode(middle - 4)),
            },
            1 if is_odd => Self::AddPair(pair),
            1 => Self::LoadPairImmediate(pair),
            2 => match middle {
                0 => Self::StoreAccumulator(Pointer::Bc),
                1 => Self::LoadAccumulator(Pointer::Bc),
                2 => Self::StoreAccumulator(Pointer::De),
                3 => Self::LoadAccumulator(Pointer::De),
                4 => Self::StorePair(RegisterPair::Hl),
                5 => Self::LoadPair(RegisterPair::Hl),
                6 => Self::StoreAccumulator(Pointer::Immediate),
                _ => Self::LoadAccumulator(Pointer::Immediate),
            },
            3 if is_odd => Self::DecrementPair(pair),
            3 => Self::IncrementPair(pair),
            4 => Self::Increment(Operand::decode(middle)),
            5 => Self::Decrement(Operand::decode(middle)),
            6 => Self::LoadImmediate(Operand::decode(middle)),
            _ => match middle {
                4 => Self::AdjustDecimal,
                5 => Self::Complement,
                6 => Self::SetCarry,
                7 => Self::ComplementCarry,
                _ => Self::ShiftAccumulator(ShiftOperation::decode(middle)),
            },
        }
    }

    /// Decode opcodes `C0` to `FF`.
    ///
    /// # Arguments
    /// * `middle` - Bits 3 to 5 of the opcode.
    /// * `low` - Bits 0 to 2 of the opcode.
    ///
    /// # Returns
    /// The instruction.
    const fn decode_last_quarter(middle: u8, low: u8) -> Self {
        // PUSH and POP can name AF; other instructions have SP in its place.
        let stack_pair = match RegisterPair::decode(middle >> 1) {
            RegisterPair::Sp => RegisterPair::Af,
            pair => pair,
        };
        match low {
            0 => Self::ReturnIf(Condition::decode(middle)),
            1 => match middle {
                1 => Self::Return,
                3 => Self::ExchangeRegisterSets,
                5 => Self::JumpToIndex,
                7 => Self::LoadStackPointer,
                _ => Self::Pop(stack_pair),
            },
            2 => Self::Jump(Condition::decode(middle)),
            3 => match middle {
                0 => Self::Jump(Condition::Always),
                1 => Self::DoNothing, // prefix CB
                2 => Self::OutputImmediate,
                3 => Self::InputImmediate,
                4 => Self::ExchangeStackTop,
                5 => Self::ExchangeDeHl,
                6 => Self::DisableInterrupts,
                _ => Self::EnableInterrupts,
            },
            4 => Self::Call(Condition::decode(middle)),
            5 => match middle {
                1 => Self::Call(Condition::Always),
                3 | 5 | 7 => Self::DoNothing, // prefixes DD, ED and FD
                _ => Self::Push(stack_pair),
            },
            6 => Self::CombineImmediate(AccumulatorOperation::decode(middle)),
            _ => Self::Restart(middle as u16 * 8),
        }
    }

    /// Decode an opcode after the prefix `CB`.
    ///
    /// # Arguments
    /// * `opcode` - The opcode after the prefix.
    ///
    /// # Returns
    /// The operation and the byte it works on.
    pub(crate) const fn decode_bit(opcode: u8) -> (BitOperation, Operand) {
        let (middle, low) = split_opcode(opcode);
        let operand = Operand::decode(low);
        let mask = 1 << middle;
        let operation = match opcode >> 6 {
            0 => BitOperation::Shift(ShiftOperation::decode(middle)),
            1 => BitOperation::Test(mask),
            2 => BitOperation::Reset(mask),
            _ => BitOperation::Set(mask),
        };
        (operation, operand)
    }

    /// Decode an opcode after the prefix `ED`.
    ///
    /// # Arguments
    /// * `opcode` - The opcode after the prefix.
    ///
    /// # Returns
    /// The instruction.
    const fn decode_extended(opcode: u8) -> Self {
        let (middle, low) = split_opcode(opcode);
        match opcode >> 6 {
            1 => Self::decode_extended_group(middle, low),
            2 if middle >= 4 && low <= 3 => Self::Block {
                operation: match low {
                    0 => BlockOperation::Copy,
                    1 => BlockOperation::Search,
                    2 => BlockOperation::Input,
                    _ => BlockOperation::Output,
                },
                direction: match middle & 1 {
                    0 => Direction::Up,
                    _ => Direction::Down,
                },
                is_repeated: middle >= 6,
            },
            _ => Self::DoNothing,
        }
    }

    /// Decode opcodes `ED 40` to `ED 7F`.
    ///
    /// # Arguments
    /// * `middle` - Bits 3 to 5 of the opcode.
    /// * `low` - Bits 0 to 2 of the opcode.
    ///
    /// # Returns
    /// The instruction.
    const fn decode_extended_group(middle: u8, low: u8) -> Self {
        let pair = RegisterPair::decode(middle >> 1);
        let is_odd = middle & 1 != 0;
        let register = match Operand::decode(middle) {
            Operand::Register(register) => Some(register),
            Operand::Memory => None,
        };
        match low {
            0 => Self::Input(register),
            1 => Self::Output(register),
            2 if is_odd => Self::AddPairWithCarry(pair),
            2 => Self::SubtractPairWithCarry(pair),
            3 if is_odd => Self::LoadPair(pair),
            3 => Self::StorePair(pair),
            4 => Self::Negate,
            5 => Self::ReturnFromInterrupt,
            6 => Self::SetInterruptMode(match middle & 3 {
                2 => 1,
                3 => 2,
                _ => 0,
            }),
            _ => match middle {
                0 => Self::StoreInInterruptRegister,
                1 => Self::StoreInRefreshRegister,
                2 => Self::LoadFromInterruptRegister,
                3 => Self::LoadFromRefreshRegister,
                4 => Self::RotateDigitsRight,
                5 => Self::RotateDigitsLeft,
                _ => Self::DoNothing,
            },
        }
    }
}

impl Operand {
    /// Decode a 3-bit operand number.
    ///
    /// # Arguments
    /// * `bits` - Number from 0 to 7.
    ///
    /// # Returns
    /// The operand.
    const fn decode(bits: u8) -> Self {
        Self::Register(match bits {
            0 => ByteRegister::B,
            1 => ByteRegister::C,
            2 => ByteRegister::D,
            3 => ByteRegister::E,
            4 => ByteRegister::H,
            5 => ByteRegister::L,
            6 => return Self::Memory,
            _ => ByteRegister::A,
        })
    }
}

impl RegisterPair {
    /// Decode a 2-bit register pair number.
    ///
    /// # Arguments
    /// * `bits` - Number from 0 to 3.
    ///
    /// # Returns
    /// The register pair.
    const fn decode(bits: u8) -> Self {
        match bits {
            0 => Self::Bc,
            1 => Self::De,
            2 => Self::Hl,
            _ => Self::Sp,
        }
    }
}

impl Condition {
    /// Decode a 3-bit condition number.
    ///
    /// # Arguments
    /// * `bits` - Number from 0 to 7.
    ///
    /// # Returns
    /// The condition.
    const fn decode(bits: u8) -> Self {
        match bits {
            0 => Self::NotZero,
            1 => Self::Zero,
            2 => Self::NoCarry,
            3 => Self::Carry,
            4 => Self::ParityOdd,
            5 => Self::ParityEven,
            6 => Self::Positive,
            _ => Self::Negative,
        }
    }
}

impl AccumulatorOperation {
    /// Decode a 3-bit operation number.
    ///
    /// # Arguments
    /// * `bits` - Number from 0 to 7.
    ///
    /// # Returns
    /// The operation.
    const fn decode(bits: u8) -> Self {
        match bits {
            0 => Self::Add,
            1 => Self::AddWithCarry,
            2 => Self::Subtract,
            3 => Self::SubtractWithCarry,
            4 => Self::And,
            5 => Self::Xor,
            6 => Self::Or,
            _ => Self::Compare,
        }
    }
}

impl ShiftOperation {
    /// Decode a 3-bit operation number.
    ///
    /// # Arguments
    /// * `bits` - Number from 0 to 7.
    ///
    /// # Returns
    /// The operation.
    const fn decode(bits: u8) -> Self {
        match bits {
            0 => Self::RotateLeft,
            1 => Self::RotateRight,
            2 => Self::RotateLeftThroughCarry,
            3 => Self::RotateRightThroughCarry,
            4 => Self::ShiftLeft,
            5 => Self::ShiftRightSigned,
            6 => Self::ShiftLeftWithOne,
            _ => Self::ShiftRight,
        }
    }
}

/// Split the lower six bits of an opcode.
///
/// # Arguments
/// * `opcode` - The opcode.
///
/// # Returns
/// Bits 3 to 5 and bits 0 to 2.
const fn split_opcode(opcode: u8) -> (u8, u8) {
    ((opcode >> 3) & 7, opcode & 7)
}
