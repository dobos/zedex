//! Verifies what only the +2A and +3 have: the second port and the layouts
//! without ROM. What they share with the 128 is in `spectrum128.rs`.

use zemu::machine::Machine;
use zemu::target::platform::spectrum::model::spectrum_plus3::SPECTRUM_PLUS3;

use crate::target::platform::spectrum::{get_rom_path, run_commands_with};

/// The port that selects bank, screen and the low bit of the ROM.
const FIRST_PORT: u16 = 0x7FFD;
/// The port with the high bit of the ROM and the layouts without ROM.
const SECOND_PORT: u16 = 0x1FFD;
/// Values of the second port for all layouts without ROM, and the banks that
/// the CPU sees then.
const RAM_LAYOUTS: [(u8, [u8; 4]); 4] = [
    (0x01, [0, 1, 2, 3]),
    (0x03, [4, 5, 6, 7]),
    (0x05, [4, 5, 6, 3]),
    (0x07, [4, 7, 6, 3]),
];

/// Build a +3 in which each memory can be recognized.
///
/// # Returns
/// The machine. Byte `0100` of each bank is its number, and that of each ROM
/// its number with `E0`.
fn build_machine() -> Machine {
    let mut roms = vec![0; 0x10000];
    for number in 0..4 {
        roms[number * 0x4000 + 0x0100] = 0xE0 + number as u8;
    }
    let mut machine = SPECTRUM_PLUS3.build_machine(roms).unwrap();
    for number in 0..8 {
        change_bank(&mut machine, number, 0x0100, &[number]);
    }
    machine
}

/// Change a bank, whether the CPU sees it or not.
///
/// # Arguments
/// * `machine` - The machine.
/// * `number` - Number of the bank.
/// * `offset` - Place of the first byte.
/// * `bytes` - The bytes.
fn change_bank(machine: &mut Machine, number: u8, offset: usize, bytes: &[u8]) {
    let map = machine.get_memory_map();
    let bank = map.find_memory(&number.to_string()).unwrap();
    for (offset, byte) in (offset..).zip(bytes) {
        machine.change_memory(bank, offset, *byte);
    }
}

/// List the marks of what the CPU sees in the four windows.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// The marks, from the lowest address on.
fn list_marks(machine: &Machine) -> [u8; 4] {
    [0x0100, 0x4100, 0x8100, 0xC100].map(|place| machine.peek_memory(place))
}

/// Verify that both ports together select one of four ROMs.
#[test]
fn verify_roms() {
    let mut machine = build_machine();
    assert_eq!(list_marks(&machine), [0xE0, 5, 2, 0]);
    for (first, second, rom) in
        [(0x13, 0x00, 1), (0x03, 0x04, 2), (0x13, 0x04, 3)]
    {
        machine.write_port(FIRST_PORT, first);
        // The bits for the motor and the printer mean nothing here.
        machine.write_port(SECOND_PORT, second | 0x18);
        assert_eq!(list_marks(&machine), [0xE0 + rom, 5, 2, 3]);
    }
}

/// Verify that a program can read and write all banks in each layout without
/// ROM.
#[test]
fn verify_ram_layouts() {
    for (value, banks) in RAM_LAYOUTS {
        let mut machine = build_machine();
        let program = [
            0x01, 0xFD, 0x1F, // LD BC,1FFD
            0x3E, value, // LD A,value
            0xED, 0x79, // OUT (C),A
            0x21, 0x00, 0x01, // LD HL,0100
            0x11, 0x00, 0x40, // LD DE,4000
            // next:
            0x7E, // LD A,(HL)
            0xC6, 0x10, // ADD A,10
            0x77, // LD (HL),A
            0x19, // ADD HL,DE
            0x30, 0xF9, // JR NC,next
            0x18, 0xFE, // JR to itself
        ];
        // The bank below the program changes: it is 2 or 6.
        for bank in [2, 6] {
            change_bank(&mut machine, bank, 0, &program);
        }
        machine.cpu.registers.pc = 0x8000;
        machine.run_cycles(1000);
        assert_eq!(machine.cpu.registers.pc, 0x8014);
        assert_eq!(list_marks(&machine), banks.map(|bank| bank + 0x10));
        let map = machine.get_memory_map();
        for number in 0..8 {
            let bank = map.find_memory(&number.to_string()).unwrap();
            let is_visible = banks.contains(&number);
            let expected = number + if is_visible { 0x10 } else { 0 };
            assert_eq!(map.get_bytes(bank)[0x0100], expected, "{value:02X}");
        }
        // Back to the ROM and the usual banks.
        machine.write_port(SECOND_PORT, 0x00);
        assert_eq!(list_marks(&machine)[0], 0xE0);
    }
}

/// Verify that the picture does not depend on what the CPU sees.
#[test]
fn verify_screens() {
    for (value, _) in RAM_LAYOUTS {
        let mut machine = build_machine();
        change_bank(&mut machine, 5, 0x1800, &[1 << 3]);
        change_bank(&mut machine, 7, 0x1800, &[2 << 3]);
        machine.write_port(SECOND_PORT, value);
        for (value, color) in [(0x00, 1), (0x08, 2)] {
            machine.write_port(FIRST_PORT, value);
            let picture = machine.draw_picture().unwrap();
            assert_eq!(picture.pixels[24 * picture.width + 32], color);
        }
    }
}

/// Verify that the lock holds both ports until a reset.
#[test]
fn verify_lock() {
    let mut machine = build_machine();
    machine.write_port(SECOND_PORT, 0x04);
    machine.write_port(FIRST_PORT, 0x31);
    machine.write_port(SECOND_PORT, 0x01);
    machine.write_port(FIRST_PORT, 0x00);
    assert_eq!(list_marks(&machine), [0xE3, 5, 2, 1]);
    machine.reset();
    assert_eq!(list_marks(&machine), [0xE0, 5, 2, 0]);
    machine.write_port(SECOND_PORT, 0x01);
    assert_eq!(list_marks(&machine), [0, 1, 2, 3]);
}

/// Verify the addresses of the debugger: a bank can be at more places than on
/// the 128.
#[test]
fn verify_debugger() {
    let names = ["plus3-0.rom", "plus3-1.rom", "plus3-2.rom", "plus3-3.rom"];
    let paths = names.map(get_rom_path);
    let mut options = vec!["--rom"];
    options.extend(paths.iter().map(String::as_str));
    let (lines, output) = run_commands_with(
        env!("CARGO_BIN_EXE_spectrum_plus3"),
        &options,
        "plus3_debugger.png",
        "break 4:0123\nbreak 1:4123\nbreak 0:4123\nbreak rom2:0100\n\
         break 3@0123\ndisassemble rom3:0556 1\nset paging.ram_only 4\n\
         break",
    );
    assert!(lines.join("\n").contains("Drive M: available"), "{output}");
    for expected in [
        "breakpoint at 4:0123",
        "breakpoint at 1:4123",
        "breakpoint at rom2:0100",
        "rom3:0556  14           INC D",
        "0 is never at 4123",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}
