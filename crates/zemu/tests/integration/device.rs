//! Checks the device interface with small invented devices.

mod drive;

use zemu::device::{AddressRange, Device, Effect, FetchSwitch};
use zemu::machine::Machine;
use zemu::memory::{Mapping, Memory, MemoryHandle, MemoryMap};

/// A timer requests an interrupt at regular times, like the ULA.
struct Timer {
    period: u64,
    /// Length of each request.
    duration: u64,
    /// Data byte for the CPU.
    data: u8,
    next_event: u64,
    is_active: bool,
}

impl Device for Timer {
    fn get_name(&self) -> &str {
        "timer"
    }

    fn get_next_event(&self) -> Option<u64> {
        Some(self.next_event)
    }

    fn handle_event(&mut self, _clock: u64, _memory: &MemoryMap) -> Effect {
        self.is_active = !self.is_active;
        self.next_event += if self.is_active {
            self.duration
        } else {
            self.period - self.duration
        };
        Effect::None
    }

    fn is_requesting_interrupt(&self) -> bool {
        self.is_active
    }

    fn acknowledge_interrupt(&mut self) -> u8 {
        self.data
    }
}

/// A shadow ROM replaces the start of memory, like the Interface 1.
///
/// It appears with the fetch from `0008` and vanishes after the fetch from
/// `0700`.
struct ShadowRom {
    memory: MemoryHandle,
    is_visible: bool,
}

impl Device for ShadowRom {
    fn get_name(&self) -> &str {
        "shadow"
    }

    fn list_mappings(&self) -> Vec<Mapping> {
        if !self.is_visible {
            return Vec::new();
        }
        vec![Mapping {
            first: 0x0000,
            last: 0x1FFF,
            memory: self.memory,
            offset: 0,
        }]
    }

    fn is_watching_fetches(&self) -> bool {
        true
    }

    fn list_fetch_switches(&self) -> Vec<FetchSwitch> {
        let visible = Self {
            memory: self.memory,
            is_visible: true,
        };
        vec![FetchSwitch {
            addresses: vec![0x0008],
            mappings: visible.list_mappings(),
        }]
    }

    fn begin_fetch(&mut self, address: u16) -> Effect {
        if address != 0x0008 {
            return Effect::None;
        }
        self.is_visible = true;
        Effect::Changed
    }

    fn end_fetch(&mut self, address: u16) -> Effect {
        if address != 0x0700 {
            return Effect::None;
        }
        self.is_visible = false;
        Effect::Changed
    }
}

/// A switch answers ports with bit 0 clear. Writing to them presses a button.
struct Switch {
    name: &'static str,
    answer: u8,
    is_button_pressed: bool,
}

impl Device for Switch {
    fn get_name(&self) -> &str {
        self.name
    }

    fn read_port(&mut self, port: u16, _clock: u64) -> Option<u8> {
        (port & 1 == 0).then_some(self.answer)
    }

    fn write_port(&mut self, port: u16, value: u8, _clock: u64) -> Effect {
        if port & 1 == 0 {
            self.answer = value;
            self.is_button_pressed = true;
        }
        Effect::Changed
    }

    fn take_nonmaskable_interrupt(&mut self) -> bool {
        std::mem::take(&mut self.is_button_pressed)
    }
}

/// A bank switch shows one of its banks at `C000`, like the 128K Spectrum.
struct BankSwitch {
    banks: Vec<MemoryHandle>,
    selected: usize,
}

impl Device for BankSwitch {
    fn get_name(&self) -> &str {
        "banks"
    }

    fn list_mappings(&self) -> Vec<Mapping> {
        vec![Mapping {
            first: 0xC000,
            last: 0xFFFF,
            memory: self.banks[self.selected],
            offset: 0,
        }]
    }

    fn write_port(&mut self, _port: u16, value: u8, _clock: u64) -> Effect {
        self.selected = usize::from(value);
        Effect::Changed
    }
}

/// A counter has two registers in memory, at `8010` and `8011`.
///
/// Reading the first one gives the count and adds 1. Writing the second one
/// sets the count and requests an interrupt until the next read.
struct Counter {
    count: u8,
    is_requesting: bool,
}

impl Device for Counter {
    fn get_name(&self) -> &str {
        "counter"
    }

    fn list_register_addresses(&self) -> Vec<AddressRange> {
        vec![AddressRange {
            first: 0x8010,
            last: 0x8011,
        }]
    }

    fn peek_memory(&self, address: u16) -> Option<u8> {
        (address == 0x8010).then_some(self.count)
    }

    fn read_memory(&mut self, address: u16, _clock: u64) -> Option<u8> {
        let value = self.peek_memory(address)?;
        self.count += 1;
        self.is_requesting = false;
        Some(value)
    }

    fn write_memory(
        &mut self,
        address: u16,
        value: u8,
        _clock: u64,
    ) -> Option<Effect> {
        if address != 0x8011 {
            return None;
        }
        self.count = value;
        self.is_requesting = true;
        Some(Effect::Changed)
    }

    fn is_requesting_interrupt(&self) -> bool {
        self.is_requesting
    }
}

/// Build a machine with ROM at 0 and RAM at `8000`.
///
/// # Arguments
/// * `code` - Pairs of address and bytes to put into the ROM.
///
/// # Returns
/// The machine.
fn build_machine(code: &[(usize, &[u8])]) -> Machine {
    let mut rom = vec![0; 0x4000];
    for (address, bytes) in code {
        rom[*address..address + bytes.len()].copy_from_slice(bytes);
    }
    let mut machine = Machine::new(3_500_000);
    machine
        .add_memory_at(0, Memory::create_rom("rom", rom))
        .unwrap();
    machine
        .add_memory_at(0x8000, Memory::create_ram("ram", 0x4000))
        .unwrap();
    machine.cpu.registers.sp = 0xC000;
    machine
}

/// Build a timer that fires every 1000 T-states.
///
/// # Returns
/// The timer.
fn build_timer() -> Timer {
    Timer {
        period: 1000,
        duration: 32,
        data: 0x20,
        next_event: 1000,
        is_active: false,
    }
}

/// Verify that ROM keeps its contents and unused addresses read as `FF`.
#[test]
fn verify_memory_map() {
    // LD A,55; LD (0100),A; LD (8000),A; LD A,(4000); LD B,A; HALT
    let code = [
        0x3E, 0x55, 0x32, 0x00, 0x01, 0x32, 0x00, 0x80, 0x3A, 0x00, 0x40, 0x47,
        0x76,
    ];
    let mut machine = build_machine(&[(0, &code)]);
    machine.run_cycles(100);
    assert!(machine.cpu.is_halted);
    assert_eq!(machine.peek_memory(0x0100), 0x00);
    assert_eq!(machine.peek_memory(0x8000), 0x55);
    assert_eq!(machine.cpu.registers.b, 0xFF);
}

/// Verify that a mode 1 interrupt ends HALT at the right time.
#[test]
fn verify_mode_1_interrupt() {
    // IM 1; EI; HALT; NOP. At 0038: INC A; RET.
    let mut machine = build_machine(&[
        (0, &[0xED, 0x56, 0xFB, 0x76, 0x00]),
        (0x38, &[0x3C, 0xC9]),
    ]);
    machine.cpu.registers.a = 0;
    machine.add_device(build_timer());
    while machine.cpu.registers.pc != 0x0038 {
        machine.step();
    }
    // 1000 is a multiple of the 4 T-states of HALT; accepting takes 13.
    assert_eq!(machine.get_clock(), 1013);
    machine.step();
    machine.step();
    assert_eq!(machine.cpu.registers.pc, 0x0004);
    assert_eq!(machine.cpu.registers.a, 1);
}

/// Verify that mode 2 uses the data byte and that DI blocks interrupts.
#[test]
fn verify_mode_2_interrupt() {
    // LD A,01; LD I,A; IM 2; EI; HALT. Table at 0120 points to 0200.
    let code = [0x3E, 0x01, 0xED, 0x47, 0xED, 0x5E, 0xFB, 0x76];
    let mut machine =
        build_machine(&[(0, &code), (0x120, &[0x00, 0x02]), (0x200, &[0x76])]);
    machine.add_device(build_timer());
    while machine.cpu.registers.pc != 0x0200 {
        machine.step();
    }
    assert_eq!(machine.get_clock() % 4, (7 + 9 + 8 + 4 + 19) % 4);
    // The handler halts with interrupts off, so the next ones are ignored.
    machine.run_cycles(5000);
    assert_eq!(machine.cpu.registers.pc, 0x0201);
}

/// Verify that no interrupt is accepted directly after EI.
#[test]
fn verify_delay_after_enabling() {
    // IM 1; then EI; INC B at the time of the interrupt.
    let mut machine = build_machine(&[(0, &[0xED, 0x56, 0xFB, 0x04])]);
    machine.add_device(Timer {
        next_event: 1,
        ..build_timer()
    });
    for _ in 0..3 {
        machine.step();
    }
    assert_eq!(machine.cpu.registers.pc, 0x0004);
    machine.step();
    assert_eq!(machine.cpu.registers.pc, 0x0038);
}

/// Verify that a plug-in ROM can swap itself in and out during fetches.
#[test]
fn verify_shadow_rom() {
    // XOR A; RST 08; HALT. The main ROM has HALT at 0008.
    let mut machine = build_machine(&[(0, &[0xAF, 0xCF, 0x76]), (8, &[0x76])]);
    // INC A everywhere, and RET.
    let mut shadow = vec![0x3C; 0x2000];
    shadow[0x0700] = 0xC9;
    let memory = machine.add_memory(Memory::create_rom("shadow", shadow));
    machine.add_device(ShadowRom {
        memory: memory.unwrap(),
        is_visible: false,
    });
    // The machine knows before each step what the instruction will see.
    let mut names = Vec::new();
    while !machine.cpu.is_halted {
        let pc = machine.cpu.registers.pc;
        let map = machine.get_memory_map();
        let layout = map.get_earlier_layout(map.get_fetch_layout(pc));
        let (memory, _) = layout.find_byte(pc).unwrap();
        names.push(map.get_view(memory).name.to_string());
        machine.step();
    }
    let changes = names.chunk_by(|one, other| one == other);
    let counts = changes.map(|names| (names[0].as_str(), names.len()));
    let counts: Vec<_> = counts.collect();
    assert_eq!(counts, [("rom", 2), ("shadow", 0x06F9), ("rom", 1)]);
    assert_eq!(machine.cpu.registers.pc, 0x0003);
    // INC A ran from 0008 to 06FF.
    assert_eq!(machine.cpu.registers.a, (0x0700_u16 - 0x0008) as u8);
    assert_eq!(machine.peek_memory(0x0008), 0x76);
}

/// Verify that a program can switch banks, and that hidden ones can be seen.
#[test]
fn verify_bank_switch() {
    // LD A,1; OUT (FE),A; LD (C123),A; XOR A; OUT (FE),A; LD A,(C123); HALT
    let code = [
        0x3E, 0x01, 0xD3, 0xFE, 0x32, 0x23, 0xC1, 0xAF, 0xD3, 0xFE, 0x3A, 0x23,
        0xC1, 0x76,
    ];
    let mut machine = build_machine(&[(0, &code)]);
    let banks: Vec<MemoryHandle> = ["0", "1"]
        .iter()
        .map(|name| {
            let bank = Memory::create_ram(name, 0x4000);
            machine.add_memory(bank).unwrap()
        })
        .collect();
    machine.add_device(BankSwitch {
        banks: banks.clone(),
        selected: 0,
    });
    machine.poke_memory(0xC123, 0x55);
    while !machine.cpu.is_halted {
        machine.step();
    }
    assert_eq!(machine.cpu.registers.a, 0x55, "bank 0 again");
    let map = machine.get_memory_map();
    assert_eq!(map.get_bytes(banks[1])[0x0123], 1, "bank 1 is hidden");
    assert_eq!(map.list_mappings(banks[1]), []);
    assert_eq!(map.locate_address(0xC123), Some((banks[0], 0x0123)));
}

/// Verify registers in memory, with RAM at all other addresses.
#[test]
fn verify_registers_in_memory() {
    // LD HL,8010; LD A,(HL); LD B,(HL); LD (HL),A; INC HL; LD (HL),40;
    // LD C,(HL); INC HL; LD (HL),A; DEC HL; DEC HL; LD D,(HL); HALT
    let code = [
        0x21, 0x10, 0x80, 0x7E, 0x46, 0x77, 0x23, 0x36, 0x40, 0x4E, 0x23, 0x77,
        0x2B, 0x2B, 0x56, 0x76,
    ];
    let mut machine = build_machine(&[(0, &code)]);
    machine.add_device(Counter {
        count: 7,
        is_requesting: false,
    });
    assert_eq!(machine.peek_memory(0x8010), 7);
    assert_eq!(machine.peek_memory(0x8010), 7, "looking changes nothing");
    while !machine.cpu.is_halted {
        machine.step();
    }
    let registers = &machine.cpu.registers;
    assert_eq!([registers.a, registers.b], [7, 8]);
    assert_eq!(registers.d, 0x40, "set through the second register");
    assert_eq!(registers.c, 0, "it cannot be read, so the RAM answers");
    assert_eq!(machine.peek_memory(0x8012), 7, "RAM in the same page");
    assert_eq!(machine.peek_memory(0x8010), 0x41);
    let map = machine.get_memory_map();
    assert_eq!(map.read_byte(0x8010), 7, "the RAM below got this write");
    assert!(machine.poke_memory(0x8011, 0x20));
    assert_eq!(machine.peek_memory(0x8010), 0x20);
}

/// Verify that reading and writing registers can end and request interrupts.
#[test]
fn verify_interrupt_by_register() {
    // IM 1; EI; LD (8011),A; NOP. At 0038: LD A,(8010); HALT
    let code = [0xED, 0x56, 0xFB, 0x32, 0x11, 0x80, 0x00];
    let mut machine =
        build_machine(&[(0, &code), (0x38, &[0x3A, 0x10, 0x80, 0xFB, 0x76])]);
    machine.cpu.registers.a = 0x30;
    machine.add_device(Counter {
        count: 0,
        is_requesting: false,
    });
    machine.run_cycles(200);
    assert!(machine.cpu.is_halted, "only one interrupt");
    assert_eq!(machine.cpu.registers.pc, 0x003D);
    assert_eq!(machine.cpu.registers.a, 0x30);
}

/// Verify shared ports and the non-maskable interrupt.
#[test]
fn verify_ports_and_button() {
    // IN A,(FE); LD B,A; IN A,(FF); OUT (FE),A. At 0066: HALT.
    let code = [0xDB, 0xFE, 0x47, 0xDB, 0xFF, 0xD3, 0xFE];
    let mut machine = build_machine(&[(0, &code), (0x66, &[0x76])]);
    for (name, answer) in [("first", 0xF0), ("second", 0x3C)] {
        machine.add_device(Switch {
            name,
            answer,
            is_button_pressed: false,
        });
    }
    for _ in 0..4 {
        machine.step();
    }
    assert_eq!(machine.cpu.registers.b, 0xF0 & 0x3C);
    assert_eq!(machine.cpu.registers.a, 0xFF);
    let clock = machine.get_clock();
    machine.step();
    assert_eq!(machine.cpu.registers.pc, 0x0066);
    assert_eq!(machine.get_clock() - clock, 11);
}
