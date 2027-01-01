//! The Z80 processor: how it executes instructions, how they are written, and
//! what a debugger can see of it.
//!
//! `instruction` turns opcodes into named instructions, `execute` carries
//! them out with the help of the other modules.

mod arithmetic;
mod bit_operations;
pub(crate) mod block;
pub mod bus;
pub mod conventions;
pub mod disassembler;
mod execute;
pub mod flags;
pub(crate) mod instruction;
pub mod register_list;
mod registers;

pub use registers::Registers;

use bus::Bus;
use instruction::{ByteRegister, Instruction, Operand, RegisterPair};

/// An index mode tells which register an instruction uses in place of HL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IndexMode {
    /// No prefix: HL itself.
    Hl,
    /// Prefix `DD`: IX.
    Ix,
    /// Prefix `FD`: IY.
    Iy,
}

/// Number of bytes that a call or an interrupt puts on the stack: the address
/// at which the program continues.
pub(crate) const RETURN_SIZE: u16 = 2;

/// A step outcome tells what the CPU did in one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    /// It executed an instruction that is not a taken call.
    Instruction,
    /// It executed a `CALL` or `RST` and pushed the return address.
    Call,
    /// It accepted an interrupt instead of executing an instruction.
    Interrupt,
}

/// A Z80 processor executes instructions over a bus.
#[derive(Clone, Debug)]
pub struct Cpu {
    /// The registers visible to programs, plus MEMPTR.
    pub registers: Registers,
    /// True after `HALT`, until an interrupt arrives.
    pub is_halted: bool,
    /// Flags written by the current instruction, or 0.
    new_flags: u8,
    /// Flags written by the previous instruction, or 0.
    previous_flags: u8,
    /// True directly after `EI` or an unfinished prefix.
    is_interrupt_delayed: bool,
    /// True directly after `LD A,I` or `LD A,R`.
    has_loaded_iff: bool,
    /// True if the current instruction called a routine.
    has_called: bool,
    /// Prefix read by the previous step but not used yet.
    pending_prefix: Option<IndexMode>,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// Create a CPU in its state after a reset.
    ///
    /// # Returns
    /// The new CPU.
    pub fn new() -> Self {
        let registers = Registers {
            a: 0xFF,
            f: 0xFF,
            sp: 0xFFFF,
            ..Registers::default()
        };
        Self {
            registers,
            is_halted: false,
            new_flags: 0,
            previous_flags: 0,
            is_interrupt_delayed: false,
            has_loaded_iff: false,
            has_called: false,
            pending_prefix: None,
        }
    }

    /// Reset the CPU, as the reset pin does.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Execute one instruction or accept one interrupt.
    ///
    /// # Arguments
    /// * `bus` - Bus that connects memory, ports and interrupts.
    ///
    /// # Returns
    /// What the CPU did.
    ///
    /// # Details
    /// While halted, one step is one idle instruction fetch. If a prefix is
    /// followed by another prefix, the first one is a step of its own.
    pub fn step(&mut self, bus: &mut impl Bus) -> StepOutcome {
        if self.accept_interrupt(bus) {
            return StepOutcome::Interrupt;
        }
        self.begin_instruction();
        if self.is_halted {
            self.advance_refresh();
            bus.fetch_opcode(self.registers.pc);
            return StepOutcome::Instruction;
        }
        let mut mode = self.pending_prefix.take().unwrap_or(IndexMode::Hl);
        let mut opcode = self.fetch_opcode(bus);
        if mode == IndexMode::Hl
            && let Some(prefix) = decode_prefix(opcode)
        {
            // The prefix counts as an instruction that wrote no flags.
            self.previous_flags = 0;
            mode = prefix;
            opcode = self.fetch_opcode(bus);
        }
        if let Some(prefix) = decode_prefix(opcode) {
            self.pending_prefix = Some(prefix);
            self.is_interrupt_delayed = true;
            return StepOutcome::Instruction;
        }
        self.execute_opcode(bus, opcode, mode);
        if self.has_called {
            StepOutcome::Call
        } else {
            StepOutcome::Instruction
        }
    }

    /// Continue at another address, as if a new program starts there.
    ///
    /// # Arguments
    /// * `address` - Address of the next instruction.
    ///
    /// # Details
    /// Ends `HALT` and drops an unfinished prefix.
    pub fn restart_at(&mut self, address: u16) {
        self.registers.pc = address;
        self.is_halted = false;
        self.pending_prefix = None;
        self.is_interrupt_delayed = false;
    }

    /// Set the flags that the previous instruction is taken to have written.
    ///
    /// # Arguments
    /// * `value` - The flags, or 0 if it wrote none.
    ///
    /// # Details
    /// Only SCF and CCF depend on this. It is part of the state that a
    /// complete snapshot of the CPU has to restore.
    pub fn set_previous_flags(&mut self, value: u8) {
        self.new_flags = value;
    }

    /// Forget what only concerned the previous instruction.
    fn begin_instruction(&mut self) {
        self.previous_flags = self.new_flags;
        self.new_flags = 0;
        self.is_interrupt_delayed = false;
        self.has_loaded_iff = false;
        self.has_called = false;
    }

    /// Execute an instruction whose first opcode byte is known.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `opcode` - The opcode after any index prefix.
    /// * `mode` - Register that replaces HL.
    fn execute_opcode(
        &mut self,
        bus: &mut impl Bus,
        opcode: u8,
        mode: IndexMode,
    ) {
        match opcode {
            0xCB if mode == IndexMode::Hl => {
                let opcode = self.fetch_opcode(bus);
                let (operation, operand) = Instruction::decode_bit(opcode);
                self.change_bits(bus, operation, operand);
            }
            0xCB => self.execute_indexed_bit_opcode(bus, mode),
            0xED => {
                // An index prefix has no effect on these instructions.
                let instruction =
                    Instruction::find_extended(self.fetch_opcode(bus));
                self.execute_instruction(bus, instruction, IndexMode::Hl);
            }
            _ => {
                let instruction = Instruction::find_basic(opcode);
                self.execute_instruction(bus, instruction, mode);
            }
        }
    }

    /// Accept an interrupt if one is requested and allowed.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    ///
    /// # Returns
    /// True if an interrupt was accepted.
    fn accept_interrupt(&mut self, bus: &mut impl Bus) -> bool {
        if self.is_interrupt_delayed {
            return false;
        }
        if bus.take_nonmaskable_interrupt() {
            self.leave_halt();
            self.registers.iff1 = false;
            bus.fetch_opcode(self.registers.pc);
            self.wait_after_refresh(bus, 1);
            self.call_address(bus, 0x0066);
            return true;
        }
        if !self.registers.iff1 || !bus.is_interrupt_requested() {
            return false;
        }
        self.leave_halt();
        self.registers.iff1 = false;
        self.registers.iff2 = false;
        let data = bus.acknowledge_interrupt();
        match self.registers.interrupt_mode {
            0 => self.execute_opcode(bus, data, IndexMode::Hl),
            1 => {
                self.wait_after_refresh(bus, 1);
                self.call_address(bus, 0x0038);
            }
            _ => {
                self.wait_after_refresh(bus, 1);
                let pointer = u16::from_be_bytes([self.registers.i, data]);
                self.push_word(bus, self.registers.pc);
                let target = self.read_word(bus, pointer);
                self.jump_to(target);
            }
        }
        true
    }

    /// Prepare the CPU state for an interrupt.
    fn leave_halt(&mut self) {
        if self.has_loaded_iff {
            // The real chip loses this flag if an interrupt comes at once.
            self.registers.f &= !flags::PARITY;
        }
        self.begin_instruction();
        self.is_halted = false;
        self.advance_refresh();
    }

    /// Count one instruction fetch in the low 7 bits of R.
    fn advance_refresh(&mut self) {
        let r = self.registers.r;
        self.registers.r = (r & 0x80) | (r.wrapping_add(1) & 0x7F);
    }

    /// Let time pass directly after an instruction fetch.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `cycles` - Number of T-states.
    ///
    /// # Details
    /// The bus still holds the refresh address, with R as it was before the
    /// fetch.
    fn wait_after_refresh(&mut self, bus: &mut impl Bus, cycles: u32) {
        let r = self.registers.r;
        let old_r = (r & 0x80) | (r.wrapping_sub(1) & 0x7F);
        let address = u16::from_be_bytes([self.registers.i, old_r]);
        bus.wait(address, cycles);
    }

    /// Fetch an opcode byte at PC and advance PC.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    ///
    /// # Returns
    /// The opcode byte.
    fn fetch_opcode(&mut self, bus: &mut impl Bus) -> u8 {
        let opcode = bus.fetch_opcode(self.registers.pc);
        self.registers.pc = self.registers.pc.wrapping_add(1);
        self.advance_refresh();
        opcode
    }

    /// Read the operand byte at PC and advance PC.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    ///
    /// # Returns
    /// The operand byte.
    fn read_operand(&mut self, bus: &mut impl Bus) -> u8 {
        let value = bus.read_memory(self.registers.pc);
        self.registers.pc = self.registers.pc.wrapping_add(1);
        value
    }

    /// Read the operand word at PC and advance PC.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    ///
    /// # Returns
    /// The operand word.
    fn read_operand_word(&mut self, bus: &mut impl Bus) -> u16 {
        let low = self.read_operand(bus);
        let high = self.read_operand(bus);
        u16::from_le_bytes([low, high])
    }

    /// Read a word from memory, low byte first.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `address` - Address of the low byte.
    ///
    /// # Returns
    /// The word.
    fn read_word(&mut self, bus: &mut impl Bus, address: u16) -> u16 {
        let low = bus.read_memory(address);
        let high = bus.read_memory(address.wrapping_add(1));
        u16::from_le_bytes([low, high])
    }

    /// Write a word to memory, low byte first.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `address` - Address of the low byte.
    /// * `value` - Word to store.
    fn write_word(&mut self, bus: &mut impl Bus, address: u16, value: u16) {
        let [low, high] = value.to_le_bytes();
        bus.write_memory(address, low);
        bus.write_memory(address.wrapping_add(1), high);
    }

    /// Push a word on the stack.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `value` - Word to push.
    fn push_word(&mut self, bus: &mut impl Bus, value: u16) {
        let [high, low] = value.to_be_bytes();
        for byte in [high, low] {
            self.registers.sp = self.registers.sp.wrapping_sub(1);
            bus.write_memory(self.registers.sp, byte);
        }
    }

    /// Pop a word from the stack.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    ///
    /// # Returns
    /// The word.
    fn pop_word(&mut self, bus: &mut impl Bus) -> u16 {
        let value = self.read_word(bus, self.registers.sp);
        self.registers.sp = self.registers.sp.wrapping_add(2);
        value
    }

    /// Continue execution at another address.
    ///
    /// # Arguments
    /// * `address` - Address of the next instruction.
    fn jump_to(&mut self, address: u16) {
        self.registers.pc = address;
        self.registers.memptr = address;
    }

    /// Push the return address and continue at another address.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `address` - Address of the next instruction.
    fn call_address(&mut self, bus: &mut impl Bus, address: u16) {
        self.push_word(bus, self.registers.pc);
        self.jump_to(address);
        self.has_called = true;
    }

    /// Store new flags and remember that this instruction wrote them.
    ///
    /// # Arguments
    /// * `value` - New value of F.
    fn write_flags(&mut self, value: u8) {
        self.registers.f = value;
        self.new_flags = value;
    }

    /// Get HL or the index register that replaces it.
    ///
    /// # Arguments
    /// * `mode` - Register to use.
    ///
    /// # Returns
    /// The value of the register.
    fn get_index(&self, mode: IndexMode) -> u16 {
        match mode {
            IndexMode::Hl => self.registers.get_hl(),
            IndexMode::Ix => self.registers.ix,
            IndexMode::Iy => self.registers.iy,
        }
    }

    /// Set HL or the index register that replaces it.
    ///
    /// # Arguments
    /// * `mode` - Register to use.
    /// * `value` - New value.
    fn set_index(&mut self, mode: IndexMode, value: u16) {
        match mode {
            IndexMode::Hl => self.registers.set_hl(value),
            IndexMode::Ix => self.registers.ix = value,
            IndexMode::Iy => self.registers.iy = value,
        }
    }

    /// Get an 8-bit register.
    ///
    /// # Arguments
    /// * `register` - The register.
    /// * `mode` - Replaces H and L by the halves of IX or IY.
    ///
    /// # Returns
    /// The value of the register.
    fn get_register(&self, register: ByteRegister, mode: IndexMode) -> u8 {
        match register {
            ByteRegister::A => self.registers.a,
            ByteRegister::B => self.registers.b,
            ByteRegister::C => self.registers.c,
            ByteRegister::D => self.registers.d,
            ByteRegister::E => self.registers.e,
            ByteRegister::H => self.get_index(mode).to_be_bytes()[0],
            ByteRegister::L => self.get_index(mode).to_be_bytes()[1],
        }
    }

    /// Set an 8-bit register.
    ///
    /// # Arguments
    /// * `register` - The register.
    /// * `mode` - Replaces H and L by the halves of IX or IY.
    /// * `value` - New value.
    fn set_register(
        &mut self,
        register: ByteRegister,
        mode: IndexMode,
        value: u8,
    ) {
        let [high, low] = self.get_index(mode).to_be_bytes();
        match register {
            ByteRegister::A => self.registers.a = value,
            ByteRegister::B => self.registers.b = value,
            ByteRegister::C => self.registers.c = value,
            ByteRegister::D => self.registers.d = value,
            ByteRegister::E => self.registers.e = value,
            ByteRegister::H => {
                self.set_index(mode, u16::from_be_bytes([value, low]));
            }
            ByteRegister::L => {
                self.set_index(mode, u16::from_be_bytes([high, value]));
            }
        }
    }

    /// Get a 16-bit register.
    ///
    /// # Arguments
    /// * `pair` - The register.
    /// * `mode` - Replaces HL by IX or IY.
    ///
    /// # Returns
    /// The value of the register.
    fn get_register_pair(&self, pair: RegisterPair, mode: IndexMode) -> u16 {
        match pair {
            RegisterPair::Af => self.registers.get_af(),
            RegisterPair::Bc => self.registers.get_bc(),
            RegisterPair::De => self.registers.get_de(),
            RegisterPair::Hl => self.get_index(mode),
            RegisterPair::Sp => self.registers.sp,
        }
    }

    /// Set a 16-bit register.
    ///
    /// # Arguments
    /// * `pair` - The register.
    /// * `mode` - Replaces HL by IX or IY.
    /// * `value` - New value.
    fn set_register_pair(
        &mut self,
        pair: RegisterPair,
        mode: IndexMode,
        value: u16,
    ) {
        match pair {
            RegisterPair::Af => self.registers.set_af(value),
            RegisterPair::Bc => self.registers.set_bc(value),
            RegisterPair::De => self.registers.set_de(value),
            RegisterPair::Hl => self.set_index(mode, value),
            RegisterPair::Sp => self.registers.sp = value,
        }
    }

    /// Read the byte named by an operand.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `source` - The operand.
    /// * `mode` - Register that replaces HL.
    ///
    /// # Returns
    /// The byte.
    fn read_source(
        &mut self,
        bus: &mut impl Bus,
        source: Operand,
        mode: IndexMode,
    ) -> u8 {
        match source {
            Operand::Register(register) => self.get_register(register, mode),
            Operand::Memory => {
                let address = self.compute_operand_address(bus, mode);
                bus.read_memory(address)
            }
        }
    }

    /// Compute the address meant by `(HL)`, `(IX+d)` or `(IY+d)`.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `mode` - Register that holds the base address.
    ///
    /// # Returns
    /// The address.
    fn compute_operand_address(
        &mut self,
        bus: &mut impl Bus,
        mode: IndexMode,
    ) -> u16 {
        if mode == IndexMode::Hl {
            return self.registers.get_hl();
        }
        let offset = self.read_operand(bus);
        bus.wait(self.registers.pc.wrapping_sub(1), 5);
        self.compute_indexed_address(offset, mode)
    }

    /// Add a signed offset to an index register.
    ///
    /// # Arguments
    /// * `offset` - Offset byte of the instruction.
    /// * `mode` - Register that holds the base address.
    ///
    /// # Returns
    /// The address, which is also kept in MEMPTR.
    fn compute_indexed_address(&mut self, offset: u8, mode: IndexMode) -> u16 {
        let base = self.get_index(mode);
        let address = base.wrapping_add_signed((offset as i8).into());
        self.registers.memptr = address;
        address
    }
}

/// Decode an index prefix.
///
/// # Arguments
/// * `opcode` - Opcode byte.
///
/// # Returns
/// The index mode, or nothing if the byte is not an index prefix.
fn decode_prefix(opcode: u8) -> Option<IndexMode> {
    match opcode {
        0xDD => Some(IndexMode::Ix),
        0xFD => Some(IndexMode::Iy),
        _ => None,
    }
}
