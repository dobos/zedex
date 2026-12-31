//! Controlling and inspecting a machine.
//!
//! The debugger offers operations and returns data. The modules `console` and
//! `editor` turn commands into operations, and results into text.

mod calls;
mod console;
mod editor;
mod history;
mod lines;
mod mode;
pub mod registers;
mod stack;
pub mod symbols;
mod text;
mod tool;
pub mod variables;

pub use calls::{CallFrame, StackFrame};
pub use console::{hold_keys, load_matching_symbols};
pub use history::{HistoryEntry, HistoryEvent};
pub use mode::{DebugMode, debug_machine};
pub use text::parse_address;
pub use tool::{Suggestion, Tool, ToolError};

use std::collections::{BTreeSet, VecDeque};

use crate::device::drive::Request;
use crate::machine::{Machine, StepResult};
use crate::target::{Disassembly, RETURN_SIZE, StepOutcome, is_repeated_block};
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

/// A line mode tells what stepping by line passes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineMode {
    /// Only code without source.
    Into,
    /// Also calls and macros.
    Over {
        /// Number of macros that begin at the current instruction and are not
        /// passed over, because the user has entered them already.
        entered_macros: usize,
    },
}

/// A run time is the time that a machine has been running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunTime {
    /// All T-states.
    pub total: u64,
    /// Those of them that interrupts have taken.
    pub interrupts: u64,
}

impl RunTime {
    /// Calculate the time that has passed since an earlier one.
    ///
    /// # Arguments
    /// * `earlier` - The earlier time.
    ///
    /// # Returns
    /// The difference.
    pub fn subtract(self, earlier: Self) -> Self {
        Self {
            total: self.total - earlier.total,
            interrupts: self.interrupts - earlier.interrupts,
        }
    }
}

/// A debugger owns a machine and records what it does.
pub struct Debugger {
    machine: Machine,
    /// One entry for each address, true if it has a breakpoint.
    has_breakpoint: Vec<bool>,
    breakpoints: BTreeSet<u16>,
    calls: CallStack,
    history: History,
    /// T-states that interrupts have taken.
    interrupt_time: u64,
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
            interrupt_time: 0,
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

    /// Get the address of the top of the stack.
    ///
    /// # Returns
    /// The value of SP.
    pub fn get_sp(&self) -> u16 {
        self.machine.cpu.registers.sp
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

    /// List the routines that have not ended.
    ///
    /// # Returns
    /// At least one frame, that of the current routine first and the
    /// outermost one last.
    pub fn list_frames(&self) -> Vec<StackFrame> {
        let mut address = self.get_pc();
        let mut registers = &self.machine.cpu.registers;
        let mut stack_start = registers.sp;
        let mut frames = Vec::new();
        for call in self.calls.get_frames().iter().rev() {
            frames.push(StackFrame {
                address,
                stack_start,
                registers: registers.clone(),
                entry: Some(call.clone()),
            });
            address = call.origin;
            registers = &call.registers;
            stack_start = call.stack_address.wrapping_add(RETURN_SIZE);
        }
        frames.push(StackFrame {
            address,
            stack_start,
            registers: registers.clone(),
            entry: None,
        });
        frames
    }

    /// Get the most recent steps.
    ///
    /// # Returns
    /// The entries, the oldest first.
    pub fn get_history(&self) -> &VecDeque<HistoryEntry> {
        self.history.get_entries()
    }

    /// Get the time that the machine has been running.
    ///
    /// # Returns
    /// The time. Two of them tell what the code between them has cost.
    pub fn get_run_time(&self) -> RunTime {
        RunTime {
            total: self.machine.get_clock(),
            interrupts: self.interrupt_time,
        }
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
                let reason = self.finish_new_call(depth, is_pausing);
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

    /// Execute the current source line and go on to the next one.
    ///
    /// # Arguments
    /// * `mode` - What to pass over.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Why the machine stopped, or nothing if no source is known.
    ///
    /// # Details
    /// Code without source is passed over, but calls from there are followed,
    /// because they can lead back to the program. Interrupts, repeated block
    /// instructions and the wait after `HALT` belong to the line. A line that
    /// jumps to its own beginning is a line of its own each time.
    ///
    /// A macro is passed over as a whole only from its first instruction.
    /// Inside of it, its lines are executed one after another.
    pub fn step_line(
        &mut self,
        mode: LineMode,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Option<StopReason> {
        if !self.symbols.has_sources() {
            return None;
        }
        self.machine.go_on();
        let start = self.get_pc();
        let is_block = self.is_repeated_block(start);
        let start_line = self.symbols.find_line_code(start);
        let start_macro = match mode {
            LineMode::Into => None,
            LineMode::Over { entered_macros } => {
                let code = self.symbols.find_macro_code(start, entered_macros);
                code.filter(|_| start_line.is_some())
            }
        };
        let mut has_source = start_line.is_some();
        let mut is_started = false;
        let mut countdown = PAUSE_INTERVAL;
        loop {
            let depth = self.calls.get_frames().len();
            let result = self.execute_step();
            if result == StepResult::Waiting {
                return Some(StopReason::Request);
            }
            let is_interrupt =
                result == StepResult::Executed(StepOutcome::Interrupt);
            let is_passed =
                is_interrupt || mode != LineMode::Into && has_source;
            if is_passed && self.calls.get_frames().len() > depth {
                let reason = self.finish_new_call(depth, is_pausing);
                if reason != StopReason::Goal {
                    return Some(reason);
                }
            }
            // An interrupt can come before the first instruction.
            is_started |= !is_interrupt;
            let pc = self.get_pc();
            let line = self.symbols.find_line_code(pc);
            has_source = line.is_some();
            let is_waiting = self.machine.cpu.is_halted
                || !is_started
                || is_block && pc == start;
            if !is_waiting {
                let position = u32::from(pc);
                let is_new_line = match (&start_macro, line) {
                    (_, None) => false,
                    (Some(code), _) => !code.contains(&position),
                    (None, Some(line)) => {
                        let start = start_line.as_ref();
                        start.is_none_or(|start| start.is_left_for(&line, pc))
                    }
                };
                if is_new_line {
                    return Some(StopReason::Goal);
                }
                if self.has_breakpoint[usize::from(pc)] {
                    return Some(StopReason::Breakpoint);
                }
            }
            countdown -= 1;
            if countdown == 0 {
                if is_pausing() {
                    return Some(StopReason::Pause);
                }
                countdown = PAUSE_INTERVAL;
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

    /// Run until a call or an interrupt that has just begun has returned.
    ///
    /// # Arguments
    /// * `depth` - Number of call frames before it.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Why the machine stopped.
    fn finish_new_call(
        &mut self,
        depth: usize,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> StopReason {
        if self.has_breakpoint[usize::from(self.get_pc())] {
            return StopReason::Breakpoint;
        }
        self.run(Goal::FramesBelow(depth + 1), is_pausing)
    }

    /// Execute one step and record it.
    ///
    /// # Returns
    /// What happened.
    fn execute_step(&mut self) -> StepResult {
        let clock = self.machine.get_clock();
        let is_in_interrupt = self.calls.is_in_interrupt();
        let before = self.machine.cpu.registers.clone();
        let pc = before.pc;
        let is_halted = self.machine.cpu.is_halted;
        let bytes: [u8; 4] = std::array::from_fn(|offset| {
            self.machine.peek_memory(pc.wrapping_add(offset as u16))
        });
        let result = self.machine.step();
        if is_in_interrupt
            || result == StepResult::Executed(StepOutcome::Interrupt)
        {
            self.interrupt_time += self.machine.get_clock() - clock;
        }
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
        self.calls.update(&self.machine, outcome, before);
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
        is_repeated_block([
            self.machine.peek_memory(address),
            self.machine.peek_memory(address.wrapping_add(1)),
        ])
    }
}
