//! Checks how a machine and its debugger work with drives.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use emulator::debugger::{Debugger, Goal, HistoryEvent, StopReason};
use emulator::devices::MemoryBlock;
use emulator::drive::{Drive, DriveAction, DriveAnswer, Request};
use emulator::machine::{Machine, StepResult};
use emulator::runner::Runner;

/// Address of the routine that the test drive serves.
const ROUTINE_ADDRESS: u16 = 0x0010;
/// Address of the end of this routine.
const END_ADDRESS: u16 = 0x0014;

/// A test drive serves a routine as soon as it has a medium.
struct TestDrive {
    has_medium: Arc<AtomicBool>,
}

impl Drive for TestDrive {
    fn list_addresses(&self) -> Vec<u16> {
        vec![ROUTINE_ADDRESS]
    }

    fn handle_address(&mut self, machine: &mut Machine) -> DriveAnswer {
        if !self.has_medium.load(Ordering::Relaxed) {
            return DriveAnswer::Waiting(Request {
                drive: "disk".to_string(),
                action: DriveAction::Load,
                description: "a file".to_string(),
                reason: "no disk".to_string(),
                name: None,
            });
        }
        machine.cpu.registers.pc = END_ADDRESS;
        DriveAnswer::Served
    }
}

/// Build a machine that executes NOP instructions and has a drive.
///
/// # Returns
/// The machine and the switch that inserts the medium.
fn build_machine() -> (Machine, Arc<AtomicBool>) {
    let has_medium = Arc::new(AtomicBool::new(false));
    let mut machine = Machine::new(1_000_000);
    machine.add_device(MemoryBlock::create_ram("ram", 0, 0x10000).unwrap());
    machine.add_drive(TestDrive {
        has_medium: Arc::clone(&has_medium),
    });
    (machine, has_medium)
}

/// Verify that the machine stands still until it gets a medium.
#[test]
fn verify_waiting() {
    let (mut machine, has_medium) = build_machine();
    machine.run_cycles(1000);
    let clock = machine.get_clock();
    assert_eq!(machine.cpu.registers.pc, ROUTINE_ADDRESS);
    let expected = "the program wants to load from disk: a file; no disk";
    assert_eq!(machine.get_request().unwrap().describe(), expected);
    assert_eq!(machine.step(), StepResult::Waiting);
    assert_eq!(machine.get_clock(), clock);

    has_medium.store(true, Ordering::Relaxed);
    assert_eq!(machine.step(), StepResult::Served);
    assert_eq!(machine.cpu.registers.pc, END_ADDRESS);
    assert_eq!(machine.get_clock(), clock);
    assert!(machine.get_request().is_none());
}

/// Verify that the program can go on without a medium, but only once.
#[test]
fn verify_going_on() {
    let (mut machine, _) = build_machine();
    machine.run_cycles(1000);
    machine.go_on();
    assert!(matches!(machine.step(), StepResult::Executed(_)));
    assert_eq!(machine.cpu.registers.pc, ROUTINE_ADDRESS + 1);
    machine.cpu.registers.pc = ROUTINE_ADDRESS;
    assert_eq!(machine.step(), StepResult::Waiting);

    machine.reset();
    assert!(machine.get_request().is_none());
    machine.cpu.registers.pc = ROUTINE_ADDRESS;
    assert_eq!(machine.step(), StepResult::Waiting);
}

/// Verify what the debugger reports about a drive.
#[test]
fn verify_debugger() {
    let (machine, has_medium) = build_machine();
    let mut debugger = Debugger::new(machine);
    let pause = &mut || false;
    assert_eq!(debugger.run(Goal::Endless, pause), StopReason::Request);
    assert!(debugger.take_new_request().is_some());
    assert!(debugger.take_new_request().is_none());

    has_medium.store(true, Ordering::Relaxed);
    assert_eq!(debugger.step_over(pause), StopReason::Goal);
    assert_eq!(debugger.get_pc(), END_ADDRESS);
    let entry = debugger.get_history().back().unwrap();
    assert_eq!(entry.event, HistoryEvent::Served);
    assert_eq!(entry.address, ROUTINE_ADDRESS);
    assert!(entry.disassemble().is_none());
}

/// Verify that a machine without a user reports a request and goes on.
#[test]
fn verify_runner() {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let (machine, _) = build_machine();
    let runner = Runner::start(machine, Some(1000), |_| {
        COUNT.fetch_add(1, Ordering::Relaxed);
    });
    let machine = runner.wait();
    assert!(machine.get_clock() >= 1000);
    assert_eq!(COUNT.load(Ordering::Relaxed), 1);
}
