//! The ULA of all models: picture, frame interrupt and keyboard.
//!
//! It has no memory. It reads the screen from the memory chips that the CPU
//! uses, too, and stops the CPU meanwhile. Where the numbers for this are from
//! is in `docs/agent/plan/contention.md`.

use crate::device::contention::DelayTable;
use crate::device::keyboard::Key;
use crate::device::video::Frame;
use crate::device::{Device, DeviceRegister, Effect, PortRange};
use crate::memory::{MemoryHandle, MemoryMap};
use crate::target::platform::spectrum::keyboard::{
    Keyboard, has_equivalent, list_strokes,
};
use crate::target::platform::spectrum::screen::{
    DISPLAY_SIZE, HEIGHT, add_border, decode_screen,
};

/// The ULA of the 16K and 48K.
pub const ULA_48: UlaModel = UlaModel {
    frame_length: 69_888,
    line_length: 224,
    first_delay: 14_335,
    delays: [6, 5, 4, 3, 2, 1, 0, 0],
    delay_length: 128,
    has_only_memory_delays: false,
    has_speaker_echo: true,
};
/// The ULA of the 128 and +2.
pub const ULA_128: UlaModel = UlaModel {
    frame_length: 70_908,
    line_length: 228,
    first_delay: 14_361,
    ..ULA_48
};
/// The gate array of the +2A and +3, which replaces the ULA.
pub const ULA_PLUS3: UlaModel = UlaModel {
    delays: [1, 0, 7, 6, 5, 4, 3, 2],
    delay_length: 130,
    has_only_memory_delays: true,
    has_speaker_echo: false,
    ..ULA_128
};
/// T-states for which the interrupt is requested.
const INTERRUPT_LENGTH: u64 = 32;
/// Frames after which flashing characters swap their colors.
const FLASH_FRAMES: u32 = 16;

/// Bits of the port that set the border.
const BORDER_BITS: u8 = 0x07;
/// Bit of the port that drives the tape output.
const MICROPHONE_BIT: u8 = 0x08;
/// Bit of the port that drives the speaker.
const SPEAKER_BIT: u8 = 0x10;
/// Bit of the port that reads the tape input.
const EAR_BIT: u8 = 0x40;

/// A ULA model holds what differs between the ULAs of the Spectrums.
#[derive(Clone, Copy, Debug)]
pub struct UlaModel {
    /// T-states from one frame to the next.
    pub frame_length: u64,
    /// T-states from one line to the next.
    pub line_length: usize,
    /// T-states from the interrupt to the first delay.
    pub first_delay: usize,
    /// Delays from there on. They repeat every 8 T-states.
    pub delays: [u8; 8],
    /// T-states of a line in which there are delays.
    pub delay_length: usize,
    /// True if only an access to memory can be delayed, but neither ports nor
    /// the internal work of the CPU.
    pub has_only_memory_delays: bool,
    /// True if the tape input follows the speaker output while there is no
    /// tape. Otherwise it is 0.
    pub has_speaker_echo: bool,
}

/// A snapshot holds what the television showed in the last frame.
///
/// The picture is drawn from it only when somebody wants to see it.
struct Snapshot {
    display: Vec<u8>,
    border: u8,
    is_flash_inverted: bool,
}

/// A ULA draws the picture from a memory of the machine.
///
/// It shows the memory of the last moment of a frame. Changes made while the
/// picture is drawn are not shown separately yet.
pub struct Ula {
    /// The memory that begins with the screen, unless a device chooses one.
    screen: MemoryHandle,
    model: UlaModel,
    keyboard: Keyboard,
    /// Last value written to the port.
    output: u8,
    /// Frames completed since the start.
    frame_count: u32,
    snapshot: Snapshot,
    next_event: u64,
    is_interrupt_active: bool,
    /// True if the CPU has to wait while the picture is drawn.
    has_contention: bool,
}

impl Ula {
    /// Create a ULA at the start of a frame.
    ///
    /// # Arguments
    /// * `screen` - The memory that begins with the screen. It does not matter
    ///   where the CPU sees it. A device can choose another one later.
    /// * `model` - Which ULA it is.
    /// * `has_contention` - True if the CPU has to wait while the picture is
    ///   drawn, as on the real machine.
    ///
    /// # Returns
    /// The new ULA.
    pub fn new(
        screen: MemoryHandle,
        model: UlaModel,
        has_contention: bool,
    ) -> Self {
        Self {
            screen,
            model,
            keyboard: Keyboard::default(),
            output: 0,
            frame_count: 0,
            snapshot: Snapshot {
                display: vec![0; DISPLAY_SIZE],
                border: 0,
                is_flash_inverted: false,
            },
            next_event: model.frame_length,
            is_interrupt_active: false,
            has_contention,
        }
    }

    /// Get the bytes of the screen.
    ///
    /// # Arguments
    /// * `memory` - All memories of the machine.
    ///
    /// # Returns
    /// The bytes that are drawn now.
    fn get_display<'a>(&self, memory: &'a MemoryMap) -> &'a [u8] {
        let screen = memory.get_displayed_memory().unwrap_or(self.screen);
        &memory.get_bytes(screen)[..DISPLAY_SIZE]
    }

    /// Record what the television shows of the current memory.
    ///
    /// # Arguments
    /// * `memory` - All memories of the machine.
    ///
    /// # Returns
    /// The picture, not drawn yet.
    fn take_snapshot(&self, memory: &MemoryMap) -> Snapshot {
        Snapshot {
            display: self.get_display(memory).to_vec(),
            border: self.output & BORDER_BITS,
            is_flash_inverted: self.is_flash_inverted(),
        }
    }

    /// Check whether flashing characters have swapped their colors.
    ///
    /// # Returns
    /// True in every second period.
    fn is_flash_inverted(&self) -> bool {
        (self.frame_count / FLASH_FRAMES) & 1 != 0
    }

    /// Record the picture at the end of a frame.
    ///
    /// # Arguments
    /// * `memory` - All memories of the machine.
    fn finish_frame(&mut self, memory: &MemoryMap) {
        let display = self.get_display(memory);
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

    fn build_delay_table(&self) -> Option<DelayTable> {
        self.has_contention.then(|| build_delay_table(&self.model))
    }

    fn list_ports(&self) -> Vec<PortRange> {
        vec![PortRange {
            mask: 0x0001,
            value: 0x0000,
            usual_port: 0x00FE,
            input: "keyboard and tape",
            output: "border, speaker and tape",
        }]
    }

    fn read_port(&mut self, port: u16, _clock: u64) -> Option<u8> {
        if port & 1 != 0 {
            return None;
        }
        let keys = self.keyboard.read_half_rows((port >> 8) as u8);
        // There is no tape signal.
        let is_ear_high =
            self.model.has_speaker_echo && self.output & SPEAKER_BIT != 0;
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

    fn handle_event(&mut self, _clock: u64, memory: &MemoryMap) -> Effect {
        self.is_interrupt_active = !self.is_interrupt_active;
        if self.is_interrupt_active {
            self.finish_frame(memory);
            self.next_event += INTERRUPT_LENGTH;
        } else {
            self.next_event += self.model.frame_length - INTERRUPT_LENGTH;
        }
        Effect::None
    }

    fn is_requesting_interrupt(&self) -> bool {
        self.is_interrupt_active
    }

    fn get_frame(&self) -> Option<Frame> {
        Some(self.snapshot.draw())
    }

    fn draw_picture(&self, memory: &MemoryMap) -> Option<Frame> {
        Some(self.take_snapshot(memory).draw())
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
}

/// Build the table of the delays of a ULA.
///
/// # Arguments
/// * `model` - Which ULA it is.
///
/// # Returns
/// The table for all lines of a frame.
fn build_delay_table(model: &UlaModel) -> DelayTable {
    let mut delays = vec![0; model.frame_length as usize];
    for line in 0..HEIGHT {
        let start = model.first_delay + line * model.line_length;
        let pattern = model.delays.iter().cycle();
        let places = &mut delays[start..start + model.delay_length];
        for (place, delay) in places.iter_mut().zip(pattern) {
            *place = *delay;
        }
    }
    if model.has_only_memory_delays {
        DelayTable::new(delays, |_, _| [false; 4], false)
    } else {
        DelayTable::new(delays, find_port_stops, true)
    }
}

/// Find out when the ULA can stop a port access.
///
/// # Arguments
/// * `port` - All 16 bits of the port address.
/// * `is_like_memory` - True if the CPU would have to wait for memory at this
///   address.
///
/// # Returns
/// True for each T-state before which it can stop the CPU.
///
/// # Details
/// The ULA takes a port for its memory if the address fits, as from `4000` to
/// `7FFF`. Even ports are its own, and it answers them only when it has time.
fn find_port_stops(port: u16, is_like_memory: bool) -> [bool; 4] {
    let is_even = port & 1 == 0;
    match (is_like_memory, is_even) {
        (false, false) => [false; 4],
        (false, true) => [false, true, false, false],
        (true, true) => [true, true, false, false],
        (true, false) => [true; 4],
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/target/platform/spectrum/device/test_ula.rs"]
mod tests;
