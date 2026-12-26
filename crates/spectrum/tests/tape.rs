//! Loads a tape with the original ROM, which has to be in `third_party`.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;

use emulator::debugger::{Debugger, Tool};
use spectrum::spectrum_48k::build_machine;
use spectrum::tape::TapeTool;

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Add a block to a tape file.
///
/// # Arguments
/// * `tape` - The file.
/// * `kind` - First byte of the block: 0 for a header, FF for data.
/// * `contents` - The other bytes, without the checksum.
fn add_block(tape: &mut Vec<u8>, kind: u8, contents: &[u8]) {
    tape.extend((contents.len() as u16 + 2).to_le_bytes());
    tape.push(kind);
    tape.extend(contents);
    tape.push(contents.iter().fold(kind, |sum, byte| sum ^ byte));
}

/// Add a header and its data to a tape file.
///
/// # Arguments
/// * `tape` - The file.
/// * `kind` - 0 for a BASIC program, 3 for code.
/// * `parameters` - Start line and length, or address and 8000.
/// * `contents` - The data.
fn add_file(
    tape: &mut Vec<u8>,
    kind: u8,
    parameters: [u16; 2],
    contents: &[u8],
) {
    let mut header = vec![kind];
    header.extend(b"zedex test"); // the ROM expects 10 characters
    header.extend((contents.len() as u16).to_le_bytes());
    header.extend(parameters.map(u16::to_le_bytes).concat());
    add_block(tape, 0, &header);
    add_block(tape, 0xFF, contents);
}

/// Build a tape with a BASIC loader, code, and a block that the code loads.
///
/// # Returns
/// Contents of the file.
fn build_tape() -> Vec<u8> {
    // 10 LOAD "" CODE: RANDOMIZE USR 32768
    let mut line = vec![0xEF, b'"', b'"', 0xAF, b':', 0xF9, 0xC0];
    line.extend(b"32768");
    line.extend([0x0E, 0, 0, 0, 0x80, 0, 0x0D]);
    let mut program = vec![0, 10];
    program.extend((line.len() as u16).to_le_bytes());
    program.extend(line);
    let code = [
        0xDD, 0x21, 0x00, 0x90, // LD IX,9000
        0x11, 0x03, 0x00, // LD DE,3
        0x3E, 0xFF, // LD A,FF
        0x37, // SCF
        0xCD, 0x56, 0x05, // CALL 0556
        0x38, 0xFE, // JR C to itself
        0xC7, // RST 0
    ];
    let mut tape = Vec::new();
    let size = program.len() as u16;
    add_file(&mut tape, 0, [10, size], &program);
    add_file(&mut tape, 3, [0x8000, 0x8000], &code);
    add_block(&mut tape, 0xFF, &[7, 8, 9]);
    tape
}

/// Verify that a tape starts by itself and can load more later.
#[test]
fn verify_tape() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = directory.join("test tape.tap");
    fs::write(&path, build_tape()).unwrap();
    let rom = fs::read(ROM_FILE).expect("ROM");
    let mut debugger = Debugger::new(build_machine(rom).unwrap());
    let mut tool = TapeTool::default();
    assert!(tool.run(&mut debugger, &[""], &mut || true).is_err());

    // Stop in the middle, at the call that loads the last block.
    debugger.add_breakpoint(0x800A);
    let arguments = [path.to_str().unwrap()];
    let text = tool.run(&mut debugger, &arguments, &mut || false).unwrap();
    assert!(
        text.contains("breakpoint reached at 800A, 4 of 5"),
        "{text}"
    );
    assert_eq!(debugger.get_machine().peek_memory(0x9000), 0);

    let checks = Cell::new(0);
    let mut is_pausing = || {
        checks.set(checks.get() + 1);
        checks.get() > 10
    };
    let text = tool.run(&mut debugger, &[""], &mut is_pausing).unwrap();
    assert!(text.contains("paused at 800D, 5 of 5"), "{text}");
    let machine = debugger.get_machine();
    assert_eq!(machine.copy_memory(0x9000, 3), [7, 8, 9]);
}
