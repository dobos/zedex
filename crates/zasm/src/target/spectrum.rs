//! Tape files for the ZX Spectrum, with a BASIC program that loads the code.

use zedex::platform::spectrum::rom::LINE_END;
use zedex::platform::spectrum::tape::{
    DATA_KIND, FileKind, HEADER_KIND, Header, NAME_SIZE, add_block,
};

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
    add_file(&mut tape, FileKind::Program, name, [10, size], &loader);
    // The ROM does not use the second value of a code file.
    add_file(
        &mut tape,
        FileKind::Code,
        name,
        [image.start, 0x8000],
        &image.bytes,
    );
    for part in &program.parts {
        add_block(&mut tape, DATA_KIND, &part.image.bytes);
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
    line.push(LINE_END);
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
/// * `kind` - What is in the file.
/// * `name` - Name of the program.
/// * `parameters` - Two values, which depend on the kind.
/// * `contents` - The data.
fn add_file(
    tape: &mut Vec<u8>,
    kind: FileKind,
    name: &str,
    parameters: [u16; 2],
    contents: &[u8],
) {
    let characters = name.bytes().filter(|byte| matches!(byte, b' '..=b'~'));
    let mut characters = characters.chain([b' '; NAME_SIZE]);
    let header = Header {
        kind,
        name: std::array::from_fn(|_| characters.next().unwrap_or(b' ')),
        size: contents.len() as u16,
        parameters,
    };
    add_block(tape, HEADER_KIND, &header.to_bytes());
    add_block(tape, DATA_KIND, contents);
}
