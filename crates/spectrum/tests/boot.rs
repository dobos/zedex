//! Boots the original 48K ROM and checks the copyright screen.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};

use emulator::video::Frame;
use spectrum::screen::{BORDER_HEIGHT, BORDER_WIDTH, HEIGHT, WIDTH};
use spectrum::spectrum_48k::{build_machine, build_machine_without_ula};
use spectrum::tools::encode_screen_memory;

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
/// * `picture` - Frame of the screen.
/// * `rom` - ROM that contains the font.
///
/// # Returns
/// The 24 text lines. Unknown patterns become `?`, the copyright sign `(c)`.
fn read_text(picture: &Frame, rom: &[u8]) -> Vec<String> {
    let left = (picture.width - WIDTH) / 2;
    let top = (picture.height - HEIGHT) / 2;
    let mut lines = vec![String::new(); HEIGHT / 8];
    for (y, line) in lines.iter_mut().enumerate() {
        for x in 0..WIDTH / 8 {
            // No character of the font uses its top left pixel.
            let corner = (top + y * 8) * picture.width + left + x * 8;
            let paper = picture.pixels[corner];
            let mut pattern = [0; 8];
            for (row, byte) in pattern.iter_mut().enumerate() {
                let start = (top + y * 8 + row) * picture.width + left + x * 8;
                for pixel in &picture.pixels[start..start + 8] {
                    *byte = (*byte << 1) | u8::from(*pixel != paper);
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
/// * `picture` - Frame of the screen.
/// * `rom` - The ROM.
fn check_copyright_screen(picture: &Frame, rom: &[u8]) {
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
fn read_png(path: &Path) -> Frame {
    let file = fs::read(path).expect("screenshot");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().unwrap();
    let mut packed = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut packed).unwrap();
    let palette = reader.info().palette.as_ref().unwrap();
    assert_eq!(palette[21..24], [0xD7, 0xD7, 0xD7], "white in the palette");
    let pixels = packed.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    Frame {
        width: reader.info().width as usize,
        height: reader.info().height as usize,
        pixel_shape: (1, 1),
        palette: palette.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(),
        pixels: pixels.collect(),
    }
}

/// Get the path of a temporary file.
///
/// # Arguments
/// * `name` - Name of the file.
///
/// # Returns
/// The path in the build directory.
fn get_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Read the original ROM.
///
/// # Returns
/// Its contents.
fn read_rom() -> Vec<u8> {
    fs::read(ROM_FILE).expect("ROM; see third_party/README.md")
}

/// Run the driver and check the screenshot it writes.
///
/// # Arguments
/// * `name` - Name of the screenshot file.
/// * `options` - Options in addition to the ROM and the file.
/// * `size` - Expected width and height.
fn check_driver(name: &str, options: &[&str], size: (usize, usize)) {
    let path = get_path(name);
    let status = Command::new(env!("CARGO_BIN_EXE_spectrum48"))
        .args(["--rom", ROM_FILE, "--screenshot"])
        .arg(&path)
        .args(options)
        .status()
        .expect("driver");
    assert!(status.success());
    let picture = read_png(&path);
    assert_eq!((picture.width, picture.height), size);
    check_copyright_screen(&picture, &read_rom());
}

/// Run debugger commands after the ROM has booted.
///
/// # Arguments
/// * `name` - Name of the screenshot file to write at the end.
/// * `commands` - Commands, one per line.
///
/// # Returns
/// The text on the screen and the output of the debugger.
fn run_commands(name: &str, commands: &str) -> (Vec<String>, String) {
    let path = get_path(name);
    let mut child = Command::new(env!("CARGO_BIN_EXE_spectrum48"))
        .args(["--rom", ROM_FILE, "--debug", "console"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("driver");
    let path_name = path.display();
    let script =
        format!("cycles #10500000\n{commands}\nscreenshot {path_name}\n");
    let mut input = child.stdin.take().unwrap();
    input.write_all(script.as_bytes()).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    (read_text(&read_png(&path), &read_rom()), output)
}

/// Verify that the ROM boots, enables interrupts and counts frames.
#[test]
fn verify_boot_with_ula() {
    let rom = read_rom();
    let mut machine = build_machine(rom.clone()).unwrap();
    machine.run_cycles(10_500_000);
    let frame = machine.get_frame().unwrap();
    check_copyright_screen(&frame, &rom);
    assert!(
        frame.pixels[..BORDER_HEIGHT * frame.width + BORDER_WIDTH]
            .iter()
            .all(|pixel| *pixel == WHITE)
    );
    let count = machine.peek_memory(0x5C78);
    machine.run_cycles(50 * 69_888);
    assert_eq!(machine.peek_memory(0x5C78), count.wrapping_add(50));
}

/// Verify that the ROM boots when only ROM and RAM are plugged in.
#[test]
fn verify_boot_without_ula() {
    let rom = read_rom();
    let mut machine = build_machine_without_ula(rom.clone()).unwrap();
    machine.run_cycles(10_500_000);
    assert!(machine.get_frame().is_none());
    let path = get_path("memory.png");
    let picture = encode_screen_memory(&machine, 0x4000).unwrap();
    fs::write(&path, picture).unwrap();
    check_copyright_screen(&read_png(&path), &rom);
    assert!(encode_screen_memory(&machine, 0xF000).is_err());
}

/// Verify the driver with a run limited by T-states.
#[test]
fn verify_driver_with_cycles() {
    check_driver("cycles.png", &["--cycles", "10500000"], (320, 240));
}

/// Verify the driver with a run limited by real time and without ULA.
#[test]
fn verify_driver_with_seconds() {
    let options = ["--seconds", "3", "--ula", "off"];
    check_driver("seconds.png", &options, (256, 192));
}

/// Verify that the ROM executes a BASIC line that was typed.
#[test]
fn verify_typed_program() {
    // The ROM turns B into BORDER and P into PRINT.
    let (lines, output) =
        run_commands("typed.png", "type b2:p7*6\npress enter\ndevices");
    assert_eq!(lines[0].trim_end(), "42");
    assert_eq!(lines[23].trim_end(), "0 OK, 0:2");
    assert!(output.contains("register ula.border: 2\n"));
    assert_eq!(read_png(&get_path("typed.png")).pixels[0], 2);
}

/// Verify every character that has a key, and repeated characters.
#[test]
fn verify_all_characters() {
    let text = "abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ  \
                0011223344 56789 !@#$%&'()_<>;-+=:?/*,.";
    let commands = format!("type p\"{text}\"\npress enter");
    let (lines, _) = run_commands("characters.png", &commands);
    let shown = lines[..5].concat();
    assert_eq!(shown.trim_end(), text);
}

/// Verify symbols of the extended mode and Enter within a text.
#[test]
fn verify_escapes() {
    let commands = "type p\"[]{}~|\\\\\u{a9}\"\\np1\\n\ntype a\\b";
    let (lines, output) = run_commands("escapes.png", commands);
    assert_eq!(lines[0].trim_end(), "[]{}~|\\(c)");
    assert_eq!(lines[1].trim_end(), "1");
    assert!(output.contains("! write \\\\ for a backslash\n"));
}

/// Verify that every keyword is entered as itself.
#[test]
fn verify_keywords() {
    // The ROM rejects these lines, so they stay in the editor.
    let commands = "NEW: BORDER: CONTINUE: DIM: FOR: GO TO: GO SUB: \
         INPUT: LOAD: LIST: LET: PAUSE: NEXT: POKE: PRINT: PLOT: RUN: SAVE: \
         RANDOMIZE: IF: CLS: DRAW: CLEAR: RETURN: COPY";
    let others = "PRINT STOP STEP >= TO THEN: PRINT AT <= NOT OR <> AND \
         READ BIN LPRINT DATA TAN SGN ABS SQR CODE VAL LEN USR PI INKEY$ \
         PEEK TAB SIN INT RESTORE RND CHR$ LLIST COS EXP STR$ LN BRIGHT \
         PAPER ATN CIRCLE IN VAL$ SCREEN$ ATTR INVERSE OVER OUT ASN VERIFY \
         MERGE FLASH ACS INK BEEP FORMAT DEF FN FN LINE OPEN # CLOSE # MOVE \
         ERASE POINT CAT: REM Quite PRINT";
    for (name, line) in [("commands.png", commands), ("others.png", others)] {
        let (lines, output) = run_commands(name, &format!("basic {line}"));
        assert!(output.contains("! syntax error"), "{output}");
        let shown = lines[2..].concat().replace([' ', '?'], "");
        // The last character is the cursor.
        let expected = line.replace(' ', "") + "L";
        assert!(shown.ends_with(&expected), "{shown}");
    }
}

/// Verify a program, correction of an error, and input.
#[test]
fn verify_basic_program() {
    let (lines, output) = run_commands(
        "program.png",
        "press shift 2\nbasic 10 FOR n=1 TO 3: PRINT n;\" TO  \";: NEXT n\n\
         basic 20 PRIN\nbasic 20 INPUT a$: PRINT a$: IF a$=\"Ab\" THEN STOP\n\
         basic RUN\nbasic Ab\nbasic print 1\nbasic LET a=LET",
    );
    assert_eq!(lines[0].trim_end(), "1 TO  2 TO  3 TO  Ab");
    let message = "! the ROM expects a command here; not entered: ";
    assert!(output.contains(&format!("{message}PRIN\n")));
    assert!(output.contains(&format!("{message}print 1\n")));
    assert!(output.contains("no command here; not entered: LET\n"));
}

/// Verify that a running program and another ROM are reported.
#[test]
fn verify_basic_errors() {
    let (_, output) = run_commands(
        "errors.png",
        "basic 10 GOTO 10\nbasic RUN\nbasic RUN\npoke 15DE 0\nbasic RUN",
    );
    assert!(output.contains("entered, the program is still running\n"));
    assert!(output.contains("! the ROM does not wait for input\n"));
    assert!(output.contains("! basic needs the original 48K ROM"));
}

/// Verify Backspace, a held key at a breakpoint, and unknown keys.
#[test]
fn verify_single_keys() {
    let (lines, output) = run_commands(
        "keys.png",
        "type p12\npress backspace\npress enter\ntype a\u{e4}\npress foo\n\
         break 028E\npress a\ndelete all\ndisassemble 0\nrelease",
    );
    assert_eq!(lines[0].trim_end(), "1");
    assert!(output.contains("! this machine has no key for \u{e4}\n"));
    assert!(output.contains("! there is no key foo\n"));
    assert!(output.contains("keys may still be pressed"));
    assert!(output.contains("all keys released\n"));
}
