//! Turning machine code into readable instructions.

use crate::target::z80::cpu::IndexMode;
use crate::target::z80::cpu::instruction::{
    AccumulatorOperation, BitOperation, BlockOperation, ByteRegister,
    Condition, Direction, Instruction, Operand, Pointer, RegisterPair,
    ShiftOperation,
};

/// An address use tells what an instruction does with an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressUse {
    /// It jumps there or calls a routine there.
    Jump,
    /// It calls a routine with `RST`. The text shows only two digits.
    Restart,
    /// It reads or writes the memory there.
    Memory,
    /// It loads the number into a register. It can be an address or not.
    Number,
}

/// A disassembly is one instruction in readable form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disassembly {
    /// Address of the first byte.
    pub address: u16,
    /// All bytes of the instruction, including prefixes.
    pub bytes: Vec<u8>,
    /// The instruction in Zilog's notation. Numbers are hexadecimal.
    pub text: String,
    /// The address or 16-bit number in the text, if there is one.
    pub address_operand: Option<(u16, AddressUse)>,
}

impl Disassembly {
    /// Disassemble one instruction.
    ///
    /// # Arguments
    /// * `read` - Function that returns the byte at an address.
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// The instruction.
    ///
    /// # Details
    /// The length always matches what the CPU executes in one step. Bytes
    /// without a meaning appear as `DEFB`.
    pub fn decode(read: &dyn Fn(u16) -> u8, address: u16) -> Self {
        let mut reader = CodeReader {
            read,
            next: address,
            bytes: Vec::new(),
            address_operand: None,
        };
        let text = reader.decode_instruction();
        Self {
            address,
            bytes: reader.bytes,
            text,
            address_operand: reader.address_operand,
        }
    }

    /// Get the address behind the instruction.
    ///
    /// # Returns
    /// The address of the next instruction in memory.
    pub fn get_end(&self) -> u16 {
        self.address.wrapping_add(self.bytes.len() as u16)
    }
}

/// A code reader collects the bytes of one instruction.
struct CodeReader<'a> {
    read: &'a dyn Fn(u16) -> u8,
    next: u16,
    bytes: Vec<u8>,
    address_operand: Option<(u16, AddressUse)>,
}

impl CodeReader<'_> {
    /// Read the next byte of the instruction.
    ///
    /// # Returns
    /// The byte.
    fn read_byte(&mut self) -> u8 {
        let value = (self.read)(self.next);
        self.next = self.next.wrapping_add(1);
        self.bytes.push(value);
        value
    }

    /// Read a byte operand.
    ///
    /// # Returns
    /// The number as text.
    fn read_number(&mut self) -> String {
        format!("0x{:02X}", self.read_byte())
    }

    /// Read a word operand.
    ///
    /// # Arguments
    /// * `address_use` - What the instruction does with it.
    ///
    /// # Returns
    /// The number as text.
    fn read_word(&mut self, address_use: AddressUse) -> String {
        let low = self.read_byte();
        let high = self.read_byte();
        let value = u16::from_le_bytes([low, high]);
        self.address_operand = Some((value, address_use));
        format!("0x{value:04X}")
    }

    /// Read the offset of a relative jump.
    ///
    /// # Returns
    /// The target address as text.
    fn read_target(&mut self) -> String {
        let offset = self.read_byte() as i8;
        let target = self.next.wrapping_add_signed(offset.into());
        self.address_operand = Some((target, AddressUse::Jump));
        format!("0x{target:04X}")
    }

    /// Read the offset of an indexed operand, if there is one.
    ///
    /// # Arguments
    /// * `mode` - Register that holds the address.
    ///
    /// # Returns
    /// The operand as text, such as `(HL)` or `(IX+0x05)`.
    fn read_memory_operand(&mut self, mode: IndexMode) -> String {
        if mode == IndexMode::Hl {
            return "(HL)".to_string();
        }
        let offset = self.read_byte() as i8;
        let sign = if offset < 0 { '-' } else { '+' };
        let name = get_index_name(mode);
        format!("({name}{sign}0x{:02X})", offset.unsigned_abs())
    }

    /// Read a byte operand of any kind.
    ///
    /// # Arguments
    /// * `operand` - The operand.
    /// * `mode` - Register that replaces HL.
    ///
    /// # Returns
    /// The operand as text.
    fn read_operand(&mut self, operand: Operand, mode: IndexMode) -> String {
        match operand {
            Operand::Register(register) => format_register(register, mode),
            Operand::Memory => self.read_memory_operand(mode),
        }
    }

    /// Read a pointer operand.
    ///
    /// # Arguments
    /// * `pointer` - Where the address comes from.
    ///
    /// # Returns
    /// The operand as text.
    fn read_pointer(&mut self, pointer: Pointer) -> String {
        match pointer {
            Pointer::Bc => "(BC)".to_string(),
            Pointer::De => "(DE)".to_string(),
            Pointer::Immediate => {
                format!("({})", self.read_word(AddressUse::Memory))
            }
        }
    }

    /// Decode a whole instruction.
    ///
    /// # Returns
    /// The instruction as text.
    fn decode_instruction(&mut self) -> String {
        let opcode = self.read_byte();
        let mode = match opcode {
            0xDD => IndexMode::Ix,
            0xFD => IndexMode::Iy,
            _ => return self.decode_opcode(opcode, IndexMode::Hl),
        };
        if matches!((self.read)(self.next), 0xDD | 0xFD) {
            // The CPU ignores a prefix that is followed by another one.
            return format!("DEFB 0x{opcode:02X}");
        }
        let opcode = self.read_byte();
        self.decode_opcode(opcode, mode)
    }

    /// Decode an instruction after any index prefix.
    ///
    /// # Arguments
    /// * `opcode` - Opcode behind the prefix.
    /// * `mode` - Register that replaces HL.
    ///
    /// # Returns
    /// The instruction as text.
    fn decode_opcode(&mut self, opcode: u8, mode: IndexMode) -> String {
        match opcode {
            0xCB if mode == IndexMode::Hl => {
                let (operation, operand) =
                    Instruction::decode_bit(self.read_byte());
                let operand = self.read_operand(operand, mode);
                format!("{}{operand}", format_bit_operation(operation))
            }
            0xCB => self.decode_indexed_bit(mode),
            0xED => {
                let opcode = self.read_byte();
                match Instruction::find_extended(opcode) {
                    Instruction::DoNothing => {
                        format!("DEFB 0xED,0x{opcode:02X}")
                    }
                    instruction => {
                        self.format_instruction(instruction, IndexMode::Hl)
                    }
                }
            }
            _ => self.format_instruction(Instruction::find_basic(opcode), mode),
        }
    }

    /// Decode an instruction after `DD CB` or `FD CB`.
    ///
    /// # Arguments
    /// * `mode` - Register that holds the address.
    ///
    /// # Returns
    /// The instruction as text. A register at the end receives a copy.
    fn decode_indexed_bit(&mut self, mode: IndexMode) -> String {
        let memory = self.read_memory_operand(mode);
        let (operation, operand) = Instruction::decode_bit(self.read_byte());
        let mut text = format_bit_operation(operation) + &memory;
        let is_test = matches!(operation, BitOperation::Test(_));
        if let Operand::Register(register) = operand
            && !is_test
        {
            text += ",";
            text += &format_register(register, IndexMode::Hl);
        }
        text
    }

    /// Format an instruction and read its operands.
    ///
    /// # Arguments
    /// * `instruction` - The instruction.
    /// * `mode` - Register that replaces HL.
    ///
    /// # Returns
    /// The instruction as text.
    fn format_instruction(
        &mut self,
        instruction: Instruction,
        mode: IndexMode,
    ) -> String {
        use Instruction as I;
        let index = get_index_name(mode);
        let format_pair = |pair| match pair {
            RegisterPair::Af => "AF",
            RegisterPair::Bc => "BC",
            RegisterPair::De => "DE",
            RegisterPair::Hl => index,
            RegisterPair::Sp => "SP",
        };
        match instruction {
            I::DoNothing => "NOP".to_string(),
            I::Halt => "HALT".to_string(),
            I::DisableInterrupts => "DI".to_string(),
            I::EnableInterrupts => "EI".to_string(),
            I::SetInterruptMode(number) => format!("IM {number}"),

            I::Load { target, source } => {
                // Next to a memory operand, H and L are never replaced.
                let has_memory =
                    target == Operand::Memory || source == Operand::Memory;
                let format_side = |reader: &mut Self, operand| match operand {
                    Operand::Register(register) if has_memory => {
                        format_register(register, IndexMode::Hl)
                    }
                    _ => reader.read_operand(operand, mode),
                };
                let target = format_side(self, target);
                let source = format_side(self, source);
                format!("LD {target},{source}")
            }
            I::LoadImmediate(target) => {
                let target = self.read_operand(target, mode);
                format!("LD {target},{}", self.read_number())
            }
            I::LoadAccumulator(pointer) => {
                format!("LD A,{}", self.read_pointer(pointer))
            }
            I::StoreAccumulator(pointer) => {
                format!("LD {},A", self.read_pointer(pointer))
            }
            I::LoadFromInterruptRegister => "LD A,I".to_string(),
            I::LoadFromRefreshRegister => "LD A,R".to_string(),
            I::StoreInInterruptRegister => "LD I,A".to_string(),
            I::StoreInRefreshRegister => "LD R,A".to_string(),

            I::LoadPairImmediate(pair) => {
                let number = self.read_word(AddressUse::Number);
                format!("LD {},{number}", format_pair(pair))
            }
            I::LoadPair(pair) => {
                let address = self.read_word(AddressUse::Memory);
                format!("LD {},({address})", format_pair(pair))
            }
            I::StorePair(pair) => {
                let address = self.read_word(AddressUse::Memory);
                format!("LD ({address}),{}", format_pair(pair))
            }
            I::LoadStackPointer => format!("LD SP,{index}"),
            I::Push(pair) => format!("PUSH {}", format_pair(pair)),
            I::Pop(pair) => format!("POP {}", format_pair(pair)),

            I::ExchangeAccumulators => "EX AF,AF'".to_string(),
            I::ExchangeRegisterSets => "EXX".to_string(),
            I::ExchangeDeHl => "EX DE,HL".to_string(),
            I::ExchangeStackTop => format!("EX (SP),{index}"),

            I::Combine(operation, source) => {
                let source = self.read_operand(source, mode);
                format!("{}{source}", get_accumulator_text(operation))
            }
            I::CombineImmediate(operation) => {
                let number = self.read_number();
                format!("{}{number}", get_accumulator_text(operation))
            }
            I::Increment(operand) => {
                format!("INC {}", self.read_operand(operand, mode))
            }
            I::Decrement(operand) => {
                format!("DEC {}", self.read_operand(operand, mode))
            }
            I::ShiftAccumulator(operation) => {
                format!("{}A", get_shift_name(operation))
            }
            I::AdjustDecimal => "DAA".to_string(),
            I::Complement => "CPL".to_string(),
            I::Negate => "NEG".to_string(),
            I::SetCarry => "SCF".to_string(),
            I::ComplementCarry => "CCF".to_string(),
            I::RotateDigitsLeft => "RLD".to_string(),
            I::RotateDigitsRight => "RRD".to_string(),

            I::IncrementPair(pair) => format!("INC {}", format_pair(pair)),
            I::DecrementPair(pair) => format!("DEC {}", format_pair(pair)),
            I::AddPair(pair) => {
                format!("ADD {index},{}", format_pair(pair))
            }
            I::AddPairWithCarry(pair) => {
                format!("ADC HL,{}", format_pair(pair))
            }
            I::SubtractPairWithCarry(pair) => {
                format!("SBC HL,{}", format_pair(pair))
            }

            I::Jump(condition) => {
                let target = self.read_word(AddressUse::Jump);
                format!("JP {}{target}", get_condition_text(condition))
            }
            I::JumpToIndex => format!("JP ({index})"),
            I::JumpRelative(condition) => {
                let target = self.read_target();
                format!("JR {}{target}", get_condition_text(condition))
            }
            I::DecrementAndJump => format!("DJNZ {}", self.read_target()),
            I::Call(condition) => {
                let target = self.read_word(AddressUse::Jump);
                format!("CALL {}{target}", get_condition_text(condition))
            }
            I::Return => "RET".to_string(),
            I::ReturnIf(condition) => {
                let text = get_condition_text(condition);
                format!("RET {}", text.trim_end_matches(','))
            }
            I::ReturnFromInterrupt => match self.bytes.last() {
                Some(0x4D) => "RETI".to_string(),
                _ => "RETN".to_string(),
            },
            I::Restart(address) => {
                self.address_operand = Some((address, AddressUse::Restart));
                format!("RST 0x{address:02X}")
            }

            I::InputImmediate => format!("IN A,({})", self.read_number()),
            I::OutputImmediate => format!("OUT ({}),A", self.read_number()),
            I::Input(register) => {
                let name = register
                    .map_or("F".to_string(), |r| format_register(r, mode));
                format!("IN {name},(C)")
            }
            I::Output(register) => {
                let name = register
                    .map_or("0".to_string(), |r| format_register(r, mode));
                format!("OUT (C),{name}")
            }
            I::Block {
                operation,
                direction,
                is_repeated,
            } => format_block(operation, direction, is_repeated),
        }
    }
}

/// Get the name of HL or the register that replaces it.
///
/// # Arguments
/// * `mode` - The register.
///
/// # Returns
/// The name.
fn get_index_name(mode: IndexMode) -> &'static str {
    match mode {
        IndexMode::Hl => "HL",
        IndexMode::Ix => "IX",
        IndexMode::Iy => "IY",
    }
}

/// Format an 8-bit register.
///
/// # Arguments
/// * `register` - The register.
/// * `mode` - Replaces H and L by the halves of IX or IY.
///
/// # Returns
/// The name.
fn format_register(register: ByteRegister, mode: IndexMode) -> String {
    let name = match register {
        ByteRegister::A => "A",
        ByteRegister::B => "B",
        ByteRegister::C => "C",
        ByteRegister::D => "D",
        ByteRegister::E => "E",
        ByteRegister::H => "H",
        ByteRegister::L => "L",
    };
    let is_half = matches!(register, ByteRegister::H | ByteRegister::L);
    if is_half && mode != IndexMode::Hl {
        format!("{}{name}", get_index_name(mode))
    } else {
        name.to_string()
    }
}

/// Get the text of an accumulator instruction up to its operand.
///
/// # Arguments
/// * `operation` - The operation.
///
/// # Returns
/// The text.
fn get_accumulator_text(operation: AccumulatorOperation) -> &'static str {
    match operation {
        AccumulatorOperation::Add => "ADD A,",
        AccumulatorOperation::AddWithCarry => "ADC A,",
        AccumulatorOperation::Subtract => "SUB ",
        AccumulatorOperation::SubtractWithCarry => "SBC A,",
        AccumulatorOperation::And => "AND ",
        AccumulatorOperation::Xor => "XOR ",
        AccumulatorOperation::Or => "OR ",
        AccumulatorOperation::Compare => "CP ",
    }
}

/// Get the name of a shift instruction.
///
/// # Arguments
/// * `operation` - The operation.
///
/// # Returns
/// The name.
fn get_shift_name(operation: ShiftOperation) -> &'static str {
    match operation {
        ShiftOperation::RotateLeft => "RLC",
        ShiftOperation::RotateRight => "RRC",
        ShiftOperation::RotateLeftThroughCarry => "RL",
        ShiftOperation::RotateRightThroughCarry => "RR",
        ShiftOperation::ShiftLeft => "SLA",
        ShiftOperation::ShiftRightSigned => "SRA",
        ShiftOperation::ShiftLeftWithOne => "SLL",
        ShiftOperation::ShiftRight => "SRL",
    }
}

/// Get the text of a branch condition.
///
/// # Arguments
/// * `condition` - The condition.
///
/// # Returns
/// The name and a comma, or nothing for an unconditional branch.
fn get_condition_text(condition: Condition) -> &'static str {
    match condition {
        Condition::Always => "",
        Condition::NotZero => "NZ,",
        Condition::Zero => "Z,",
        Condition::NoCarry => "NC,",
        Condition::Carry => "C,",
        Condition::ParityOdd => "PO,",
        Condition::ParityEven => "PE,",
        Condition::Positive => "P,",
        Condition::Negative => "M,",
    }
}

/// Format a bit instruction up to its operand.
///
/// # Arguments
/// * `operation` - The operation.
///
/// # Returns
/// The text.
fn format_bit_operation(operation: BitOperation) -> String {
    match operation {
        BitOperation::Shift(shift) => format!("{} ", get_shift_name(shift)),
        BitOperation::Test(mask) => format!("BIT {},", mask.trailing_zeros()),
        BitOperation::Reset(mask) => format!("RES {},", mask.trailing_zeros()),
        BitOperation::Set(mask) => format!("SET {},", mask.trailing_zeros()),
    }
}

/// Format a block instruction.
///
/// # Arguments
/// * `operation` - What it does with each byte.
/// * `direction` - Whether addresses go up or down.
/// * `is_repeated` - True if it repeats itself.
///
/// # Returns
/// The name.
fn format_block(
    operation: BlockOperation,
    direction: Direction,
    is_repeated: bool,
) -> String {
    let name = match operation {
        BlockOperation::Copy => "LD",
        BlockOperation::Search => "CP",
        BlockOperation::Input => "IN",
        BlockOperation::Output if is_repeated => "OT",
        BlockOperation::Output => "OUT",
    };
    let direction = match direction {
        Direction::Up => "I",
        Direction::Down => "D",
    };
    let repeated = if is_repeated { "R" } else { "" };
    format!("{name}{direction}{repeated}")
}
