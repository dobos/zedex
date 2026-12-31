//! Carrying out decoded instructions.

use super::flags::{
    CARRY, PARITY, SIGN, ZERO, compute_value_flags, subtract_bytes,
};
use super::instruction::{
    ByteRegister, Condition, Instruction, Operand, Pointer, RegisterPair,
};
use super::{Cpu, IndexMode};
use crate::target::cpu::z80::bus::Bus;

impl Cpu {
    /// Carry out an instruction.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `instruction` - The instruction.
    /// * `mode` - Register that replaces HL.
    ///
    /// # Details
    /// Time is counted by the bus: every access adds its T-states, and
    /// `wait` adds those in which the CPU works internally. The opcode fetch
    /// has been counted before this function is called.
    pub(super) fn execute_instruction(
        &mut self,
        bus: &mut impl Bus,
        instruction: Instruction,
        mode: IndexMode,
    ) {
        use Instruction as I;
        match instruction {
            I::DoNothing => {}
            I::Halt => self.is_halted = true,
            I::DisableInterrupts => self.switch_interrupts(false),
            I::EnableInterrupts => {
                self.switch_interrupts(true);
                self.is_interrupt_delayed = true;
            }
            I::SetInterruptMode(number) => {
                self.registers.interrupt_mode = number;
            }

            I::Load { target, source } => {
                self.load_operand(bus, target, source, mode);
            }
            I::LoadImmediate(target) => self.load_immediate(bus, target, mode),
            I::LoadAccumulator(pointer) => self.load_accumulator(bus, pointer),
            I::StoreAccumulator(pointer) => {
                self.store_accumulator(bus, pointer);
            }
            I::LoadFromInterruptRegister => {
                self.wait_after_refresh(bus, 1);
                self.load_accumulator_with_iff(self.registers.i);
            }
            I::LoadFromRefreshRegister => {
                self.wait_after_refresh(bus, 1);
                self.load_accumulator_with_iff(self.registers.r);
            }
            I::StoreInInterruptRegister => {
                self.wait_after_refresh(bus, 1);
                self.registers.i = self.registers.a;
            }
            I::StoreInRefreshRegister => {
                self.wait_after_refresh(bus, 1);
                self.registers.r = self.registers.a;
            }

            I::LoadPairImmediate(pair) => {
                let value = self.read_operand_word(bus);
                self.set_register_pair(pair, mode, value);
            }
            I::LoadPair(pair) => {
                let address = self.read_operand_word(bus);
                self.registers.memptr = address.wrapping_add(1);
                let value = self.read_word(bus, address);
                self.set_register_pair(pair, mode, value);
            }
            I::StorePair(pair) => {
                let address = self.read_operand_word(bus);
                self.registers.memptr = address.wrapping_add(1);
                let value = self.get_register_pair(pair, mode);
                self.write_word(bus, address, value);
            }
            I::LoadStackPointer => {
                self.wait_after_refresh(bus, 2);
                self.registers.sp = self.get_index(mode);
            }
            I::Push(pair) => {
                self.wait_after_refresh(bus, 1);
                let value = self.get_register_pair(pair, mode);
                self.push_word(bus, value);
            }
            I::Pop(pair) => {
                let value = self.pop_word(bus);
                self.set_register_pair(pair, mode, value);
            }

            I::ExchangeAccumulators => {
                let af = self.registers.get_af();
                self.registers.set_af(self.registers.alternate_af);
                self.registers.alternate_af = af;
            }
            I::ExchangeRegisterSets => self.exchange_register_sets(),
            I::ExchangeDeHl => {
                // An index prefix never affects this instruction.
                let de = self.registers.get_de();
                self.registers.set_de(self.registers.get_hl());
                self.registers.set_hl(de);
            }
            I::ExchangeStackTop => self.exchange_stack_top(bus, mode),

            I::Combine(operation, source) => {
                let value = self.read_source(bus, source, mode);
                self.combine_accumulator(operation, value);
            }
            I::CombineImmediate(operation) => {
                let value = self.read_operand(bus);
                self.combine_accumulator(operation, value);
            }
            I::Increment(operand) => {
                self.change_operand(bus, operand, mode, Self::increment_byte);
            }
            I::Decrement(operand) => {
                self.change_operand(bus, operand, mode, Self::decrement_byte);
            }
            I::ShiftAccumulator(operation) => self.shift_accumulator(operation),
            I::AdjustDecimal => self.adjust_decimal(),
            I::Complement => self.complement_accumulator(),
            I::Negate => {
                let (result, flags) = subtract_bytes(0, self.registers.a, 0);
                self.registers.a = result;
                self.write_flags(flags);
            }
            I::SetCarry => self.set_carry(),
            I::ComplementCarry => self.complement_carry(),
            I::RotateDigitsLeft => self.rotate_digits(bus, true),
            I::RotateDigitsRight => self.rotate_digits(bus, false),

            I::IncrementPair(pair) => self.step_pair(bus, pair, mode, 1),
            I::DecrementPair(pair) => self.step_pair(bus, pair, mode, -1),
            I::AddPair(pair) => {
                let value = self.get_register_pair(pair, mode);
                self.add_to_index(bus, value, mode);
            }
            I::AddPairWithCarry(pair) => {
                let value = self.get_register_pair(pair, mode);
                self.combine_hl_with_carry(bus, value, true);
            }
            I::SubtractPairWithCarry(pair) => {
                let value = self.get_register_pair(pair, mode);
                self.combine_hl_with_carry(bus, value, false);
            }

            I::Jump(condition) => {
                let target = self.read_operand_word(bus);
                self.registers.memptr = target;
                if self.test_condition(condition) {
                    self.registers.pc = target;
                }
            }
            I::JumpToIndex => self.registers.pc = self.get_index(mode),
            I::JumpRelative(condition) => {
                let is_taken = self.test_condition(condition);
                self.jump_relative(bus, is_taken);
            }
            I::DecrementAndJump => {
                self.wait_after_refresh(bus, 1);
                self.registers.b = self.registers.b.wrapping_sub(1);
                self.jump_relative(bus, self.registers.b != 0);
            }
            I::Call(condition) => {
                let target = self.read_operand_word(bus);
                self.registers.memptr = target;
                if self.test_condition(condition) {
                    bus.wait(self.registers.pc.wrapping_sub(1), 1);
                    self.call_address(bus, target);
                }
            }
            I::Return => self.return_from_call(bus),
            I::ReturnIf(condition) => {
                self.wait_after_refresh(bus, 1);
                if self.test_condition(condition) {
                    self.return_from_call(bus);
                }
            }
            I::ReturnFromInterrupt => {
                self.registers.iff1 = self.registers.iff2;
                self.return_from_call(bus);
            }
            I::Restart(address) => {
                self.wait_after_refresh(bus, 1);
                self.call_address(bus, address);
            }

            I::InputImmediate => {
                let low = self.read_operand(bus);
                let port = u16::from_be_bytes([self.registers.a, low]);
                self.registers.a = bus.read_port(port);
                self.registers.memptr = port.wrapping_add(1);
            }
            I::OutputImmediate => {
                let low = self.read_operand(bus);
                let a = self.registers.a;
                bus.write_port(u16::from_be_bytes([a, low]), a);
                let next = low.wrapping_add(1);
                self.registers.memptr = u16::from_be_bytes([a, next]);
            }
            I::Input(register) => self.input_register(bus, register),
            I::Output(register) => self.output_register(bus, register),

            I::Block {
                operation,
                direction,
                is_repeated,
            } => {
                self.execute_block(bus, operation, direction, is_repeated);
            }
        }
    }

    /// Allow or forbid maskable interrupts.
    ///
    /// # Arguments
    /// * `is_enabled` - True to allow them.
    fn switch_interrupts(&mut self, is_enabled: bool) {
        self.registers.iff1 = is_enabled;
        self.registers.iff2 = is_enabled;
    }

    /// Copy a byte between two registers or a register and memory.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `target` - Where the byte goes.
    /// * `source` - Where the byte comes from.
    /// * `mode` - Register that replaces HL.
    ///
    /// # Details
    /// If one side is memory, the other side is always the plain H or L.
    fn load_operand(
        &mut self,
        bus: &mut impl Bus,
        target: Operand,
        source: Operand,
        mode: IndexMode,
    ) {
        match (target, source) {
            (Operand::Register(target), Operand::Register(source)) => {
                let value = self.get_register(source, mode);
                self.set_register(target, mode, value);
            }
            (Operand::Register(target), Operand::Memory) => {
                let value = self.read_source(bus, source, mode);
                self.set_register(target, IndexMode::Hl, value);
            }
            (Operand::Memory, _) => {
                let address = self.compute_operand_address(bus, mode);
                let value = self.read_source(bus, source, IndexMode::Hl);
                bus.write_memory(address, value);
            }
        }
    }

    /// Load the byte after the opcode into a register or into memory.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `target` - Where the byte goes.
    /// * `mode` - Register that replaces HL.
    fn load_immediate(
        &mut self,
        bus: &mut impl Bus,
        target: Operand,
        mode: IndexMode,
    ) {
        if let Operand::Register(register) = target {
            let value = self.read_operand(bus);
            self.set_register(register, mode, value);
        } else if mode == IndexMode::Hl {
            let value = self.read_operand(bus);
            bus.write_memory(self.registers.get_hl(), value);
        } else {
            // The CPU computes the address while it reads the value.
            let offset = self.read_operand(bus);
            let address = self.compute_indexed_address(offset, mode);
            let value = self.read_operand(bus);
            bus.wait(self.registers.pc.wrapping_sub(1), 2);
            bus.write_memory(address, value);
        }
    }

    /// Resolve a pointer to an address.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `pointer` - Where the address comes from.
    ///
    /// # Returns
    /// The address.
    fn resolve_pointer(&mut self, bus: &mut impl Bus, pointer: Pointer) -> u16 {
        match pointer {
            Pointer::Bc => self.registers.get_bc(),
            Pointer::De => self.registers.get_de(),
            Pointer::Immediate => self.read_operand_word(bus),
        }
    }

    /// Load A from memory.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `pointer` - Where the address comes from.
    fn load_accumulator(&mut self, bus: &mut impl Bus, pointer: Pointer) {
        let address = self.resolve_pointer(bus, pointer);
        self.registers.a = bus.read_memory(address);
        self.registers.memptr = address.wrapping_add(1);
    }

    /// Store A in memory.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `pointer` - Where the address comes from.
    fn store_accumulator(&mut self, bus: &mut impl Bus, pointer: Pointer) {
        let address = self.resolve_pointer(bus, pointer);
        let a = self.registers.a;
        bus.write_memory(address, a);
        let next = address.wrapping_add(1) as u8;
        self.registers.memptr = u16::from_be_bytes([a, next]);
    }

    /// Load A from I or R and copy IFF2 to the parity flag.
    ///
    /// # Arguments
    /// * `value` - Value of I or R.
    fn load_accumulator_with_iff(&mut self, value: u8) {
        self.registers.a = value;
        let parity = if self.registers.iff2 { PARITY } else { 0 };
        let carry = self.registers.f & CARRY;
        self.write_flags(compute_value_flags(value) | parity | carry);
        self.has_loaded_iff = true;
    }

    /// Exchange BC, DE and HL with the alternate registers.
    fn exchange_register_sets(&mut self) {
        let registers = &mut self.registers;
        let bc = registers.get_bc();
        let de = registers.get_de();
        let hl = registers.get_hl();
        registers.set_bc(registers.alternate_bc);
        registers.set_de(registers.alternate_de);
        registers.set_hl(registers.alternate_hl);
        registers.alternate_bc = bc;
        registers.alternate_de = de;
        registers.alternate_hl = hl;
    }

    /// Exchange HL, IX or IY with the word on top of the stack.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `mode` - Register to exchange.
    fn exchange_stack_top(&mut self, bus: &mut impl Bus, mode: IndexMode) {
        let sp = self.registers.sp;
        let above = sp.wrapping_add(1);
        let value = self.read_word(bus, sp);
        bus.wait(above, 1);
        let [high, low] = self.get_index(mode).to_be_bytes();
        bus.write_memory(above, high);
        bus.write_memory(sp, low);
        bus.wait(sp, 2);
        self.set_index(mode, value);
        self.registers.memptr = value;
    }

    /// Change a register or a byte in memory.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `operand` - Byte to change.
    /// * `mode` - Register that replaces HL.
    /// * `change` - Function that computes the new byte and sets the flags.
    fn change_operand(
        &mut self,
        bus: &mut impl Bus,
        operand: Operand,
        mode: IndexMode,
        change: fn(&mut Self, u8) -> u8,
    ) {
        match operand {
            Operand::Register(register) => {
                let value = self.get_register(register, mode);
                let result = change(self, value);
                self.set_register(register, mode, result);
            }
            Operand::Memory => {
                let address = self.compute_operand_address(bus, mode);
                let value = bus.read_memory(address);
                bus.wait(address, 1);
                let result = change(self, value);
                bus.write_memory(address, result);
            }
        }
    }

    /// Add 1 to or subtract 1 from a 16-bit register. Flags are kept.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `pair` - Register to change.
    /// * `mode` - Register that replaces HL.
    /// * `step` - 1 or -1.
    fn step_pair(
        &mut self,
        bus: &mut impl Bus,
        pair: RegisterPair,
        mode: IndexMode,
        step: i16,
    ) {
        self.wait_after_refresh(bus, 2);
        let value = self.get_register_pair(pair, mode);
        self.set_register_pair(pair, mode, value.wrapping_add_signed(step));
    }

    /// Read the offset of a relative jump and jump if required.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `is_taken` - True to jump.
    fn jump_relative(&mut self, bus: &mut impl Bus, is_taken: bool) {
        let offset = self.read_operand(bus) as i8;
        if is_taken {
            bus.wait(self.registers.pc.wrapping_sub(1), 5);
            let target = self.registers.pc.wrapping_add_signed(offset.into());
            self.jump_to(target);
        }
    }

    /// Return to the address on the stack.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    fn return_from_call(&mut self, bus: &mut impl Bus) {
        let target = self.pop_word(bus);
        self.jump_to(target);
    }

    /// Test a branch condition.
    ///
    /// # Arguments
    /// * `condition` - The condition.
    ///
    /// # Returns
    /// True if the condition holds.
    fn test_condition(&self, condition: Condition) -> bool {
        let is_set = |flag| self.registers.f & flag != 0;
        match condition {
            Condition::Always => true,
            Condition::NotZero => !is_set(ZERO),
            Condition::Zero => is_set(ZERO),
            Condition::NoCarry => !is_set(CARRY),
            Condition::Carry => is_set(CARRY),
            Condition::ParityOdd => !is_set(PARITY),
            Condition::ParityEven => is_set(PARITY),
            Condition::Positive => !is_set(SIGN),
            Condition::Negative => is_set(SIGN),
        }
    }

    /// Read the port named by BC.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `register` - Register for the byte, or nothing to set only flags.
    fn input_register(
        &mut self,
        bus: &mut impl Bus,
        register: Option<ByteRegister>,
    ) {
        let port = self.registers.get_bc();
        let value = bus.read_port(port);
        self.registers.memptr = port.wrapping_add(1);
        if let Some(register) = register {
            self.set_register(register, IndexMode::Hl, value);
        }
        self.write_logic_flags(value);
    }

    /// Write to the port named by BC.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `register` - Register to send, or nothing to send 0.
    fn output_register(
        &mut self,
        bus: &mut impl Bus,
        register: Option<ByteRegister>,
    ) {
        let port = self.registers.get_bc();
        let value = register
            .map_or(0, |register| self.get_register(register, IndexMode::Hl));
        bus.write_port(port, value);
        self.registers.memptr = port.wrapping_add(1);
    }
}
