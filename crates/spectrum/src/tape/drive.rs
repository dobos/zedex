//! The tape drive: it loads and saves instead of the ROM.
//!
//! No tape signal is emulated. When the ROM wants to read or write a block,
//! the drive copies it at once and lets the ROM go on at the end of its
//! routine. All results are those of the ROM.

use std::fmt::Display;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use emulator::drive::{Drive, DriveAction, DriveAnswer, Request};
use emulator::machine::Machine;
use machine_driver::files::{FileAccess, UserFile};

use super::Tape;
use super::profile::{Header, OriginalRom, RomProfile};
use crate::spectrum_48k::ROM_SIZE;

/// Name of the drive in messages.
pub(super) const DRIVE_NAME: &str = "tape";
/// Bit of F with the carry.
const CARRY_BIT: u8 = 0x01;
/// F after a block was saved, as the original ROM leaves it.
const SAVED_FLAGS: u8 = 0x51;
/// AF' after a block was saved. The program cannot rely on it, but it is as
/// after the true routine.
const SAVED_ALTERNATE_AF: u16 = 0x0DBA;
/// C after a block was saved.
const SAVED_C: u8 = 0x0E;
/// Kind of block with the contents of a file.
const DATA_KIND: u8 = 0xFF;
/// Kind of block and checksum are saved together with the bytes, and a TAP
/// file has 16 bits for the length of all.
const LARGEST_SIZE: u16 = 0xFFFF - 2;

/// A record mode tells what happens to a file that exists already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordMode {
    /// It stays, and nothing is recorded.
    New,
    /// It is overwritten with the first block.
    Replace,
    /// The blocks are added at its end.
    Append,
}

/// A recording is a file that receives what the program saves.
struct Recording {
    file: UserFile,
    /// Contents of the file so far.
    bytes: Vec<u8>,
    /// Where the last header begins in it.
    file_start: usize,
    /// True to go on after the first file of the program.
    is_for_all: bool,
    /// Length of the data that belongs to the last header.
    expected_size: Option<u16>,
    /// True if the last block could not be written.
    has_failed: bool,
}

/// A loaded tape knows where it came from.
struct LoadedTape {
    file: UserFile,
    tape: Tape,
}

/// The state that the drive in the machine shares with the user's side.
struct TapeState {
    profile: Box<dyn RomProfile>,
    is_on: bool,
    tape: Option<LoadedTape>,
    recording: Option<Recording>,
    /// The last file, whose directory is used for the next one.
    last_file: Option<UserFile>,
    files: FileAccess,
}

/// A tape drive serves the tape routines of the ROM.
///
/// Copies of it are handles for the same drive: one is in the machine, and
/// others insert tapes.
#[derive(Clone)]
pub struct TapeDrive {
    state: Arc<Mutex<TapeState>>,
}

impl TapeDrive {
    /// Create a drive for the original ROM and connect it to a machine.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    /// * `files` - Access to the files of the user.
    ///
    /// # Returns
    /// A handle for the drive. It is switched on and has no tape.
    pub fn connect(machine: &mut Machine, files: &FileAccess) -> Self {
        let state = TapeState {
            profile: Box::new(OriginalRom),
            is_on: true,
            tape: None,
            recording: None,
            last_file: None,
            files: files.clone(),
        };
        let drive = Self {
            state: Arc::new(Mutex::new(state)),
        };
        machine.add_drive(drive.clone());
        drive
    }

    /// Get the state of the drive.
    ///
    /// # Returns
    /// The state. Nobody else can use it meanwhile.
    fn get_state(&self) -> MutexGuard<'_, TapeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Check that the drive knows the ROM of a machine.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Errors
    /// Fails for another ROM.
    pub fn check_rom(&self, machine: &Machine) -> Result<(), String> {
        if self.get_state().profile.is_present(machine) {
            Ok(())
        } else {
            Err("tape needs the original 48K ROM".to_string())
        }
    }

    /// Get the routine of the ROM that reads a block.
    ///
    /// # Returns
    /// Its address.
    pub fn get_load_address(&self) -> u16 {
        self.get_state().profile.get_load_address()
    }

    /// Switch the drive on or off.
    ///
    /// # Arguments
    /// * `is_on` - False to let the ROM do its work itself.
    pub fn set_on(&self, is_on: bool) {
        self.get_state().is_on = is_on;
    }

    /// Insert a tape for loading.
    ///
    /// # Arguments
    /// * `file` - The TAP file.
    ///
    /// # Returns
    /// The number of blocks.
    ///
    /// # Errors
    /// Fails if the file cannot be read or is no tape. The earlier tape stays
    /// then.
    pub fn insert_tape(&self, file: &UserFile) -> Result<usize, String> {
        let mut state = self.get_state();
        let tape = Tape::from_bytes(&state.files.read(file)?)
            .map_err(|error| state.name_error(file, error))?;
        let count = tape.blocks.len();
        state.last_file = Some(file.clone());
        state.tape = Some(LoadedTape {
            file: file.clone(),
            tape,
        });
        Ok(count)
    }

    /// Choose the file for what the program saves next.
    ///
    /// # Arguments
    /// * `file` - The TAP file. It is written with the first block.
    /// * `mode` - What happens if it exists.
    /// * `is_for_all` - True for everything that is saved from now on, false
    ///   for one file of the program.
    ///
    /// # Errors
    /// Fails if the file exists and must stay, or is no tape that could be
    /// continued.
    ///
    /// # Details
    /// If the earlier file could not be written, the header of the block that
    /// still waits is taken over, because it would be useless without it.
    pub fn start_recording(
        &self,
        file: &UserFile,
        mode: RecordMode,
        is_for_all: bool,
    ) -> Result<(), String> {
        let mut state = self.get_state();
        let is_existing = state.files.check(file)?.is_some();
        let mut bytes = match (mode, is_existing) {
            (RecordMode::New, true) => {
                let message = "it exists; use --replace or --append";
                return Err(state.name_error(file, message));
            }
            (RecordMode::Append, true) => {
                let bytes = state.files.read(file)?;
                Tape::from_bytes(&bytes)
                    .map_err(|error| state.name_error(file, error))?;
                bytes
            }
            _ => Vec::new(),
        };
        let mut file_start = bytes.len();
        let mut expected_size = None;
        if let Some(earlier) = &state.recording
            && earlier.has_failed
            && earlier.expected_size.is_some()
        {
            expected_size = earlier.expected_size;
            let header = &earlier.bytes[earlier.file_start..];
            if bytes.ends_with(header) {
                file_start -= header.len();
            } else {
                bytes.extend(header);
            }
        }
        state.last_file = Some(file.clone());
        state.recording = Some(Recording {
            file: file.clone(),
            bytes,
            file_start,
            is_for_all,
            expected_size,
            has_failed: false,
        });
        Ok(())
    }

    /// Take out the tape and end the recording.
    pub fn eject(&self) {
        let mut state = self.get_state();
        state.tape = None;
        state.recording = None;
    }

    /// Name a file next to the last one, or in the current directory.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// The file. It may not exist.
    pub fn propose_file(&self, name: &str) -> UserFile {
        let state = self.get_state();
        match &state.last_file {
            Some(file) => file.get_neighbour(name),
            None => state.files.propose(name),
        }
    }

    /// Get the file of the tape for loading.
    ///
    /// # Returns
    /// The file, or nothing if no tape is inserted.
    pub fn get_tape_file(&self) -> Option<UserFile> {
        let state = self.get_state();
        state.tape.as_ref().map(|loaded| loaded.file.clone())
    }

    /// Get the access to the files of the user.
    ///
    /// # Returns
    /// A handle for the access that the drive uses.
    pub fn get_files(&self) -> FileAccess {
        self.get_state().files.clone()
    }

    /// Describe the drive to the user.
    ///
    /// # Returns
    /// A few lines of text.
    pub fn describe(&self) -> String {
        let state = self.get_state();
        let mut text = match &state.tape {
            None => "no tape inserted\n".to_string(),
            Some(loaded) => format!(
                "playing {}, {} of {} blocks read (decimal)\n",
                state.files.describe(&loaded.file),
                loaded.tape.position,
                loaded.tape.blocks.len()
            ),
        };
        text += &match &state.recording {
            None => "not recording\n".to_string(),
            Some(recording) => {
                let range = if recording.is_for_all {
                    "everything"
                } else {
                    "the next file"
                };
                let name = state.files.describe(&recording.file);
                format!("recording {range} to {name}\n")
            }
        };
        if !state.is_on {
            text += "switched off, the ROM does its work itself\n";
        }
        text
    }
}

impl Drive for TapeDrive {
    fn list_addresses(&self) -> Vec<u16> {
        let state = self.get_state();
        let profile = &state.profile;
        vec![profile.get_load_address(), profile.get_save_address()]
    }

    fn handle_address(&mut self, machine: &mut Machine) -> DriveAnswer {
        let mut state = self.get_state();
        if !state.is_on || !state.profile.is_present(machine) {
            return DriveAnswer::NotMine;
        }
        if machine.cpu.registers.pc == state.profile.get_load_address() {
            state.load(machine)
        } else {
            state.save(machine)
        }
    }
}

impl TapeState {
    /// Add the name of a file to an error.
    ///
    /// # Arguments
    /// * `file` - The file.
    /// * `error` - The error.
    ///
    /// # Returns
    /// The message for the user.
    fn name_error(&self, file: &UserFile, error: impl Display) -> String {
        format!("{}: {error}", self.files.describe(file))
    }

    /// Give the ROM the next block of the tape.
    ///
    /// # Arguments
    /// * `machine` - The machine, at the start of the load routine.
    ///
    /// # Returns
    /// What was done.
    fn load(&mut self, machine: &mut Machine) -> DriveAnswer {
        let block = self.tape.as_mut().and_then(|tape| tape.tape.read_block());
        if let Some(block) = block {
            load_block(machine, block);
            machine.cpu.registers.pc = self.profile.get_end_address();
            return DriveAnswer::Served;
        }
        let reason = match &self.tape {
            None => "no tape is inserted".to_string(),
            Some(loaded) => {
                let name = self.files.describe(&loaded.file);
                format!("{name} is at its end")
            }
        };
        let header = self.profile.find_wanted_header(machine);
        let registers = &machine.cpu.registers;
        let is_loading = registers.f & CARRY_BIT != 0;
        let (action, direction) = if is_loading {
            (DriveAction::Load, "to")
        } else {
            (DriveAction::Compare, "at")
        };
        let description = match &header {
            Some(header) if header.name.is_empty() => {
                format!("{}, with any name", header.kind)
            }
            Some(header) => format!("{}: {}", header.kind, header.name),
            None => describe_block(machine, direction),
        };
        DriveAnswer::Waiting(Request {
            drive: DRIVE_NAME.to_string(),
            action,
            description,
            reason,
            name: header
                .map(|header| header.name)
                .filter(|name| !name.is_empty()),
        })
    }

    /// Write a block of the ROM to the file.
    ///
    /// # Arguments
    /// * `machine` - The machine, at the start of the save routine.
    ///
    /// # Returns
    /// What was done.
    fn save(&mut self, machine: &mut Machine) -> DriveAnswer {
        let registers = &machine.cpu.registers;
        let address = registers.ix;
        let kind = registers.a;
        let size = u16::from_be_bytes([registers.d, registers.e]);
        if size > LARGEST_SIZE {
            return DriveAnswer::NotMine;
        }
        let header = self.profile.read_saved_header(machine);
        // The data comes next if nobody has interrupted the ROM. Anything
        // else belongs to another file.
        self.recording.take_if(|recording| {
            let is_other = kind != DATA_KIND
                || recording.expected_size.is_some_and(|other| other != size);
            !recording.is_for_all
                && recording.expected_size.is_some()
                && is_other
        });
        let Some(recording) = &mut self.recording else {
            let request = build_save_request(machine, header, None);
            return DriveAnswer::Waiting(request);
        };
        let contents = machine.copy_memory(address, size);
        let old_size = recording.bytes.len();
        add_block(&mut recording.bytes, kind, &contents);
        let result = self.files.write(&recording.file, &recording.bytes);
        recording.has_failed = result.is_err();
        if let Err(error) = result {
            // The program still waits with this block, so the user can try
            // again or choose another file.
            recording.bytes.truncate(old_size);
            return DriveAnswer::Waiting(build_save_request(
                machine,
                header,
                Some(error),
            ));
        }
        if header.is_some() {
            recording.file_start = old_size;
        }
        recording.expected_size = header.map(|header| header.size);
        if recording.expected_size.is_none() && !recording.is_for_all {
            self.recording = None;
        }
        finish_saving(machine);
        machine.cpu.registers.pc = self.profile.get_end_address();
        DriveAnswer::Served
    }
}

/// Build the request for a file that receives a block.
///
/// # Arguments
/// * `machine` - The machine, at the start of the save routine.
/// * `header` - The block, if it is a header.
/// * `reason` - What went wrong, if it was not only that no file was chosen.
///
/// # Returns
/// The request.
fn build_save_request(
    machine: &Machine,
    header: Option<Header>,
    reason: Option<String>,
) -> Request {
    let address = machine.cpu.registers.ix;
    let description = match &header {
        Some(header) => format!(
            "{}: {}, {} bytes (decimal)",
            header.kind, header.name, header.size
        ),
        None => describe_block(machine, "from"),
    };
    Request {
        drive: DRIVE_NAME.to_string(),
        action: DriveAction::Save,
        description,
        reason: reason.unwrap_or("not recording".to_string()),
        name: Some(match header {
            Some(header) => header.name,
            None => format!("block-{address:04X}"),
        }),
    }
}

/// Describe a block without a header that is known.
///
/// # Arguments
/// * `machine` - The machine, at the start of a tape routine.
/// * `direction` - Word before the address, such as `to`.
///
/// # Returns
/// Kind, length and address of the block.
fn describe_block(machine: &Machine, direction: &str) -> String {
    let registers = &machine.cpu.registers;
    let size = u16::from_be_bytes([registers.d, registers.e]);
    format!(
        "a block of kind {:02X}, {size} bytes (decimal) {direction} {:04X}",
        registers.a, registers.ix
    )
}

/// Add a block to the contents of a TAP file.
///
/// # Arguments
/// * `bytes` - The contents.
/// * `kind` - First byte of the block: 0 for a header, FF for data.
/// * `contents` - The other bytes, without the checksum.
fn add_block(bytes: &mut Vec<u8>, kind: u8, contents: &[u8]) {
    bytes.extend((contents.len() as u16 + 2).to_le_bytes());
    bytes.push(kind);
    bytes.extend(contents);
    bytes.push(contents.iter().fold(kind, |sum, byte| sum ^ byte));
}

/// Set the registers as the ROM leaves them after it has saved a block.
///
/// # Arguments
/// * `machine` - The machine. IX and DE still describe the block.
fn finish_saving(machine: &mut Machine) {
    let registers = &mut machine.cpu.registers;
    let size = u16::from_be_bytes([registers.d, registers.e]);
    // The ROM also counts the checksum.
    registers.ix = registers.ix.wrapping_add(size).wrapping_add(1);
    [registers.d, registers.e] = [0xFF, 0xFF];
    [registers.b, registers.c] = [0, SAVED_C];
    [registers.h, registers.l] = [0, 0];
    [registers.a, registers.f] = [0, SAVED_FLAGS];
    registers.alternate_af = SAVED_ALTERNATE_AF;
    registers.iff1 = false;
    registers.iff2 = false;
}

/// Do the work of the ROM routine that reads a block.
///
/// # Arguments
/// * `machine` - The machine, at the start of the routine.
/// * `block` - The block, with its kind and checksum.
///
/// # Details
/// PC does not change. The result is that of the ROM: a block of another kind
/// is skipped, one that is too short or has a wrong checksum fails after its
/// bytes were loaded.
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum_48k::build_machine;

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
