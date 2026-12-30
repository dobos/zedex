//! Tape files for the ZX Spectrum, with a BASIC program that loads the code.

use crate::messages::{MessageKind, Problem};
use crate::program::{Image, Program};

/// Lowest address of a program. The BASIC loader and its variables are below.
const LOWEST_ADDRESS: u16 = 0x5E00;

/// Codes of words in a BASIC program.
const CLEAR: u8 = 0xFD;
const LOAD: u8 = 0xEF;
const CODE: u8 = 0xAF;
const RANDOMIZE: u8 = 0xF9;
const USR: u8 = 0xC0;

/// Build a tape file.
///
/// # Arguments
/// * `name` - Name of the program. The tape has room for 10 characters.
/// * `program` - The program. It starts at `main`.
///
/// # Returns
/// Contents of the file, in the TAP format.
///
/// # Errors
/// Fails if the code would overwrite the loader, or does not contain the
/// start.
///
/// # Details
/// The parts that are loaded later follow as single blocks without a header,
/// as the ROM routine at 0556 reads them.
pub fn build_tape(name: &str, program: &Program) -> Result<Vec<u8>, Problem> {
    let image = program.image.as_ref().ok_or_else(|| {
        MessageKind::MissingCode.describe("there is no machine code")
    })?;
    let main = program
        .names
        .get("main")
        .ok_or_else(|| {
            MessageKind::MissingStart.describe(
                "a tape needs the label main, where the program starts",
            )
        })?
        .value;
    check_image(image, main)?;
    let loader = build_loader(image.start, main as u16);
    let size = loader.len() as u16;
    let mut tape = Vec::new();
    // Line 10 starts by itself. The variables follow behind the program.
    add_file(&mut tape, 0, name, [10, size], &loader);
    // The ROM does not use the second value of a code file.
    add_file(&mut tape, 3, name, [image.start, 0x8000], &image.bytes);
    for part in &program.parts {
        add_block(&mut tape, 0xFF, &part.image.bytes);
    }
    Ok(tape)
}

/// Check that a program can be started from a tape.
///
/// # Arguments
/// * `image` - The machine code.
/// * `main` - Address where the program starts.
///
/// # Errors
/// Fails if the code would overwrite the loader, or does not contain the
/// start.
fn check_image(image: &Image, main: i32) -> Result<(), Problem> {
    if image.start < LOWEST_ADDRESS {
        return Err(MessageKind::TapeAddressTooLow.describe(format!(
            "a program on tape must begin at 0x{LOWEST_ADDRESS:X} or higher, \
             not at 0x{:X}",
            image.start
        )));
    }
    let offset = main - i32::from(image.start);
    if !(0..image.bytes.len() as i32).contains(&offset) {
        return Err(MessageKind::StartOutside
            .describe("main is outside of the program"));
    }
    Ok(())
}

/// Build the BASIC loader.
///
/// # Arguments
/// * `start` - Address of the code.
/// * `main` - Address where the program starts.
///
/// # Returns
/// `10 CLEAR start-1: LOAD "" CODE: RANDOMIZE USR main` as the ROM stores it.
fn build_loader(start: u16, main: u16) -> Vec<u8> {
    let mut line = vec![CLEAR];
    add_number(&mut line, start - 1);
    line.extend([b':', LOAD, b'"', b'"', CODE, b':', RANDOMIZE, USR]);
    add_number(&mut line, main);
    line.push(0x0D);
    let mut program = vec![0, 10]; // the line number has its high byte first
    program.extend((line.len() as u16).to_le_bytes());
    program.extend(line);
    program
}

/// Add a number to a BASIC line.
///
/// # Arguments
/// * `line` - The line.
/// * `number` - The number.
///
/// # Details
/// BASIC stores a number as text, followed by `0E` and its 5-byte value.
fn add_number(line: &mut Vec<u8>, number: u16) {
    let [low, high] = number.to_le_bytes();
    line.extend(number.to_string().bytes());
    line.extend([0x0E, 0, 0, low, high, 0]);
}

/// Add a header and its data to a tape file.
///
/// # Arguments
/// * `tape` - The file.
/// * `kind` - 0 for a BASIC program, 3 for code.
/// * `name` - Name of the program.
/// * `parameters` - Two values, which depend on the kind.
/// * `contents` - The data.
fn add_file(
    tape: &mut Vec<u8>,
    kind: u8,
    name: &str,
    parameters: [u16; 2],
    contents: &[u8],
) {
    let mut header = vec![kind];
    let characters = name.chars().filter(|c| matches!(c, ' '..='~'));
    header.extend(characters.chain([' '; 10]).take(10).map(|c| c as u8));
    header.extend((contents.len() as u16).to_le_bytes());
    header.extend(parameters.map(u16::to_le_bytes).concat());
    add_block(tape, 0, &header);
    add_block(tape, 0xFF, contents);
}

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
