//! Checks the debugger core with small programs.

mod console;
mod editor;
mod lines;
mod places;
mod registers;
mod symbols;

use zemu::debug::registers::find_register;
use zemu::debug::{Debugger, Goal, StopReason};
use zemu::device::{Device, Effect};
use zemu::machine::Machine;
use zemu::memory::{Memory, MemoryMap};

/// A pulse requests one interrupt at a given time until it is accepted.
struct Pulse {
    time: Option<u64>,
    is_active: bool,
}

impl Device for Pulse {
    fn get_name(&self) -> &str {
        "pulse"
    }

    fn get_next_event(&self) -> Option<u64> {
        self.time
    }

    fn handle_event(&mut self, _clock: u64, _memory: &MemoryMap) -> Effect {
        self.time = None;
        self.is_active = true;
        Effect::None
    }

    fn is_requesting_interrupt(&self) -> bool {
        self.is_active
    }

    fn acknowledge_interrupt(&mut self) -> u8 {
        self.is_active = false;
        0xFF
    }
}

/// Build a debugger for a machine with 64K RAM.
///
/// # Arguments
/// * `code` - Pairs of address and bytes to load.
///
/// # Returns
/// The debugger.
fn build_debugger(code: &[(u16, &[u8])]) -> Debugger {
    let mut machine = Machine::new(1_000_000);
    machine
        .add_memory_at(0, Memory::create_ram("ram", 0x10000))
        .unwrap();
    machine.cpu.registers.sp = 0;
    for (address, bytes) in code {
        for (offset, &byte) in bytes.iter().enumerate() {
            assert!(machine.poke_memory(address + offset as u16, byte));
        }
    }
    Debugger::new(machine)
}

/// Never ask for a pause.
///
/// # Returns
/// False.
fn is_never_pausing() -> bool {
    false
}

/// Verify the goals, breakpoints and pausing.
#[test]
fn verify_running() {
    // INC A; INC A; INC A; JR 0000
    let mut debugger = build_debugger(&[(0, &[0x3C, 0x3C, 0x3C, 0x18, 0xFB])]);
    let pause = &mut is_never_pausing;
    assert_eq!(debugger.run(Goal::Steps(2), pause), StopReason::Goal);
    assert_eq!(debugger.get_pc(), 2);
    assert_eq!(debugger.run(Goal::Place(0.into()), pause), StopReason::Goal);
    assert_eq!(debugger.get_pc(), 0);

    debugger.add_breakpoint(1);
    for _ in 0..2 {
        let reason = debugger.run(Goal::Endless, pause);
        assert_eq!(reason, StopReason::Breakpoint);
        assert_eq!(debugger.get_pc(), 1);
    }
    assert!(debugger.remove_breakpoint(1));
    assert!(!debugger.remove_breakpoint(1));
    let reason = debugger.run(Goal::Endless, &mut || true);
    assert_eq!(reason, StopReason::Pause);

    let clock = debugger.get_machine().get_clock();
    debugger.run(Goal::Cycles(1000), pause);
    let passed = debugger.get_machine().get_clock() - clock;
    assert!((1000..1012).contains(&passed));
}

/// Verify call frames, `finish` and stepping over calls.
#[test]
fn verify_calls() {
    let mut debugger = build_debugger(&[
        // CALL 0100; NOP
        (0x0000, &[0xCD, 0x00, 0x01, 0x00]),
        // RST 28; one byte of data; RET
        (0x0100, &[0xEF, 0xFF, 0xC9]),
        // POP HL; INC HL; PUSH HL; RET: skips the byte behind the call
        (0x0028, &[0xE1, 0x23, 0xE5, 0xC9]),
    ]);
    let pause = &mut is_never_pausing;
    assert_eq!(debugger.finish_call(pause), None);
    debugger.run(Goal::Place(0x0028.into()), pause);
    let frames: Vec<_> = debugger.get_calls().iter().cloned().collect();
    assert_eq!(frames.len(), 2);
    assert_eq!((frames[0].origin, frames[0].target), (0x0000, 0x0100));
    assert_eq!(frames[0].return_address, 0x0003);
    assert_eq!((frames[1].origin, frames[1].target), (0x0100, 0x0028));
    let frames: Vec<_> = debugger
        .list_frames()
        .iter()
        .map(|frame| (frame.address, frame.stack_start, frame.entry.is_some()))
        .collect();
    let expected = [
        (0x0028, 0xFFFC, true),
        (0x0100, 0xFFFE, true),
        (0x0000, 0x0000, false),
    ];
    assert_eq!(frames, expected);

    debugger.reset();
    debugger.get_machine_mut().cpu.registers.set_hl(0x1234);
    debugger.run(Goal::Place(0x0100.into()), pause);
    // The called routine changes a register.
    debugger.get_machine_mut().cpu.registers.set_hl(0x5678);
    debugger.run(Goal::Place(0x0028.into()), pause);
    debugger.run(Goal::Steps(1), pause);
    let frames = debugger.list_frames();
    // POP HL has dropped the frame of RST.
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].registers.get_hl(), 0x0101);
    assert_eq!(frames[1].registers.get_hl(), 0x1234);
    assert_eq!(frames[1].registers.pc, 0x0000);

    debugger.reset();
    debugger.get_machine_mut().cpu.registers.sp = 0;
    debugger.run(Goal::Place(0x0100.into()), pause);
    // The routine drops its frame with POP, so the step ends there.
    assert_eq!(debugger.step_over(pause), StopReason::Goal);
    assert_eq!(debugger.get_pc(), 0x0029);
    assert_eq!(debugger.finish_call(pause), Some(StopReason::Goal));
    assert_eq!(debugger.get_pc(), 0x0003);
    assert!(debugger.get_calls().is_empty());

    debugger.reset();
    debugger.get_machine_mut().cpu.registers.sp = 0;
    debugger.add_breakpoint(0x0102);
    assert_eq!(debugger.step_over(pause), StopReason::Breakpoint);
    assert_eq!(debugger.get_calls().len(), 1);

    // The first instruction of the routine counts, too.
    debugger.reset();
    debugger.add_breakpoint(0x0100);
    assert_eq!(debugger.step_over(pause), StopReason::Breakpoint);
    assert_eq!(debugger.get_pc(), 0x0100);
}

/// Verify that a call through a register belongs to the routine it reaches.
#[test]
fn verify_calls_through_registers() {
    let mut debugger = build_debugger(&[
        // EI; CALL 0100; CALL 0110; CALL 0120
        (0x0000, &[0xFB, 0xCD, 0x00, 0x01]),
        (0x0004, &[0xCD, 0x10, 0x01, 0xCD, 0x20, 0x01]),
        // JP (HL)
        (0x0100, &[0xE9]),
        // PUSH DE; RET
        (0x0110, &[0xD5, 0xC9]),
        // JP (IX)
        (0x0120, &[0xDD, 0xE9]),
        // RET
        (0x0200, &[0xC9]),
        (0x0210, &[0xC9]),
        (0x0220, &[0xC9]),
        // EI; RET
        (0x0038, &[0xFB, 0xC9]),
    ]);
    let registers = &mut debugger.get_machine_mut().cpu.registers;
    registers.interrupt_mode = 1;
    registers.set_hl(0x0200);
    registers.set_de(0x0210);
    registers.ix = 0x0220;
    // The first interrupt comes before the first jump.
    debugger.get_machine_mut().add_device(Pulse {
        time: Some(5),
        is_active: false,
    });
    let pause = &mut is_never_pausing;
    let mut targets = Vec::new();
    for _ in 0..15 {
        debugger.run(Goal::Steps(1), pause);
        let calls = debugger.get_calls().iter().map(|call| call.target);
        targets.push((debugger.get_pc(), calls.collect::<Vec<_>>()));
    }
    let expected = [
        (0x0001, vec![]),
        (0x0100, vec![0x0100]),
        (0x0038, vec![0x0100, 0x0038]),
        (0x0039, vec![0x0100, 0x0038]),
        (0x0100, vec![0x0100]),
        (0x0200, vec![0x0200]),
        (0x0004, vec![]),
        (0x0110, vec![0x0110]),
        // Between PUSH and RET.
        (0x0111, vec![0x0110]),
        (0x0210, vec![0x0210]),
        (0x0007, vec![]),
        (0x0120, vec![0x0120]),
        (0x0220, vec![0x0220]),
        (0x000A, vec![]),
        (0x000B, vec![]),
    ];
    assert_eq!(targets, expected);
}

/// Verify that a routine keeps its frame pointer while IX has another value.
#[test]
fn verify_frame_pointers() {
    let mut debugger = build_debugger(&[
        // CALL 0100
        (0x0000, &[0xCD, 0x00, 0x01]),
        // PUSH IX; LD IX,0000; ADD IX,SP
        (0x0100, &[0xDD, 0xE5, 0xDD, 0x21, 0x00, 0x00, 0xDD, 0x39]),
        // LD IX,1234; CALL 0200
        (0x0108, &[0xDD, 0x21, 0x34, 0x12, 0xCD, 0x00, 0x02]),
        // RET
        (0x0200, &[0xC9]),
    ]);
    debugger.get_machine_mut().cpu.registers.ix = 0x5555;
    let pause = &mut is_never_pausing;
    debugger.run(Goal::Place(0x0100.into()), pause);
    let list_pointers = |debugger: &Debugger| -> Vec<u16> {
        let frames = debugger.list_frames();
        frames.iter().map(|frame| frame.frame_pointer).collect()
    };
    // Until a routine says something else, it is what IX has.
    assert_eq!(list_pointers(&debugger), [0x5555, 0x5555]);
    debugger.run(Goal::Place(0x010C.into()), pause);
    assert_eq!(list_pointers(&debugger), [0xFFFC, 0x5555]);
    debugger.run(Goal::Place(0x0200.into()), pause);
    assert_eq!(list_pointers(&debugger), [0x1234, 0xFFFC, 0x5555]);
    // The registers themselves stay as they are.
    assert_eq!(debugger.list_frames()[1].registers.ix, 0x1234);

    // The variables follow what the user changes, but not in other routines.
    debugger.run(Goal::Steps(1), pause);
    assert_eq!(list_pointers(&debugger), [0xFFFC, 0x5555]);
    let mut change = |name: &str, value: u16| {
        let register = find_register(name).unwrap();
        assert!(debugger.write_register(register, value));
        list_pointers(&debugger)
    };
    assert_eq!(change("hl", 0x4321), [0xFFFC, 0x5555]);
    assert_eq!(change("ix", 0x4321), [0x4321, 0x5555]);
}

/// Verify that `PUSH` and `RET` used as a jump is not taken for a call.
#[test]
fn verify_jump_by_return() {
    // LD HL,0100; PUSH HL; RET. At 0100: NOP.
    let mut debugger = build_debugger(&[(0, &[0x21, 0x00, 0x01, 0xE5, 0xC9])]);
    debugger.run(Goal::Steps(3), &mut is_never_pausing);
    assert_eq!(debugger.get_pc(), 0x0100);
    assert!(debugger.get_calls().is_empty());
}

/// Verify that stepping over completes block instructions and interrupts.
#[test]
fn verify_stepping_over_interrupts() {
    let mut debugger = build_debugger(&[
        // IM 1; EI; LD BC,0100; LDIR; NOP
        (0, &[0xED, 0x56, 0xFB, 0x01, 0x00, 0x01, 0xED, 0xB0, 0x00]),
        // LD A,55; RET
        (0x0038, &[0x3E, 0x55, 0xC9]),
    ]);
    let registers = &mut debugger.get_machine_mut().cpu.registers;
    registers.set_hl(0x4000);
    registers.set_de(0x5000);
    debugger.get_machine_mut().add_device(Pulse {
        time: Some(500),
        is_active: false,
    });
    let pause = &mut is_never_pausing;
    debugger.run(Goal::Place(6.into()), pause);
    assert_eq!(debugger.step_over(pause), StopReason::Goal);
    assert_eq!(debugger.get_pc(), 8);
    assert_eq!(debugger.get_machine().cpu.registers.get_bc(), 0);
    assert_eq!(debugger.get_machine().cpu.registers.a, 0x55);
}

/// Verify that the instruction behind `HALT` is reached after the interrupt.
#[test]
fn verify_place_behind_halt() {
    // IM 1; EI; HALT; INC A; JR to itself. At 0038: EI; RET.
    let code = [0xED, 0x56, 0xFB, 0x76, 0x3C, 0x18, 0xFE];
    for has_breakpoint in [false, true] {
        let mut debugger =
            build_debugger(&[(0, &code), (0x0038, &[0xFB, 0xC9])]);
        debugger.get_machine_mut().add_device(Pulse {
            time: Some(1000),
            is_active: false,
        });
        let (goal, expected) = if has_breakpoint {
            debugger.add_breakpoint(4);
            (Goal::Endless, StopReason::Breakpoint)
        } else {
            (Goal::Place(4.into()), StopReason::Goal)
        };
        assert_eq!(debugger.run(goal, &mut is_never_pausing), expected);
        assert_eq!(debugger.get_pc(), 4);
        assert!(!debugger.get_machine().cpu.is_halted);
        assert!(debugger.get_machine().get_clock() > 1000);
    }
}

/// Verify the history, also after the code has changed.
#[test]
fn verify_history() {
    // LD A,3C; LD (0000),A; HALT
    let code = [0x3E, 0x3C, 0x32, 0x00, 0x00, 0x76];
    let mut debugger = build_debugger(&[(0, &code)]);
    debugger.run(Goal::Steps(10), &mut is_never_pausing);
    let texts: Vec<String> = debugger
        .get_history()
        .iter()
        .map(|entry| entry.disassemble().unwrap().text)
        .collect();
    assert_eq!(texts, ["LD A,0x3C", "LD (0x0000),A", "HALT"]);
    assert_eq!(debugger.get_history()[1].clock, 7);
}

/// Verify that endless recursion neither fails nor uses up memory.
#[test]
fn verify_endless_recursion() {
    // CALL 0000
    let mut debugger = build_debugger(&[(0, &[0xCD, 0x00, 0x00])]);
    debugger.run(Goal::Steps(20_000), &mut is_never_pausing);
    assert_eq!(debugger.get_calls().len(), 1024);
    assert_eq!(debugger.get_history().len(), 4096);
}
