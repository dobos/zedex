//! Tape files, and a debugger command that loads and starts them.
//!
//! No tape signal is emulated. When the original ROM wants to read a block,
//! the command copies it into memory and lets the ROM continue.

use std::error::Error;
use std::fmt;
use std::path::Path;

use emulator::debugger::{Debugger, Goal, StopReason, Tool, ToolError};
use emulator::keyboard::Key;
use emulator::machine::Machine;
use machine_driver::debugging::{get_debug_path, load_matching_symbols};
use machine_driver::running::read_file;

use crate::basic::{prepare_line, run_until_address};
use crate::spectrum_48k::ROM_SIZE;

/// Address of the ROM routine that reads one block from the tape.
///
/// It expects the kind of block in A, the address in IX and the length in DE.
/// Carry is set to load the block and clear to compare it with the memory.
const LOAD_ADDRESS: u16 = 0x0556;
/// Start of this routine, to recognise the original ROM.
const LOAD_CODE: [u8; 8] = [0x14, 0x08, 0x15, 0xF3, 0x3E, 0x0F, 0xD3, 0xFE];
/// Address where this routine ends: it restores the border, switches the
/// interrupts on and returns, with carry set if all went well.
const LOAD_END_ADDRESS: u16 = 0x053F;
/// Bit of F with the carry.
const CARRY_BIT: u8 = 0x01;
/// Option that stops at the first instruction of the program.
const STOP_OPTION: &str = "--stop";
/// Label where programs of our assembler start.
const START_NAME: &str = "main";
/// First bytes of a file in the TZX format.
const TZX_START: &[u8] = b"ZXTape!";

/// A tape error tells what is wrong with a tape file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapeError {
    /// The file has the TZX format.
    OtherFormat,
    /// The file has no blocks.
    Empty,
    /// The block that starts at this offset is incomplete.
    DamagedBlock(usize),
}

impl fmt::Display for TapeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherFormat => {
                write!(formatter, "TZX files are not supported, only TAP")
            }
            Self::Empty => write!(formatter, "the tape is empty"),
            Self::DamagedBlock(offset) => write!(
                formatter,
                "not a TAP file, or damaged: the block at byte {offset} \
                 (decimal) is incomplete"
            ),
        }
    }
}

impl Error for TapeError {}

/// A tape is a sequence of blocks with a position.
///
/// Each block begins with a byte for its kind, and ends with a checksum.
#[derive(Debug)]
pub struct Tape {
    blocks: Vec<Vec<u8>>,
    /// Number of blocks that were already read.
    position: usize,
}

impl Tape {
    /// Create a tape from the contents of a TAP file.
    ///
    /// # Arguments
    /// * `bytes` - Contents of the file: for each block its length in two
    ///   bytes, and then the block.
    ///
    /// # Returns
    /// The tape, at its start.
    ///
    /// # Errors
    /// Fails if the file is empty, cut off or of another format.
    ///
    /// # Details
    /// Checksums are left to the ROM, as on the real machine.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TapeError> {
        if bytes.starts_with(TZX_START) {
            return Err(TapeError::OtherFormat);
        }
        let mut blocks = Vec::new();
        let mut rest = bytes;
        while !rest.is_empty() {
            let error = TapeError::DamagedBlock(bytes.len() - rest.len());
            let (size, contents) = rest.split_first_chunk().ok_or(error)?;
            let size = usize::from(u16::from_le_bytes(*size));
            if size == 0 || size > contents.len() {
                return Err(error);
            }
            let (block, next) = contents.split_at(size);
            blocks.push(block.to_vec());
            rest = next;
        }
        if blocks.is_empty() {
            return Err(TapeError::Empty);
        }
        Ok(Self {
            blocks,
            position: 0,
        })
    }

    /// Read the next block.
    ///
    /// # Returns
    /// The block, or nothing at the end of the tape.
    fn read_block(&mut self) -> Option<&[u8]> {
        let block = self.blocks.get(self.position)?;
        self.position += 1;
        Some(block)
    }
}

/// A tape tool loads a tape and starts what is on it.
///
/// It keeps the tape, so that a paused game can go on loading.
#[derive(Default)]
pub struct TapeTool {
    tape: Option<Tape>,
    /// The debug file of the program on the tape, whether it exists or not.
    debug_file: Option<String>,
}

impl Tool for TapeTool {
    fn get_name(&self) -> &str {
        "tape"
    }

    fn get_arguments(&self) -> &str {
        "[[--stop] FILE]"
    }

    fn get_summary(&self) -> &str {
        "reset, load a TAP file and run; without a file, run on with the tape"
    }

    fn is_taking_text(&self) -> bool {
        true
    }

    fn is_endless(&self) -> bool {
        true
    }

    fn run(
        &mut self,
        debugger: &mut Debugger,
        arguments: &[&str],
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError> {
        let size = LOAD_CODE.len() as u16;
        if debugger.get_machine().copy_memory(LOAD_ADDRESS, size) != LOAD_CODE {
            return Err("tape needs the original 48K ROM".into());
        }
        let text = arguments.first().copied().unwrap_or("").trim();
        let (path, is_stopping) = match text.split_once(char::is_whitespace) {
            Some((STOP_OPTION, path)) => (path.trim_start(), true),
            _ => (text, false),
        };
        if path == STOP_OPTION {
            return Err("tape --stop needs a file".into());
        }
        if path.is_empty() {
            let tape = self.tape.as_mut().ok_or("tape needs a file")?;
            return Ok(run_with_tape(debugger, tape, None, is_pausing));
        }
        let path = Path::new(path);
        let tape = Tape::from_bytes(&read_file(path)?)?;
        let names = self.update_names(debugger, path);
        let start = if is_stopping {
            Some(self.find_start(debugger)?)
        } else {
            None
        };
        let tape = self.tape.insert(tape);
        debugger.reset();
        enter_load_command(debugger, is_pausing)
            .map_err(|error| format!("LOAD \"\" was not entered: {error}"))?;
        Ok(names + &run_with_tape(debugger, tape, start, is_pausing))
    }
}

impl TapeTool {
    /// Load the names of a new tape and forget those of the previous one.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `path` - The new tape.
    ///
    /// # Returns
    /// Text to show; empty if there are no names.
    fn update_names(&mut self, debugger: &mut Debugger, path: &Path) -> String {
        let debug_file = get_debug_path(path).display().to_string();
        if let Some(previous) = self.debug_file.replace(debug_file) {
            debugger.symbols.remove_table(&previous);
        }
        load_matching_symbols(debugger, path, None)
    }

    /// Find the first instruction of the program on the tape.
    ///
    /// # Arguments
    /// * `debugger` - The debugger with the names of the program.
    ///
    /// # Returns
    /// Its address.
    ///
    /// # Errors
    /// Fails if there is no debug file with the label `main`.
    fn find_start(&self, debugger: &Debugger) -> Result<u16, String> {
        let file = self.debug_file.as_deref().unwrap_or_default();
        debugger
            .symbols
            .find_value_in(file, START_NAME)
            .and_then(|address| u16::try_from(address).ok())
            .ok_or_else(|| {
                format!("tape --stop needs the label {START_NAME} in {file}")
            })
    }
}

/// Enter `LOAD ""` and stop when the ROM wants the first block.
///
/// # Arguments
/// * `debugger` - Debugger with the machine, just reset.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Errors
/// Fails if the machine stops before that.
fn enter_load_command(
    debugger: &mut Debugger,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<(), ToolError> {
    prepare_line(debugger, "LOAD \"\"", is_pausing)?;
    // The first block is wanted while the key is still pressed.
    debugger.get_machine_mut().press_key(Key::Enter);
    let result = run_until_address(debugger, LOAD_ADDRESS, is_pausing);
    debugger.get_machine_mut().release_all_keys();
    if !result? {
        return Err("the ROM does not start to load".into());
    }
    Ok(())
}

/// Run the machine and give it a block whenever the ROM wants one.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `tape` - The tape.
/// * `start` - Address at which to stop once, or nothing.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Returns
/// Text that tells why and where the machine stopped.
///
/// # Details
/// At the end of the tape, the ROM waits for a signal that never comes, as on
/// the real machine. BREAK ends that.
fn run_with_tape(
    debugger: &mut Debugger,
    tape: &mut Tape,
    start: Option<u16>,
    is_pausing: &mut dyn FnMut() -> bool,
) -> String {
    // A breakpoint of the user at the same address has to stay.
    let own_breakpoint =
        start.filter(|address| !debugger.get_breakpoints().contains(address));
    if let Some(address) = own_breakpoint {
        debugger.add_breakpoint(address);
    }
    let reason = loop {
        if debugger.get_pc() == LOAD_ADDRESS
            && let Some(block) = tape.read_block()
        {
            load_block(debugger.get_machine_mut(), block);
        }
        match debugger.run(Goal::Address(LOAD_ADDRESS), is_pausing) {
            StopReason::Goal => {}
            StopReason::Breakpoint => break "breakpoint reached",
            StopReason::Pause => break "paused",
        }
    };
    let pc = debugger.get_pc();
    let reason = if own_breakpoint == Some(pc) {
        "stopped"
    } else {
        reason
    };
    if let Some(address) = own_breakpoint {
        debugger.remove_breakpoint(address);
    }
    let place = match debugger.symbols.describe_address(pc) {
        Some(name) => format!("{pc:04X} {name}"),
        None => format!("{pc:04X}"),
    };
    format!(
        "{reason} at {place}, {} of {} tape blocks read (decimal)\n",
        tape.position,
        tape.blocks.len()
    )
}

/// Do the work of the ROM routine that reads a block.
///
/// # Arguments
/// * `machine` - The machine, at the start of the routine.
/// * `block` - The block, with its kind and checksum.
///
/// # Details
/// The result is that of the ROM: a block of another kind is skipped, one
/// that is too short or has a wrong checksum fails after its bytes were
/// loaded.
fn load_block(machine: &mut Machine, block: &[u8]) {
    let registers = &machine.cpu.registers;
    let is_loading = registers.f & CARRY_BIT != 0;
    let mut address = registers.ix;
    let mut left = u16::from_be_bytes([registers.d, registers.e]);
    let mut checksum = block[0];
    let mut is_matching = block[0] == registers.a;
    let mut bytes = block[1..].iter();
    while is_matching && left > 0 {
        let Some(byte) = bytes.next() else {
            break;
        };
        if !is_loading {
            is_matching = machine.peek_memory(address) == *byte;
        } else if usize::from(address) >= ROM_SIZE {
            machine.poke_memory(address, *byte);
        }
        checksum ^= byte;
        address = address.wrapping_add(1);
        left -= 1;
    }
    let is_complete = is_matching
        && left == 0
        && bytes.next().is_some_and(|byte| *byte == checksum);
    let registers = &mut machine.cpu.registers;
    registers.ix = address;
    [registers.d, registers.e] = left.to_be_bytes();
    registers.a = 0;
    registers.f = if is_complete { CARRY_BIT } else { 0 };
    registers.iff1 = false;
    registers.iff2 = false;
    registers.pc = LOAD_END_ADDRESS;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum_48k::build_machine;

    /// Verify the blocks of a file.
    #[test]
    fn verify_blocks() {
        let mut tape = Tape::from_bytes(&[2, 0, 0, 0, 3, 0, 1, 2, 3]).unwrap();
        assert_eq!(tape.read_block(), Some(&[0, 0][..]));
        assert_eq!(tape.read_block(), Some(&[1, 2, 3][..]));
        assert_eq!(tape.read_block(), None);
        assert_eq!(tape.position, 2);
    }

    /// Verify that files which are not tapes are refused.
    #[test]
    fn verify_damaged_files() {
        let read_error = |bytes: &[u8]| Tape::from_bytes(bytes).unwrap_err();
        assert_eq!(read_error(&[]), TapeError::Empty);
        assert_eq!(read_error(b"ZXTape!\x1A"), TapeError::OtherFormat);
        assert_eq!(read_error(&[1]), TapeError::DamagedBlock(0));
        assert_eq!(read_error(&[0, 0]), TapeError::DamagedBlock(0));
        let cut_off = [2, 0, 0, 0, 3, 0, 1, 2];
        assert_eq!(read_error(&cut_off), TapeError::DamagedBlock(4));
    }

    /// Load a block as the ROM would.
    ///
    /// # Arguments
    /// * `address` - Where to load it.
    /// * `size` - Number of bytes that the program expects.
    /// * `flags` - Value of F, with carry to load.
    /// * `block` - The block. The program expects the kind FF.
    ///
    /// # Returns
    /// The machine afterwards.
    fn load(address: u16, size: u16, flags: u8, block: &[u8]) -> Machine {
        let mut machine = build_machine(vec![0; ROM_SIZE]).unwrap();
        machine.poke_memory(0x8000, 5);
        let registers = &mut machine.cpu.registers;
        registers.a = 0xFF;
        registers.f = flags;
        registers.ix = address;
        [registers.d, registers.e] = size.to_be_bytes();
        load_block(&mut machine, block);
        assert_eq!(machine.cpu.registers.pc, LOAD_END_ADDRESS);
        machine
    }

    /// Check whether the ROM would report success.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Returns
    /// True if carry is set.
    fn is_successful(machine: &Machine) -> bool {
        machine.cpu.registers.f & CARRY_BIT != 0
    }

    /// Verify the results of good and bad blocks.
    #[test]
    fn verify_loading() {
        let block = [0xFF, 1, 2, 0xFF ^ 3];
        let machine = load(0x8000, 2, CARRY_BIT, &block);
        assert!(is_successful(&machine));
        assert_eq!(machine.copy_memory(0x8000, 3), [1, 2, 0]);
        assert_eq!(machine.cpu.registers.ix, 0x8002);
        assert_eq!(machine.cpu.registers.e, 0);

        let bad_checksum = [0xFF, 1, 2, 0];
        assert!(!is_successful(&load(0x8000, 2, CARRY_BIT, &bad_checksum)));
        assert!(!is_successful(&load(0x8000, 1, CARRY_BIT, &block)));
        assert!(!is_successful(&load(0x8000, 9, CARRY_BIT, &block)));

        let other_kind = load(0x8000, 2, CARRY_BIT, &[0, 1, 2, 3]);
        assert!(!is_successful(&other_kind));
        assert_eq!(other_kind.peek_memory(0x8000), 5);
        assert_eq!(other_kind.cpu.registers.e, 2);
    }

    /// Verify that a block does not change the ROM.
    #[test]
    fn verify_loading_into_rom() {
        let block = [0xFF, 1, 2, 0xFF ^ 3];
        let machine = load(0x3FFF, 2, CARRY_BIT, &block);
        assert!(is_successful(&machine));
        assert_eq!(machine.copy_memory(0x3FFF, 2), [0, 2]);
    }

    /// Verify the comparison with the memory.
    #[test]
    fn verify_comparing() {
        assert!(is_successful(&load(0x8000, 1, 0, &[0xFF, 5, 0xFA])));
        let machine = load(0x8000, 1, 0, &[0xFF, 6, 0xF9]);
        assert!(!is_successful(&machine));
        assert_eq!(machine.peek_memory(0x8000), 5);
    }
}
