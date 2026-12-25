//! The ULA of the 48K Spectrum: picture, frame interrupt and keyboard.

use emulator::device::{
    Device, DeviceRegister, Effect, MemoryArea, MemoryRange,
};
use emulator::keyboard::Key;
use emulator::video::Frame;

use crate::keyboard::{Keyboard, has_equivalent, list_strokes};
use crate::screen::{DISPLAY_SIZE, add_border, decode_screen};

/// First address of the memory behind the ULA.
const MEMORY_ADDRESS: u16 = 0x4000;
/// Size of the memory behind the ULA.
const MEMORY_SIZE: usize = 0x4000;
/// T-states from one frame to the next.
pub const FRAME_LENGTH: u64 = 69_888;
/// T-states for which the interrupt is requested.
const INTERRUPT_LENGTH: u64 = 32;
/// Frames after which flashing characters swap their colours.
const FLASH_FRAMES: u32 = 16;

/// Bits of the port that set the border.
const BORDER_BITS: u8 = 0x07;
/// Bit of the port that drives the tape output.
const MICROPHONE_BIT: u8 = 0x08;
/// Bit of the port that drives the speaker.
const SPEAKER_BIT: u8 = 0x10;
/// Bit of the port that reads the tape input.
const EAR_BIT: u8 = 0x40;

/// A snapshot holds what the television showed in the last frame.
///
/// The picture is drawn from it only when somebody wants to see it.
struct Snapshot {
    display: Vec<u8>,
    border: u8,
    is_flash_inverted: bool,
}

/// A ULA draws the picture from its own 16K of memory.
///
/// The memory is that of the last moment of a frame. Changes made while the
/// picture is drawn are not shown separately yet, and the CPU is not delayed.
pub struct Ula {
    memory: Vec<u8>,
    keyboard: Keyboard,
    /// Last value written to the port.
    output: u8,
    /// Frames completed since the start.
    frame_count: u32,
    snapshot: Snapshot,
    next_event: u64,
    is_interrupt_active: bool,
}

impl Default for Ula {
    fn default() -> Self {
        Self::new()
    }
}

impl Ula {
    /// Create a ULA at the start of a frame, with its memory cleared.
    ///
    /// # Returns
    /// The new ULA.
    pub fn new() -> Self {
        Self {
            memory: vec![0; MEMORY_SIZE],
            keyboard: Keyboard::default(),
            output: 0,
            frame_count: 0,
            snapshot: Snapshot {
                display: vec![0; DISPLAY_SIZE],
                border: 0,
                is_flash_inverted: false,
            },
            next_event: FRAME_LENGTH,
            is_interrupt_active: false,
        }
    }

    /// Record what the television shows of the current memory.
    ///
    /// # Returns
    /// The picture, not drawn yet.
    fn take_snapshot(&self) -> Snapshot {
        Snapshot {
            display: self.memory[..DISPLAY_SIZE].to_vec(),
            border: self.output & BORDER_BITS,
            is_flash_inverted: self.is_flash_inverted(),
        }
    }

    /// Check whether flashing characters have swapped their colours.
    ///
    /// # Returns
    /// True in every second period.
    fn is_flash_inverted(&self) -> bool {
        (self.frame_count / FLASH_FRAMES) & 1 != 0
    }

    /// Record the picture at the end of a frame.
    fn finish_frame(&mut self) {
        let display = &self.memory[..DISPLAY_SIZE];
        self.snapshot.display.copy_from_slice(display);
        self.snapshot.border = self.output & BORDER_BITS;
        self.snapshot.is_flash_inverted = self.is_flash_inverted();
        self.frame_count = self.frame_count.wrapping_add(1);
    }
}

impl Snapshot {
    /// Draw the picture.
    ///
    /// # Returns
    /// The picture with its border.
    fn draw(&self) -> Frame {
        let screen = decode_screen(&self.display, self.is_flash_inverted);
        add_border(&screen, self.border)
    }
}

impl Device for Ula {
    fn get_name(&self) -> &str {
        "ula"
    }

    fn list_memory_ranges(&self) -> Vec<MemoryRange> {
        vec![MemoryRange {
            first: MEMORY_ADDRESS,
            last: MEMORY_ADDRESS + (MEMORY_SIZE - 1) as u16,
            is_readable: true,
            is_writable: true,
        }]
    }

    fn peek_memory(&self, address: u16) -> u8 {
        self.memory[usize::from(address - MEMORY_ADDRESS)]
    }

    fn poke_memory(&mut self, address: u16, value: u8) -> bool {
        self.memory[usize::from(address - MEMORY_ADDRESS)] = value;
        true
    }

    fn write_memory(&mut self, address: u16, value: u8, _clock: u64) -> Effect {
        self.poke_memory(address, value);
        Effect::None
    }

    fn read_port(&mut self, port: u16, _clock: u64) -> Option<u8> {
        if port & 1 != 0 {
            return None;
        }
        let keys = self.keyboard.read_half_rows((port >> 8) as u8);
        // Without a tape, the input follows the speaker output.
        let is_ear_high = self.output & SPEAKER_BIT != 0;
        let ear = if is_ear_high { EAR_BIT } else { 0 };
        Some(0xA0 | ear | keys)
    }

    fn write_port(&mut self, port: u16, value: u8, _clock: u64) -> Effect {
        if port & 1 == 0 {
            self.output = value;
        }
        Effect::None
    }

    fn get_next_event(&self) -> Option<u64> {
        Some(self.next_event)
    }

    fn handle_event(&mut self, _clock: u64) -> Effect {
        self.is_interrupt_active = !self.is_interrupt_active;
        if self.is_interrupt_active {
            self.finish_frame();
            self.next_event += INTERRUPT_LENGTH;
        } else {
            self.next_event += FRAME_LENGTH - INTERRUPT_LENGTH;
        }
        Effect::None
    }

    fn is_requesting_interrupt(&self) -> bool {
        self.is_interrupt_active
    }

    fn get_frame(&self) -> Option<Frame> {
        Some(self.snapshot.draw())
    }

    fn draw_picture(&self) -> Option<Frame> {
        Some(self.take_snapshot().draw())
    }

    fn get_frame_count(&self) -> u64 {
        u64::from(self.frame_count)
    }

    fn has_key(&self, key: Key) -> bool {
        has_equivalent(key)
    }

    fn translate_character(&self, character: char) -> Vec<Vec<Key>> {
        list_strokes(character)
    }

    fn press_key(&mut self, key: Key) {
        self.keyboard.press_key(key);
    }

    fn release_key(&mut self, key: Key) {
        self.keyboard.release_key(key);
    }

    fn release_all_keys(&mut self) {
        self.keyboard.release_all_keys();
    }

    fn list_registers(&self) -> Vec<DeviceRegister> {
        let output = self.output;
        vec![
            DeviceRegister {
                name: "border",
                bits: 3,
                value: u32::from(output & BORDER_BITS),
            },
            DeviceRegister {
                name: "microphone",
                bits: 1,
                value: u32::from(output & MICROPHONE_BIT != 0),
            },
            DeviceRegister {
                name: "speaker",
                bits: 1,
                value: u32::from(output & SPEAKER_BIT != 0),
            },
            DeviceRegister {
                name: "frames",
                bits: 32,
                value: self.frame_count,
            },
        ]
    }

    fn set_register(&mut self, name: &str, value: u32) -> bool {
        if name != "border" || value > u32::from(BORDER_BITS) {
            return false;
        }
        self.output = self.output & !BORDER_BITS | value as u8;
        true
    }

    fn list_memory_areas(&self) -> Vec<MemoryArea<'_>> {
        vec![MemoryArea {
            name: "contents",
            bytes: &self.memory,
        }]
    }
}

#[cfg(test)]
mod tests {
    use emulator::devices::MemoryBlock;
    use emulator::machine::Machine;

    use super::*;

    /// Build a machine with a ULA.
    ///
    /// # Arguments
    /// * `program` - Bytes at the start of the ROM.
    ///
    /// # Returns
    /// The machine.
    fn build_machine(program: &[u8]) -> Machine {
        let mut rom = vec![0; 0x4000];
        rom[..program.len()].copy_from_slice(program);
        // INC HL; EI; RET
        rom[0x38..0x3B].copy_from_slice(&[0x23, 0xFB, 0xC9]);
        let mut machine = Machine::new(3_500_000);
        machine.add_device(MemoryBlock::create_rom("rom", 0, rom).unwrap());
        machine.add_device(Ula::new());
        machine
    }

    /// Verify one interrupt per frame at the documented time.
    #[test]
    fn verify_interrupts() {
        // LD SP,8000; IM 1; EI; HALT; JR to HALT
        let program = [0x31, 0x00, 0x80, 0xED, 0x56, 0xFB, 0x76, 0x18, 0xFD];
        let mut machine = build_machine(&program);
        machine.run_cycles(FRAME_LENGTH - 10);
        assert_eq!(machine.cpu.registers.l, 0);
        machine.run_cycles(100);
        assert_eq!(machine.cpu.registers.l, 1);
        machine.run_cycles(99 * FRAME_LENGTH);
        assert_eq!(machine.cpu.registers.l, 100);
    }

    /// Verify that an interrupt which nobody accepts goes away.
    #[test]
    fn verify_missed_interrupt() {
        let mut machine = build_machine(&[0x18, 0xFE]);
        machine.run_cycles(FRAME_LENGTH + INTERRUPT_LENGTH + 4);
        machine.cpu.registers.sp = 0x7000;
        machine.cpu.registers.pc = 0x0039; // EI; RET
        machine.run_cycles(1000);
        assert_eq!(machine.cpu.registers.l, 0);
    }

    /// Verify that a frame shows memory and border at its end.
    #[test]
    fn verify_frame() {
        // LD A,2; OUT (FE),A; LD (4000),A; JR to itself
        let program = [0x3E, 2, 0xD3, 0xFE, 0x32, 0x00, 0x40, 0x18, 0xFE];
        let mut machine = build_machine(&program);
        machine.poke_memory(0x5800, 0x38 | 4);
        machine.run_cycles(1000);
        assert_eq!(machine.get_frame().unwrap().pixels[0], 0, "no frame yet");
        assert_eq!(machine.draw_picture().unwrap().pixels[0], 2);
        machine.run_cycles(FRAME_LENGTH);
        let frame = machine.get_frame().unwrap();
        assert_eq!(frame.pixels[0], 2);
        let first = 24 * 320 + 32;
        assert_eq!(frame.pixels[first + 5..first + 8], [7, 4, 7]);
    }

    /// Verify the exchange of colours after 16 frames.
    #[test]
    fn verify_flashing() {
        let mut machine = build_machine(&[0x18, 0xFE]);
        machine.poke_memory(0x5800, 0x80 | 4);
        let first = 24 * 320 + 32;
        machine.run_cycles(16 * FRAME_LENGTH + 100);
        assert_eq!(machine.get_frame().unwrap().pixels[first], 0);
        machine.run_cycles(FRAME_LENGTH);
        assert_eq!(machine.get_frame().unwrap().pixels[first], 4);
    }

    /// Verify that the program can read a key.
    #[test]
    fn verify_key_port() {
        // LD A,BF; IN A,(FE); JR to the start
        let mut machine = build_machine(&[0x3E, 0xBF, 0xDB, 0xFE, 0x18, 0xFA]);
        machine.press_key(Key::Enter);
        machine.run_cycles(18);
        assert_eq!(machine.cpu.registers.a, 0xBE);
        machine.release_key(Key::Enter);
        machine.run_cycles(30);
        assert_eq!(machine.cpu.registers.a, 0xBF);
    }
}
