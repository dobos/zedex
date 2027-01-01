//! Recording calls while the machine runs.

use std::collections::VecDeque;

use crate::machine::Machine;
use crate::memory::LayoutHandle;
use crate::target::{RETURN_SIZE, Registers, StepOutcome};

/// Most frames kept. Endless recursion drops the oldest ones.
const MAXIMUM_DEPTH: usize = 1024;

/// A call frame is a call or an interrupt that has not returned yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallFrame {
    /// Address of the call, or of the interrupted instruction.
    pub origin: u16,
    /// Address of the called routine.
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
    /// What the first instruction of the routine sees. The call can have
    /// switched something.
    pub target_layout: LayoutHandle,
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

    /// Update the frames after a step.
    ///
    /// # Arguments
    /// * `machine` - The machine after the step.
    /// * `outcome` - What the CPU did.
    /// * `before` - The registers before the step.
    /// * `layout` - What the CPU saw before the step.
    ///
    /// # Details
    /// A frame ends when SP moves above its return address, no matter how.
    pub(super) fn update(
        &mut self,
        machine: &Machine,
        outcome: StepOutcome,
        before: Registers,
        layout: LayoutHandle,
    ) {
        let registers = &machine.cpu.registers;
        let sp = registers.sp;
        while let Some(frame) = self.frames.back()
            && sp.wrapping_sub(frame.stack_address) as i16 > 0
        {
            self.interrupt_count -= usize::from(frame.is_interrupt);
            self.frames.pop_back();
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
            target_layout: machine
                .get_memory_map()
                .get_fetch_layout(registers.pc),
        });
    }
}
