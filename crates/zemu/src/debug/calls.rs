//! Recording calls while the machine runs.

use std::collections::VecDeque;

use crate::machine::Machine;
use crate::memory::LayoutHandle;
use crate::target::{
    CONVENTION_SIZE, RETURN_SIZE, Registers, StepOutcome, count_jump_steps,
    get_frame_pointer, is_frame_start,
};

/// Most frames kept. Endless recursion drops the oldest ones.
const MAXIMUM_DEPTH: usize = 1024;

/// A call frame is a call or an interrupt that has not returned yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallFrame {
    /// Address of the call, or of the interrupted instruction.
    pub origin: u16,
    /// Address of the called routine. If that only jumps to an address in a
    /// register, this is the routine there, as soon as it is reached.
    pub target: u16,
    /// Address where the program is expected to continue.
    pub return_address: u16,
    /// Address of the return address on the stack.
    pub stack_address: u16,
    /// True for an interrupt.
    pub is_interrupt: bool,
    /// All registers just before the call or interrupt.
    pub registers: Registers,
    /// What the CPU saw then, for the origin and the return address.
    pub layout: LayoutHandle,
    /// What the CPU saw at the beginning of the routine. The call can have
    /// switched something.
    pub target_layout: LayoutHandle,
    /// Where the routine has its variables, or nothing if it has not said so.
    pub frame_pointer: Option<u16>,
    /// Number of instructions until the routine in the register is reached.
    jump_steps: usize,
}

impl CallFrame {
    /// Look at an instruction that the routine has executed.
    ///
    /// # Arguments
    /// * `machine` - The machine after the instruction.
    /// * `bytes` - The first bytes of the instruction.
    fn follow_instruction(
        &mut self,
        machine: &Machine,
        bytes: [u8; CONVENTION_SIZE],
    ) {
        let registers = &machine.cpu.registers;
        if self.jump_steps > 0 {
            self.jump_steps -= 1;
            if self.jump_steps == 0 {
                self.target = registers.pc;
                self.target_layout =
                    machine.get_memory_map().get_layout_handle();
            }
        } else if is_frame_start(bytes) {
            self.frame_pointer = Some(get_frame_pointer(registers));
        }
    }
}

/// A stack frame is a routine that has not ended, with its part of the stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackFrame {
    /// The next instruction, or in an outer frame the call that has not
    /// returned or the instruction before which an interrupt came.
    pub address: u16,
    /// Lowest address of what the routine has on the stack. It ends below the
    /// return address of the entry.
    pub stack_start: u16,
    /// The registers now, or in an outer frame those just before the call.
    /// The called routines may have changed them since.
    pub registers: Registers,
    /// What the CPU sees now, or in an outer frame what it saw at the call.
    pub layout: LayoutHandle,
    /// The address from which a compiled function counts to its variables.
    /// It has no meaning for other routines.
    pub frame_pointer: u16,
    /// The call that has begun the routine, or nothing if it was not
    /// recorded.
    pub entry: Option<CallFrame>,
}

/// A call stack holds the frames recorded so far.
#[derive(Default)]
pub(super) struct CallStack {
    frames: VecDeque<CallFrame>,
    /// Number of frames that are interrupts.
    interrupt_count: usize,
}

impl CallStack {
    /// Get the frames.
    ///
    /// # Returns
    /// The frames, the oldest first.
    pub(super) fn get_frames(&self) -> &VecDeque<CallFrame> {
        &self.frames
    }

    /// Check whether the machine is serving an interrupt.
    ///
    /// # Returns
    /// True if an interrupt has not returned yet.
    pub(super) fn is_in_interrupt(&self) -> bool {
        self.interrupt_count > 0
    }

    /// Forget where the current routine has its variables.
    pub(super) fn remove_frame_pointer(&mut self) {
        if let Some(frame) = self.frames.back_mut() {
            frame.frame_pointer = None;
        }
    }

    /// Check whether the machine is on its way to a routine whose address is
    /// in a register.
    ///
    /// # Returns
    /// True between the call and the first instruction of the routine.
    pub(super) fn is_jumping(&self) -> bool {
        self.frames.back().is_some_and(|frame| frame.jump_steps > 0)
    }

    /// Update the frames after a step.
    ///
    /// # Arguments
    /// * `machine` - The machine after the step.
    /// * `outcome` - What the CPU did.
    /// * `before` - The registers before the step.
    /// * `layout` - What the CPU saw before the step.
    /// * `bytes` - The first bytes of the instruction.
    ///
    /// # Details
    /// A frame ends when SP moves above its return address, no matter how.
    pub(super) fn update(
        &mut self,
        machine: &Machine,
        outcome: StepOutcome,
        before: Registers,
        layout: LayoutHandle,
        bytes: [u8; CONVENTION_SIZE],
    ) {
        let registers = &machine.cpu.registers;
        let sp = registers.sp;
        let depth = self.frames.len();
        while let Some(frame) = self.frames.back()
            && sp.wrapping_sub(frame.stack_address) as i16 > 0
        {
            self.interrupt_count -= usize::from(frame.is_interrupt);
            self.frames.pop_back();
        }
        // What ends a frame does not belong to the one below it.
        if outcome == StepOutcome::Instruction
            && self.frames.len() == depth
            && let Some(frame) = self.frames.back_mut()
        {
            frame.follow_instruction(machine, bytes);
        }
        let has_pushed = sp == before.sp.wrapping_sub(RETURN_SIZE);
        if outcome == StepOutcome::Instruction || !has_pushed {
            return;
        }
        if self.frames.len() == MAXIMUM_DEPTH
            && let Some(frame) = self.frames.pop_front()
        {
            self.interrupt_count -= usize::from(frame.is_interrupt);
        }
        let is_interrupt = outcome == StepOutcome::Interrupt;
        self.interrupt_count += usize::from(is_interrupt);
        let jump_steps = match is_interrupt {
            true => 0,
            false => count_jump_steps(std::array::from_fn(|offset| {
                machine.peek_memory(registers.pc.wrapping_add(offset as u16))
            })),
        };
        self.frames.push_back(CallFrame {
            origin: before.pc,
            target: registers.pc,
            return_address: u16::from_le_bytes([
                machine.peek_memory(sp),
                machine.peek_memory(sp.wrapping_add(1)),
            ]),
            stack_address: sp,
            is_interrupt,
            registers: before,
            layout,
            target_layout: machine.get_memory_map().get_layout_handle(),
            frame_pointer: None,
            jump_steps,
        });
    }
}
