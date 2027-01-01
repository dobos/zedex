//! Plugs an Interface 1 or a cartridge into the 16K and the 48K Spectrum.

use std::fs;
use std::process::Command;

use zemu::debug::{Debugger, Goal, Place, StopReason};
use zemu::machine::Machine;
use zemu::target::platform::spectrum::extension::interface1::Interface1;
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;

use crate::target::platform::spectrum::{
    ROM_FILE, get_path, run_commands_with,
};

/// The original ROM of the interface.
const INTERFACE_ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/if1-2.rom"
);
const PROGRAM_16: &str = env!("CARGO_BIN_EXE_spectrum16");
const PROGRAM_48: &str = env!("CARGO_BIN_EXE_spectrum48");

/// Build a 48K Spectrum with an interface. Both ROMs have only `NOP` and what
/// is given here.
///
/// # Arguments
/// * `code` - Code for the ROM of the Spectrum: addresses with bytes.
/// * `interface_code` - The same for the ROM of the interface.
///
/// # Returns
/// The machine.
fn build_machine(
    code: &[(usize, &[u8])],
    interface_code: &[(usize, &[u8])],
) -> Machine {
    let fill = |size: usize, code: &[(usize, &[u8])]| {
        let mut rom = vec![0; size];
        for (start, bytes) in code {
            rom[*start..start + bytes.len()].copy_from_slice(bytes);
        }
        rom
    };
    let mut machine = SPECTRUM_48.build_machine(fill(0x4000, code)).unwrap();
    Interface1::connect(&mut machine, fill(0x2000, interface_code)).unwrap();
    machine
}

/// Get the names of the memories in the lower 16K.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// The names of what is at `0000` and at `2000`.
fn list_visible(machine: &Machine) -> [&str; 2] {
    let map = machine.get_memory_map();
    [0x0000, 0x2000].map(|address| {
        let (memory, _) = map.locate_address(address).unwrap();
        map.get_view(memory).name
    })
}

/// Verify which fetches show and hide the ROM.
#[test]
fn verify_switching() {
    for entry in [0x0008_u16, 0x1708] {
        let [low, high] = entry.to_le_bytes();
        // LD A,(entry); JP entry; HALT behind it, which must not run.
        let start = [0x3A, low, high, 0xC3, low, high];
        let mut machine = build_machine(
            &[(0, &start), (usize::from(entry), &[0x76])],
            // JP 0700, where RET is.
            &[(usize::from(entry), &[0xC3, 0x00, 0x07]), (0x0700, &[0xC9])],
        );
        machine.cpu.registers.sp = 0x9000;
        machine.poke_memory(0x9001, 0x40);
        // Reading and jumping there is not enough.
        machine.step();
        assert_eq!(machine.cpu.registers.a, 0x76);
        machine.step();
        assert_eq!(list_visible(&machine), ["rom0", "rom0"]);
        machine.step();
        assert_eq!(list_visible(&machine), ["if1", "if1"]);
        assert_eq!(machine.peek_memory(0x2700), 0xC9);
        assert_eq!(machine.cpu.registers.pc, 0x0700);
        machine.step();
        assert_eq!(machine.cpu.registers.pc, 0x4000);
        assert_eq!(list_visible(&machine), ["rom0", "rom0"]);
        // A reset hides the ROM, too.
        machine.cpu.registers.pc = entry;
        machine.step();
        machine.reset();
        assert_eq!(list_visible(&machine), ["rom0", "rom0"]);
    }
}

/// Build a machine for the debugger: `RST 8` leads to the interface, and its
/// exit calls a routine in the ROM of the Spectrum.
///
/// # Returns
/// The debugger.
fn build_debugger() -> Debugger {
    Debugger::new(build_machine(
        &[
            // LD SP,9000; RST 8; HALT.
            (0, &[0x31, 0x00, 0x90, 0xCF, 0x76]),
            // LD B,1, which never runs.
            (8, &[0x06, 0x01]),
            // POP HL; RET, back to the HALT.
            (0x10, &[0xE1, 0xC9]),
        ],
        // INC A; JP 0700. RST 10 hides the ROM.
        &[(8, &[0x3C, 0xC3, 0x00, 0x07]), (0x0700, &[0xD7])],
    ))
}

/// Verify at which places the debugger stops.
#[test]
fn verify_breakpoints() {
    let find = |name| {
        let debugger = build_debugger();
        let map = debugger.get_machine().get_memory_map();
        map.find_memory(name).unwrap()
    };
    let build_place = |name, address| Place::Visible {
        address,
        memory: find(name),
    };
    let build_stored = |name, offset| Place::Stored {
        memory: find(name),
        offset,
    };
    for (place, expected) in [
        (Place::Address(8), Some(8)),
        (build_place("rom0", 8), Some(8)),
        (build_stored("rom0", 8), Some(8)),
        // Only the fetch makes this ROM visible, which is too late.
        (build_place("if1", 8), None),
        (build_stored("if1", 8), None),
        (build_place("if1", 9), Some(9)),
        (build_stored("if1", 9), Some(9)),
    ] {
        let mut debugger = build_debugger();
        debugger.add_breakpoint(place);
        let reason = debugger.run(Goal::Cycles(400), &mut || false);
        let is_stopped = reason == StopReason::Breakpoint;
        let address = is_stopped.then(|| debugger.get_pc());
        assert_eq!(address, expected, "{place:?}");
    }
}

/// Verify that the debugger shows what the CPU sees now, and does not say in
/// advance what the next fetch will change.
#[test]
fn verify_debugger() {
    let mut debugger = build_debugger();
    let get_name = |debugger: &Debugger, layout| {
        let map = debugger.get_machine().get_memory_map();
        let location = map.get_earlier_layout(layout).locate(0);
        map.get_view(location.memory.unwrap()).name.to_string()
    };
    debugger.run(Goal::Steps(2), &mut || false);
    assert_eq!(debugger.get_pc(), 8);
    assert_eq!(debugger.disassemble(8).text, "LD B,0x01");
    assert_eq!(list_visible(debugger.get_machine()), ["rom0", "rom0"]);
    let accumulator = debugger.get_machine().cpu.registers.a;
    debugger.run(Goal::Steps(1), &mut || false);
    // The instruction of the interface ran, and its ROM is there now.
    let machine = debugger.get_machine();
    assert_eq!(machine.cpu.registers.a, accumulator.wrapping_add(1));
    assert_eq!(list_visible(machine), ["if1", "if1"]);
    let registers = machine.get_devices().iter();
    let mut registers = registers.flat_map(|device| device.list_registers());
    assert_eq!(
        registers.find(|one| one.name == "visible").unwrap().value,
        1
    );
    assert_eq!(debugger.disassemble(9).text, "JP 0x0700");
    debugger.run(Goal::Steps(2), &mut || false);
    // This call came from the interface and hid it.
    assert_eq!(debugger.get_pc(), 0x0010);
    let call = &debugger.get_calls()[1];
    assert_eq!(get_name(&debugger, call.layout), "if1");
    assert_eq!(get_name(&debugger, call.target_layout), "rom0");

    // All of this is one step for the caller.
    let mut debugger = build_debugger();
    debugger.run(Goal::Steps(1), &mut || false);
    debugger.step_over(&mut || false);
    assert_eq!(debugger.get_pc(), 4);
}

/// Verify the original ROMs together: messages, variables and names.
#[test]
fn verify_original_rom() {
    let options = ["--rom", ROM_FILE, "--interface1", INTERFACE_ROM_FILE];
    for (program, name) in [(PROGRAM_16, "16"), (PROGRAM_48, "48")] {
        let (lines, output) = run_commands_with(
            program,
            &options,
            &format!("interface1_{name}.png"),
            "dump 5C53 2\nbreak if1:1709\nbasic OPEN #4,\"s\": CLOSE #4\n\
             delete all\ncycles #3000000\nbasic CAT 1\ncycles #3000000\n\
             dump 5C53 2",
        );
        let last = lines.last().unwrap().trim_end();
        assert_eq!(last, "Microdrive not present, 0:1", "{output}");
        // The first error has made room for the variables of the interface.
        for expected in ["5C53  CB 5C", "5C53  05 5D", "stopped at a break"] {
            assert!(output.contains(expected), "{expected}\n{output}");
        }
    }
}

/// Verify that names next to the ROM of the interface belong to it.
#[test]
fn verify_names() {
    let rom = get_path("interface_names.rom");
    fs::copy(INTERFACE_ROM_FILE, &rom).unwrap();
    let names = "zasm-debug 1\narea 0 2000\nlabel 0008 shadow_error\n";
    fs::write(rom.with_extension("dbg"), names).unwrap();
    let options = ["--rom", ROM_FILE, "--interface1", rom.to_str().unwrap()];
    let (_, output) = run_commands_with(
        PROGRAM_48,
        &options,
        "interface1_names.png",
        "break shadow_error\ndisassemble rom0:0008 1\ndisassemble if1:2008 1",
    );
    assert!(output.contains("breakpoint at if1:0008 shadow_error"));
    // Once in the command and once in the reply.
    assert_eq!(output.matches("shadow_error").count(), 2, "{output}");
    assert!(output.contains("rom0:0008  2A 5D 5C"), "{output}");

    // Other names mean the ROM of the Spectrum, even while it is hidden.
    let names = get_path("interface_other_names.dbg");
    let text = "zasm-debug 1\narea 0 4000\nlabel 0011 behind_print\n";
    fs::write(&names, text).unwrap();
    let commands = format!(
        "break 0008\nbasic CAT 1\nstep\nsymbols {}\n\
         break behind_print",
        names.display()
    );
    let (_, output) = run_commands_with(
        PROGRAM_48,
        &options,
        "interface1_other_names.png",
        &commands,
    );
    assert!(output.contains("\nif1:000B"), "{output}");
    assert!(output.contains("breakpoint at rom0:0011 behind_print"));
}

/// Verify that a cartridge replaces the ROM.
#[test]
fn verify_cartridge() {
    let options = ["--cartridge", ROM_FILE, "--rom", "no such file"];
    let (lines, output) = run_commands_with(
        PROGRAM_48,
        &options,
        "cartridge.png",
        "devices\ndisassemble cart:0008 1\nbreak rom0:0008",
    );
    assert!(lines.last().unwrap().contains("1982 Sinclair"));
    for expected in [
        "cart: 4000 bytes, read only, visible at 0000-3FFF",
        "\n0008  2A 5D 5C",
        "nor is it a memory",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}

/// Verify that wrong files and options are explained.
#[test]
fn verify_wrong_extensions() {
    let program_128 = env!("CARGO_BIN_EXE_spectrum128");
    for (program, options, reason) in [
        (PROGRAM_48, ["--interface1", ROM_FILE], "file has 16384"),
        (
            PROGRAM_48,
            ["--cartridge", INTERFACE_ROM_FILE],
            "file has 8192",
        ),
        (PROGRAM_48, ["--interface1", "x"], "x: "),
        (
            program_128,
            ["--cartridge", "x"],
            "unknown option --cartridge",
        ),
    ] {
        let output = Command::new(program)
            .args(["--rom", ROM_FILE, "--debug", "console"])
            .args(options)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    let output = Command::new(PROGRAM_48)
        .args(["--interface1", "x", "--cartridge", "x", "--debug", "wait"])
        .output()
        .unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("cannot be used together"), "{error}");
}
