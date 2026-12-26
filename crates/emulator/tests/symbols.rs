//! Checks names of addresses from debug files.

use emulator::debugger::symbols::{SymbolTable, Symbols};
use emulator::disassembler::Disassembly;

const DEBUG_FILE: &str = "\
zasm-debug 1
area 8000 20 code
area 9000 2
area 0000 200 rom
area C000 8 level1
area C004 8 level2
shared C004 4
constant -5 LIMIT
constant 16384 DISPLAY
external 0010 rom_print
label 0008 rom_error
label 0100 rom_table
label 8000 first
proc 8000 6 main
label 8003 main.next
label 8010 add
label 8012 add.loop
label 9000 score
label C000 play1
label C004 play2
future 1 2 3
file 1 my file.asm
code 8000 3 1 10
";

/// Load the names of the debug file above.
///
/// # Returns
/// The names.
fn load_symbols() -> Symbols {
    let mut symbols = Symbols::default();
    let table = SymbolTable::from_text(DEBUG_FILE).unwrap();
    assert_eq!(table.count_names(), 13);
    symbols.add_table("a.dbg", table);
    symbols
}

/// Verify names that become values.
#[test]
fn verify_values() {
    let symbols = load_symbols();
    for (name, value) in [
        ("main", Some(0x8000)),
        ("first", Some(0x8000)),
        ("main.next", Some(0x8003)),
        ("LIMIT", Some(-5)),
        ("rom_print", Some(0x10)),
        ("play2", Some(0xC004)),
        ("Main", None),
    ] {
        assert_eq!(symbols.find_value(name), value, "{name}");
    }
}

/// Verify addresses that become names.
#[test]
fn verify_descriptions() {
    let symbols = load_symbols();
    for (address, expected) in [
        (0x8000, Some("main")),
        (0x8001, Some("main+1")),
        (0x8003, Some("main.next")),
        (0x8005, Some("main+5")),
        (0x8006, Some("main+6")),
        (0x8013, Some("add+3")),
        (0x801F, Some("add+F")),
        // Outside of the program, only exact addresses have a name.
        (0x8020, None),
        (0x0010, Some("rom_print")),
        (0x0011, Some("rom_error+9")),
        (0x4000, None),
        (0x9001, Some("score+1")),
        // Nobody knows which part is loaded here.
        (0xC003, Some("play1+3")),
        (0xC004, None),
        (0xC008, Some("play2+4")),
    ] {
        let name = symbols.describe_address(address);
        assert_eq!(name.as_deref(), expected, "{address:04X}");
    }
}

/// Verify names in instructions.
#[test]
fn verify_instructions() {
    let symbols = load_symbols();
    let cases: [(&[u8], &str); 12] = [
        (&[0xCD, 0x00, 0x80], "CALL main"),
        (&[0xC2, 0x03, 0x80], "JP NZ,main.next"),
        (&[0xD7], "RST rom_print"),
        (&[0xCF], "RST rom_error"),
        (&[0xDF], "RST 0x18"),
        (&[0x21, 0x00, 0x90], "LD HL,score"),
        (&[0xED, 0x4B, 0x00, 0x90], "LD BC,(score)"),
        // This could be any number.
        (&[0x21, 0x10, 0x00], "LD HL,0x0010"),
        (&[0x21, 0x08, 0x00], "LD HL,0x0008"),
        (&[0x21, 0x00, 0x01], "LD HL,rom_table"),
        (&[0x3A, 0x10, 0x00], "LD A,(rom_print)"),
        (&[0x3E, 0x10], "LD A,0x10"),
    ];
    for (bytes, expected) in cases {
        let read = |address: u16| {
            bytes.get(usize::from(address)).copied().unwrap_or(0)
        };
        let instruction = Disassembly::decode(&read, 0);
        assert_eq!(symbols.format_instruction(&instruction), expected);
    }
}

/// Verify that names of a file replace the earlier ones from this file.
#[test]
fn verify_tables() {
    let mut symbols = load_symbols();
    let load = |text: &str| {
        SymbolTable::from_text(&format!("zasm-debug 1\n{text}")).unwrap()
    };
    symbols.add_table("b.dbg", load("label 1234 main"));
    assert_eq!(symbols.find_value("main"), Some(0x1234));
    assert_eq!(symbols.find_name(0x8010), Some("add"));
    symbols.add_table("a.dbg", load("label 0001 start"));
    assert_eq!(symbols.find_value("add"), None);
    assert_eq!(symbols.find_value("main"), Some(0x1234));
    assert_eq!(symbols.list_names().len(), 2);
    symbols.remove_all();
    assert_eq!(symbols.find_value("main"), None);
}

/// Verify that damaged files are refused.
#[test]
fn verify_wrong_files() {
    for text in [
        "",
        "label 8000 main",
        "zasm-debug 2",
        "zasm-debug 1\nlabel main",
        "zasm-debug 1\nlabel 12345 main",
        "zasm-debug 1\nproc 8000 main",
        "zasm-debug 1\narea 8000 FFFFFFFF",
        "zasm-debug 1\nconstant x y",
    ] {
        assert!(SymbolTable::from_text(text).is_err(), "{text}");
    }
}
