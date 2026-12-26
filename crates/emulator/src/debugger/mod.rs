//! Controlling and inspecting a machine.
//!
//! The debugger offers operations and returns data. Turning commands into
//! operations and results into text is up to the program that uses it.

mod calls;
mod history;
pub mod register_access;
pub mod symbols;
mod tool;

pub use calls::CallFrame;
pub use history::{HistoryEntry, HistoryEvent};
pub use tool::{Tool, ToolError};

use std::collections::{BTreeSet, VecDeque};

use crate::cpu::StepOutcome;
use crate::disassembler::Disassembly;
use crate::drive::Request;
use crate::machine::{Machine, StepResult};
use calls::CallStack;
use history::History;
use symbols::Symbols;

/// Steps between two checks for a pause request.
const PAUSE_INTERVAL: u32 = 4096;

/// A goal tells how far to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// Until something else stops the machine.
    Endless,
    /// For a number of steps.
    Steps(u64),
    /// Until the next instruction is at an address.
    Address(u16),
    /// Until a number of T-states has passed.
    Cycles(u64),
    /// Until fewer call frames are left than this.
    FramesBelow(usize),
}

/// A stop reason tells why the machine stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The goal was reached.
    Goal,
    /// The next instruction has a breakpoint.
    Breakpoint,
    /// The user asked for a pause.
    Pause,
    /// A drive needs a medium. The machine knows the request.
    Request,
}

/// A debugger owns a machine and records what it does.
pub struct Debugger {
    machine: Machine,
    /// One entry for each address, true if it has a breakpoint.
    has_breakpoint: Vec<bool>,
    breakpoints: BTreeSet<u16>,
    calls: CallStack,
    history: History,
    /// True if nobody has asked for the request that stopped the machine.
    is_request_new: bool,
    /// Names of addresses.
    pub symbols: Symbols,
}

impl Debugger {
    /// Attach a debugger to a machine.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Returns
    /// The debugger.
    pub fn new(machine: Machine) -> Self {
        Self {
            machine,
            has_breakpoint: vec![false; 0x10000],
            breakpoints: BTreeSet::new(),
            calls: CallStack::default(),
            history: History::default(),
            is_request_new: false,
            symbols: Symbols::default(),
        }
    }

    /// Give the machine back.
    ///
    /// # Returns
    /// The machine in its current state.
    pub fn into_machine(self) -> Machine {
        self.machine
    }

    /// Get the machine to look at it.
    ///
    /// # Returns
    /// The machine.
    pub fn get_machine(&self) -> &Machine {
        &self.machine
    }

    /// Get the machine to change it.
    ///
    /// # Returns
    /// The machine.
    pub fn get_machine_mut(&mut self) -> &mut Machine {
        &mut self.machine
    }

    /// Get the address of the next instruction.
    ///
    /// # Returns
    /// The value of PC.
    pub fn get_pc(&self) -> u16 {
        self.machine.cpu.registers.pc
    }

    /// Reset the machine and forget calls and history. Breakpoints and
    /// names stay.
    pub fn reset(&mut self) {
        self.machine.reset();
        self.calls = CallStack::default();
        self.history = History::default();
    }

    /// Set a breakpoint.
    ///
    /// # Arguments
    /// * `address` - Address of an instruction.
    pub fn add_breakpoint(&mut self, address: u16) {
        self.breakpoints.insert(address);
        self.has_breakpoint[usize::from(address)] = true;
    }

    /// Remove a breakpoint.
    ///
    /// # Arguments
    /// * `address` - Address of the breakpoint.
    ///
    /// # Returns
    /// True if there was one.
    pub fn remove_breakpoint(&mut self, address: u16) -> bool {
        self.has_breakpoint[usize::from(address)] = false;
        self.breakpoints.remove(&address)
    }

    /// Get all breakpoints.
    ///
    /// # Returns
    /// Their addresses in ascending order.
    pub fn get_breakpoints(&self) -> &BTreeSet<u16> {
        &self.breakpoints
    }

    /// Get the calls that have not returned yet.
    ///
    /// # Returns
    /// The frames, the oldest first.
    pub fn get_calls(&self) -> &VecDeque<CallFrame> {
        self.calls.get_frames()
    }

    /// Get the most recent steps.
    ///
    /// # Returns
    /// The entries, the oldest first.
    pub fn get_history(&self) -> &VecDeque<HistoryEntry> {
        self.history.get_entries()
    }

    /// Take the request that has stopped the machine.
    ///
    /// # Returns
    /// The request, or nothing if there is none or it was taken before.
    pub fn take_new_request(&mut self) -> Option<Request> {
        let is_new = std::mem::take(&mut self.is_request_new);
        let request = self.machine.get_request().filter(|_| is_new);
        request.cloned()
    }

    /// Disassemble one instruction in memory.
    ///
    /// # Arguments
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// The instruction.
    pub fn disassemble(&self, address: u16) -> Disassembly {
        let read = |address| self.machine.peek_memory(address);
        Disassembly::decode(&read, address)
    }

    /// Run until a goal is reached, but at least one step.
    ///
    /// # Arguments
    /// * `goal` - How far to run.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Why the machine stopped.
    ///
    /// # Details
    /// If the machine stands at a request, it goes on without a medium
    /// unless one was inserted in the meantime.
    pub fn run(
        &mut self,
        goal: Goal,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> StopReason {
        self.machine.go_on();
        let start_clock = self.machine.get_clock();
        let mut steps = 0;
        let mut countdown = PAUSE_INTERVAL;
        loop {
            if self.execute_step() == StepResult::Waiting {
                return StopReason::Request;
            }
            steps += 1;
            let pc = self.get_pc();
            let is_reached = match goal {
                Goal::Endless => false,
                Goal::Steps(count) => steps >= count,
                Goal::Address(address) => pc == address,
                Goal::Cycles(cycles) => {
                    self.machine.get_clock() - start_clock >= cycles
                }
                Goal::FramesBelow(count) => {
                    self.calls.get_frames().len() < count
                }
            };
            if is_reached {
                return StopReason::Goal;
            }
            if self.has_breakpoint[usize::from(pc)] {
                return StopReason::Breakpoint;
            }
            countdown -= 1;
            if countdown == 0 {
                if is_pausing() {
                    return StopReason::Pause;
                }
                countdown = PAUSE_INTERVAL;
            }
        }
    }

    /// Execute one instruction and everything it calls.
    ///
    /// # Arguments
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Why the machine stopped.
    ///
    /// # Details
    /// Interrupts that come first and repeated block instructions are also
    /// completed. A call ends wherever the routine returns to, which can be
    /// behind data that follows the call.
    pub fn step_over(
        &mut self,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> StopReason {
        self.machine.go_on();
        let start = self.get_pc();
        let is_block = self.is_repeated_block(start);
        loop {
            let depth = self.calls.get_frames().len();
            let result = self.execute_step();
            if result == StepResult::Waiting {
                return StopReason::Request;
            }
            if self.calls.get_frames().len() > depth {
                let reason = self.run(Goal::FramesBelow(depth + 1), is_pausing);
                if reason != StopReason::Goal {
                    return reason;
                }
            }
            let is_done = match result {
                StepResult::Executed(StepOutcome::Interrupt) => {
                    self.get_pc() != start
                }
                _ => !is_block || self.get_pc() != start,
            };
            if is_done {
                return StopReason::Goal;
            }
            if is_pausing() {
                return StopReason::Pause;
            }
        }
    }

    /// Run until the current routine has returned.
    ///
    /// # Arguments
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Why the machine stopped, or nothing if no call was recorded.
    pub fn finish_call(
        &mut self,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Option<StopReason> {
        match self.calls.get_frames().len() {
            0 => None,
            depth => Some(self.run(Goal::FramesBelow(depth), is_pausing)),
        }
    }

    /// Execute one step and record it.
    ///
    /// # Returns
    /// What happened.
    fn execute_step(&mut self) -> StepResult {
        let clock = self.machine.get_clock();
        let pc = self.get_pc();
        let sp = self.machine.cpu.registers.sp;
        let is_halted = self.machine.cpu.is_halted;
        let bytes: [u8; 4] = std::array::from_fn(|offset| {
            self.machine.peek_memory(pc.wrapping_add(offset as u16))
        });
        let result = self.machine.step();
        let outcome = match result {
            StepResult::Executed(outcome) => outcome,
            StepResult::Served => {
                self.history.record(clock, pc, HistoryEvent::Served);
                return result;
            }
            StepResult::Waiting => {
                self.is_request_new = true;
                return result;
            }
        };
        match outcome {
            StepOutcome::Interrupt => {
                self.history.record(clock, pc, HistoryEvent::Interrupt);
            }
            _ if is_halted => {}
            _ => {
                let event = HistoryEvent::Instruction(bytes);
                self.history.record(clock, pc, event);
            }
        }
        self.calls.update(&self.machine, outcome, pc, sp);
        result
    }

    /// Check for an instruction such as `LDIR`.
    ///
    /// # Arguments
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// True if the instruction there repeats itself.
    fn is_repeated_block(&self, address: u16) -> bool {
        let opcode = self.machine.peek_memory(address.wrapping_add(1));
        self.machine.peek_memory(address) == 0xED && opcode & 0xF4 == 0xB0
    }
}
