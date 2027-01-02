//! Z80 instructions, as the generator writes them.
//!
//! An instruction is an operation with up to two operands, in the order of
//! the assembler: in `LD A,(IX-3)`, the first one is changed. They are kept in
//! parts and not as text, so that later stages can ask what an instruction
//! does.
//!
//! Between them are labels and *notes*. A note is a comment, which says which
//! step the instructions behind it belong to. A *claim* says what a register
//! must hold at this place. Only the `verifier` reads it.

use super::frame::Frame;
use crate::intermediate::Value;
use crate::messages::Place;
use std::fmt::{self, Display, Formatter};

/// How many columns a note has before the line of the source.
const LINE_COLUMN: usize = 39;
/// How many labels of a table are in one line.
const TABLE_WIDTH: usize = 4;
/// What the macro for a `naked inline` function has in front of its name. So it
/// is never the name of an instruction.
pub const INSERTION_START: &str = "inline_";

/// A register name says which register an operand is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterName {
    /// 8 bits, where most calculations are.
    A,
    /// 8 bits.
    B,
    /// 8 bits.
    C,
    /// 8 bits.
    D,
    /// 8 bits.
    E,
    /// 8 bits.
    H,
    /// 8 bits.
    L,
    /// `A` and the flags.
    AF,
    /// `B` and `C`.
    BC,
    /// `D` and `E`.
    DE,
    /// `H` and `L`, where calculations with 16 bits are.
    HL,
    /// The address of the stack frame.
    IX,
    /// The ROM keeps the address of its variables here.
    IY,
    /// The address of the stack.
    SP,
}

/// An operation says what an instruction does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// `LD`: the first operand gets the value of the second one.
    Load,
    /// `EX`: both change places.
    Exchange,
    /// `EXX`: `BC`, `DE` and `HL` change places with those of the second set.
    ExchangeSets,
    /// `PUSH`: a register goes to the stack.
    Push,
    /// `POP`: a register comes from the stack.
    Pop,
    /// `ADD`
    Add,
    /// `SUB`, always from `A`.
    Subtract,
    /// `SBC`: subtract, and also the carry.
    SubtractWithCarry,
    /// `AND`, always with `A`.
    And,
    /// `OR`, always with `A`.
    Or,
    /// `XOR`, always with `A`.
    ExclusiveOr,
    /// `CP`: subtract from `A`, but only the flags keep the result.
    Compare,
    /// `CPL`: invert all bits of `A`.
    Complement,
    /// `NEG`: change the sign of `A`.
    Negate,
    /// `INC`: add 1.
    Increment,
    /// `DEC`: subtract 1.
    Decrement,
    /// `LDI`: copy a byte from where `HL` points to where `DE` does. Both go
    /// on by 1, and `BC` goes down.
    CopyByte,
    /// `LDIR`: the same until `BC` is 0.
    CopyBytes,
    /// `SRL`: all bits go to the right, and a 0 comes from the left.
    ShiftRight,
    /// `SRA`: the same, but the sign stays.
    ShiftRightSigned,
    /// `RR`: the same, but the carry comes from the left.
    RotateRight,
    /// `JP`: go on at a label.
    Jump,
    /// `JR`: go on at a label nearby.
    JumpNear,
    /// `DJNZ`: subtract 1 from `B`, and go to a label if it is not 0.
    CountDown,
    /// `CALL`: run a function, and go on behind this instruction.
    Call,
    /// `RET`: go back to the caller.
    Return,
    /// `EI`: allow interrupts, but only behind the next instruction.
    EnableInterrupts,
    /// `RETI`: go back to what was interrupted. Devices can see it.
    ReturnFromInterrupt,
    /// `RETN`: the same for the interrupt that `DI` does not stop. Others are
    /// allowed afterwards if they were before.
    ReturnFromForcedInterrupt,
}

impl Operation {
    /// Check whether the function ends here.
    ///
    /// # Returns
    /// True for each kind of `RET`.
    pub fn is_return(self) -> bool {
        matches!(
            self,
            Self::Return
                | Self::ReturnFromInterrupt
                | Self::ReturnFromForcedInterrupt
        )
    }
}

/// An operand is what an instruction works with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// A register.
    Register(RegisterName),
    /// What is in memory where a register points to: `(HL)`.
    Pointed(RegisterName),
    /// What is in the stack frame, so far from `IX`: `(IX-3)`.
    Frame(i64),
    /// A number.
    Number(i64),
    /// The address of something with a name, and so many bytes behind it.
    Address(String, i64),
    /// A label of the same function.
    Label(String),
    /// When to jump.
    Condition(Condition),
    /// A register or a condition of the second set: `AF'`.
    Second(Box<Operand>),
}

/// A condition is a question to the flags. Behind a subtraction, they know how
/// both values compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    /// `Z`: the result was 0, so both were the same.
    Zero,
    /// `NZ`: they were not.
    NotZero,
    /// `C`: the first value was smaller, both without a sign.
    Carry,
    /// `NC`: it was not.
    NoCarry,
    /// `M`: the upper bit of the result was 1.
    Sign,
    /// `PE`: the number of its bits that are 1 was even.
    ParityEven,
}

/// An instruction is one line of machine code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// What it does.
    pub operation: Operation,
    /// With what.
    pub operands: Vec<Operand>,
}

/// A line is one line of the code of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A place that jumps lead to.
    Label(String),
    /// A comment, with its place in the source if it belongs to one.
    Note(String, Option<Place>),
    /// An instruction.
    Instruction(Instruction),
    /// What the generator believes here.
    Claim(Claim),
    /// A line of an `asm` block, with its number in the source.
    Assembly(Vec<Piece>, usize),
    /// The assembly of the `naked inline` function with this name.
    Insertion(String),
    /// A table for `switch`: its label, and the labels whose addresses are in
    /// it. The instruction before it is the jump to one of them.
    Table(String, Vec<String>),
}

/// A claim is something that the generator believes, for the `verifier`. The
/// operand is a register, or a condition for the flag that it asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// What comes now only works if the register holds this.
    Needs(Operand, Content),
    /// The instructions before have calculated this.
    Has(Operand, Content),
    /// The code never comes here.
    Unreachable,
    /// The next instruction is a call, or an insertion instead of one. It
    /// takes so many bytes from the stack, which the function can change, and
    /// changes these parts of the processor.
    Calls(i64, u64),
    /// The lines of an `asm` block follow. All together change at most these
    /// parts of the processor.
    Assembles(u64),
    /// The next instruction is `LDIR`. It copies at most so many bytes.
    Copies(i64),
}

/// A content is what a register can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// A value of the function. A register with 8 bits holds its lower byte.
    Value(Value),
    /// A result inside of a step, which has no name but a number.
    Work(usize),
}

/// A piece is a part of a line from an `asm` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Text that stays as it is.
    Text(String),
    /// The name of a function or of data, which can be another one for `zasm`.
    Address(String),
}

/// Code is a function in instructions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// The name of the function.
    pub name: String,
    /// Its lines.
    pub lines: Vec<Line>,
    /// Where its variables are.
    pub frame: Frame,
    /// How many words it pushes before its frame, to save registers. Only
    /// interrupt functions do this.
    pub saved: i64,
}

impl Operand {
    /// Build an operand of the second set.
    ///
    /// # Arguments
    /// * `first` - The one with the same name in the first set.
    ///
    /// # Returns
    /// The operand.
    pub fn build_second(first: impl Into<Self>) -> Self {
        Self::Second(Box::new(first.into()))
    }
}

impl From<Value> for Content {
    fn from(value: Value) -> Self {
        Self::Value(value)
    }
}

impl From<RegisterName> for Operand {
    fn from(name: RegisterName) -> Self {
        Self::Register(name)
    }
}

impl Display for Operation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Load => "LD",
            Self::Exchange => "EX",
            Self::ExchangeSets => "EXX",
            Self::Push => "PUSH",
            Self::Pop => "POP",
            Self::Add => "ADD",
            Self::Subtract => "SUB",
            Self::SubtractWithCarry => "SBC",
            Self::And => "AND",
            Self::Or => "OR",
            Self::ExclusiveOr => "XOR",
            Self::Compare => "CP",
            Self::Complement => "CPL",
            Self::Negate => "NEG",
            Self::Increment => "INC",
            Self::Decrement => "DEC",
            Self::CopyByte => "LDI",
            Self::CopyBytes => "LDIR",
            Self::ShiftRight => "SRL",
            Self::ShiftRightSigned => "SRA",
            Self::RotateRight => "RR",
            Self::Jump => "JP",
            Self::JumpNear => "JR",
            Self::CountDown => "DJNZ",
            Self::Call => "CALL",
            Self::Return => "RET",
            Self::EnableInterrupts => "EI",
            Self::ReturnFromInterrupt => "RETI",
            Self::ReturnFromForcedInterrupt => "RETN",
        })
    }
}

impl Display for Operand {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Register(name) => write!(formatter, "{name:?}"),
            Self::Pointed(name) => write!(formatter, "({name:?})"),
            Self::Frame(distance) => write!(formatter, "(IX{distance:+})"),
            Self::Number(number) => write!(formatter, "{number}"),
            Self::Address(name, 0) => write!(formatter, "{name}"),
            Self::Address(name, distance) => {
                write!(formatter, "{name}{distance:+}")
            }
            Self::Label(name) => write!(formatter, ".{name}"),
            Self::Second(operand) => write!(formatter, "{operand}'"),
            Self::Condition(condition) => {
                formatter.write_str(match condition {
                    Condition::Zero => "Z",
                    Condition::NotZero => "NZ",
                    Condition::Carry => "C",
                    Condition::NoCarry => "NC",
                    Condition::Sign => "M",
                    Condition::ParityEven => "PE",
                })
            }
        }
    }
}

impl Display for Instruction {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.operation)?;
        for (index, operand) in self.operands.iter().enumerate() {
            let sign = if index == 0 { ' ' } else { ',' };
            write!(formatter, "{sign}{operand}")?;
        }
        Ok(())
    }
}

impl Display for Line {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Label(name) => write!(formatter, ".{name}:"),
            Self::Note(text, None) => write!(formatter, "    ; {text}"),
            Self::Note(text, Some(place)) => {
                let line = place.line;
                write!(formatter, "    ; {text:<LINE_COLUMN$} line {line}")
            }
            Self::Instruction(instruction) => {
                write!(formatter, "    {instruction}")
            }
            Self::Claim(claim) => write!(formatter, "    ; {claim:?}"),
            Self::Assembly(pieces, _) => {
                pieces.iter().try_for_each(|piece| match piece {
                    Piece::Text(text) | Piece::Address(text) => {
                        formatter.write_str(text)
                    }
                })
            }
            Self::Insertion(name) => {
                write!(formatter, "    {INSERTION_START}{name}")
            }
            Self::Table(name, targets) => {
                write!(formatter, ".{name}:")?;
                for targets in targets.chunks(TABLE_WIDTH) {
                    let targets = targets.join(", .");
                    write!(formatter, "\n    word .{targets}")?;
                }
                Ok(())
            }
        }
    }
}

impl Display for Code {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        writeln!(formatter, "{}:", self.name)?;
        let is_claim = |line: &&Line| matches!(line, Line::Claim(_));
        for line in self.lines.iter().filter(|line| !is_claim(line)) {
            writeln!(formatter, "{line}")?;
        }
        Ok(())
    }
}
