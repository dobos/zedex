//! Runs the models with banks with their original ROMs, and a 128 without.

use std::fs;
use std::process::Command;

use zemu::debug::{Debugger, Tool};
use zemu::device::keyboard::Key;
use zemu::machine::Machine;
use zemu::target::platform::spectrum::model::Model;
use zemu::target::platform::spectrum::model::spectrum_plus3::SPECTRUM_PLUS3;
use zemu::target::platform::spectrum::model::spectrum128::{
    SPECTRUM_128, SPECTRUM_PLUS2,
};
use zemu::target::platform::spectrum::rom::basic48::basic::BasicTool;

use crate::target::platform::spectrum::{
    get_path, get_rom_path, read_png, read_rom, read_text,
};

/// Each model with the path of its program and the names of its ROM files.
const MODELS: [(Model, &str, &[&str]); 3] = [
    (
        SPECTRUM_128,
        env!("CARGO_BIN_EXE_spectrum128"),
        &["128-0.rom", "128-1.rom"],
    ),
    (
        SPECTRUM_PLUS2,
        env!("CARGO_BIN_EXE_spectrum_plus2"),
        &["plus2-0.rom", "plus2-1.rom"],
    ),
    (
        SPECTRUM_PLUS3,
        env!("CARGO_BIN_EXE_spectrum_plus3"),
        &["plus3-0.rom", "plus3-1.rom", "plus3-2.rom", "plus3-3.rom"],
    ),
];
/// T-states after which the menu waits for a key.
const BOOT_TIME: u64 = 8_000_000;
/// The port that selects ROM, bank and screen.
const PAGING_PORT: u16 = 0x7FFD;
/// What is in the menus of all models.
const MENU: [&str; 4] = ["Loader", " BASIC", "Calculator", "48 BASIC"];

/// Build a machine and boot it.
///
/// # Arguments
/// * `model` - The model.
/// * `names` - Names of its ROM files.
///
/// # Returns
/// The machine with the menu on the screen.
fn start_machine(model: &Model, names: &[&str]) -> Machine {
    let roms = names.iter();
    let roms = roms.map(|name| fs::read(get_rom_path(name)).expect("ROM"));
    let roms: Vec<_> = roms.collect();
    let mut machine = model.build_machine(roms.concat()).unwrap();
    machine.run_cycles(BOOT_TIME);
    machine
}

/// Build a 128 with an empty ROM that runs a program.
///
/// # Arguments
/// * `program` - The program. It is copied to `8000`, which is in bank 2.
///
/// # Returns
/// The machine at the start of the program.
fn build_machine(program: &[u8]) -> Machine {
    let mut machine = SPECTRUM_128.build_machine(vec![0; 0x8000]).unwrap();
    for (address, byte) in (0x8000..).zip(program) {
        assert!(machine.poke_memory(address, *byte));
    }
    machine.cpu.registers.pc = 0x8000;
    machine
}

/// Get the bytes of a memory, whether the CPU sees it or not.
///
/// # Arguments
/// * `machine` - The machine.
/// * `name` - Name of the memory.
///
/// # Returns
/// Its bytes.
fn get_memory<'a>(machine: &'a Machine, name: &str) -> &'a [u8] {
    let map = machine.get_memory_map();
    map.get_bytes(map.find_memory(name).expect("memory"))
}

/// Verify that all models show their menu, and 48 BASIC when it is chosen.
#[test]
fn verify_menus() {
    let font = read_rom();
    for (model, _, names) in MODELS {
        let mut machine = start_machine(&model, names);
        let text = read_text(&machine.get_frame().unwrap(), &font).join("\n");
        for line in MENU {
            assert!(text.contains(line), "{}: {text}", model.title);
        }

        // The menu needs 48 BASIC, the fourth line: three times down.
        let mut press = |keys: &[Key]| {
            for is_pressed in [true, false] {
                for key in keys {
                    if is_pressed {
                        machine.press_key(*key);
                    } else {
                        machine.release_key(*key);
                    }
                }
                machine.run_cycles(700_000);
            }
        };
        for _ in 0..3 {
            press(&[Key::Shift, Key::Character('6')]);
        }
        press(&[Key::Enter]);
        machine.run_cycles(BOOT_TIME);
        let lines = read_text(&machine.get_frame().unwrap(), &font);
        assert!(lines[23].starts_with("(c) 1982"), "{lines:?}");
        assert_eq!(machine.peek_memory(0), 0xF3);
        let name = format!("rom{}", names.len() - 1);
        let rom = get_memory(&machine, &name);
        assert_eq!(machine.copy_memory(0, 0x4000), rom);
    }
}

/// Verify that a program can fill and read all 8 banks.
#[test]
fn verify_banks() {
    let program = [
        0x01, 0xFD, 0x7F, // LD BC,7FFD
        0xAF, // XOR A
        // write:
        0xED, 0x79, // OUT (C),A
        0xF6, 0xA0, // OR A0
        0x32, 0x23, 0xC1, // LD (C123),A
        0xE6, 0x0F, // AND 0F
        0x3C, // INC A
        0xFE, 0x08, // CP 8
        0x20, 0xF2, // JR NZ,write
        0x21, 0x00, 0x90, // LD HL,9000
        0xAF, // XOR A
        // read:
        0xED, 0x79, // OUT (C),A
        0x57, // LD D,A
        0x3A, 0x23, 0xC1, // LD A,(C123)
        0x77, // LD (HL),A
        0x23, // INC HL
        0x7A, // LD A,D
        0x3C, // INC A
        0xFE, 0x08, // CP 8
        0x20, 0xF2, // JR NZ,read
        0x18, 0xFE, // JR to itself
    ];
    let mut machine = build_machine(&program);
    machine.run_cycles(3000);
    let expected = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7];
    assert_eq!(machine.copy_memory(0x9000, 8), expected);
    for (number, value) in expected.into_iter().enumerate() {
        let bank = get_memory(&machine, &number.to_string());
        assert_eq!(bank[0x0123], value);
    }
    // Banks 5 and 2 have a second address, where they are always visible.
    assert_eq!(machine.peek_memory(0x4123), 0xA5);
    assert_eq!(machine.peek_memory(0x8123), 0xA2);
}

/// Verify that a locked port only opens again with a reset.
#[test]
fn verify_lock() {
    let mut machine = build_machine(&[]);
    machine.write_port(PAGING_PORT, 0x01);
    machine.poke_memory(0xC000, 1);
    machine.write_port(PAGING_PORT, 0x30);
    machine.write_port(PAGING_PORT, 0x01);
    assert_eq!(machine.peek_memory(0xC000), 0, "still bank 0");
    machine.reset();
    machine.write_port(PAGING_PORT, 0x01);
    assert_eq!(machine.peek_memory(0xC000), 1, "RAM survives the reset");
}

/// Verify that the ULA shows bank 5 or bank 7, wherever the CPU sees them.
#[test]
fn verify_second_screen() {
    let mut machine = build_machine(&[]);
    machine.poke_memory(0x5800, 1 << 3);
    machine.write_port(PAGING_PORT, 0x07);
    machine.poke_memory(0xD800, 2 << 3);
    for (value, color) in [(0x07, 1), (0x0F, 2), (0x08, 2), (0x00, 1)] {
        machine.write_port(PAGING_PORT, value);
        let picture = machine.draw_picture().unwrap();
        let first = 24 * picture.width + 32;
        assert_eq!(picture.pixels[first], color, "{value:02X}");
    }
}

/// Verify that `basic` says what to do while the menu is visible.
#[test]
fn verify_basic_in_menu() {
    let (model, _, names) = &MODELS[0];
    let mut debugger = Debugger::new(start_machine(model, names));
    let mut basic = BasicTool::new(model.frame_length);
    let result = basic.run(&mut debugger, &["CLS"], &mut || false);
    let error = result.unwrap_err().to_string();
    assert!(error.contains("48 BASIC, which is in the menu"), "{error}");
}

/// Verify `--rom` with a file for each ROM, one for all, and only one.
#[test]
fn verify_rom_option() {
    let font = read_rom();
    for (model, program, names) in MODELS {
        let paths: Vec<_> =
            names.iter().map(|name| get_rom_path(name)).collect();
        let whole = get_path(&format!("{} whole.rom", model.program));
        let picture = get_path(&format!("{} menu.png", model.program));
        let bytes = paths.iter().map(|path| fs::read(path).unwrap());
        fs::write(&whole, bytes.collect::<Vec<_>>().concat()).unwrap();
        let run = |files: &[&str]| {
            let mut command = Command::new(program);
            command.arg("--rom").args(files);
            command.args(["--cycles", "8000000", "--screenshot"]);
            command.arg(&picture).output().unwrap()
        };
        let whole = whole.display().to_string();
        let all_paths = paths.iter().map(String::as_str).collect();
        for files in [all_paths, vec![whole.as_str()]] {
            assert!(run(&files).status.success());
            let text = read_text(&read_png(&picture), &font).join("\n");
            assert!(text.contains(MENU[0]), "{text}");
            fs::remove_file(&picture).unwrap();
        }
        let output = run(&[&paths[0]]);
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        let size = names.len() * 0x4000;
        let expected = format!("{size} bytes, but --rom gives 16384");
        assert!(error.contains(&expected), "{error}");
    }
}
