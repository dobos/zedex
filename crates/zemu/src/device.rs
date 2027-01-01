//! The interface through which all hardware is plugged into a machine.

pub mod contention;
pub mod drive;
pub mod keyboard;
pub mod video;

use contention::DelayTable;
use keyboard::Key;
use video::Frame;

use crate::memory::{Mapping, MemoryHandle, MemoryMap};

/// An effect tells the machine whether a device changed its connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Nothing that concerns the machine.
    None,
    /// Mappings, interrupt requests or the next event may differ.
    Changed,
}

/// A device register is a named value shown by the debugger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRegister {
    /// Name, unique within the device.
    pub name: &'static str,
    /// Size in bits.
    pub bits: u8,
    /// Current value.
    pub value: u32,
}

/// A fetch switch tells what a device makes visible when the CPU fetches an
/// opcode from certain addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchSwitch {
    /// The addresses.
    pub addresses: Vec<u16>,
    /// What the device makes visible then, already for this opcode. It
    /// replaces what `Device::list_mappings` gives now.
    pub mappings: Vec<Mapping>,
}

/// An address range tells where a device has registers in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressRange {
    /// First address.
    pub first: u16,
    /// Last address, included.
    pub last: u16,
}

/// A port range describes the ports that a device answers.
///
/// Most devices look only at some address lines, so that they answer many
/// ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortRange {
    /// 1 for each address line that the device looks at.
    pub mask: u16,
    /// What these lines have to be. The other bits are 0.
    pub value: u16,
    /// The port that programs use.
    pub usual_port: u16,
    /// What reading gives, or an empty text if the device does not answer.
    pub input: &'static str,
    /// What writing does, or an empty text if nothing.
    pub output: &'static str,
}

/// A device is a piece of hardware connected to the bus of a machine.
///
/// Every function except `get_name` has a default, so that a device only
/// provides what it needs. All times are T-states since the machine started.
pub trait Device: Send {
    /// Get the name of the device.
    ///
    /// # Returns
    /// The name, unique within a machine.
    fn get_name(&self) -> &str;

    /// Return to the state after switching on.
    fn reset(&mut self) {}

    /// List the memories the device makes visible at present.
    ///
    /// # Returns
    /// The mappings. They cover the memories with a fixed place and those of
    /// the devices added before it.
    fn list_mappings(&self) -> Vec<Mapping> {
        Vec::new()
    }

    /// List everything that the device can ever make visible.
    ///
    /// # Returns
    /// The mappings. Must never change. A device that switches memories has
    /// to say this, so that the debugger knows the addresses of hidden ones.
    fn list_possible_mappings(&self) -> Vec<Mapping> {
        self.list_mappings()
    }

    /// List the addresses at which the device itself answers.
    ///
    /// # Returns
    /// The ranges. Empty for a device that uses only ports.
    ///
    /// # Details
    /// This is for registers that are placed in memory. The device is asked
    /// for all addresses in the 256-byte pages of these ranges, before the
    /// memory. A later device covers an earlier one.
    fn list_register_addresses(&self) -> Vec<AddressRange> {
        Vec::new()
    }

    /// Answer a memory read with a register.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// The byte, or nothing if no register is there. The CPU gets the byte of
    /// the memory then.
    fn read_memory(&mut self, address: u16, clock: u64) -> Option<u8> {
        let _ = clock;
        self.peek_memory(address)
    }

    /// Look at a register in memory without changing anything.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    ///
    /// # Returns
    /// The byte the CPU would read, or nothing if no register is there.
    fn peek_memory(&self, address: u16) -> Option<u8> {
        let _ = address;
        None
    }

    /// Receive a memory write in a register.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    /// * `value` - Byte sent by the CPU.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// Whether the connections changed, or nothing if no register is there.
    /// The byte goes to the memory then.
    fn write_memory(
        &mut self,
        address: u16,
        value: u8,
        clock: u64,
    ) -> Option<Effect> {
        let _ = (address, value, clock);
        None
    }

    /// Get the memory that the device wants to have displayed.
    ///
    /// # Returns
    /// The memory, or nothing if the device does not choose it. The video
    /// device finds it in the memory map.
    fn get_displayed_memory(&self) -> Option<MemoryHandle> {
        None
    }

    /// Build the table with the delays of the CPU.
    ///
    /// # Returns
    /// The table, or nothing if the device never makes the CPU wait. The
    /// machine asks once, when the device is plugged in.
    fn build_delay_table(&self) -> Option<DelayTable> {
        None
    }

    /// List the ports for the debugger.
    ///
    /// # Returns
    /// The ports that the device answers.
    fn list_ports(&self) -> Vec<PortRange> {
        Vec::new()
    }

    /// Answer a port read.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// The byte, or nothing if the device does not use this port.
    fn read_port(&mut self, port: u16, clock: u64) -> Option<u8> {
        let _ = (port, clock);
        None
    }

    /// Receive a port write. Every device sees all writes.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `value` - Byte sent by the CPU.
    /// * `clock` - Current time.
    ///
    /// # Returns
    /// Whether the connections of the device changed.
    fn write_port(&mut self, port: u16, value: u8, clock: u64) -> Effect {
        let _ = (port, value, clock);
        Effect::None
    }

    /// Check whether the device wants to see instruction fetches.
    ///
    /// # Returns
    /// True to receive `begin_fetch` and `end_fetch`. Must never change.
    fn is_watching_fetches(&self) -> bool {
        false
    }

    /// List the fetches that would make something else visible.
    ///
    /// # Returns
    /// What `begin_fetch` would do in the present state. Empty if it would
    /// change nothing.
    ///
    /// # Details
    /// With this, the debugger knows the next instruction without executing
    /// it. The machine asks again whenever something has changed.
    fn list_fetch_switches(&self) -> Vec<FetchSwitch> {
        Vec::new()
    }

    /// Notice that the CPU is about to fetch an opcode.
    ///
    /// # Arguments
    /// * `address` - Address of the opcode.
    ///
    /// # Returns
    /// Whether the connections changed. If the device now covers the address,
    /// it supplies this opcode.
    fn begin_fetch(&mut self, address: u16) -> Effect {
        let _ = address;
        Effect::None
    }

    /// Notice that the CPU has fetched an opcode.
    ///
    /// # Arguments
    /// * `address` - Address of the opcode.
    ///
    /// # Returns
    /// Whether the connections changed. This affects the next access.
    fn end_fetch(&mut self, address: u16) -> Effect {
        let _ = address;
        Effect::None
    }

    /// Get the time at which the device next needs attention.
    ///
    /// # Returns
    /// The time, or nothing if the device is not waiting for any.
    fn get_next_event(&self) -> Option<u64> {
        None
    }

    /// Do the work that is due.
    ///
    /// # Arguments
    /// * `clock` - Current time, at or shortly after the requested time.
    /// * `memory` - All memories of the machine. A video device reads its
    ///   picture from there.
    ///
    /// # Returns
    /// Whether mappings changed. Interrupts and the next event are
    /// always checked afterwards.
    fn handle_event(&mut self, clock: u64, memory: &MemoryMap) -> Effect {
        let _ = (clock, memory);
        Effect::None
    }

    /// Check whether the device requests a maskable interrupt.
    ///
    /// # Returns
    /// True for as long as the request lasts.
    fn is_requesting_interrupt(&self) -> bool {
        false
    }

    /// Notice that the CPU accepted the interrupt of this device.
    ///
    /// # Returns
    /// The data byte for the CPU. `FF` if the device supplies none.
    fn acknowledge_interrupt(&mut self) -> u8 {
        0xFF
    }

    /// Take a pending non-maskable interrupt, if there is one.
    ///
    /// # Returns
    /// True once for each interrupt.
    fn take_nonmaskable_interrupt(&mut self) -> bool {
        false
    }

    /// Get the last complete picture.
    ///
    /// # Returns
    /// The picture, or nothing if the device has no video output.
    fn get_frame(&self) -> Option<Frame> {
        None
    }

    /// Draw the picture as it is now, in the middle of a frame.
    ///
    /// # Arguments
    /// * `memory` - All memories of the machine.
    ///
    /// # Returns
    /// The picture, or nothing if the device has no video output.
    fn draw_picture(&self, memory: &MemoryMap) -> Option<Frame> {
        let _ = memory;
        self.get_frame()
    }

    /// Get the number of frames completed.
    ///
    /// # Returns
    /// The number. It stays the same if the device has no video output.
    fn get_frame_count(&self) -> u64 {
        0
    }

    /// Check whether the device is a keyboard that knows a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    ///
    /// # Returns
    /// True if pressing the key has an effect.
    fn has_key(&self, key: Key) -> bool {
        let _ = key;
        false
    }

    /// Translate a character into the keys that enter it.
    ///
    /// # Arguments
    /// * `character` - The character.
    ///
    /// # Returns
    /// One list for each stroke, with the keys to hold together. Empty if
    /// the character cannot be entered.
    fn translate_character(&self, character: char) -> Vec<Vec<Key>> {
        let key = Key::Character(character);
        if self.has_key(key) {
            vec![vec![key]]
        } else {
            Vec::new()
        }
    }

    /// Notice that the user pressed a key and holds it.
    ///
    /// # Arguments
    /// * `key` - The key.
    fn press_key(&mut self, key: Key) {
        let _ = key;
    }

    /// Notice that the user released a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    fn release_key(&mut self, key: Key) {
        let _ = key;
    }

    /// Release all keys.
    fn release_all_keys(&mut self) {}

    /// List the registers for the debugger.
    ///
    /// # Returns
    /// The registers with their current values.
    fn list_registers(&self) -> Vec<DeviceRegister> {
        Vec::new()
    }

    /// Change a register from the debugger.
    ///
    /// # Arguments
    /// * `name` - Name of the register.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if the register exists and can be changed.
    fn set_register(&mut self, name: &str, value: u32) -> bool {
        let _ = (name, value);
        false
    }
}
