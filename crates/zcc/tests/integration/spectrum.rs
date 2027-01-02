//! Compiles programs, loads them from a tape in an emulated ZX Spectrum with
//! the original ROM, and lets them run. The ROM has to be in `third_party`.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use zemu::debug::symbols::SymbolTable;
use zemu::debug::variables::VariablePlace;
use zemu::debug::{Debugger, Goal, LineMode, Tool};
use zemu::host::files::FileAccess;
use zemu::machine::Machine;
use zemu::target::platform::spectrum::device::tape::{TapeDrive, TapeTool};
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Where the colors of the screen are.
const COLORS: u16 = 0x5800;

/// Run `zcc`.
///
/// # Arguments
/// * `arguments` - The command line.
///
/// # Returns
/// The exit status, and all that was printed.
fn run_zcc(arguments: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_zcc"))
        .args(arguments)
        .output()
        .expect("zcc");
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

/// Run an example from a tape until BASIC goes on and says so. It clears the
/// two lowest lines of the screen for that.
///
/// # Arguments
/// * `path` - The example in the directory `examples`, without its ending.
///
/// # Returns
/// The debugger with the machine.
fn run_example(path: &str) -> Debugger {
    let source = format!("{PROJECT}/examples/{path}.zc");
    run_source(&source, &path.replace('/', "_"), "0 OK, 10:3")
}

/// Run a program from a tape until BASIC goes on.
///
/// # Arguments
/// * `source` - The path of the main file.
/// * `name` - The name for its tape.
/// * `expected` - What BASIC says in the end.
///
/// # Returns
/// The debugger with the machine.
fn run_source(source: &str, name: &str, expected: &str) -> Debugger {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let tape = directory.join(format!("{name}.tap"));
    let tape_name = tape.to_str().unwrap();
    let (status, text) = run_zcc(&[
        source,
        "--tap",
        tape_name,
        "-L",
        &format!("{PROJECT}/library"),
        "--platform",
        "z80/spectrum/basic48",
    ]);
    assert_eq!(status, Some(0), "{text}");

    let rom = fs::read(format!("{PROJECT}/third_party/spectrum-roms/48.rom"))
        .expect("ROM");
    let mut debugger =
        Debugger::new(SPECTRUM_48.build_machine(rom.clone()).unwrap());
    let checks = Cell::new(0);
    let mut is_pausing = || {
        checks.set(checks.get() + 1);
        checks.get() > 1000
    };
    let drive =
        TapeDrive::connect(debugger.get_machine_mut(), &FileAccess::default());
    let command = format!("run {tape_name}");
    TapeTool::new(drive)
        .run(&mut debugger, &[&command], &mut is_pausing)
        .unwrap();
    debugger.run(Goal::Endless, &mut is_pausing);
    assert_eq!(read_line(debugger.get_machine(), &rom, 23), expected);
    debugger
}

/// List the points of the triangles, by another rule than the program: in
/// each line, the one before is moved by one place to both sides, and points
/// that meet are gone.
///
/// # Returns
/// 128 lines with 256 points each.
fn list_triangles() -> Vec<[bool; 256]> {
    let mut line = [false; 256];
    line[127] = true;
    let mut lines = vec![line];
    for _ in 1..128 {
        let old = line;
        for x in 0..256 {
            let left = x > 0 && old[x - 1];
            line[x] = left != (x < 255 && old[x + 1]);
        }
        lines.push(line);
    }
    lines
}

/// Verify that functions can call each other, themselves and the ROM.
#[test]
fn verify_triangles() {
    let debugger = run_example("z80/spectrum/basic48/triangles");
    let machine = debugger.get_machine();
    let triangles = list_triangles();
    // The two lowest lines of text belong to BASIC.
    for y in 0..176 {
        let row = usize::from(y).checked_sub(32);
        let row = row.and_then(|row| triangles.get(row));
        for x in 0..256 {
            let is_set = is_point_set(machine, x, y);
            let expected = row.is_some_and(|row| row[usize::from(x)]);
            assert_eq!(is_set, expected, "line {y}, column {x}");
        }
    }
}

/// Check whether a point of the screen is set.
///
/// # Arguments
/// * `machine` - The machine.
/// * `x` - The column, 0 to 255.
/// * `y` - The line, 0 at the top.
///
/// # Returns
/// True if it is.
fn is_point_set(machine: &Machine, x: u16, y: u16) -> bool {
    let address =
        0x4000 | (y & 0xC0) << 5 | (y & 7) << 8 | (y & 0x38) << 2 | x >> 3;
    machine.peek_memory(address) & 0x80 >> (x & 7) != 0
}

/// Verify curves whose functions are called through a table of pointers.
#[test]
fn verify_curves() {
    let debugger = run_example("z80/spectrum/basic48/curves");
    for x in 0..256u16 {
        let heights = [
            x / 2,
            100 + if x % 128 < 64 { x % 64 } else { 63 - x % 64 },
            20 + (x.abs_diff(128) * x.abs_diff(128)) / 128,
            x / 32 * 16,
        ];
        for y in 0..176 {
            let is_set = is_point_set(debugger.get_machine(), x, 175 - y);
            assert_eq!(is_set, heights.contains(&y), "x = {x}, y = {y}");
        }
    }
}

/// Verify `asm` blocks between other statements: the scale is played, and BASIC
/// goes on.
#[test]
fn verify_speaker() {
    run_example("z80/spectrum/speaker");
}

/// Verify both ways to compile a `switch`.
#[test]
fn verify_months() {
    let debugger = run_example("z80/spectrum/basic48/months");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    let names = [
        "?",
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
        "?",
    ];
    let days = [31, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31, 31];
    for (row, (name, days)) in names.into_iter().zip(days).enumerate() {
        let expected = format!("{name:12}{days}");
        assert_eq!(read_line(machine, &rom, row as u16), expected);
    }
}

/// Verify structs that are copied, passed by value, and returned.
#[test]
fn verify_scores() {
    let debugger = run_example("z80/spectrum/basic48/scores");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    let before = ["Ada 420", "Grace 1906", "Alan 1912", "Edsger 77", "Z. 1500"];
    let after = ["Alan 1912", "Grace 1906", "Z. 1500", "Ada 420", "Edsger 77"];
    for (index, (left, right)) in before.into_iter().zip(after).enumerate() {
        let [left, right] = [left, right].map(|text| {
            let (name, score) = text.split_once(' ').unwrap();
            format!("{name:10}{score}")
        });
        let expected = format!("{left:16}{right}");
        assert_eq!(read_line(machine, &rom, index as u16 + 1), expected);
    }
}

/// Verify that a function can go through a string twice.
#[test]
fn verify_centered() {
    let debugger = run_example("z80/spectrum/basic48/centered");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    for (row, expected) in [
        (4, "           a constant"),
        (6, "             ZEDEX"),
        (8, "              Ada"),
        (10, "           Hello, Ada"),
        (12, "           well done"),
        (14, "           120 points"),
    ] {
        assert_eq!(read_line(machine, &rom, row), expected);
    }
}

/// Verify `print` and `print_at` with all kinds of strings, and with functions
/// that change many registers.
#[test]
fn verify_print() {
    let source = "import <rom.zc>;
        const str TITLE = \"Dr.\";
        str[8] name = \"Ada\"; struct Entry { str[6] title; u8 count; }
        Entry entry = { \"abc\", 7 };
        str[12] format_Entry(in Entry value) {
            return $\"{value.title}:{value.count}\";
        }
        bool count(u8 number, out const char* text) {
            str[4] digits = $\"{number}\";
            name = digits;
            text = &name[0];
            return number < 12;
        }
        void show(u8 row, const str text, u16 n, const char* address) {
            str[6] own = \"own\";
            print_at(row, 1, $\"{text} {n} {own}!\");
            print($\"<{n,6}|{entry}|{'c'}>\");
            print((const str)address);
        }
        void forward(str_callback get_piece) {
            print_at(9, 31, get_piece);
            print(get_piece);
        }
        void main() {
            clear_screen();
            open_stream(2);
            print_str(\"fir\");
            print(\"st\");
            print(\"\");
            print(TITLE);
            print(name);
            print_at(2, 3, name + \"-\" + TITLE);
            set_cursor(3, 0);
            print($\"{name}{name}\");
            show(5, name, 65535, &name[1]);
            forward($\"{name}{TITLE}\");
            print_at_str(14, 3, TITLE);
            print_at_str(15, 31, name);
            print_at(12, 2, count);
            print_at(21, 31, \"x\");
        }";
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = directory.join("print.zc");
    fs::write(&path, source).unwrap();
    let debugger = run_source(path.to_str().unwrap(), "print", "0 OK, 10:3");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    for (row, expected) in [
        (0, "firstDr.Ada"),
        (1, ""),
        (2, "   Ada-Dr."),
        (3, "AdaAda"),
        (5, " Ada 65535 own!< 65535|abc:7|c>d"),
        (6, "a"),
        (9, "                               A"),
        // The rest goes on in the next line.
        (10, "daDr.AdaDr."),
        (12, "  01234567891011"),
        (14, "   Dr."),
        (15, "                               A"),
        (16, "da"),
        (21, "                               x"),
    ] {
        assert_eq!(read_line(machine, &rom, row), expected, "{row}");
    }
}

/// Verify buffers with strings, and addresses of strings.
#[test]
fn verify_people() {
    let debugger = run_example("z80/spectrum/basic48/people");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    for (row, expected) in [
        (0, "Ada         3   Countess"),
        (1, "Grace       5   Rear admiral"),
        (2, "Alan        4   Doctor"),
        (4, "Hart        4   of 6"),
        (6, "Longest: Rear admiral"),
        (8, "Rear admiral Grace"),
        (9, "Rear admiral G"),
        (10, "Rear. Grace"),
        (11, "as expected"),
        (13, "Grace uses 5 of 9"),
        (14, "Miles 12345"),
        (15, "Miles 123"),
        (16, "Miles ***"),
    ] {
        assert_eq!(read_line(machine, &rom, row), expected);
    }
}

/// Verify functions that override those of the library. Its own assembly and
/// the operators call them, too.
#[test]
fn verify_overrides() {
    let debugger = run_example("z80/spectrum/basic48/override");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    assert_eq!(read_line(machine, &rom, 0), "HELLO");
    assert_eq!(read_line(machine, &rom, 1), "3 KEYS");
    assert_eq!(read_line(machine, &rom, 5), "          3 LIVES");
    assert_eq!(read_line(machine, &rom, 6), "          THE END");

    let source = "import <rom.zc>;
        import <multiply.zc>;
        [size(0x4000)] override section PROGRAM;
        [at(0xC000), size(0x100)] section FAST;
        [section(FAST)] override print_str;
        [section(FAST)] override TABLE;
        const u8[2] TABLE = { 9, 2 };
        [destroys(AF)] override naked u8 multiply_u8(
            [register(A)] u8 left, [register(L)] u8 right
        ) { asm { SUB L
                  RET } }
        void print_product(u8 left, u8 right) { print($\"{left * right}\"); }
        void main() { clear_screen(); open_stream(2);
            print_product(TABLE[0], TABLE[1]); }";
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = directory.join("override_operator.zc");
    fs::write(&path, source).unwrap();
    let path = path.to_str().unwrap();
    let debugger = run_source(path, "override_operator", "0 OK, 10:3");
    let machine = debugger.get_machine();
    assert_eq!(read_line(machine, &rom, 0), "7");
    // LD A,(HL), the first instruction of print_str.
    assert_eq!(machine.peek_memory(0xC000), 0x7E);
    // The table is behind it.
    assert_eq!(machine.peek_memory(0xC007), 9);
}

/// Verify second buffers from the library, and that BASIC has the last word if
/// there is no memory left for one.
#[test]
fn verify_second_buffers() {
    let build_source = |last: &str| {
        format!(
            "#pragma strbuffer(library)
            #pragma warning(C1010, off)
            import <rom.zc>;
            import <strings.zc>;
            import <strbuffer.zc>;
            str[200] line = \"Ada\";
            void frame(str text) {{ text = \"[\" + text + ']'; }}
            void nest(u8 depth) {{
                line = \"<\" + (depth == 0 ? \"\" : line);
                if (depth != 0) {{ nest(depth - 1); }}
            }}
            str[200] again() {{ line = \"a\" + line; return line; }}
            void main() {{
                clear_screen();
                open_stream(2);
                frame(line);
                line = \"* \" + line;
                print_at(1, 0, line);
                {last}
                print_at(2, 0, \"end\");
            }}"
        )
    };
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let rom = fs::read(format!("{PROJECT}/third_party/spectrum-roms/48.rom"));
    let rom = rom.expect("ROM");
    for (name, last, end, report) in [
        ("fits", "nest(3);", "end", "0 OK, 10:3"),
        // The second one begins while the first one is needed.
        (
            "full",
            "line = again() + line;",
            "",
            "4 Out of memory, 10:3",
        ),
    ] {
        let path = directory.join(format!("buffers_{name}.zc"));
        fs::write(&path, build_source(last)).unwrap();
        let path = path.to_str().unwrap();
        let debugger = run_source(path, &format!("buffers_{name}"), report);
        let machine = debugger.get_machine();
        assert_eq!(read_line(machine, &rom, 1), "* [Ada]");
        assert_eq!(read_line(machine, &rom, 2), end);
    }
}

/// Verify routines of the ROM with values in many registers.
#[test]
fn verify_string() {
    let debugger = run_example("z80/spectrum/basic48/text");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    let peek_word = |address: u16| {
        let bytes = [address, address + 1].map(|at| machine.peek_memory(at));
        u16::from_le_bytes(bytes)
    };
    // A line of BASIC begins with its number and the length of the rest.
    let size = peek_word(peek_word(0x5C53) + 2) + 4;
    let lines = [
        (1, "    Hello from ZC!".to_string()),
        (5, format!("First line of BASIC: {size} bytes")),
        (7, "Powers of 2:".to_string()),
        (8, "1 2 4 8 16 32 64 128 256 512".to_string()),
    ];
    for (row, expected) in lines {
        assert_eq!(read_line(machine, &rom, row), expected);
    }
    // What is free changes with the stack, so only its range is known.
    let text = read_line(machine, &rom, 4);
    let free = text.strip_prefix("Free for BASIC: ").expect(&text);
    let free: u16 = free.parse().unwrap();
    assert!((8000..10_000).contains(&free), "{free}");
    // The line that was drawn, 156 points above the lowest one of 175.
    for column in 0..32 {
        let expected = if (4..18).contains(&column) { 0xFF } else { 0 };
        assert_eq!(machine.peek_memory(0x4340 + column), expected);
    }
}

/// Verify calculations with the functions of the library.
#[test]
fn verify_numbers() {
    let debugger = run_example("z80/spectrum/basic48/numbers");
    let machine = debugger.get_machine();
    let rom: Vec<u8> = (0..0x4000).map(|at| machine.peek_memory(at)).collect();
    for row in 1..=7 {
        let numbers = (1..=7).map(|column| format!("{:2}", row * column));
        let expected = numbers.collect::<Vec<_>>().join(" ");
        assert_eq!(read_line(machine, &rom, row - 1), expected);
    }
    // A number can begin on one line and end on the next one.
    let primes = (8..11).map(|row| {
        let line = read_line(machine, &rom, row);
        format!("{line:<32}")
    });
    let primes = primes.collect::<String>();
    let is_prime = |n: &u32| *n > 1 && !(2..*n).any(|d| n.is_multiple_of(d));
    let expected = (0..100).filter(is_prime).map(|n| n.to_string());
    let expected: Vec<_> = expected.collect();
    assert_eq!(primes.split_whitespace().collect::<Vec<_>>(), expected);
    assert_eq!(read_line(machine, &rom, 12), "-12345 / 7 = -1763");
}

/// Verify an interrupt routine at a fixed address.
#[test]
fn verify_ticks() {
    let debugger = run_example("z80/spectrum/basic48/ticks");
    let rom = fs::read(format!("{PROJECT}/third_party/spectrum-roms/48.rom"));
    let machine = debugger.get_machine();
    let line = read_line(machine, &rom.unwrap(), 2);
    assert_eq!(line.trim_end(), "100 interrupts");
    // PUSH HL and LD HL,(ticks)
    assert_eq!(machine.peek_memory(0x8181), 0xE5);
    assert_eq!(machine.peek_memory(0x8182), 0x2A);
}

/// Verify the second screen: it is not on the tape, and the program draws on
/// it first.
#[test]
fn verify_second_screen() {
    let debugger = run_example("z80/spectrum/second_screen");
    let machine = debugger.get_machine();
    for offset in 0..0x1800 {
        // Three thirds with eight rows of eight lines.
        let row = (offset >> 8 & 0x18) | (offset >> 5 & 7);
        let y = row << 3 | (offset >> 8 & 7);
        let column = offset & 31;
        let pixels = (0..8).filter(|x| (column << 3 | x) & y == 0);
        let expected: u8 = pixels.map(|x| 0x80_u8 >> x).sum();
        assert_eq!(machine.peek_memory(0xC000 + offset), expected);
        // BASIC prints its report into the last two rows.
        if row < 22 {
            assert_eq!(machine.peek_memory(0x4000 + offset), expected);
        }
    }
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let tape =
        fs::metadata(directory.join("z80_spectrum_second_screen.tap")).unwrap();
    assert!(tape.len() < 1000, "{}", tape.len());
}

/// Verify that both versions of `set_memory` give all variables in `extern`
/// sections their start values, and change nothing else. Something else was
/// there before.
#[test]
fn verify_memory_table() {
    let source = "[at(0x8000), size(0x1000), default] section PROGRAM;
        [at(0xC000), size(0x0040)] extern section FIRST;
        [at(0xC040), size(0x0040)] extern section SECOND;
        [section(FIRST)] u8[3] values = { 1, 2, 3 };
        [section(FIRST)] u16 zero;
        [section(FIRST)] u8[4] zeros;
        [section(FIRST)] str[3] label = \"zc\";
        [at(0xC020)] u8 fixed_byte;
        [at(0xC022)] u16 fixed_word;
        [at(0xC025)] u8 fixed_value = 7;
        [at(0xC027)] u16 fixed_number = 0x1234;
        [at(0xC02A)] u8[3] fixed_values = { 4, 5, 6 };
        [section(SECOND)] u8 alone = 8;
        [destroys(AF, BC, DE, HL)]
        naked void fill() {
            asm {
                LD HL,0xC000
                LD DE,0xC001
                LD BC,0x7F
                LD (HL),0xEE
                LDIR
                RET
            }
        }
        void main() { fill(); set_memory(MEMORY_TABLE); }";
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut expected = [0xEE; 0x80];
    for (start, bytes) in [
        (0x00, &[0, 0, 0, 0, 0, 0, 1, 2, 3, b'z', b'c', 0][..]),
        (0x20, &[0]),
        (0x22, &[0, 0]),
        (0x25, &[7]),
        (0x27, &[0x34, 0x12]),
        (0x2A, &[4, 5, 6]),
        (0x40, &[8]),
    ] {
        expected[start..start + bytes.len()].copy_from_slice(bytes);
    }
    for version in ["generic", "z80"] {
        let name = format!("memory_table_{version}");
        let path = directory.join(format!("{name}.zc"));
        fs::write(&path, format!("import <{version}/memory.zc>; {source}"))
            .unwrap();
        let debugger = run_source(path.to_str().unwrap(), &name, "0 OK, 10:3");
        let machine = debugger.get_machine();
        let found: Vec<u8> =
            (0..0x80).map(|i| machine.peek_memory(0xC000 + i)).collect();
        assert_eq!(found, expected, "{version}");
    }
}

/// Verify that a ROM can restart itself from ZC, and then has its start values
/// again.
#[test]
fn verify_reboot() {
    let source = "import <boot.zc>;
        import <interrupts.zc>;
        import <memory.zc>;
        [at(0), size(0x4000), default, variables(RAM)] section ROM;
        [at(0x5C00), size(0x0100)] extern section RAM;
        [at(0x5C00)] u8 lives = 3;
        [at(0x6000)] extern u8 rounds;
        [noreturn] override void handle_nmi() { reboot(); }
        [noreturn] void boot() {
            set_memory(MEMORY_TABLE);
            enable_interrupts();
            lives++;
            rounds++;
            if (rounds != 5) { reboot(); }
            disable_interrupts();
            while (true) { }
        }";
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = directory.join("reboot.zc");
    fs::write(&path, source).unwrap();
    let rom = directory.join("reboot.rom");
    let (status, text) = run_zcc(&[
        path.to_str().unwrap(),
        "--output",
        rom.to_str().unwrap(),
        "--no-truncate",
        "-L",
        &format!("{PROJECT}/library"),
        "--platform",
        "z80/spectrum",
    ]);
    assert_eq!(status, Some(0), "{text}");
    let rom = fs::read(&rom).unwrap();
    // The override is at the same address, and only has CALL 0.
    assert_eq!(rom[0x66..0x69], [0xCD, 0x00, 0x00]);
    let mut machine = SPECTRUM_48.build_machine(rom).unwrap();
    machine.run_cycles(1_000_000);
    assert_eq!(machine.peek_memory(0x6000), 5);
    assert_eq!(machine.peek_memory(0x5C00), 4);
}

/// Verify interrupt functions in a ROM: one that is short enough for its
/// address, and one that is not. The program calculates all the time, and each
/// register that is not restored would be noticed there.
#[test]
fn verify_interrupt_functions() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    for (name, body, is_near) in [
        ("near", "asm {\n LD HL,frames\n INC (HL)\n }", true),
        (
            "far",
            "count_frame(); if (frames == 100) { frames = 0; }",
            false,
        ),
    ] {
        let source = format!(
            "import <memory.zc>;
            import <interrupts.zc>;
            [at(0), size(0x4000), default, variables(RAM)] section ROM;
            [at(0x5C00), size(0x0100)] extern section RAM;
            [at(0x6000)] extern u16 rounds;
            [at(0x6002)] extern bool has_failed;
            [at(0x6003)] extern u8 frames;
            [at(0x0000), noreturn] naked void start() {{
                asm {{
                    LD SP,0
                    IM 1
                    JP boot
                }}
            }}
            [at(0x0038), interrupt] void handle_interrupt() {{ {body} }}
            [at(0x0066), interrupt] void handle_nmi() {{ }}
            void count_frame() {{ frames++; }}
            u16 add(u16 a, u8 b, u16 c) {{ return a + b + c; }}
            [noreturn] void boot() {{
                enable_interrupts();
                while (true) {{
                    u16 sum = 0;
                    for (u8 i = 0; i < 100; i++) {{ sum = add(sum, i, 1); }}
                    if (sum != 5050) {{ has_failed = true; }}
                    rounds++;
                }}
            }}"
        );
        let path = directory.join(format!("interrupt_{name}.zc"));
        fs::write(&path, source).unwrap();
        let rom = directory.join(format!("interrupt_{name}.rom"));
        let (status, text) = run_zcc(&[
            path.to_str().unwrap(),
            "--output",
            rom.to_str().unwrap(),
            "--no-truncate",
            "-L",
            &format!("{PROJECT}/library"),
            "--platform",
            "z80/spectrum",
        ]);
        assert_eq!(status, Some(0), "{text}");
        let rom = fs::read(&rom).unwrap();
        // The NMI stays where it is: RETN. In front of it is PUSH or JP.
        assert_eq!(rom[0x66..0x68], [0xED, 0x45]);
        assert_eq!(rom[0x38] == 0xC3, !is_near, "{name}");
        let mut machine = SPECTRUM_48.build_machine(rom).unwrap();
        machine.run_cycles(50 * 69888 + 1000);
        let frames = machine.peek_memory(0x6003);
        assert!((49..=51).contains(&frames), "{name}: {frames}");
        assert_eq!(machine.peek_memory(0x6002), 0, "{name}");
        assert!(machine.peek_memory(0x6000) > 20, "{name}");
    }
}

/// Verify an interrupt function without an address, for a table.
#[test]
fn verify_interrupt_table() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = directory.join("interrupt_table.zc");
    let source = "import <rom.zc>;
        import <interrupts.zc>;
        struct jump_code { u8 code; u16 target; }
        [at(0xFE00)] extern u8[257] interrupt_table;
        [at(0xFDFD)] extern jump_code interrupt_jump;
        [at(0xC000)] extern u16 result;
        u16 frames;
        [interrupt] void count_frame() { frames++; }
        [destroys(AF)] naked inline void switch_table([register(A)] u8 page) {
            asm {
                LD I,A
                IM 2
            }
        }
        [destroys(AF)] naked inline void switch_back() {
            asm {
                LD A,0x3F
                LD I,A
                IM 1
            }
        }
        void main() {
            disable_interrupts();
            for (u16 i = 0; i < 257; i++) { interrupt_table[i] = 0xFD; }
            interrupt_jump.code = 0xC3;
            interrupt_jump.target = (u16)count_frame;
            switch_table(0xFE);
            enable_interrupts();
            while (frames < 20) { }
            disable_interrupts();
            switch_back();
            enable_interrupts();
            result = frames;
        }";
    fs::write(&path, source).unwrap();
    let debugger =
        run_source(path.to_str().unwrap(), "interrupt_table", "0 OK, 10:3");
    assert_eq!(debugger.get_machine().peek_memory(0xC000), 20);
}

/// Verify the line editor: a ROM of its own, which takes keys and has its own
/// characters at a fixed address.
#[test]
fn verify_line_editor() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = directory.join("line_editor.rom");
    let source = format!("{PROJECT}/examples/z80/spectrum/line_editor.zc");
    let (status, text) = run_zcc(&[
        &source,
        "--output",
        path.to_str().unwrap(),
        "-L",
        &format!("{PROJECT}/library"),
        "--platform",
        "z80/spectrum",
    ]);
    assert_eq!(status, Some(0), "{text}");
    // The characters are at the end, so nothing has to be filled.
    let rom = fs::read(&path).unwrap();
    assert_eq!(rom.len(), 0x4000);
    let original = format!("{PROJECT}/third_party/spectrum-roms/48.rom");
    assert_ne!(rom[0x3D00..], fs::read(original).unwrap()[0x3D00..]);
    // Nobody calls what is in boot.zc, but the hardware needs it.
    for (address, bytes) in [
        (0x0000, &[0xF3, 0x31, 0x00, 0x00, 0xED, 0x56, 0xC3][..]),
        (0x0038, &[0xFB, 0xC9]),
        (0x0066, &[0xED, 0x45]),
    ] {
        assert_eq!(&rom[address..address + bytes.len()], bytes);
    }

    let mut machine = SPECTRUM_48.build_machine(rom.clone()).unwrap();
    machine.run_cycles(1_000_000);
    for character in "zc 2027".chars() {
        for keys in machine.translate_character(character) {
            keys.iter().for_each(|key| machine.press_key(*key));
            machine.run_cycles(300_000);
            machine.release_all_keys();
            machine.run_cycles(300_000);
        }
    }
    assert_eq!(read_line(&machine, &rom, 23).trim_end(), "zc 2027");
}

/// Verify that the first program draws its stripes and returns to BASIC.
#[test]
fn verify_colors() {
    let debugger = run_example("z80/spectrum/colors");
    let machine = debugger.get_machine();
    for index in 0..22 * 32 {
        let (line, column) = (index / 32, index % 32);
        let expected = ((line + column + 31) % 8) << 3;
        let color = machine.peek_memory(COLORS + index);
        assert_eq!(u16::from(color), expected, "line {line}, {column}");
    }
}

/// Verify that the debugger goes through the lines of the source and shows
/// its variables, with and without the assembly between them.
#[test]
fn verify_debugger() {
    let source = format!("{PROJECT}/examples/z80/spectrum/colors.zc");
    let rom = format!("{PROJECT}/third_party/spectrum-roms/48.rom");
    for with_assembly in [false, true] {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let name = format!("debugged_{with_assembly}");
        let [tape, debug_file, assembly] = ["tap", "dbg", "asm"].map(|end| {
            let path = directory.join(format!("{name}.{end}"));
            path.to_str().unwrap().to_string()
        });
        let mut arguments =
            vec![&*source, "--tap", &tape, "--debug-file", &debug_file];
        if with_assembly {
            arguments.extend(["--assembly", &assembly]);
        }
        let (status, text) = run_zcc(&arguments);
        assert_eq!(status, Some(0), "{text}");

        let mut debugger = Debugger::new(
            SPECTRUM_48.build_machine(fs::read(&rom).unwrap()).unwrap(),
        );
        let drive = TapeDrive::connect(
            debugger.get_machine_mut(),
            &FileAccess::default(),
        );
        let text = fs::read_to_string(&debug_file).unwrap();
        let mut table = SymbolTable::from_text(&text).unwrap();
        let paths: Vec<_> = table
            .list_source_paths()
            .iter()
            .map(|p| p.to_string())
            .collect();
        for path in paths {
            let text = fs::read_to_string(&path).unwrap();
            table.set_source_text(&path, &text);
        }
        TapeTool::new(drive)
            .run(&mut debugger, &[&format!("run --stop {tape}")], &mut || {
                false
            })
            .unwrap();
        debugger.symbols.add_table("colors", table, None);

        let mode = LineMode::Over { entered_macros: 0 };
        let mut lines = Vec::new();
        for _ in 0..8 {
            let place = debugger.symbols.find_place(debugger.get_pc());
            let place = place.unwrap();
            assert_eq!(place.name, "colors.zc");
            lines.push(place.line);
            debugger.step_line(mode, &mut || false);
        }
        assert_eq!(lines, [25, 26, 27, 28, 29, 31, 32, 29]);
        let tables = debugger.symbols.list_variable_tables(debugger.get_pc());
        let locals = tables[0].list_locals(debugger.get_pc());
        let names: Vec<_> = locals.iter().map(|v| &*v.name).collect();
        assert_eq!(names, ["round", "place", "line", "column"]);
        let frame = debugger.get_machine().cpu.registers.ix;
        let VariablePlace::Frame(distance) = locals[3].place else {
            panic!("{:?}", locals[3]);
        };
        let address = frame.wrapping_add_signed(distance);
        assert_eq!(debugger.get_machine().peek_memory(address), 1);
    }
}

/// Read a line of the screen by comparing it with the font of the ROM.
///
/// # Arguments
/// * `machine` - The machine.
/// * `rom` - Its ROM.
/// * `row` - The line, 0 to 23.
///
/// # Returns
/// The text without spaces at its end. Unknown patterns become `?`.
fn read_line(machine: &Machine, rom: &[u8], row: u16) -> String {
    let start = 0x4000 + (row / 8) * 0x800 + (row % 8) * 32;
    let read_character = |column: u16| {
        let lines = (0..8).map(|line| start + column + line * 0x100);
        let pattern: Vec<u8> =
            lines.map(|address| machine.peek_memory(address)).collect();
        let code = rom[0x3D00..].chunks(8).position(|font| font == pattern);
        code.map_or('?', |code| char::from(code as u8 + 32))
    };
    let line: String = (0..32).map(read_character).collect();
    line.trim_end().to_string()
}

/// Verify that no source is overwritten, and that a program without a section
/// is only a mistake when something is written.
#[test]
fn verify_mistakes() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let source = directory.join("mistakes.zc");
    let source_name = source.to_str().unwrap();
    let text = "void main() { }\n";
    fs::write(&source, text).unwrap();
    assert_eq!(run_zcc(&[source_name]).0, Some(0));
    let (status, message) = run_zcc(&[source_name, "--sizes"]);
    assert_eq!(status, Some(1));
    assert!(
        message.contains("mistakes.zc:1:6: error C0813: "),
        "{message}"
    );

    let section = "[at(0x8000), size(9), default] section RAM;\n";
    let text = format!("{section}{text}");
    fs::write(&source, &text).unwrap();
    let (status, message) = run_zcc(&[source_name, "--output", source_name]);
    assert_eq!(status, Some(2));
    assert!(message.contains("is a source file"), "{message}");
    assert_eq!(fs::read_to_string(&source).unwrap(), text);
}
