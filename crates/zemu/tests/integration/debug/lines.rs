//! Checks source lines, stepping by line and the time that code takes.

use zemu::debug::symbols::{LineLevel, SymbolTable};
use zemu::debug::{Debugger, LineMode, RunTime, StopReason};
use zemu::device::{Device, Effect};
use zemu::machine::Machine;
use zemu::memory::{Memory, MemoryMap};

/// Lines of the program below. The macro in line 2 is used in line 12.
const DEBUG_FILE: &str = "\
zasm-debug 1
file 1 src/my test.asm
code 0100 3 1 10
code 0103 2 1 11
code 0105 1 1 3
code 0106 3 1 4
code 0109 2 1 13
code 010B 2 1 14
code 010D 1 1 15
code 010E 2 1 16
code 0200 1 1 20
code 0201 1 1 21
used 0105 4 1 12
";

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

/// Build a debugger with a program and its source.
///
/// # Returns
/// The debugger. The machine requests an interrupt after 1000 T-states.
fn build_program() -> Debugger {
    let mut debugger = build_debugger(&[
        // Interrupts: EI; RET
        (0x0038, &[0xFB, 0xC9]),
        // CALL 0200; PUSH BC; PUSH HL
        (0x0100, &[0xCD, 0x00, 0x02, 0xC5, 0xE5]),
        // INC A; CALL 0300
        (0x0105, &[0x3C, 0xCD, 0x00, 0x03]),
        // LD B,2; DJNZ to itself; HALT; JR 0100
        (0x0109, &[0x06, 0x02, 0x10, 0xFE, 0x76, 0x18, 0xF0]),
        // NOP; RET
        (0x0200, &[0x00, 0xC9]),
        // Without source: CALL 0200; RET
        (0x0300, &[0xCD, 0x00, 0x02, 0xC9]),
    ]);
    let machine = debugger.get_machine_mut();
    machine.add_device(Pulse {
        time: Some(1000),
        is_active: false,
    });
    let registers = &mut machine.cpu.registers;
    registers.pc = 0x0100;
    registers.interrupt_mode = 1;
    registers.iff1 = true;
    let mut table = SymbolTable::from_text(DEBUG_FILE).unwrap();
    table.set_source_text("src/my test.asm", "the text");
    debugger.symbols.add_table("test", table, None);
    debugger
}

/// Step by line and verify the addresses and the times.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `mode` - What to pass over.
/// * `expected` - The next instruction after each step, and the T-states.
fn verify_steps(
    debugger: &mut Debugger,
    mode: LineMode,
    expected: &[(u16, u64)],
) {
    for (address, time) in expected {
        let start_time = debugger.get_run_time();
        let reason = debugger.step_line(mode, &mut || false);
        assert_eq!(reason, Some(StopReason::Goal), "{address:04X}");
        assert_eq!(debugger.get_pc(), *address);
        let passed = debugger.get_run_time().subtract(start_time);
        assert_eq!(passed.total, *time, "{address:04X}");
        assert_eq!(passed.interrupts, 0, "{address:04X}");
    }
}

/// Verify that `HALT` waits for the interrupt, whose time is known.
///
/// # Arguments
/// * `debugger` - The debugger at the `HALT` of the program.
/// * `mode` - What to pass over.
fn verify_halt(debugger: &mut Debugger, mode: LineMode) {
    let start_time = debugger.get_run_time();
    let reason = debugger.step_line(mode, &mut || false);
    assert_eq!(reason, Some(StopReason::Goal));
    assert_eq!(debugger.get_pc(), 0x010E);
    let end_time = debugger.get_run_time();
    // 13 T-states to accept it, 4 for EI and 10 for the return.
    let interrupts = end_time.subtract(start_time).interrupts;
    assert_eq!(interrupts, 27);
    let waited = end_time.total - interrupts;
    assert!((1000..1004).contains(&waited), "{waited}");
}

/// Verify stepping into calls and macros.
#[test]
fn verify_line_into() {
    let mut debugger = build_program();
    let steps = [
        (0x0200, 17),
        (0x0201, 4),
        (0x0103, 10),
        // Two instructions in one line.
        (0x0105, 22),
        (0x0106, 4),
        // The routine without source calls one that has some.
        (0x0200, 17 + 17),
        (0x0201, 4),
        (0x0109, 10 + 10),
        (0x010B, 7),
        // The loop in one line stops each time.
        (0x010B, 13),
        (0x010D, 8),
    ];
    verify_steps(&mut debugger, LineMode::Into, &steps);
    verify_halt(&mut debugger, LineMode::Into);
    verify_steps(&mut debugger, LineMode::Into, &[(0x0100, 12)]);
}

/// Verify stepping over calls and macros.
#[test]
fn verify_line_over() {
    let mut debugger = build_program();
    let steps = [
        (0x0103, 31),
        (0x0105, 22),
        (0x0109, 4 + 17 + 31 + 10),
        (0x010B, 7),
        (0x010B, 13),
        (0x010D, 8),
    ];
    verify_steps(&mut debugger, LineMode::Over { entered_macros: 0 }, &steps);
    verify_halt(&mut debugger, LineMode::Over { entered_macros: 0 });

    // Inside of the macro, its lines count.
    let mut debugger = build_program();
    debugger.get_machine_mut().cpu.registers.pc = 0x0106;
    verify_steps(
        &mut debugger,
        LineMode::Over { entered_macros: 0 },
        &[(0x0109, 58)],
    );
}

/// Verify what else can stop a step by line.
#[test]
fn verify_interrupted_lines() {
    let mut debugger = build_program();
    // One breakpoint at the start, which must not stop at once, and one in
    // code that is passed over.
    debugger.add_breakpoint(0x0106);
    debugger.add_breakpoint(0x0300);
    debugger.get_machine_mut().cpu.registers.pc = 0x0106;
    let reason =
        debugger.step_line(LineMode::Over { entered_macros: 0 }, &mut || false);
    assert_eq!(reason, Some(StopReason::Breakpoint));
    assert_eq!(debugger.get_pc(), 0x0300);

    // JR to itself, without source.
    let machine = debugger.get_machine_mut();
    machine.poke_memory(0x4000, 0x18);
    machine.poke_memory(0x4001, 0xFE);
    machine.cpu.registers.pc = 0x4000;
    let reason = debugger.step_line(LineMode::Into, &mut || true);
    assert_eq!(reason, Some(StopReason::Pause));

    debugger.symbols.remove_all();
    let reason = debugger.step_line(LineMode::Into, &mut || false);
    assert_eq!(reason, None);
}

/// Verify that a block instruction and interrupts belong to the line.
#[test]
fn verify_line_with_block() {
    // LDIR; NOP
    let mut debugger = build_debugger(&[
        (0x0038, &[0xFB, 0xC9]),
        (0x0100, &[0xED, 0xB0, 0x00]),
    ]);
    let machine = debugger.get_machine_mut();
    machine.add_device(Pulse {
        time: Some(100),
        is_active: false,
    });
    let registers = &mut machine.cpu.registers;
    registers.pc = 0x0100;
    registers.interrupt_mode = 1;
    registers.iff1 = true;
    registers.set_bc(10);
    registers.set_hl(0x4000);
    registers.set_de(0x5000);
    let text = "zasm-debug 1\nfile 1 a\ncode 0100 2 1 1\ncode 0102 1 1 2";
    let mut table = SymbolTable::from_text(text).unwrap();
    table.set_source_text("a", "LDIR\nNOP");
    debugger.symbols.add_table("test", table, None);
    debugger.add_breakpoint(0x0100);
    let reason = debugger.step_line(LineMode::Into, &mut || false);
    assert_eq!(reason, Some(StopReason::Goal));
    assert_eq!(debugger.get_pc(), 0x0102);
    let expected = RunTime {
        total: 9 * 21 + 16 + 27,
        interrupts: 27,
    };
    assert_eq!(debugger.get_run_time(), expected);
}

/// Verify steps into a call through a register. Its jump is a line only in
/// the assembly.
#[test]
fn verify_line_through_register() {
    // CALL 0104; HALT. At 0104: PUSH DE and RET. At 0108: NOP and RET.
    let mut debugger = build_debugger(&[
        (0x0100, &[0xCD, 0x04, 0x01, 0x76]),
        (0x0104, &[0xD5, 0xC9]),
        (0x0108, &[0x00, 0xC9]),
    ]);
    let text = "zasm-debug 1\nproc 0100 A main\n\
                file 1 a.asm\nfile 2 a.zc\n\
                code 0100 3 1 1\norigin 0100 3 2 1\n\
                code 0103 1 1 2\norigin 0103 1 2 2\n\
                code 0104 1 1 3\norigin 0104 1 2 3\n\
                code 0105 1 1 4\norigin 0105 1 2 3\n\
                code 0108 1 1 5\norigin 0108 1 2 4\n\
                code 0109 1 1 6\norigin 0109 1 2 5\n";
    let mut table = SymbolTable::from_text(text).unwrap();
    table.set_source_text("a.asm", "the text");
    table.set_source_text("a.zc", "the text");
    debugger.symbols.add_table("test", table, None);
    let restart = |debugger: &mut Debugger| {
        let registers = &mut debugger.get_machine_mut().cpu.registers;
        registers.pc = 0x0100;
        registers.sp = 0;
        registers.set_de(0x0108);
    };
    restart(&mut debugger);
    let steps = [(0x0108, 17 + 11 + 10), (0x0109, 4), (0x0103, 10)];
    verify_steps(&mut debugger, LineMode::Into, &steps);
    // A breakpoint at the jump still counts.
    restart(&mut debugger);
    debugger.add_breakpoint(0x0104);
    let reason = debugger.step_line(LineMode::Into, &mut || false);
    assert_eq!(reason, Some(StopReason::Breakpoint));
    verify_steps(&mut debugger, LineMode::Into, &[(0x0108, 11 + 10)]);
    debugger.remove_breakpoint(0x0104);

    debugger.symbols.level = LineLevel::Assembly;
    restart(&mut debugger);
    let steps = [(0x0104, 17), (0x0105, 11), (0x0108, 10)];
    verify_steps(&mut debugger, LineMode::Into, &steps);
}

/// Verify steps through lines of a compiler, whose code is not in one piece.
#[test]
fn verify_compiled_lines() {
    // LD B,2 and a jump to the test; INC A; DJNZ back to INC A; HALT. The
    // first and the third part belong to line 1, as those of a `for`.
    let mut debugger = build_debugger(&[
        (0x0100, &[0x06, 0x03, 0x18, 0x01]),
        (0x0104, &[0x3C, 0x10, 0xFD, 0x76]),
    ]);
    let text = "zasm-debug 1\nproc 0100 8 main\n\
                file 1 a.asm\nfile 2 a.zc\n\
                code 0100 2 1 1\norigin 0100 2 2 1\n\
                code 0102 2 1 2\norigin 0102 2 2 1\n\
                code 0104 1 1 3\norigin 0104 1 2 2\n\
                code 0105 2 1 4\norigin 0105 2 2 1\n\
                code 0107 1 1 5\norigin 0107 1 2 3\n";
    let mut table = SymbolTable::from_text(text).unwrap();
    table.set_source_text("a.asm", "the text");
    table.set_source_text("a.zc", "the text");
    debugger.symbols.add_table("test", table, None);
    debugger.get_machine_mut().cpu.registers.pc = 0x0100;
    let mode = LineMode::Over { entered_macros: 0 };
    // The first jump goes from line 1 to line 1.
    let steps = [
        (0x0104, 7 + 12 + 13),
        (0x0105, 4),
        (0x0104, 13),
        (0x0105, 4),
        (0x0107, 8),
    ];
    verify_steps(&mut debugger, mode, &steps);

    // The lines of the assembly are still there.
    debugger.symbols.level = LineLevel::Assembly;
    debugger.get_machine_mut().cpu.registers.pc = 0x0100;
    debugger.get_machine_mut().cpu.registers.b = 0;
    verify_steps(&mut debugger, mode, &[(0x0102, 7), (0x0105, 12)]);
}
