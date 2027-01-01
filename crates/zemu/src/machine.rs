//! A computer made of a CPU and plugged-in devices.

use crate::device::contention::DelayTable;
use crate::device::drive::{Drive, DriveAnswer, Request};
use crate::device::keyboard::Key;
use crate::device::video::Frame;
use crate::device::{Device, Effect};
use crate::memory::{
    Mapping, Memory, MemoryHandle, MemoryMap, MemorySizeError,
};
use crate::target::{Bus, Cpu, StepOutcome};

/// Number of 256-byte pages the CPU can address.
const PAGE_COUNT: usize = 256;

/// A frame observer is called whenever a frame is complete.
pub type FrameObserver = Box<dyn FnMut(&mut Machine) + Send>;

/// A step result tells what happened in one step of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepResult {
    /// The CPU did something.
    Executed(StepOutcome),
    /// A drive did the work of a routine. This takes no time.
    Served,
    /// Nothing, because a drive waits for a medium.
    Waiting,
}

/// A machine is a CPU connected to memories and a list of devices.
pub struct Machine {
    /// The processor.
    pub cpu: Cpu,
    bus: DeviceBus,
    clock_rate: u32,
    line_end: u8,
    frame_observer: Option<FrameObserver>,
    /// Frames completed when the observer was last called.
    frame_count: u64,
    drives: Vec<Box<dyn Drive>>,
    /// Addresses at which the drives are asked.
    drive_addresses: Vec<u16>,
    /// True for each 256 bytes with such an address. This check is fast.
    drive_pages: [bool; 256],
    /// What a drive waits for, since the last step.
    request: Option<Request>,
    /// The last request, if the user wants to go on without a medium.
    declined_request: Option<Request>,
}

impl Machine {
    /// Create a machine without any memory and devices.
    ///
    /// # Arguments
    /// * `clock_rate` - T-states per second of the real machine.
    ///
    /// # Returns
    /// The new machine.
    pub fn new(clock_rate: u32) -> Self {
        Self {
            cpu: Cpu::new(),
            bus: DeviceBus::new(),
            clock_rate,
            line_end: b'\n',
            frame_observer: None,
            frame_count: 0,
            drives: Vec::new(),
            drive_addresses: Vec::new(),
            drive_pages: [false; 256],
            request: None,
            declined_request: None,
        }
    }

    /// Get the character with which the software of the machine begins a line.
    ///
    /// # Returns
    /// Its code. The debugger shows it as `\n`.
    pub fn get_line_end(&self) -> u8 {
        self.line_end
    }

    /// Set the character with which the software of the machine begins a line.
    ///
    /// # Arguments
    /// * `code` - Its code. Without this call, it is 10 as on a PC.
    pub fn set_line_end(&mut self, code: u8) {
        self.line_end = code;
    }

    /// Add a memory that is hidden until a device makes it visible.
    ///
    /// # Arguments
    /// * `memory` - The memory.
    ///
    /// # Returns
    /// Its handle, for the device.
    ///
    /// # Errors
    /// Fails if it is empty or its size is not a multiple of 256.
    pub fn add_memory(
        &mut self,
        memory: Memory,
    ) -> Result<MemoryHandle, MemorySizeError> {
        self.bus.memory.add_memory(memory)
    }

    /// Add a memory with a fixed place.
    ///
    /// # Arguments
    /// * `first` - Address of its first byte.
    /// * `memory` - The memory. A ROM covers what the CPU reads from earlier
    ///   memories, a RAM covers them completely.
    ///
    /// # Returns
    /// Its handle.
    ///
    /// # Errors
    /// Fails if the size does not suit the address.
    pub fn add_memory_at(
        &mut self,
        first: u16,
        memory: Memory,
    ) -> Result<MemoryHandle, MemorySizeError> {
        let handle = self.add_memory(memory)?;
        self.bus.memory.place_memory(first, handle)?;
        self.bus.refresh_connections();
        Ok(handle)
    }

    /// Get all memories and what the CPU sees of them.
    ///
    /// # Returns
    /// The memory map.
    pub fn get_memory_map(&self) -> &MemoryMap {
        &self.bus.memory
    }

    /// Choose what programs find in memory if they switch nothing.
    ///
    /// # Arguments
    /// * `mappings` - The mappings, for each memory that can be hidden. The
    ///   debugger uses them for the names of programs.
    pub fn set_program_mappings(&mut self, mappings: Vec<Mapping>) {
        self.bus.memory.set_program_mappings(mappings);
    }

    /// Change a byte of a memory, no matter whether the CPU sees it.
    ///
    /// # Arguments
    /// * `memory` - The memory. It can be a ROM.
    /// * `offset` - Place in the memory.
    /// * `value` - New value.
    pub fn change_memory(
        &mut self,
        memory: MemoryHandle,
        offset: usize,
        value: u8,
    ) {
        self.bus.memory.change_byte(memory, offset, value);
    }

    /// Plug in a device.
    ///
    /// # Arguments
    /// * `device` - The device. What it makes visible covers the mappings of
    ///   earlier devices.
    pub fn add_device(&mut self, device: impl Device + 'static) {
        if let Some(table) = device.build_delay_table() {
            self.bus.delay_table = Some(table);
        }
        self.bus.devices.push(Box::new(device));
        self.bus.refresh_connections();
        let devices = self.bus.devices.iter();
        self.bus.memory.set_possible_mappings(
            devices.flat_map(|device| device.list_possible_mappings()),
        );
    }

    /// Connect a drive.
    ///
    /// # Arguments
    /// * `drive` - The drive.
    pub fn add_drive(&mut self, drive: impl Drive + 'static) {
        for address in drive.list_addresses() {
            self.drive_addresses.push(address);
            self.drive_pages[usize::from(address >> 8)] = true;
        }
        self.drives.push(Box::new(drive));
    }

    /// Get what a drive waits for.
    ///
    /// # Returns
    /// The request, or nothing if the machine can go on.
    pub fn get_request(&self) -> Option<&Request> {
        self.request.as_ref()
    }

    /// Close the request, so that the machine can go on.
    ///
    /// # Details
    /// The drive is asked once more. If it makes the same request again, the
    /// CPU executes the routine itself. A new problem is a new request.
    /// Without a request nothing happens.
    pub fn go_on(&mut self) {
        let pc = self.cpu.registers.pc;
        let request = self.request.take();
        self.declined_request =
            request.filter(|_| self.drive_addresses.contains(&pc));
    }

    /// Reset the CPU and all devices. Time goes on, and the media stay.
    pub fn reset(&mut self) {
        self.request = None;
        self.declined_request = None;
        self.cpu.reset();
        for device in &mut self.bus.devices {
            device.reset();
        }
        self.bus.refresh_connections();
    }

    /// Execute one instruction and all device events that are due.
    ///
    /// # Returns
    /// What happened.
    pub fn step(&mut self) -> StepResult {
        if let Some(result) = self.serve_routine() {
            return result;
        }
        StepResult::Executed(self.execute_instruction())
    }

    /// Execute one instruction and all device events that are due, without
    /// asking the drives.
    ///
    /// # Returns
    /// What the CPU did.
    fn execute_instruction(&mut self) -> StepOutcome {
        let outcome = self.cpu.step(&mut self.bus);
        if self.bus.clock >= self.bus.next_event {
            self.bus.handle_events();
            self.notify_observer();
        }
        outcome
    }

    /// Let the drives do the work if there is a routine for them at PC.
    ///
    /// # Returns
    /// What happened, or nothing if the CPU has to execute an instruction.
    ///
    /// # Details
    /// This is called before each instruction, so it has to be fast.
    #[inline(always)]
    fn serve_routine(&mut self) -> Option<StepResult> {
        let pc = self.cpu.registers.pc;
        if self.drive_pages[usize::from(pc >> 8)]
            && self.drive_addresses.contains(&pc)
        {
            return self.ask_drives();
        }
        None
    }

    /// Let the drives do the work of the routine at PC.
    ///
    /// # Returns
    /// What happened, or nothing if the CPU has to execute the routine.
    #[cold]
    #[inline(never)]
    fn ask_drives(&mut self) -> Option<StepResult> {
        let declined_request = self.declined_request.take();
        self.request = None;
        // Drives need the machine, so they are taken out of it for a moment.
        let mut drives = std::mem::take(&mut self.drives);
        let answer = drives
            .iter_mut()
            .map(|drive| drive.handle_address(self))
            .find(|answer| *answer != DriveAnswer::NotMine);
        self.drives = drives;
        match answer? {
            DriveAnswer::NotMine => None,
            DriveAnswer::Served => Some(StepResult::Served),
            DriveAnswer::Waiting(request)
                if declined_request.as_ref() == Some(&request) =>
            {
                None
            }
            DriveAnswer::Waiting(request) => {
                self.request = Some(request);
                Some(StepResult::Waiting)
            }
        }
    }

    /// Run for a number of T-states.
    ///
    /// # Arguments
    /// * `cycles` - T-states to run.
    ///
    /// # Details
    /// The last instruction is completed, so slightly more time may pass.
    /// Less time passes if a drive waits for a medium.
    pub fn run_cycles(&mut self, cycles: u64) {
        let end = self.bus.clock.saturating_add(cycles);
        while self.bus.clock < end {
            match self.serve_routine() {
                None => {
                    self.execute_instruction();
                }
                Some(StepResult::Waiting) => break,
                Some(_) => {}
            }
        }
    }

    /// Get the current time.
    ///
    /// # Returns
    /// T-states since the machine was created.
    pub fn get_clock(&self) -> u64 {
        self.bus.clock
    }

    /// Get the clock rate of the real machine.
    ///
    /// # Returns
    /// T-states per second.
    pub fn get_clock_rate(&self) -> u32 {
        self.clock_rate
    }

    /// Get the devices, for example to inspect them.
    ///
    /// # Returns
    /// The devices in the order they were added.
    pub fn get_devices(&self) -> &[Box<dyn Device>] {
        &self.bus.devices
    }

    /// Look at memory without changing anything and without using time.
    ///
    /// # Arguments
    /// * `address` - Address to look at.
    ///
    /// # Returns
    /// The byte the CPU would read.
    pub fn peek_memory(&self, address: u16) -> u8 {
        self.bus
            .find_register_device(address)
            .and_then(|index| self.bus.devices[index].peek_memory(address))
            .unwrap_or_else(|| self.bus.memory.read_byte(address))
    }

    /// Change memory from outside, even ROM, without using time.
    ///
    /// A register of a device receives the byte as from the CPU.
    ///
    /// # Arguments
    /// * `address` - Address to change.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if there is memory or a register at this address.
    pub fn poke_memory(&mut self, address: u16, value: u8) -> bool {
        self.bus.write_register(address, value)
            || self.bus.memory.poke_byte(address, value)
    }

    /// Read a port from outside, without using time.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    ///
    /// # Returns
    /// The byte the CPU would get.
    ///
    /// # Details
    /// The devices do not know who asks. If one changes when it is read, it
    /// does so here, too.
    pub fn read_port(&mut self, port: u16) -> u8 {
        self.bus.ask_port(port)
    }

    /// Write to a port from outside, without using time.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `value` - The byte.
    pub fn write_port(&mut self, port: u16, value: u8) {
        self.bus.send_to_port(port, value);
    }

    /// Check whether the CPU can write to an address.
    ///
    /// # Arguments
    /// * `address` - Address to check.
    ///
    /// # Returns
    /// True for RAM, false for ROM, registers of devices and where nothing is.
    pub fn is_writable(&self, address: u16) -> bool {
        self.bus.memory.is_writable(address)
    }

    /// Change a register of a device.
    ///
    /// # Arguments
    /// * `device_name` - Name of the device.
    /// * `register_name` - Name of the register.
    /// * `value` - New value.
    ///
    /// # Returns
    /// True if the register exists and can be changed.
    pub fn set_device_register(
        &mut self,
        device_name: &str,
        register_name: &str,
        value: u32,
    ) -> bool {
        let device = self
            .bus
            .devices
            .iter_mut()
            .find(|device| device.get_name() == device_name);
        let is_changed = device
            .is_some_and(|device| device.set_register(register_name, value));
        self.bus.refresh_connections();
        is_changed
    }

    /// Get the last complete picture on the screen.
    ///
    /// # Returns
    /// The picture, or nothing if the machine has no video device.
    pub fn get_frame(&self) -> Option<Frame> {
        self.bus
            .devices
            .iter()
            .find_map(|device| device.get_frame())
    }

    /// Draw the picture as it is now, in the middle of a frame.
    ///
    /// # Returns
    /// The picture, or nothing if the machine has no video device.
    pub fn draw_picture(&self) -> Option<Frame> {
        self.bus
            .devices
            .iter()
            .find_map(|device| device.draw_picture(&self.bus.memory))
    }

    /// Choose a function to call whenever a frame is complete.
    ///
    /// # Arguments
    /// * `observer` - The function. The machine waits until it returns.
    pub fn set_frame_observer(&mut self, observer: FrameObserver) {
        self.frame_observer = Some(observer);
    }

    /// Call the observer if a frame has been completed.
    fn notify_observer(&mut self) {
        let Some(mut observer) = self.frame_observer.take() else {
            return;
        };
        let devices = &self.bus.devices;
        let count = devices.iter().map(|device| device.get_frame_count()).sum();
        if count != self.frame_count {
            self.frame_count = count;
            observer(self);
        }
        self.frame_observer = Some(observer);
    }

    /// Check whether the machine has a keyboard that knows a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    ///
    /// # Returns
    /// True if pressing the key has an effect.
    pub fn has_key(&self, key: Key) -> bool {
        self.bus.devices.iter().any(|device| device.has_key(key))
    }

    /// Translate a character into the keys that enter it.
    ///
    /// # Arguments
    /// * `character` - The character.
    ///
    /// # Returns
    /// One list for each stroke, with the keys to hold together. Empty if
    /// the machine has no keyboard that can enter the character.
    pub fn translate_character(&self, character: char) -> Vec<Vec<Key>> {
        self.bus
            .devices
            .iter()
            .map(|device| device.translate_character(character))
            .find(|strokes| !strokes.is_empty())
            .unwrap_or_default()
    }

    /// Press a key and hold it.
    ///
    /// # Arguments
    /// * `key` - The key.
    pub fn press_key(&mut self, key: Key) {
        for device in &mut self.bus.devices {
            device.press_key(key);
        }
        self.bus.refresh_connections();
    }

    /// Release a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    pub fn release_key(&mut self, key: Key) {
        for device in &mut self.bus.devices {
            device.release_key(key);
        }
        self.bus.refresh_connections();
    }

    /// Release all keys.
    pub fn release_all_keys(&mut self) {
        for device in &mut self.bus.devices {
            device.release_all_keys();
        }
        self.bus.refresh_connections();
    }

    /// Copy a range of memory without changing anything.
    ///
    /// # Arguments
    /// * `address` - First address.
    /// * `size` - Number of bytes. Addresses continue at 0 after `FFFF`.
    ///
    /// # Returns
    /// The bytes the CPU would read.
    pub fn copy_memory(&self, address: u16, size: u16) -> Vec<u8> {
        (0..size)
            .map(|offset| self.peek_memory(address.wrapping_add(offset)))
            .collect()
    }
}

/// A device bus connects the CPU with the memories and the devices.
struct DeviceBus {
    memory: MemoryMap,
    devices: Vec<Box<dyn Device>>,
    /// The device that has registers in each page, if there is one.
    register_devices: [Option<usize>; PAGE_COUNT],
    clock: u64,
    /// How long the CPU waits for shared memory. Without it, never.
    delay_table: Option<DelayTable>,
    /// Devices that watch instruction fetches.
    fetch_watchers: Vec<usize>,
    /// Earliest time at which any device needs attention.
    next_event: u64,
    is_interrupt_requested: bool,
    is_nonmaskable_pending: bool,
}

impl DeviceBus {
    /// Create a bus without memories and devices.
    ///
    /// # Returns
    /// The new bus.
    fn new() -> Self {
        Self {
            memory: MemoryMap::new(),
            devices: Vec::new(),
            register_devices: [None; PAGE_COUNT],
            clock: 0,
            delay_table: None,
            fetch_watchers: Vec::new(),
            next_event: u64::MAX,
            is_interrupt_requested: false,
            is_nonmaskable_pending: false,
        }
    }

    /// Ask all devices again how they are connected.
    fn refresh_connections(&mut self) {
        self.fetch_watchers.clear();
        self.register_devices = [None; PAGE_COUNT];
        for (index, device) in self.devices.iter().enumerate() {
            if device.is_watching_fetches() {
                self.fetch_watchers.push(index);
            }
            for range in device.list_register_addresses() {
                let pages = range.first >> 8..=range.last >> 8;
                for page in pages {
                    self.register_devices[usize::from(page)] = Some(index);
                }
            }
        }
        let devices = self.devices.iter();
        self.memory
            .refresh(devices.flat_map(|device| device.list_mappings()));
        for position in 0..self.fetch_watchers.len() {
            self.refresh_fetch_layouts(self.fetch_watchers[position]);
        }
        let displayed = self
            .devices
            .iter()
            .filter_map(|device| device.get_displayed_memory())
            .next_back();
        self.memory.set_displayed_memory(displayed);
        self.refresh_requests();
    }

    /// Ask a device again what a fetch would make visible.
    ///
    /// # Arguments
    /// * `index` - Position of the device.
    fn refresh_fetch_layouts(&mut self, index: usize) {
        for switch in self.devices[index].list_fetch_switches() {
            let devices = self.devices.iter().enumerate();
            let mappings = devices.flat_map(|(other, device)| {
                if other == index {
                    switch.mappings.clone()
                } else {
                    device.list_mappings()
                }
            });
            self.memory.add_fetch_layout(&switch.addresses, mappings);
        }
    }

    /// Ask all devices again for interrupts and their next event.
    fn refresh_requests(&mut self) {
        self.next_event = u64::MAX;
        self.is_interrupt_requested = false;
        for device in &mut self.devices {
            let next_event = device.get_next_event().unwrap_or(u64::MAX);
            self.next_event = self.next_event.min(next_event);
            self.is_interrupt_requested |= device.is_requesting_interrupt();
            self.is_nonmaskable_pending |= device.take_nonmaskable_interrupt();
        }
    }

    /// Refresh the connections if a device reported a change.
    ///
    /// # Arguments
    /// * `effect` - What the device reported.
    fn apply_effect(&mut self, effect: Effect) {
        if effect == Effect::Changed {
            self.refresh_connections();
        }
    }

    /// Let the devices do the work that is due.
    fn handle_events(&mut self) {
        let mut total = Effect::None;
        for device in &mut self.devices {
            let is_due = device
                .get_next_event()
                .is_some_and(|event| event <= self.clock);
            if !is_due {
                continue;
            }
            if device.handle_event(self.clock, &self.memory) == Effect::Changed
            {
                total = Effect::Changed;
            }
        }
        self.apply_effect(total);
        self.refresh_requests();
    }

    /// Wait until the CPU may use an address.
    ///
    /// # Arguments
    /// * `address` - The address on the bus.
    ///
    /// # Details
    /// This is called for each access, so it has to be fast.
    #[inline(always)]
    fn wait_for_memory(&mut self, address: u16) {
        if self.memory.is_contended(address) {
            self.wait_for_device();
        }
    }

    /// Wait until the device that shares its memory lets the CPU go on.
    fn wait_for_device(&mut self) {
        if let Some(table) = &self.delay_table {
            self.clock += table.get_delay(self.clock);
        }
    }

    /// Find the device that may have a register at an address.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    ///
    /// # Returns
    /// Its position, or nothing if there is only memory.
    #[inline(always)]
    fn find_register_device(&self, address: u16) -> Option<usize> {
        self.register_devices[usize::from(address >> 8)]
    }

    /// Read a byte from a register or from memory.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    ///
    /// # Returns
    /// The byte.
    #[inline(always)]
    fn read_byte(&mut self, address: u16) -> u8 {
        if let Some(index) = self.find_register_device(address)
            && let Some(value) = self.read_register(index, address)
        {
            return value;
        }
        self.memory.read_byte(address)
    }

    /// Read a register in memory.
    ///
    /// # Arguments
    /// * `index` - Position of the device.
    /// * `address` - Address on the bus.
    ///
    /// # Returns
    /// The byte, or nothing if no register is there.
    #[cold]
    fn read_register(&mut self, index: usize, address: u16) -> Option<u8> {
        let value = self.devices[index].read_memory(address, self.clock)?;
        self.refresh_requests();
        Some(value)
    }

    /// Write to a register in memory.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    /// * `value` - The byte.
    ///
    /// # Returns
    /// True if there is a register, false if the byte is for the memory.
    #[inline(always)]
    fn write_register(&mut self, address: u16, value: u8) -> bool {
        let Some(index) = self.find_register_device(address) else {
            return false;
        };
        let device = &mut self.devices[index];
        let effect = device.write_memory(address, value, self.clock);
        let Some(effect) = effect else {
            return false;
        };
        self.apply_effect(effect);
        true
    }

    /// Ask all devices for the byte at a port.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    ///
    /// # Returns
    /// The byte, or `FF` if no device answers.
    fn ask_port(&mut self, port: u16) -> u8 {
        let mut value = 0xFF;
        for device in &mut self.devices {
            // Several devices may answer; a 0 bit wins over a 1 bit.
            value &= device.read_port(port, self.clock).unwrap_or(0xFF);
        }
        self.refresh_requests();
        value
    }

    /// Send a byte to all devices at a port.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `value` - The byte.
    fn send_to_port(&mut self, port: u16, value: u8) {
        for index in 0..self.devices.len() {
            let effect =
                self.devices[index].write_port(port, value, self.clock);
            self.apply_effect(effect);
        }
    }

    /// Let the time of a port access pass.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    fn wait_for_port(&mut self, port: u16) {
        let stops = match &self.delay_table {
            Some(table) => {
                table.find_port_stops(port, self.memory.is_contended(port))
            }
            None => [false; 4],
        };
        for is_stopped in stops {
            if is_stopped {
                self.wait_for_device();
            }
            self.clock += 1;
        }
    }
}

impl Bus for DeviceBus {
    fn fetch_opcode(&mut self, address: u16) -> u8 {
        for position in 0..self.fetch_watchers.len() {
            let index = self.fetch_watchers[position];
            let effect = self.devices[index].begin_fetch(address);
            self.apply_effect(effect);
        }
        self.wait_for_memory(address);
        let opcode = self.read_byte(address);
        for position in 0..self.fetch_watchers.len() {
            let index = self.fetch_watchers[position];
            let effect = self.devices[index].end_fetch(address);
            self.apply_effect(effect);
        }
        self.clock += 4;
        opcode
    }

    fn read_memory(&mut self, address: u16) -> u8 {
        self.wait_for_memory(address);
        let value = self.read_byte(address);
        self.clock += 3;
        value
    }

    fn write_memory(&mut self, address: u16, value: u8) {
        self.wait_for_memory(address);
        if !self.write_register(address, value) {
            self.memory.write_byte(address, value);
        }
        self.clock += 3;
    }

    fn read_port(&mut self, port: u16) -> u8 {
        let value = self.ask_port(port);
        self.wait_for_port(port);
        value
    }

    fn write_port(&mut self, port: u16, value: u8) {
        self.send_to_port(port, value);
        self.wait_for_port(port);
    }

    fn wait(&mut self, address: u16, cycles: u32) {
        if self.memory.is_contended(address) {
            for _ in 0..cycles {
                self.wait_for_device();
                self.clock += 1;
            }
            return;
        }
        self.clock += u64::from(cycles);
    }

    fn is_interrupt_requested(&self) -> bool {
        self.is_interrupt_requested
    }

    fn acknowledge_interrupt(&mut self) -> u8 {
        self.clock += 6;
        let source = self
            .devices
            .iter_mut()
            .find(|device| device.is_requesting_interrupt());
        let data = source.map_or(0xFF, |device| device.acknowledge_interrupt());
        self.refresh_requests();
        data
    }

    fn take_nonmaskable_interrupt(&mut self) -> bool {
        std::mem::take(&mut self.is_nonmaskable_pending)
    }
}
