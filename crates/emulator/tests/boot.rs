//! Boots the original 48K ROM and checks the copyright screen.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use emulator::devices::MemoryBlock;
use emulator::machine::Machine;
use emulator::spectrum::screen::{
    DISPLAY_ADDRESS, DISPLAY_SIZE, HEIGHT, Picture, WIDTH,
};

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Address of the font for characters 32 to 127 in the ROM.
const FONT: usize = 0x3D00;
/// White, the colour of the empty screen.
const WHITE: u8 = 7;

/// Read the text on the screen by comparing it with the ROM font.
///
/// # Arguments
/// * `picture` - Picture of the screen.
/// * `rom` - ROM that contains the font.
///
/// # Returns
/// The 24 text lines. Unknown patterns become `?`, the copyright sign `(c)`.
fn read_text(picture: &Picture, rom: &[u8]) -> Vec<String> {
    let mut lines = vec![String::new(); HEIGHT / 8];
    for (y, line) in lines.iter_mut().enumerate() {
        for x in 0..WIDTH / 8 {
            let mut pattern = [0; 8];
            for (row, byte) in pattern.iter_mut().enumerate() {
                let start = (y * 8 + row) * WIDTH + x * 8;
                for pixel in &picture.pixels[start..start + 8] {
                    *byte = (*byte << 1) | u8::from(*pixel != WHITE);
                }
            }
            let code = rom[FONT..].chunks(8).position(|font| font == pattern);
            match code {
                Some(95) => line.push_str("(c)"),
                Some(code) => line.push(char::from(code as u8 + 32)),
                None => line.push('?'),
            }
        }
    }
    lines
}

/// Check that a picture shows only the copyright message.
///
/// # Arguments
/// * `picture` - Picture of the screen.
/// * `rom` - The ROM.
fn check_copyright_screen(picture: &Picture, rom: &[u8]) {
    let lines = read_text(picture, rom);
    let (last, others) = lines.split_last().unwrap();
    assert_eq!(last.trim_end(), "(c) 1982 Sinclair Research Ltd");
    assert!(others.iter().all(|line| line.trim().is_empty()));
}

/// Read a PNG file back into a picture.
///
/// # Arguments
/// * `path` - The file.
///
/// # Returns
/// The picture.
fn read_png(path: &Path) -> Picture {
    let file = fs::read(path).expect("screenshot");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().unwrap();
    let mut packed = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut packed).unwrap();
    let palette = reader.info().palette.as_ref().unwrap();
    assert_eq!(palette[21..24], [0xD7, 0xD7, 0xD7], "white in the palette");
    let pixels = packed.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    Picture {
        pixels: pixels.collect(),
    }
}

/// Run the driver and check the screenshot it writes.
///
/// # Arguments
/// * `name` - Name of the screenshot file.
/// * `limit` - Option and value that limit the run.
fn check_driver(name: &str, limit: [&str; 2]) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let status = Command::new(env!("CARGO_BIN_EXE_zxemu"))
        .args(["--rom", ROM_FILE, "--screenshot"])
        .arg(&path)
        .args(limit)
        .status()
        .expect("driver");
    assert!(status.success());
    let rom = fs::read(ROM_FILE).expect("ROM; see third_party/README.md");
    check_copyright_screen(&read_png(&path), &rom);
}

/// Verify that the ROM boots when only ROM and RAM are plugged in.
#[test]
fn verify_copyright_screen() {
    let rom = fs::read(ROM_FILE).expect("ROM; see third_party/README.md");
    let mut machine = Machine::new(3_500_000);
    let block = MemoryBlock::create_rom("rom", 0, rom.clone()).unwrap();
    machine.add_device(block);
    machine.add_device(MemoryBlock::create_ram("ram", 0x4000, 0xC000).unwrap());
    machine.run_cycles(10_500_000);
    let memory = machine.copy_memory(DISPLAY_ADDRESS, DISPLAY_SIZE);
    check_copyright_screen(&Picture::decode(&memory, false), &rom);
}

/// Verify the driver with a run limited by T-states.
#[test]
fn verify_driver_with_cycles() {
    check_driver("cycles.png", ["--cycles", "10500000"]);
}

/// Verify the driver with a run limited by real time.
#[test]
fn verify_driver_with_seconds() {
    check_driver("seconds.png", ["--seconds", "3"]);
}
