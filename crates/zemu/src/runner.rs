//! Running a machine in a thread of its own.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use crate::device::drive::Request;
use crate::machine::Machine;

/// T-states between two checks for a stop request.
const SLICE: u64 = 10_000;

/// A runner owns a machine while it runs in the background.
pub struct Runner {
    is_stopping: Arc<AtomicBool>,
    thread: JoinHandle<Machine>,
}

impl Runner {
    /// Start a machine in a new thread.
    ///
    /// # Arguments
    /// * `machine` - Machine to run.
    /// * `cycle_limit` - T-states to run, or nothing to run until stopped.
    /// * `report_request` - Function that is told when a program needs a
    ///   medium. Nobody can insert one, so the machine goes on without.
    ///
    /// # Returns
    /// The runner that controls the thread.
    pub fn start(
        mut machine: Machine,
        cycle_limit: Option<u64>,
        report_request: fn(&Request),
    ) -> Self {
        let is_stopping = Arc::new(AtomicBool::new(false));
        let stop_signal = Arc::clone(&is_stopping);
        let thread = thread::spawn(move || {
            let limit = cycle_limit.unwrap_or(u64::MAX);
            let end = machine.get_clock().saturating_add(limit);
            while !stop_signal.load(Ordering::Relaxed) {
                let remaining = end.saturating_sub(machine.get_clock());
                if remaining == 0 {
                    break;
                }
                machine.run_cycles(remaining.min(SLICE));
                if let Some(request) = machine.get_request() {
                    report_request(request);
                    machine.go_on();
                }
            }
            machine
        });
        Self {
            is_stopping,
            thread,
        }
    }

    /// Ask the machine to stop soon. Does not wait for it.
    pub fn request_stop(&self) {
        self.is_stopping.store(true, Ordering::Relaxed);
    }

    /// Wait until the machine has stopped.
    ///
    /// # Returns
    /// The machine, in the state in which it stopped.
    pub fn wait(self) -> Machine {
        self.thread.join().expect("the machine thread panicked")
    }
}
