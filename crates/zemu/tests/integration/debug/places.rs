//! Checks the debugger on a machine with memory banks.
//!
//! The banks are those of the 128K Spectrum: port `7FFD` chooses the one at
//! `C000`, bank 5 is always at `4000` and bank 2 at `8000`.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use zemu::debug::symbols::{SymbolTable, Symbols};
use zemu::debug::{Condition, Debugger, Goal, LineMode, Place, StopReason};
use zemu::machine::Machine;
use zemu::target::platform::spectrum::model::spectrum128::SPECTRUM_128;

/// The port that chooses the bank.
const PORT: u16 = 0x7FFD;

/// Build a debugger for a machine with programs in several banks.
///
/// # Arguments
/// * `code` - Name of a memory, place in it, and the bytes there.
/// * `start` - Address of the first instruction.
///
/// # Returns
/// The debugger. The stack is at the end of bank 2.
fn build_debugger(code: &[(&str, usize, &[u8])], start: u16) -> Debugger {
    let mut machine = SPECTRUM_128.build_machine(vec![0; 0x8000]).unwrap();
    for (name, offset, bytes) in code {
        let memory = machine.get_memory_map().find_memory(name).unwrap();
        for (index, byte) in bytes.iter().enumerate() {
            machine.change_memory(memory, offset + index, *byte);
        }
    }
    machine.cpu.registers.pc = start;
    machine.cpu.registers.sp = 0xC000;
    Debugger::new(machine)
}

/// Build the place of an address in a memory.
///
/// # Arguments
/// * `machine` - The machine.
/// * `name` - Name of the memory.
/// * `address` - The address of the CPU.
///
/// # Returns
/// The place.
fn build_place(machine: &Machine, name: &str, address: u16) -> Place {
    let memory = machine.get_memory_map().find_memory(name).unwrap();
    Place::Visible { address, memory }
}

/// Get the register `bank`, to see which bank is at `C000`.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// Name of the memory.
fn get_bank(debugger: &Debugger) -> String {
    let map = debugger.get_machine().get_memory_map();
    let (memory, _) = map.locate_address(0xC000).unwrap();
    map.get_view(memory).name.to_string()
}

/// A program in bank 2 that calls `C123` in banks 4, 3 and 5, and then `4123`,
/// which is the same place in bank 5.
const CALLER: [u8; 31] = [
    0x01, 0xFD, 0x7F, // LD BC,7FFD
    0x3E, 0x04, // LD A,4
    0xED, 0x79, // OUT (C),A
    0xCD, 0x23, 0xC1, // CALL C123
    0x3E, 0x03, // LD A,3
    0xED, 0x79, // OUT (C),A
    0xCD, 0x23, 0xC1, // CALL C123
    0x3E, 0x05, // LD A,5
    0xED, 0x79, // OUT (C),A
    0xCD, 0x23, 0xC1, // CALL C123
    0xCD, 0x23, 0x41, // CALL 4123
    0x18, 0xFE, // JR to itself
    0x00, 0x00,
];

/// Build a debugger with the program above.
///
/// # Returns
/// The debugger.
fn build_caller() -> Debugger {
    let routine: &[u8] = &[0xC9]; // RET
    let banks = ["3", "4", "5"].map(|name| (name, 0x0123, routine));
    let mut code = vec![("2", 0, &CALLER[..])];
    code.extend(banks);
    build_debugger(&code, 0x8000)
}

/// Run for a while and note each breakpoint.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// Bank at `C000` and address of each stop.
fn list_stops(debugger: &mut Debugger) -> Vec<String> {
    let mut stops = Vec::new();
    while debugger.run(Goal::Cycles(2000), &mut || false)
        == StopReason::Breakpoint
    {
        stops.push(format!("{} {:04X}", get_bank(debugger), debugger.get_pc()));
    }
    stops
}

/// Verify the three kinds of address as breakpoints.
#[test]
fn verify_breakpoints() {
    let debugger = build_caller();
    let machine = debugger.get_machine();
    let memory = machine.get_memory_map().find_memory("5").unwrap();
    let stored = Place::Stored {
        memory,
        offset: 0x0123,
    };
    let visible = |name| build_place(machine, name, 0xC123);
    for (place, expected) in [
        (Place::Address(0xC123), vec!["4 C123", "3 C123", "5 C123"]),
        (visible("3"), vec!["3 C123"]),
        (visible("5"), vec!["5 C123"]),
        (stored, vec!["5 C123", "5 4123"]),
        (visible("0"), vec![]),
    ] {
        let mut debugger = build_caller();
        debugger.add_breakpoint(place);
        assert_eq!(list_stops(&mut debugger), expected);
        assert!(debugger.remove_breakpoint(place));
        assert!(!debugger.remove_breakpoint(place));
    }
}

/// Verify that a breakpoint with a condition stops only if it is met.
#[test]
fn verify_conditions() {
    let debugger = build_caller();
    let build = |name| build_place(debugger.get_machine(), name, 0xC123);
    for (place, value, expected) in [
        (build("3"), None, vec!["3 C123"]),
        (build("3"), Some(0xC9), vec!["4 C123", "3 C123", "5 C123"]),
        (build("3"), Some(0xC8), vec![]),
        (Place::Address(0xC000), Some(0), vec!["4 C123", "5 C123"]),
    ] {
        let mut debugger = build_caller();
        let map = debugger.get_machine().get_memory_map();
        let bank = map.find_memory("3").unwrap();
        debugger.get_machine_mut().change_memory(bank, 0, 1);
        let condition = Condition { place, value };
        debugger.set_breakpoint(Place::Address(0xC123), Some(condition));
        assert_eq!(list_stops(&mut debugger), expected);
    }
}

/// Verify that each entry of the history and each call keeps its bank.
#[test]
fn verify_earlier_banks() {
    let mut debugger = build_caller();
    let place = build_place(debugger.get_machine(), "4", 0xC123);
    debugger.run(Goal::Place(place), &mut || false);
    let calls = debugger.get_calls().clone();
    debugger.run(Goal::Steps(1), &mut || false);
    let place = build_place(debugger.get_machine(), "5", 0xC123);
    debugger.run(Goal::Place(place), &mut || false);
    let view = debugger.get_earlier_view(calls[0].layout);
    assert_eq!(view.format_number(calls[0].target), "4:C123");
    assert_eq!(view.format_number(calls[0].origin), "2:8007");
    let entries = debugger.get_history().iter();
    let returns = entries.filter(|entry| entry.address == 0xC123);
    let numbers: Vec<String> = returns
        .map(|entry| {
            let view = debugger.get_earlier_view(entry.layout);
            view.format_number(entry.address)
        })
        .collect();
    assert_eq!(numbers, ["4:C123", "3:C123"]);
}

/// Verify that `next` passes over a call in which an interrupt and the
/// routine itself switch the banks.
#[test]
fn verify_step_over() {
    // Bank 1 is visible after each of them.
    let interrupt: &[u8] = &[
        0xC5, 0xF5, 0x01, 0xFD, 0x7F, // PUSH BC; PUSH AF; LD BC,7FFD
        0x3E, 0x03, 0xED, 0x79, // LD A,3; OUT (C),A
        0x3E, 0x01, 0xED, 0x79, // LD A,1; OUT (C),A
        0xF1, 0xC1, 0xFB, 0xC9, // POP AF; POP BC; EI; RET
    ];
    let main: &[u8] = &[
        0xED, 0x56, 0xFB, // IM 1; EI
        0xCD, 0x00, 0x81, // CALL 8100
        0x00, // NOP
    ];
    // HALT waits for an interrupt; then bank 4 and back.
    let routine: &[u8] = &[
        0x76, 0x01, 0xFD, 0x7F, // HALT; LD BC,7FFD
        0x3E, 0x04, 0xED, 0x79, // LD A,4; OUT (C),A
        0x3E, 0x01, 0xED, 0x79, // LD A,1; OUT (C),A
        0xC9, // RET
    ];
    let code = [
        ("rom0", 0x38, interrupt),
        ("1", 0, main),
        ("2", 0x100, routine),
    ];
    let mut debugger = build_debugger(&code, 0xC000);
    debugger.get_machine_mut().write_port(PORT, 1);
    for expected in [0xC002, 0xC003, 0xC006] {
        let reason = debugger.step_over(&mut || false);
        assert_eq!((reason, debugger.get_pc()), (StopReason::Goal, expected));
        assert_eq!(get_bank(&debugger), "1");
    }
    assert!(debugger.get_calls().is_empty());
    assert!(debugger.get_run_time().interrupts > 0);
}

/// Add names and lines for code in one bank.
///
/// # Arguments
/// * `symbols` - Receives them.
/// * `machine` - The machine.
/// * `bank` - Name of the bank, which is at `C000`.
/// * `text` - The debug file behind its first line.
fn add_program(
    symbols: &mut Symbols,
    machine: &Machine,
    bank: &str,
    text: &str,
) {
    let file = format!("{bank}.asm");
    let text = format!("zasm-debug 1\nfile 1 {file}\n{text}");
    let mut table = SymbolTable::from_text(&text).unwrap();
    table.set_source_text(&file, "one\ntwo\nthree\n");
    let map = machine.get_memory_map();
    let place = build_place(machine, bank, 0xC000);
    let (_, layout) = place.build_layout(map).unwrap();
    symbols.add_table(&file, table, Some(layout));
}

/// Verify steps by line when a line switches to a bank with another source.
#[test]
fn verify_lines() {
    // Both banks have an OUT at C000 and NOP behind it, but only the first
    // half runs in bank 3.
    let first: &[u8] = &[0xED, 0x79, 0x00, 0x00];
    let code = [("3", 0, first), ("4", 0, first)];
    let mut debugger = build_debugger(&code, 0xC000);
    let machine = debugger.get_machine_mut();
    machine.write_port(PORT, 3);
    machine.cpu.registers.a = 4;
    [machine.cpu.registers.b, machine.cpu.registers.c] = PORT.to_be_bytes();
    let mut symbols = Symbols::default();
    // In both files, the same addresses belong to one line.
    let lines = "area C000 4\nlabel C000 start\ncode C000 4 1 ";
    let machine = debugger.get_machine();
    add_program(&mut symbols, machine, "3", &format!("{lines}1\n"));
    add_program(&mut symbols, machine, "4", &format!("{lines}2\n"));
    debugger.symbols = symbols;
    let describe = |debugger: &Debugger| {
        let location = debugger.locate(debugger.get_pc());
        let place = debugger.symbols.find_place(location).unwrap();
        format!("{:04X} {}:{}", location.address, place.name, place.line)
    };
    assert_eq!(describe(&debugger), "C000 3.asm:1");
    let reason = debugger.step_line(LineMode::Into, &mut || false);
    assert_eq!(reason, Some(StopReason::Goal));
    assert_eq!(describe(&debugger), "C002 4.asm:2");

    // A name and a line mean their own bank.
    let place = debugger.symbols.locate_name("start", 1).unwrap();
    assert_eq!(debugger.get_view().format_number(place.address), "4:C001");
    let (_, places) = debugger.symbols.find_code("3.asm", 1).unwrap();
    let places: Vec<String> = places
        .into_iter()
        .map(|place| {
            let map = debugger.get_machine().get_memory_map();
            Place::from(place).format(map)
        })
        .collect();
    assert_eq!(places, ["3:C000"]);
    let hidden = build_place(debugger.get_machine(), "0", 0xC000);
    let map = debugger.get_machine().get_memory_map();
    let (address, layout) = hidden.build_layout(map).unwrap();
    let view = debugger.build_view(&layout);
    assert_eq!(view.describe_address(address), None);
}

/// Run commands on a 128 with the program above in ROM 0.
///
/// # Arguments
/// * `name` - Name for the files of this test.
/// * `script` - The commands, one per line.
///
/// # Returns
/// What the debugger prints.
fn run_script(name: &str, script: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let mut rom = vec![0; 0x8000];
    rom[..CALLER.len()].copy_from_slice(&CALLER);
    fs::write(&path, rom).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_spectrum128"))
        .arg("--rom")
        .arg(&path)
        .args(["--debug", "console"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(script.as_bytes()).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    String::from_utf8(output.stdout).unwrap()
}

/// Verify the commands that take an address.
#[test]
fn verify_commands() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let copy = directory.join("bank copy").display().to_string();
    let copy = copy.replace(' ', "_");
    // A run without an end would hide what went wrong.
    let runs = "cycles #2000\n".repeat(4);
    let output = run_script(
        "places.rom",
        &format!(
            "set sp C000\nfill 3:C120 8 C9\npoke 4@0123 C9 1\npoke 5@123 C9\n\
             dump 3@011F 3\ndump 3:C11F 3\ndump C11F 3\npeek 4:C124\n\
             save {copy} 3:C120 4\nload {copy} 6@3FFC\ndump 6:FFFB 20\n\
             load {copy} 6@3FFD\nsave {copy} 6@3FFF 2\n\
             break 3:C123\nbreak 5@0123\nbreak C123 if 4:C000\n\
             break 0 if 4@0124 == 01\nbreak\n{runs}\
             disassemble 3:C123 1\nhistory 2\ncalls\n\
             delete C123\ndelete 5@0123\ndelete 5@0123\nquit\n"
        ),
    );
    for expected in [
        "\n011F  00 C9 C9  ",
        "\nC11F  00 C9 C9  ",
        "\nC11F  00 00 00  ",
        "\n4:C124: 01 (#1)\n",
        "\nFFFB  00 C9 C9 C9 C9  ",
        "! the bytes do not fit into 6, which ends at 3FFF\n",
        "! the range goes beyond 3FFF\n",
        "breakpoint at 3:C123\n",
        "breakpoint at 5@0123\n",
        "breakpoint at C123  if 4:C000\n",
        "\n5@0123     C9           RET\n",
        "\n0000       01 FD 7F     LD BC,0x7FFD  if 4@0124 == 01\n",
        "\n3:C123     C9           RET\n",
        "calls\n> 0  5:4123  called from rom0:0018, returns to rom0:001B\n",
        "breakpoint at C123 removed\n",
        "! no breakpoint at 5@0123\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    let stops = output
        .split("breakpoint reached\n")
        .skip(1)
        .map(|text| text.lines().nth(2).unwrap().split(' ').next().unwrap());
    let stops: Vec<&str> = stops.collect();
    assert_eq!(stops, ["4:C123", "3:C123", "5:C123", "5:4123"]);
}

/// Verify what is refused, and that a bank comes before a file name.
#[test]
fn verify_errors() {
    let output = run_script(
        "places errors.rom",
        "break 0:4123\nbreak 9:C000\nbreak 9:12\nbreak ./3:12\nbreak 3@4000\n\
         break C000 if C000\nbreak C000 if\nbreak C000 when 3:C000\n\
         break C000 if 3:C000 == 100\nsymbols none.dbg 3\nbreak\nquit\n",
    );
    for expected in [
        "! 0 is never at 4123, only at C000-FFFF\n",
        "! 9:C000 needs a line number behind the colon, or a memory",
        "! no program has a source file 9, nor is it a memory\n",
        "! no program has a source file ./3\n",
        "! 3 ends at 3FFF\n",
        "! C000 is always visible; ",
        "! only if and a condition can follow, see help\n",
        "! 100 is above FF\n",
        "> break\nno breakpoints\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}

/// Verify that names belong to the memory that the user gives.
#[test]
fn verify_names_in_banks() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let write_names = |name: &str, text: &str| {
        let path = directory.join(name);
        fs::write(&path, format!("zasm-debug 1\n{text}")).unwrap();
        path.display().to_string()
    };
    let bank = write_names("bank.dbg", "area C100 80\nlabel C123 draw\n");
    let rom = write_names("rom.dbg", "area 0000 4000\nlabel 0000 start\n");
    let output = run_script(
        "places names.rom",
        &format!(
            "set sp C000\nfill 3@0123 1 C9\nfill 4@0123 1 C9\nsymbols {rom}\n\
             symbols {bank} 3\nsymbols {bank} rom1\nsymbols {bank} 9\n\
             break draw\nbreak draw+1 if 3:C000\nbreak start\ncycles #2000\n\
             disassemble 4:C123 1\ndisassemble 0 1\nquit\n"
        ),
    );
    for expected in [
        "! the program begins at C100, where rom1 is never\n",
        "! there is no memory 9, see devices\n",
        "breakpoint at 3:C123 draw\n",
        "breakpoint at 3:C124 draw+1  if 3:C000\n",
        "breakpoint at rom1:0000 start\n",
        "draw:\n3:C123     C9           RET\n",
        "disassemble 4:C123 1\n4:C123     C9           RET\n",
        "disassemble 0 1\nrom0:0000  01 FD 7F     LD BC,0x7FFD\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}

/// Verify that the names of a program belong to the bank into which it was
/// loaded, whether the user has named it or it was only visible.
#[test]
fn verify_loaded_programs() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let program = directory.join("bank_program.bin");
    fs::write(&program, [0xC9]).unwrap();
    let names = "zasm-debug 1\narea C100 1\nlabel C100 draw\n";
    fs::write(program.with_extension("dbg"), names).unwrap();
    let program = program.display();
    let output = run_script(
        "places load.rom",
        &format!(
            "load {program} 3:C100\nbreak draw\nout 7FFD 4\n\
             load {program} C100\nbreak draw\n\
             load {program} 6@0100\nbreak draw\n\
             load {program} 6@0101\nquit\n"
        ),
    );
    for expected in [
        "breakpoint at 3:C100 draw\n",
        "breakpoint at 4:C100 draw\n",
        "breakpoint at 6:C100 draw\n",
        "belongs to a program at another address\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}
