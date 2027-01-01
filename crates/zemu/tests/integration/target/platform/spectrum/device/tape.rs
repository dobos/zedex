//! Loads a tape with the original ROM, which has to be in `third_party`.

use std::fs;
use std::path::PathBuf;

use zemu::debug::{Debugger, Goal, StopReason, Tool, hold_keys};
use zemu::device::drive::DriveAction;
use zemu::device::keyboard::Key;
use zemu::host::files::FileAccess;
use zemu::target::platform::spectrum::device::tape::{TapeDrive, TapeTool};
use zemu::target::platform::spectrum::model::spectrum_plus3::SPECTRUM_PLUS3;
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use zemu::target::platform::spectrum::model::spectrum128::{
    SPECTRUM_128, SPECTRUM_PLUS2,
};
use zemu::target::platform::spectrum::rom::basic48::basic::BasicTool;

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Add a block to a tape file.
///
/// # Arguments
/// * `tape` - The file.
/// * `kind` - First byte of the block: 0 for a header, FF for data.
/// * `contents` - The other bytes, without the checksum.
fn add_block(tape: &mut Vec<u8>, kind: u8, contents: &[u8]) {
    tape.extend((contents.len() as u16 + 2).to_le_bytes());
    tape.push(kind);
    tape.extend(contents);
    tape.push(contents.iter().fold(kind, |sum, byte| sum ^ byte));
}

/// Add a header and its data to a tape file.
///
/// # Arguments
/// * `tape` - The file.
/// * `kind` - 0 for a BASIC program, 3 for code.
/// * `parameters` - Start line and length, or address and 8000.
/// * `contents` - The data.
fn add_file(
    tape: &mut Vec<u8>,
    kind: u8,
    parameters: [u16; 2],
    contents: &[u8],
) {
    let mut header = vec![kind];
    header.extend(b"zedex test"); // the ROM expects 10 characters
    header.extend((contents.len() as u16).to_le_bytes());
    header.extend(parameters.map(u16::to_le_bytes).concat());
    add_block(tape, 0, &header);
    add_block(tape, 0xFF, contents);
}

/// Build a tape with a BASIC loader, code, and a block that the code loads.
///
/// # Returns
/// Contents of the file.
fn build_tape() -> Vec<u8> {
    // 10 LOAD "" CODE: RANDOMIZE USR 32768
    let mut line = vec![0xEF, b'"', b'"', 0xAF, b':', 0xF9, 0xC0];
    line.extend(b"32768");
    line.extend([0x0E, 0, 0, 0, 0x80, 0, 0x0D]);
    let mut program = vec![0, 10];
    program.extend((line.len() as u16).to_le_bytes());
    program.extend(line);
    let code = [
        0xDD, 0x21, 0x00, 0x90, // LD IX,9000
        0x11, 0x03, 0x00, // LD DE,3
        0x3E, 0xFF, // LD A,FF
        0x37, // SCF
        0xCD, 0x56, 0x05, // CALL 0556
        0x38, 0xFE, // JR C to itself
        0xC7, // RST 0
    ];
    let mut tape = Vec::new();
    let size = program.len() as u16;
    add_file(&mut tape, 0, [10, size], &program);
    add_file(&mut tape, 3, [0x8000, 0x8000], &code);
    add_block(&mut tape, 0xFF, &[7, 8, 9]);
    tape
}

/// Count the blocks of a tape file.
///
/// # Arguments
/// * `bytes` - Contents of the file.
///
/// # Returns
/// The number of blocks.
fn count_blocks(mut bytes: &[u8]) -> usize {
    let mut count = 0;
    while let [low, high, rest @ ..] = bytes {
        let size = u16::from_le_bytes([*low, *high]);
        bytes = &rest[usize::from(size)..];
        count += 1;
    }
    count
}

/// Build a debugged machine with the original ROM and a tape drive.
///
/// # Returns
/// The debugger and the command `tape`.
fn build_debugger() -> (Debugger, TapeTool) {
    let rom = fs::read(ROM_FILE).expect("ROM");
    let mut machine = SPECTRUM_48.build_machine(rom).unwrap();
    let drive = TapeDrive::connect(&mut machine, &FileAccess::default());
    (Debugger::new(machine), TapeTool::new(drive))
}

/// Get the path of a temporary file.
///
/// # Arguments
/// * `name` - Name of the file.
///
/// # Returns
/// The path in the build directory. The file does not exist any more.
fn get_new_path(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_file(&path);
    path.display().to_string()
}

/// Carry out a tape command that must succeed.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `tool` - The command `tape`.
/// * `text` - What follows its name.
///
/// # Returns
/// The text for the user.
fn run_command(
    debugger: &mut Debugger,
    tool: &mut TapeTool,
    text: &str,
) -> String {
    tool.run(debugger, &[text], &mut || false).unwrap()
}

/// Enter a line of BASIC.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `line` - The line.
fn enter_line(debugger: &mut Debugger, line: &str) {
    let mut basic = BasicTool::new(SPECTRUM_48.frame_length);
    basic.run(debugger, &[line], &mut || false).unwrap();
}

/// Answer the message of the ROM before saving and run on.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// Why the machine stopped.
fn press_enter(debugger: &mut Debugger) -> StopReason {
    hold_keys(debugger, &[Key::Enter], &mut || false)
}

/// Run until the program needs a tape or half an emulated minute has passed.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// Why the machine stopped.
fn run_on(debugger: &mut Debugger) -> StopReason {
    debugger.run(Goal::Cycles(30 * 3_500_000), &mut || false)
}

/// Verify that a tape starts by itself and can load more later.
#[test]
fn verify_tape() {
    let path = get_new_path("test tape.tap");
    fs::write(&path, build_tape()).unwrap();
    let (mut debugger, mut tool) = build_debugger();
    for command in ["run", "play", "record", &path, "eject now"] {
        let result = tool.run(&mut debugger, &[command], &mut || true);
        assert!(result.is_err(), "{command}");
    }

    // Stop in the middle, at the call that loads the last block.
    debugger.add_breakpoint(0x800A);
    let text = run_command(&mut debugger, &mut tool, &format!("run {path}"));
    assert_eq!(text, "", "the debugger lets the machine run on");
    assert_eq!(run_on(&mut debugger), StopReason::Breakpoint);
    assert_eq!(debugger.get_pc(), 0x800A);
    let text = tool.describe_state();
    assert!(text.contains("4 of 5 blocks"), "{text}");
    assert_eq!(debugger.get_machine().peek_memory(0x9000), 0);

    assert_eq!(run_on(&mut debugger), StopReason::Goal);
    assert_eq!(debugger.get_pc(), 0x800D);
    let text = run_command(&mut debugger, &mut tool, "");
    assert!(text.contains("5 of 5 blocks"), "{text}");
    let machine = debugger.get_machine();
    assert_eq!(machine.copy_memory(0x9000, 3), [7, 8, 9]);
}

/// Verify that `tape run` finds the way through the menus of all models.
#[test]
fn verify_tape_with_menu() {
    let path = get_new_path("menu tape.tap");
    fs::write(&path, build_tape()).unwrap();
    for (model, name) in [
        (SPECTRUM_128, "128"),
        (SPECTRUM_PLUS2, "plus2"),
        (SPECTRUM_PLUS3, "plus3"),
    ] {
        let roms = (0..model.rom_count).map(|number| {
            let file = format!("{name}-{number}.rom");
            fs::read(ROM_FILE.replace("48.rom", &file)).expect("ROM")
        });
        let roms: Vec<_> = roms.collect();
        let mut machine = model.build_machine(roms.concat()).unwrap();
        let drive = TapeDrive::connect(&mut machine, &FileAccess::default());
        let mut debugger = Debugger::new(machine);
        let mut tool = TapeTool::new(drive);
        // The second time, the machine is not at its start.
        for _ in 0..2 {
            let command = format!("run {path}");
            run_command(&mut debugger, &mut tool, &command);
            assert_eq!(run_on(&mut debugger), StopReason::Goal);
            assert_eq!(debugger.get_pc(), 0x800D, "{name}");
            let machine = debugger.get_machine();
            assert_eq!(machine.copy_memory(0x9000, 3), [7, 8, 9]);
        }
    }
}

/// Verify that the address of the load routine means nothing in another ROM.
#[test]
fn verify_tape_with_other_rom() {
    let path = get_new_path("other rom.tap");
    fs::write(&path, build_tape()).unwrap();
    let mut rom = vec![0; 0x4000];
    rom[..3].copy_from_slice(&[0xC3, 0x56, 0x05]); // JP 0556
    let code = [
        // 0554:
        0xED, 0x79, // OUT (C),A; goes on at 0556 in ROM 1
        // 0556:
        0x01, 0xFD, 0x7F, // LD BC,7FFD
        0x3E, 0x10, // LD A,10
        0xC3, 0x54, 0x05, // JP 0554
    ];
    rom[0x0554..0x055E].copy_from_slice(&code);
    rom.extend(fs::read(ROM_FILE).expect("ROM"));
    let mut machine = SPECTRUM_128.build_machine(rom).unwrap();
    let drive = TapeDrive::connect(&mut machine, &FileAccess::default());
    let mut debugger = Debugger::new(machine);
    let mut tool = TapeTool::new(drive);
    run_command(&mut debugger, &mut tool, &format!("run {path}"));
    assert_eq!(debugger.get_pc(), 0x0556);
    let machine = debugger.get_machine();
    assert_eq!(machine.peek_memory(0x0556), 0x14, "the code of ROM 1");
    let text = tool.describe_state();
    assert!(text.contains("0 of 5 blocks"), "{text}");
}

/// Verify that names next to a tape are loaded and leave with the tape.
#[test]
fn verify_names() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let get_path = |name: &str| directory.join(name).display().to_string();
    fs::write(get_path("named.tap"), build_tape()).unwrap();
    fs::write(get_path("unnamed.tap"), build_tape()).unwrap();
    let names = "zasm-debug 1\narea 8000 10\nlabel 8000 main\n";
    fs::write(get_path("named.dbg"), names).unwrap();
    let (mut debugger, mut tool) = build_debugger();
    debugger.add_breakpoint(0x800A);
    let mut load = |name: &str, debugger: &mut Debugger| {
        let argument = match name.strip_prefix("--stop ") {
            Some(name) => format!("run --stop  {}", get_path(name)),
            None => format!("run {}", get_path(name)),
        };
        tool.run(debugger, &[&argument], &mut || false).unwrap()
    };

    let text = load("named.tap", &mut debugger);
    assert!(text.starts_with("1 names loaded from "), "{text}");
    assert_eq!(run_on(&mut debugger), StopReason::Breakpoint);
    let place = debugger.symbols.describe_address(debugger.get_pc());
    assert_eq!(place.as_deref(), Some("main+A"));
    let text = load("unnamed.tap", &mut debugger);
    assert_eq!(text, "");
    assert_eq!(debugger.symbols.describe_address(0x800A), None);

    // Stop at the first instruction, without a breakpoint that stays.
    let text = load("--stop named.tap", &mut debugger);
    assert!(text.contains("stopped at 8000 main\n"), "{text}");
    assert_eq!(debugger.get_breakpoints().len(), 1);
    debugger.add_breakpoint(0x8000);
    let text = load("--stop named.tap", &mut debugger);
    assert!(text.contains("breakpoint reached at 8000 main"), "{text}");
    assert_eq!(debugger.get_breakpoints().len(), 2);
    debugger.remove_breakpoint(0x8000);

    // A program without its names is still loaded.
    fs::write(get_path("named.dbg"), "damaged").unwrap();
    let text = load("named.tap", &mut debugger);
    assert!(text.starts_with("no names loaded: "), "{text}");
    assert_eq!(run_on(&mut debugger), StopReason::Breakpoint);

    // Without names, there is no place to stop, and the machine stays as it is.
    let argument = format!("run --stop {}", get_path("unnamed.tap"));
    let pc = debugger.get_pc();
    for argument in [argument.as_str(), "run --stop"] {
        let result = tool.run(&mut debugger, &[argument], &mut || false);
        assert!(result.is_err(), "{argument}");
    }
    assert_eq!(debugger.get_pc(), pc);
}

/// Verify that a program on two tapes asks for the second one.
#[test]
fn verify_two_tapes() {
    let whole = build_tape();
    // The last block has two bytes of length, 3 of data and 2 others.
    let (first, second) = whole.split_at(whole.len() - 7);
    let paths = [get_new_path("side 1.tap"), get_new_path("side 2.tap")];
    fs::write(&paths[0], first).unwrap();
    fs::write(&paths[1], second).unwrap();
    let (mut debugger, mut tool) = build_debugger();
    enter_line(&mut debugger, "LOAD \"\"");
    let request = debugger.take_new_request().unwrap();
    assert_eq!(request.action, DriveAction::Load);
    assert_eq!(request.reason, "no tape is inserted");
    assert_eq!(request.description, "Program, with any name");
    assert_eq!(
        tool.suggest_command(&request).unwrap().build_line(),
        "tape play "
    );
    assert!(debugger.take_new_request().is_none());
    // Nothing else is entered while the machine stands still.
    let clock = debugger.get_machine().get_clock();
    let mut basic = BasicTool::new(SPECTRUM_48.frame_length);
    let result = basic.run(&mut debugger, &["CLS"], &mut || false);
    assert!(result.is_err());
    assert_eq!(debugger.get_machine().get_clock(), clock);

    let play = |path| format!("play {path}");
    let text = run_command(&mut debugger, &mut tool, &play(&paths[0]));
    assert!(text.ends_with("; enter run to go on\n"), "{text}");
    assert_eq!(run_on(&mut debugger), StopReason::Request);
    let request = debugger.take_new_request().unwrap();
    assert!(request.reason.ends_with("side 1.tap is at its end"));
    let expected = "a block of kind FF, 3 bytes (decimal) to 9000";
    assert_eq!(request.description, expected);
    run_command(&mut debugger, &mut tool, &play(&paths[1]));
    // A single step loads the block, too.
    debugger.run(Goal::Steps(1), &mut || false);
    let machine = debugger.get_machine();
    assert_eq!(machine.copy_memory(0x9000, 3), [7, 8, 9]);
}

/// Verify that the file with the name that the program wants is suggested.
#[test]
fn verify_wanted_file() {
    let path = get_new_path("zedex test.tap");
    fs::write(&path, build_tape()).unwrap();
    let (mut debugger, mut tool) = build_debugger();
    // The drive looks in the directory of the last file.
    run_command(&mut debugger, &mut tool, &format!("play {path}"));
    run_command(&mut debugger, &mut tool, "eject");
    enter_line(&mut debugger, "LOAD \"zedex test\"CODE");
    let request = debugger.take_new_request().unwrap();
    assert_eq!(request.description, "Bytes: zedex test");
    let command = tool.suggest_command(&request).unwrap().build_line();
    assert_eq!(command, format!("tape play {path}"));

    // Without a tape the ROM listens for a signal that never comes.
    assert_eq!(run_on(&mut debugger), StopReason::Goal);
    assert!((0x0556..0x0605).contains(&debugger.get_pc()));
}

/// Verify saving a program and loading it after a reset.
#[test]
fn verify_saving() {
    let path = get_new_path("save1.tap");
    let other_path = get_new_path("save1-2.tap");
    let (mut debugger, mut tool) = build_debugger();
    enter_line(&mut debugger, "10 PRINT 42");
    enter_line(&mut debugger, "SAVE \"save1\"");
    assert_eq!(press_enter(&mut debugger), StopReason::Request);
    let request = debugger.take_new_request().unwrap();
    assert_eq!(request.action, DriveAction::Save);
    let expected = "Program: save1, 14 bytes (decimal)";
    assert_eq!(request.description, expected);
    let command = tool.suggest_command(&request).unwrap().build_line();
    assert_eq!(command, "tape record save1.tap");

    // A file that cannot be written leaves the program waiting.
    run_command(&mut debugger, &mut tool, "record /missing/save1.tap");
    assert_eq!(run_on(&mut debugger), StopReason::Request);
    let request = debugger.take_new_request().unwrap();
    assert!(request.reason.contains("/missing/"), "{}", request.reason);
    let text = run_command(&mut debugger, &mut tool, "");
    assert!(text.contains("recording the next file"), "{text}");

    run_command(&mut debugger, &mut tool, &format!("record {path}"));
    assert_eq!(run_on(&mut debugger), StopReason::Goal);
    let saved = fs::read(&path).unwrap();
    assert_eq!(count_blocks(&saved), 2);

    // The next file needs a new name, because this one exists.
    enter_line(&mut debugger, "SAVE \"save1\"");
    assert_eq!(press_enter(&mut debugger), StopReason::Request);
    let request = debugger.take_new_request().unwrap();
    let command = tool.suggest_command(&request).unwrap().build_line();
    assert_eq!(command, format!("tape record {other_path}"));

    // LIST and PRINT would look alike, so compare the program in memory.
    let old_program = debugger.get_machine().copy_memory(0x5CCB, 14);
    let text = run_command(&mut debugger, &mut tool, &format!("play {path}"));
    assert!(text.contains(": 2 blocks"), "{text}");
    debugger.reset();
    debugger.run(Goal::Cycles(10_000_000), &mut || false);
    assert_ne!(debugger.get_machine().copy_memory(0x5CCB, 14), old_program);
    enter_line(&mut debugger, "LOAD \"save1\"");
    let new_program = debugger.get_machine().copy_memory(0x5CCB, 14);
    assert_eq!(new_program, old_program);
}

/// Verify the options of `tape record`.
#[test]
fn verify_record_options() {
    let path = get_new_path("options.tap");
    let (mut debugger, mut tool) = build_debugger();
    let mut save = |options: &str, count: usize| {
        let command = format!("rec {options} {path}");
        run_command(&mut debugger, &mut tool, &command);
        for _ in 0..count {
            enter_line(&mut debugger, "SAVE \"a\"CODE 0,5");
            assert_eq!(press_enter(&mut debugger), StopReason::Goal);
            run_on(&mut debugger);
        }
        count_blocks(&fs::read(&path).unwrap())
    };
    assert_eq!(save("", 1), 2);
    assert_eq!(save("--append", 1), 4);
    assert_eq!(save("--all --append", 2), 8);
    assert_eq!(save("--replace", 1), 2);
    for command in [
        format!("record {path}"),
        format!("record --append --replace {path}"),
        format!("record --other {path}"),
    ] {
        let result = tool.run(&mut debugger, &[&command], &mut || false);
        assert!(result.is_err(), "{command}");
    }
}

/// Verify that saving ends as in the ROM.
#[test]
fn verify_registers_after_saving() {
    let path = get_new_path("registers.tap");
    let (mut debugger, mut tool) = build_debugger();
    let command = format!("record --all {path}");
    run_command(&mut debugger, &mut tool, &command);
    for (kind, address, size) in [
        (0, 0x8000, 17),
        (0xFF, 0x4000, 1),
        (0xFF, 0xFFFF, 3),
        (0xFF, 0, 0),
    ] {
        let results = ["on", "off"].map(|state| {
            run_command(&mut debugger, &mut tool, state);
            let registers = &mut debugger.get_machine_mut().cpu.registers;
            registers.a = kind;
            registers.ix = address;
            [registers.d, registers.e] = u16::to_be_bytes(size);
            registers.sp = 0xFF00;
            registers.pc = 0x04C2;
            debugger.run(Goal::Place(0x053F.into()), &mut || false);
            let registers = &debugger.get_machine().cpu.registers;
            (
                [registers.a, registers.f, registers.b, registers.c],
                [registers.d, registers.e, registers.h, registers.l],
                [registers.ix, registers.sp, registers.alternate_af],
                [registers.iff1, registers.iff2],
            )
        });
        assert_eq!(results[0], results[1], "{address:04X}");
    }
}
