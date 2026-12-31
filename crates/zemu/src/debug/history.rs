//! Remembering the most recent steps.

use std::collections::VecDeque;

use crate::memory::LayoutHandle;
use crate::target::Disassembly;

/// Number of steps remembered.
const CAPACITY: usize = 4096;

/// A history event is what happened in one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryEvent {
    /// An instruction was executed. Holds the memory at its address.
    Instruction([u8; 4]),
    /// An interrupt was accepted.
    Interrupt,
    /// A drive did the work of the routine at this address.
    Served,
}

/// A history entry describes one step of the past.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Time at which the step began.
    pub clock: u64,
    /// PC at the beginning of the step.
    pub address: u16,
    /// What the CPU saw at the beginning of the step.
    pub layout: LayoutHandle,
    /// What happened.
    pub event: HistoryEvent,
}

impl HistoryEntry {
    /// Disassemble the instruction as it was when it was executed.
    ///
    /// # Returns
    /// The instruction, or nothing if none was executed.
    pub fn disassemble(&self) -> Option<Disassembly> {
        let HistoryEvent::Instruction(bytes) = self.event else {
            return None;
        };
        let read = |address: u16| {
            let offset = usize::from(address.wrapping_sub(self.address));
            bytes.get(offset).copied().unwrap_or(0)
        };
        Some(Disassembly::decode(&read, self.address))
    }
}

/// A history keeps the most recent steps.
#[derive(Default)]
pub(super) struct History {
    entries: VecDeque<HistoryEntry>,
}

impl History {
    /// Get the entries.
    ///
    /// # Returns
    /// The entries, the oldest first.
    pub(super) fn get_entries(&self) -> &VecDeque<HistoryEntry> {
        &self.entries
    }

    /// Record a step.
    ///
    /// # Arguments
    /// * `clock` - Time at which the step began.
    /// * `address` - PC at the beginning of the step.
    /// * `layout` - What the CPU saw then.
    /// * `event` - What happened.
    pub(super) fn record(
        &mut self,
        clock: u64,
        address: u16,
        layout: LayoutHandle,
        event: HistoryEvent,
    ) {
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(HistoryEntry {
            clock,
            address,
            layout,
            event,
        });
    }
}
