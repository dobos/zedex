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

/// Verify that the debugger knows from which ROM the next instruction comes.
#[test]
fn verify_debugger() {
    // LD SP,9000; RST 8; HALT.
    let start = [0x31, 0x00, 0x90, 0xCF, 0x76];
    let build = || {
        let code: &[(usize, &[u8])] = &[(0, &start), (8, &[0x18, 0xFE])];
        // LDIR; JP 0700.
        let routine = [0xED, 0xB0, 0xC3, 0x00, 0x07];
        let code_1: &[(usize, &[u8])] = &[(8, &routine), (0x700, &[0xC9])];
        let mut machine = build_machine(code, code_1);
        machine.cpu.registers.c = 3;
        machine.cpu.registers.d = 0xA0;
        Debugger::new(machine)
    };
    let mut debugger = build();
    let map = debugger.get_machine().get_memory_map();
    let find = |name| map.find_memory(name).unwrap();
    let build_place = |name| Place::Visible {
        address: 8,
        memory: find(name),
    };
    let stored = Place::Stored {
        memory: find("if1"),
        offset: 8,
    };
    let places = [build_place("if1"), build_place("rom0"), stored];
    let expected = [true, false, true];
    for (place, is_stopping) in places.into_iter().zip(expected) {
        let mut debugger = build();
        debugger.add_breakpoint(place);
        let limit = Goal::Cycles(400);
        let reason = debugger.run(limit, &mut || false);
        assert_eq!(reason == StopReason::Breakpoint, is_stopping);
        if is_stopping {
            assert_eq!(debugger.get_pc(), 8);
            let instruction = debugger.disassemble_next();
            assert_eq!(instruction.text, "LDIR");
            let map = debugger.get_machine().get_memory_map();
            let memory = map.find_memory("if1");
            assert_eq!(debugger.locate_next().memory, memory);
            // The CPU does not see it yet.
            assert_ne!(debugger.locate(8).memory, memory);
            assert_eq!(debugger.list_frames()[0].layout, {
                let call = &debugger.get_calls()[0];
                assert_ne!(call.layout, call.target_layout);
                call.target_layout
            });
            // A repeated instruction is one step, also at the entry.
            debugger.step_over(&mut || false);
            assert_eq!(debugger.get_pc(), 0x000A);
            let entry = debugger.get_history().back().unwrap();
            assert_eq!(entry.disassemble().unwrap().text, "LDIR");
        }
    }
    // The routine returns to the other ROM, so this is one step, too.
    debugger.step_over(&mut || false);
    debugger.step_over(&mut || false);
    assert_eq!(debugger.get_pc(), 4);
    let entries = debugger.get_history().iter().rev();
    let entry = entries.clone().find(|entry| entry.address == 8).unwrap();
    assert_eq!(entry.disassemble().unwrap().text, "LDIR");
    let map = debugger.get_machine().get_memory_map();
    let layout = map.get_earlier_layout(entry.layout);
    assert_eq!(layout.locate(8).memory, map.find_memory("if1"));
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
            "dump 5C53 2\nbreak if1:1708\nbasic OPEN #4,\"s\": CLOSE #4\n\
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
        "break shadow_error\nbasic CAT 1\nstep\nsymbols {}\n\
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
