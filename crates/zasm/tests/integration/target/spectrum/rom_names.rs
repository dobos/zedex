//! Checks the include file with the names of the original ROM.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use zasm::assembler::assemble;
use zasm::names::NameKind;
use zasm::program::Program;
use zemu::machine::Machine;
use zemu::target::Registers;
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Where the tests put the stack and a text.
const STACK: u16 = 0xF000;
const TEXT: u16 = 0xE000;
/// Where routines return to.
const RETURN_ADDRESS: u16 = 0xFF00;
/// Free memory for the block that is saved.
const SAVED_BLOCK: u16 = 0xD000;
/// Address of the system variable `E_LINE`, where memory can be inserted.
const EDITED_LINE: u16 = 0x5C59;
/// The value that the ROM needs in `IY`.
const VARIABLES: u16 = 0x5C3A;
/// The names that the book does not have.
const OWN_NAMES: [&str; 2] = ["BORDER_COLOUR", "DRAW_STEPS"];

/// Read the include file.
///
/// # Returns
/// The program, which has only names.
fn read_names() -> Program {
    let path =
        format!("{PROJECT}/examples/z80/spectrum48/original/spectrum48.inc");
    assemble(Path::new(&path), &|path| fs::read(path)).unwrap()
}

/// Start the original ROM.
///
/// # Returns
/// The machine, waiting for a command.
fn start_machine() -> Machine {
    let rom = fs::read(format!("{PROJECT}/third_party/spectrum-roms/48.rom"));
    let mut machine = SPECTRUM_48.build_machine(rom.expect("ROM")).unwrap();
    machine.run_cycles(7_000_000);
    machine
}

/// Verify the addresses with the names from the disassembly.
///
/// # Details
/// `scripts/build_rom_names.py` makes this file, which is not in git. Without
/// it, there is nothing to compare.
#[test]
fn verify_addresses() {
    let path = format!("{PROJECT}/third_party/spectrum-roms/48.dbg");
    let Ok(text) = fs::read_to_string(path) else {
        println!("no names to compare: run scripts/build_rom_names.py");
        return;
    };
    let known: BTreeSet<(&str, i32)> = text
        .lines()
        .filter(|line| {
            line.starts_with("label ") || line.starts_with("external ")
        })
        .filter_map(|line| {
            let mut words = line.split(' ').skip(1);
            let address = i32::from_str_radix(words.next()?, 16).ok()?;
            Some((words.next()?, address))
        })
        .collect();
    let program = read_names();
    let mut count = 0;
    for (name, symbol) in &program.names {
        if symbol.kind != NameKind::External
            || OWN_NAMES.contains(&name.as_str())
        {
            continue;
        }
        assert!(
            known.contains(&(name.as_str(), symbol.value)),
            "{name} is not at {:04X}",
            symbol.value
        );
        count += 1;
    }
    assert!(count > 100);
}

/// Set a register.
///
/// # Arguments
/// * `registers` - The registers.
/// * `name` - Its name.
/// * `value` - Its value.
fn set_register(registers: &mut Registers, name: &str, value: u16) {
    let byte = value as u8;
    match name {
        "A" => registers.a = byte,
        "F" => registers.f = byte,
        "B" => registers.b = byte,
        "C" => registers.c = byte,
        "D" => registers.d = byte,
        "E" => registers.e = byte,
        "H" => registers.h = byte,
        "L" => registers.l = byte,
        "AF" => registers.set_af(value),
        "BC" => registers.set_bc(value),
        "DE" => registers.set_de(value),
        "HL" => registers.set_hl(value),
        "IX" => registers.ix = value,
        _ => panic!("{name}"),
    }
}

/// Compare registers.
///
/// # Arguments
/// * `before` - The registers before a call.
/// * `after` - The registers after it.
///
/// # Returns
/// The names of all 8-bit registers that changed, `IX` and `HL'`.
fn find_changes(
    before: &Registers,
    after: &Registers,
) -> BTreeSet<&'static str> {
    [
        ("A", before.a != after.a),
        ("F", before.f != after.f),
        ("B", before.b != after.b),
        ("C", before.c != after.c),
        ("D", before.d != after.d),
        ("E", before.e != after.e),
        ("H", before.h != after.h),
        ("L", before.l != after.l),
        ("IX", before.ix != after.ix),
        ("HL'", before.alternate_hl != after.alternate_hl),
    ]
    .into_iter()
    .filter_map(|(name, is_changed)| is_changed.then_some(name))
    .collect()
}

/// Call a routine of the ROM.
///
/// # Arguments
/// * `machine` - The machine.
/// * `address` - Address of the routine.
/// * `arguments` - Registers with their values.
/// * `filler` - Value for the other registers.
///
/// # Returns
/// The registers that changed.
fn call_routine(
    machine: &mut Machine,
    address: u16,
    arguments: &[(&str, u16)],
    filler: u16,
) -> BTreeSet<&'static str> {
    for name in ["AF", "BC", "DE", "HL", "IX"] {
        set_register(&mut machine.cpu.registers, name, filler);
    }
    for (name, value) in arguments {
        set_register(&mut machine.cpu.registers, name, *value);
    }
    let [low, high] = RETURN_ADDRESS.to_le_bytes();
    machine.poke_memory(STACK, low);
    machine.poke_memory(STACK + 1, high);
    machine.cpu.registers.sp = STACK;
    machine.cpu.registers.pc = address;
    let before = machine.cpu.registers.clone();
    let end = machine.get_clock() + 70_000_000;
    while machine.cpu.registers.pc != RETURN_ADDRESS {
        machine.step();
        assert!(machine.get_clock() < end, "{address:04X} does not return");
    }
    let after = &machine.cpu.registers;
    assert_eq!(after.sp, STACK + 2, "{address:04X}");
    assert_eq!(after.iy, VARIABLES, "{address:04X}");
    find_changes(&before, after)
}

/// Verify the registers that the include file names, by calling each routine.
///
/// # Details
/// A register that changes must be named. The opposite is not checked,
/// because some registers change only in cases that do not occur here.
#[test]
fn verify_registers() {
    let program = read_names();
    let mut machine = start_machine();
    let line = u16::from_le_bytes([
        machine.peek_memory(EDITED_LINE),
        machine.peek_memory(EDITED_LINE + 1),
    ]);
    let calls: [(&str, &[(&str, u16)]); 47] = [
        ("CLS", &[]),
        ("CHAN_OPEN", &[("A", 2)]),
        ("PRINT_A_1", &[("A", 0x41)]),
        ("PRINT_A_1", &[("A", 13)]),
        ("PRINT_A_1", &[("A", 0xF0)]),
        ("PR_STRING", &[("DE", TEXT), ("BC", 5)]),
        ("OUT_CODE", &[("A", 7)]),
        ("OUT_NUM_1", &[("BC", 1234)]),
        ("PO_MSG", &[("A", 1), ("DE", 0x1391)]),
        ("CL_SET", &[("B", 10), ("C", 20)]),
        ("CLS_LOWER", &[]),
        ("CL_ALL", &[]),
        ("CL_SC_ALL", &[]),
        ("CL_LINE", &[("B", 5)]),
        ("CL_ADDR", &[("B", 5)]),
        ("TEMPS", &[]),
        ("BORDER_COLOUR", &[("A", 3)]),
        ("BORDER_COLOUR", &[("A", 6)]),
        ("PIXEL_ADD", &[("B", 100), ("C", 77)]),
        ("PLOT_SUB", &[("B", 100), ("C", 77)]),
        ("DRAW_STEPS", &[("B", 20), ("C", 50), ("D", 0xFF), ("E", 1)]),
        ("BEEPER", &[("HL", 500), ("DE", 20)]),
        ("KEY_SCAN", &[]),
        ("K_TEST", &[("D", 0xFF), ("E", 5)]),
        ("K_TEST", &[("D", 0xFF), ("E", 0xFF)]),
        ("KEY_INPUT", &[]),
        ("BREAK_KEY", &[]),
        ("PAUSE_1", &[("BC", 2)]),
        ("SA_BYTES", &[("A", 0xFF), ("IX", SAVED_BLOCK), ("DE", 9)]),
        ("HL_HLxDE", &[("HL", 200), ("DE", 300)]),
        ("HL_HLxDE", &[("HL", 2000), ("DE", 3000)]),
        ("STACK_A", &[("A", 200)]),
        ("FP_TO_A", &[]),
        ("STACK_BC", &[("BC", 1200)]),
        ("FP_TO_BC", &[]),
        (
            "STK_STORE",
            &[
                ("A", 0x81),
                ("E", 0x49),
                ("D", 0x0F),
                ("C", 0xDA),
                ("B", 0xA2),
            ],
        ),
        ("PRINT_FP", &[]),
        ("STACK_BC", &[("BC", 1200)]),
        ("STK_FETCH", &[]),
        ("LINE_ADDR", &[("HL", 10)]),
        ("NEXT_ONE", &[("HL", TEXT)]),
        ("MAKE_ROOM", &[("HL", line), ("BC", 8)]),
        ("RECLAIM_1", &[("DE", line), ("HL", line + 4)]),
        ("RECLAIM_2", &[("HL", line), ("BC", 4)]),
        ("TEST_ROOM", &[("BC", 100)]),
        ("FREE_MEM", &[]),
        ("NUMERIC", &[("A", 0x35)]),
    ];
    // Together with the letters, these are the bytes of a BASIC line.
    for (address, byte) in (TEXT..).zip(*b"\x00\x0A\x05\x00Hello\r") {
        machine.poke_memory(address, byte);
    }
    let mut problems = Vec::new();
    for filler in [0x5A3C, 0xA5C3] {
        for (name, arguments) in calls {
            let symbol = &program.names[name];
            let changes = call_routine(
                &mut machine,
                symbol.value as u16,
                arguments,
                filler,
            );
            // The text without the brackets names results and changes.
            let interface = symbol.interface.to_string();
            let results = interface.split(')').nth(1).unwrap();
            assert!(results.contains("changes") || name == "NUMERIC");
            let words: Vec<&str> = results.split([' ', ',']).collect();
            let is_named = |register: &str| {
                words.iter().any(|word| {
                    *word == register
                        || (word.len() == 2
                            && *word != "IX"
                            && word.contains(register))
                })
            };
            for register in changes {
                // The rules at the top of the file mention this one.
                let is_known = (name, register) == ("DRAW_STEPS", "HL'");
                if !is_known && !is_named(register) {
                    problems.push(format!("{name} changes {register}"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
