//! Compiles programs, loads them from a tape in an emulated ZX Spectrum with
//! the original ROM, and lets them run. The ROM has to be in `third_party`.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use emulator::debugger::{Debugger, Goal, Tool};
use emulator::machine::Machine;
use machine_driver::files::FileAccess;
use spectrum::spectrum_48k::build_machine;
use spectrum::tape::{TapeDrive, TapeTool};

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Where the colours of the screen are.
const COLOURS: u16 = 0x5800;

/// Run `zcc`.
///
/// # Arguments
/// * `arguments` - The command line.
///
/// # Returns
/// The exit status, and all that was printed.
fn run_zcc(arguments: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_zcc"))
        .args(arguments)
        .output()
        .expect("zcc");
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

/// Verify that the first program draws its stripes and returns to BASIC.
#[test]
fn verify_colours() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let tape = directory.join("colours.tap");
    let tape_name = tape.to_str().unwrap();
    let source = format!("{PROJECT}/examples/zc/colours.zc");
    let (status, text) = run_zcc(&[&source, "--tap", tape_name]);
    assert_eq!(status, Some(0), "{text}");

    let rom = fs::read(format!("{PROJECT}/third_party/spectrum-roms/48.rom"))
        .expect("ROM");
    let mut debugger = Debugger::new(build_machine(rom.clone()).unwrap());
    let checks = Cell::new(0);
    let mut is_pausing = || {
        checks.set(checks.get() + 1);
        checks.get() > 1000
    };
    let drive =
        TapeDrive::connect(debugger.get_machine_mut(), &FileAccess::default());
    let command = format!("run {tape_name}");
    TapeTool::new(drive)
        .run(&mut debugger, &[&command], &mut is_pausing)
        .unwrap();
    debugger.run(Goal::Endless, &mut is_pausing);

    // BASIC goes on and says so. It clears the two lowest lines for that.
    let machine = debugger.get_machine();
    assert_eq!(read_last_line(machine, &rom), "0 OK, 10:3");
    for index in 0..22 * 32 {
        let (line, column) = (index / 32, index % 32);
        let expected = ((line + column + 31) % 8) << 3;
        let colour = machine.peek_memory(COLOURS + index);
        assert_eq!(u16::from(colour), expected, "line {line}, {column}");
    }
}

/// Read the last line of the screen by comparing it with the font of the ROM.
///
/// # Arguments
/// * `machine` - The machine.
/// * `rom` - Its ROM.
///
/// # Returns
/// The text without spaces at its end. Unknown patterns become `?`.
fn read_last_line(machine: &Machine, rom: &[u8]) -> String {
    let read_character = |column: u16| {
        let lines = (0..8).map(|line| 0x50E0 + column + line * 0x100);
        let pattern: Vec<u8> =
            lines.map(|address| machine.peek_memory(address)).collect();
        let code = rom[0x3D00..].chunks(8).position(|font| font == pattern);
        code.map_or('?', |code| char::from(code as u8 + 32))
    };
    let line: String = (0..32).map(read_character).collect();
    line.trim_end().to_string()
}

/// Verify that no source is overwritten, and that a program without a section
/// is only a mistake when something is written.
#[test]
fn verify_mistakes() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let source = directory.join("mistakes.zc");
    let source_name = source.to_str().unwrap();
    let text = "void main() { }\n";
    fs::write(&source, text).unwrap();
    assert_eq!(run_zcc(&[source_name]).0, Some(0));
    let (status, message) = run_zcc(&[source_name, "--sizes"]);
    assert_eq!(status, Some(1));
    assert!(
        message.contains("mistakes.zc:1:6: error C0813: "),
        "{message}"
    );

    let section = "section RAM { start = 0x8000; size = 9; default; }\n";
    let text = format!("{section}{text}");
    fs::write(&source, &text).unwrap();
    let (status, message) = run_zcc(&[source_name, "--output", source_name]);
    assert_eq!(status, Some(2));
    assert!(message.contains("is a source file"), "{message}");
    assert_eq!(fs::read_to_string(&source).unwrap(), text);
}
