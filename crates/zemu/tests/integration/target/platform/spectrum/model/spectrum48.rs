//! Boots the original 48K ROM with 16K and 48K of RAM.

use std::fs;

use zemu::machine::Machine;
use zemu::target::platform::spectrum::model::Model;
use zemu::target::platform::spectrum::model::spectrum48::{
    SPECTRUM_16, SPECTRUM_48,
};
use zemu::target::platform::spectrum::screen::{BORDER_HEIGHT, BORDER_WIDTH};
use zemu::target::platform::spectrum::screenshot::encode_screen_memory;

use crate::target::platform::spectrum::{
    check_copyright_screen, check_driver, get_path, read_png, read_rom,
    run_commands_on,
};

/// Each model with the path of its program and the last address of its RAM.
const MODELS: [(Model, &str, u16); 2] = [
    (SPECTRUM_16, env!("CARGO_BIN_EXE_spectrum16"), 0x7FFF),
    (SPECTRUM_48, env!("CARGO_BIN_EXE_spectrum48"), 0xFFFF),
];
/// T-states after which the ROM has booted.
const BOOT_TIME: u64 = 10_500_000;
/// System variable with the last address of the memory.
const P_RAMT: u16 = 0x5CB4;
/// System variable that counts the frames.
const FRAMES: u16 = 0x5C78;
/// White, the colour of the empty screen.
const WHITE: u8 = 7;

/// Check that the ROM has found all of the RAM, and that no more is there.
///
/// # Arguments
/// * `machine` - The machine after the ROM has booted.
/// * `last` - Last address of the RAM.
fn check_memory(machine: &mut Machine, last: u16) {
    assert_eq!(machine.get_line_end(), 13);
    assert_eq!(machine.copy_memory(P_RAMT, 2), last.to_le_bytes());
    assert!(!machine.is_writable(0x3FFF));
    for address in [0x4000, 0x7FFF, 0x8000, 0xFFFF] {
        let is_ram = address <= last;
        assert_eq!(machine.is_writable(address), is_ram);
        assert_eq!(machine.poke_memory(address, 1), is_ram);
        let value = if is_ram { 1 } else { 0xFF };
        assert_eq!(machine.peek_memory(address), value);
    }
}

/// Verify that the ROM boots, enables interrupts and counts frames.
#[test]
fn verify_boot_with_ula() {
    let rom = read_rom();
    for (model, _, last) in MODELS {
        let mut machine = model.build_machine(rom.clone()).unwrap();
        machine.run_cycles(BOOT_TIME);
        let frame = machine.get_frame().unwrap();
        check_copyright_screen(&frame, &rom);
        assert!(
            frame.pixels[..BORDER_HEIGHT * frame.width + BORDER_WIDTH]
                .iter()
                .all(|pixel| *pixel == WHITE)
        );
        let count = machine.peek_memory(FRAMES);
        machine.run_cycles(50 * 69_888);
        assert_eq!(machine.peek_memory(FRAMES), count.wrapping_add(50));
        check_memory(&mut machine, last);
    }
}

/// Verify that the ROM boots when only ROM and RAM are plugged in.
#[test]
fn verify_boot_without_ula() {
    let rom = read_rom();
    let path = get_path("memory.png");
    for (model, _, last) in MODELS {
        let mut machine = model.build_machine_without_ula(rom.clone()).unwrap();
        machine.run_cycles(BOOT_TIME);
        assert!(machine.get_frame().is_none());
        let picture = encode_screen_memory(&machine, 0x4000).unwrap();
        fs::write(&path, picture).unwrap();
        check_copyright_screen(&read_png(&path), &rom);
        assert!(encode_screen_memory(&machine, 0xF000).is_err());
        check_memory(&mut machine, last);
    }
}

/// Verify that each program emulates its model, and BASIC on it.
#[test]
fn verify_memory_in_basic() {
    for (_, program, last) in MODELS {
        let commands = "basic PRINT PEEK 23732+256*PEEK 23733";
        let (lines, _) = run_commands_on(program, "basic.png", commands);
        assert_eq!(lines[0].trim_end(), last.to_string());
    }
}

/// Verify the drivers with a run limited by T-states.
#[test]
fn verify_driver_with_cycles() {
    for (_, program, _) in MODELS {
        let options = ["--cycles", "10500000"];
        check_driver(program, "cycles.png", &options, (320, 240));
    }
}

/// Verify the driver without a limit.
#[test]
fn verify_driver_without_limit() {
    for (_, program, _) in MODELS {
        check_driver(program, "unlimited.png", &[], (320, 240));
    }
}

/// Verify the driver with a run limited by real time and without ULA.
#[test]
fn verify_driver_with_seconds() {
    let options = ["--seconds", "3", "--ula", "off"];
    let (_, program, _) = MODELS[1];
    check_driver(program, "seconds.png", &options, (256, 192));
}
