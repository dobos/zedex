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
mod places;
pub mod registers;
mod stack;
pub mod symbols;
mod text;
mod tool;
pub mod variables;

pub use calls::{CallFrame, StackFrame};
pub use console::{hold_keys, load_matching_symbols};
pub use history::{HistoryEntry, HistoryEvent};
pub use mode::{DebugMode, LoadedProgram, debug_machine};
pub use places::{AddressView, Condition, Place};
pub use text::{format_address, parse_address};
pub use tool::{Suggestion, Tool, ToolError};

use std::collections::{BTreeMap, VecDeque};

use crate::device::drive::Request;
use crate::machine::{Machine, StepResult};
use crate::memory::{LayoutHandle, Location, MemoryLayout};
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
    /// Until the next instruction is at a place.
    Place(Place),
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
    /// One entry for each address, true if a breakpoint can be there. This
    /// makes all others fast.
    has_candidate: Vec<bool>,
    /// The breakpoints. Some stop only under a condition.
    breakpoints: BTreeMap<Place, Option<Condition>>,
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
            has_candidate: vec![false; 0x10000],
            breakpoints: BTreeMap::new(),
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

    /// Set a breakpoint that always stops.
    ///
    /// # Arguments
    /// * `place` - Place of an instruction. A breakpoint that is there loses
    ///   its condition.
    pub fn add_breakpoint(&mut self, place: impl Into<Place>) {
        self.set_breakpoint(place.into(), None);
    }

    /// Set a breakpoint.
    ///
    /// # Arguments
    /// * `place` - Place of an instruction. It replaces a breakpoint that is
    ///   there.
    /// * `condition` - When to stop, or nothing to stop always.
    pub fn set_breakpoint(
        &mut self,
        place: Place,
        condition: Option<Condition>,
    ) {
        self.breakpoints.insert(place, condition);
        self.refresh_candidates();
    }

    /// Remove a breakpoint.
    ///
    /// # Arguments
    /// * `place` - Place of the breakpoint.
    ///
    /// # Returns
    /// True if there was one.
    pub fn remove_breakpoint(&mut self, place: impl Into<Place>) -> bool {
        let is_removed = self.breakpoints.remove(&place.into()).is_some();
        self.refresh_candidates();
        is_removed
    }

    /// Find the addresses at which breakpoints can be.
    fn refresh_candidates(&mut self) {
        self.has_candidate.fill(false);
        let map = self.machine.get_memory_map();
        for place in self.breakpoints.keys() {
            for address in place.list_addresses(map) {
                self.has_candidate[usize::from(address)] = true;
            }
        }
    }

    /// Get all breakpoints.
    ///
    /// # Returns
    /// Their places with their conditions.
    pub fn get_breakpoints(&self) -> &BTreeMap<Place, Option<Condition>> {
        &self.breakpoints
    }

    /// Check whether a breakpoint stops the machine where it is now.
    ///
    /// # Returns
    /// True if the next instruction has one and its condition is met.
    pub fn is_at_breakpoint(&self) -> bool {
        let pc = self.get_pc();
        if !self.has_candidate[usize::from(pc)] {
            return false;
        }
        let map = self.machine.get_memory_map();
        self.breakpoints.iter().any(|(place, condition)| {
            place.is_reached(map, pc)
                && condition
                    .is_none_or(|condition| condition.is_met(&self.machine))
        })
    }

    /// Add the memory that the CPU sees to an address.
    ///
    /// # Arguments
    /// * `address` - Address of the CPU.
    ///
    /// # Returns
    /// The location.
    pub fn locate(&self, address: u16) -> Location {
        self.machine.get_memory_map().get_layout().locate(address)
    }

    /// Get what the next instruction sees.
    ///
    /// # Returns
    /// The handle of the layout. It differs from what the CPU sees now if a
    /// device switches something as soon as the instruction is fetched.
    fn get_next_layout(&self) -> LayoutHandle {
        let map = self.machine.get_memory_map();
        map.get_fetch_layout(self.get_pc())
    }

    /// Find the next instruction.
    ///
    /// # Returns
    /// PC and the memory from which the instruction will come.
    pub fn locate_next(&self) -> Location {
        self.get_next_view().locate(self.get_pc())
    }

    /// Get names and memories as the next instruction sees them.
    ///
    /// # Returns
    /// The view. For values in registers, `get_view` is meant.
    pub fn get_next_view(&self) -> AddressView<'_> {
        self.get_earlier_view(self.get_next_layout())
    }

    /// Disassemble the next instruction.
    ///
    /// # Returns
    /// The instruction.
    pub fn disassemble_next(&self) -> Disassembly {
        self.disassemble_with(self.get_next_view().layout, self.get_pc())
    }

    /// Get names and memories as the CPU sees them now.
    ///
    /// # Returns
    /// The view.
    pub fn get_view(&self) -> AddressView<'_> {
        self.build_view(self.machine.get_memory_map().get_layout())
    }

    /// Get names and memories as the CPU saw them earlier.
    ///
    /// # Arguments
    /// * `layout` - The layout at that time.
    ///
    /// # Returns
    /// The view.
    pub fn get_earlier_view(&self, layout: LayoutHandle) -> AddressView<'_> {
        let map = self.machine.get_memory_map();
        self.build_view(map.get_earlier_layout(layout))
    }

    /// Connect the names with a layout.
    ///
    /// # Arguments
    /// * `layout` - The layout.
    ///
    /// # Returns
    /// The view.
    pub fn build_view<'a>(
        &'a self,
        layout: &'a MemoryLayout,
    ) -> AddressView<'a> {
        AddressView {
            symbols: &self.symbols,
            map: self.machine.get_memory_map(),
            layout,
        }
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
        let mut layout = self.get_next_layout();
        let mut stack_start = registers.sp;
        let mut frames = Vec::new();
        for call in self.calls.get_frames().iter().rev() {
            frames.push(StackFrame {
                address,
                stack_start,
                registers: registers.clone(),
                layout,
                entry: Some(call.clone()),
            });
            address = call.origin;
            registers = &call.registers;
            layout = call.layout;
            stack_start = call.stack_address.wrapping_add(RETURN_SIZE);
        }
        frames.push(StackFrame {
            address,
            stack_start,
            registers: registers.clone(),
            layout,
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

    /// Disassemble one instruction that the CPU may not see now.
    ///
    /// # Arguments
    /// * `layout` - What is visible for this purpose.
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// The instruction.
    pub fn disassemble_with(
        &self,
        layout: &MemoryLayout,
        address: u16,
    ) -> Disassembly {
        let read = |address| self.read_with(layout, address);
        Disassembly::decode(&read, address)
    }

    /// Read a byte that the CPU may not see now.
    ///
    /// # Arguments
    /// * `layout` - What is visible for this purpose.
    /// * `address` - Address of the byte.
    ///
    /// # Returns
    /// The byte, or `FF` where no memory is.
    fn read_with(&self, layout: &MemoryLayout, address: u16) -> u8 {
        let map = self.machine.get_memory_map();
        match layout.find_byte(address) {
            // The machine also knows registers in memory.
            byte if byte == map.locate_address(address) => {
                self.machine.peek_memory(address)
            }
            Some((memory, offset)) => map.get_bytes(memory)[offset],
            None => u8::MAX,
        }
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
                Goal::Place(place) => {
                    place.is_reached(self.machine.get_memory_map(), pc)
                }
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
            if self.is_at_breakpoint() {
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
        let is_block = self.is_at_repeated_block();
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
        let is_block = self.is_at_repeated_block();
        let start_line = self.symbols.find_line_code(self.locate_next());
        let start_macro = match mode {
            LineMode::Into => None,
            LineMode::Over { entered_macros } => {
                let start = self.locate_next();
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
            let location = self.locate_next();
            let line = self.symbols.find_line_code(location);
            has_source = line.is_some();
            let is_waiting = self.machine.cpu.is_halted
                || !is_started
                || is_block && pc == start;
            if !is_waiting {
                let is_new_line = match (&start_macro, line) {
                    (_, None) => false,
                    (Some(code), _) => {
                        !self.symbols.is_in_macro(location, code)
                    }
                    (None, Some(line)) => {
                        let start = start_line.as_ref();
                        start.is_none_or(|start| start.is_left_for(&line, pc))
                    }
                };
                if is_new_line {
                    return Some(StopReason::Goal);
                }
                if self.is_at_breakpoint() {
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
        if self.is_at_breakpoint() {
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
        // The instruction can change it.
        let layout = self.get_next_layout();
        let bytes = self.read_next_bytes(layout);
        let result = self.machine.step();
        if is_in_interrupt
            || result == StepResult::Executed(StepOutcome::Interrupt)
        {
            self.interrupt_time += self.machine.get_clock() - clock;
        }
        let outcome = match result {
            StepResult::Executed(outcome) => outcome,
            StepResult::Served => {
                self.history.record(clock, pc, layout, HistoryEvent::Served);
                return result;
            }
            StepResult::Waiting => {
                self.is_request_new = true;
                return result;
            }
        };
        match outcome {
            StepOutcome::Interrupt => {
                self.history
                    .record(clock, pc, layout, HistoryEvent::Interrupt);
            }
            _ if is_halted => {}
            _ => {
                let event = HistoryEvent::Instruction(bytes);
                self.history.record(clock, pc, layout, event);
            }
        }
        self.calls.update(&self.machine, outcome, before, layout);
        result
    }

    /// Read the bytes from PC on.
    ///
    /// # Arguments
    /// * `layout` - What the next instruction sees.
    ///
    /// # Returns
    /// As many bytes as the longest instruction has.
    fn read_next_bytes(&self, layout: LayoutHandle) -> [u8; 4] {
        let pc = self.get_pc();
        let map = self.machine.get_memory_map();
        let is_visible = layout == map.get_layout_handle();
        std::array::from_fn(|offset| {
            let address = pc.wrapping_add(offset as u16);
            // This is faster, and nearly always right.
            if is_visible {
                self.machine.peek_memory(address)
            } else {
                self.read_with(map.get_earlier_layout(layout), address)
            }
        })
    }

    /// Check for an instruction such as `LDIR`.
    ///
    /// # Returns
    /// True if the next instruction repeats itself.
    fn is_at_repeated_block(&self) -> bool {
        let bytes = self.read_next_bytes(self.get_next_layout());
        is_repeated_block([bytes[0], bytes[1]])
    }
}
