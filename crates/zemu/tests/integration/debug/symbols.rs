//! Checks names of addresses from debug files.

use zemu::debug::symbols::{LineLevel, SymbolTable, Symbols};
use zemu::debug::variables::{VariablePlace, VariableTable};
use zemu::memory::Location;
use zemu::target::Disassembly;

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
    symbols.add_table("a.dbg", table, None);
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
        assert_eq!(symbols.format_instruction(&instruction, None), expected);
    }
}

/// Verify that names of a file replace the earlier ones from this file.
#[test]
fn verify_tables() {
    let mut symbols = load_symbols();
    let load = |text: &str| {
        SymbolTable::from_text(&format!("zasm-debug 1\n{text}")).unwrap()
    };
    symbols.add_table("b.dbg", load("label 1234 main"), None);
    assert_eq!(symbols.find_value("main"), Some(0x1234));
    assert_eq!(symbols.find_name(0x8010), Some("add"));
    symbols.add_table("a.dbg", load("label 0001 start"), None);
    assert_eq!(symbols.find_value("add"), None);
    assert_eq!(symbols.find_value("main"), Some(0x1234));
    assert_eq!(symbols.list_names().len(), 2);
    symbols.remove_all();
    assert_eq!(symbols.find_value("main"), None);
}

/// Load names and lines of two programs with source files.
///
/// # Returns
/// The symbols. Only the text of one file is known.
fn load_lines() -> Symbols {
    let mut symbols = Symbols::default();
    let text = "zasm-debug 1\nshared 9000 10\nfile 1 src/my main.asm\n\
                file 2 src/a/part.asm\nfile 3 src/unused.asm\n\
                code 8000 3 1 10\ncode 8003 1 2 5\ncode 8004 2 2 6\n\
                code 8006 1 2 5\ncode 9000 1 1 30\n\
                used 8003 3 1 12\nused 8003 1 2 20\nused 8006 1 1 14\n";
    let mut table = SymbolTable::from_text(text).unwrap();
    let paths = table.list_source_paths();
    assert_eq!(paths, ["src/my main.asm", "src/a/part.asm"]);
    table.set_source_text("src/a/part.asm", "1\n2\n3\n4\n  NOP\n");
    symbols.add_table("a.dbg", table, None);
    let text = "zasm-debug 1\nfile 7 lib/part.asm\ncode A000 1 7 5";
    symbols.add_table("b.dbg", SymbolTable::from_text(text).unwrap(), None);
    symbols
}

/// Verify the source lines of addresses, with the uses of macros.
#[test]
fn verify_places() {
    let symbols = load_lines();
    for (address, expected) in [
        (0x8000, "my main.asm:10"),
        (0x8002, "my main.asm:10"),
        (0x8003, "a/part.asm:5 a/part.asm:20 my main.asm:12"),
        (0x8005, "a/part.asm:6 my main.asm:12"),
        (0x8006, "a/part.asm:5 my main.asm:14"),
        (0x8007, ""),
        (0x7FFF, ""),
        // Nobody knows which part is loaded here.
        (0x9000, ""),
        (0xA000, "lib/part.asm:5"),
    ] {
        let mut places: Vec<_> =
            symbols.find_place(address).into_iter().collect();
        places.extend(symbols.list_macro_uses(address));
        let texts: Vec<String> = places
            .iter()
            .map(|place| format!("{}:{}", place.name, place.line))
            .collect();
        assert_eq!(texts.join(" "), expected, "{address:04X}");
    }
    let place = symbols.find_place(0x8003).unwrap();
    assert_eq!(place.file.get_text(5), Some("  NOP"));
    assert_eq!(place.file.get_text(6), None);
    assert_eq!(place.file.get_text(0), None);
    let names = symbols.list_source_names();
    assert_eq!(names, ["lib/part.asm", "a/part.asm", "my main.asm"]);
}

/// Verify the addresses of source lines.
#[test]
fn verify_code_of_lines() {
    let symbols = load_lines();
    for (name, line, found, addresses) in [
        ("my main.asm", 10, 10, vec![0x8000]),
        // The next line with code, here the use of a macro.
        ("src/my main.asm", 11, 12, vec![0x8003]),
        ("a/part.asm", 1, 5, vec![0x8003, 0x8006]),
        ("./a/part.asm", 6, 6, vec![0x8004]),
        ("/home/x/lib/part.asm", 5, 5, vec![0xA000]),
        ("my main.asm", 30, 30, vec![0x9000]),
    ] {
        let (place, actual) = symbols.find_code(name, line).unwrap();
        let actual: Vec<u16> = actual.iter().map(|one| one.address).collect();
        assert_eq!((place.line, actual), (found, addresses), "{name}");
    }
    for (name, line, message) in [
        ("part.asm", 5, "lib/part.asm or src/a/part.asm"),
        ("art.asm", 5, "no program has"),
        ("a/part.asm", 21, "no code at or behind line 21"),
    ] {
        let error = symbols.find_code(name, line).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

/// Load lines of a compiled program: `loop.zc` became `loop.asm`.
///
/// The first line of the source has the start of `main`, its test at the end
/// of the loop, and something in `other`.
///
/// # Returns
/// The symbols.
fn load_origins() -> Symbols {
    let text = "zasm-debug 1\nproc 8000 10 main\nproc 8010 4 other\n\
                file 1 loop.asm\nfile 2 loop.zc\n\
                code 8000 2 1 10\norigin 8000 2 2 1\n\
                code 8002 2 1 11\norigin 8002 2 2 1\n\
                code 8004 2 1 12\norigin 8004 2 2 2\n\
                code 8006 2 1 13\norigin 8006 2 2 1\n\
                code 8008 1 1 14\n\
                code 8010 1 1 20\norigin 8010 1 2 1\n";
    let mut symbols = Symbols::default();
    symbols.add_table("a.dbg", SymbolTable::from_text(text).unwrap(), None);
    symbols
}

/// Verify that lines of the source come before those of the assembly.
#[test]
fn verify_levels() {
    let mut symbols = load_origins();
    let find_places = |symbols: &Symbols| {
        let places = [0x8000, 0x8003, 0x8004, 0x8006, 0x8008].map(|address| {
            let place = symbols.find_place(address).unwrap();
            format!("{}:{}", place.name, place.line)
        });
        places.join(" ")
    };
    let expected = "loop.zc:1 loop.zc:1 loop.zc:2 loop.zc:1 loop.asm:14";
    assert_eq!(find_places(&symbols), expected);
    symbols.level = LineLevel::Assembly;
    let expected = "loop.asm:10 loop.asm:11 loop.asm:12 loop.asm:13 \
                    loop.asm:14";
    assert_eq!(find_places(&symbols), expected);

    // One place in each routine is enough for a breakpoint. Both files work
    // with both levels.
    let (_, addresses) = symbols.find_code("loop.zc", 1).unwrap();
    assert_eq!(addresses, [0x8000, 0x8010].map(Location::from));
    let (_, addresses) = symbols.find_code("loop.asm", 11).unwrap();
    assert_eq!(addresses, [0x8002.into()]);
}

/// Load a program with one variable.
///
/// # Arguments
/// * `text` - Its types and variables.
///
/// # Returns
/// The symbols.
fn load_variables(text: &str) -> Symbols {
    let text = format!("zasm-debug 1\narea 8000 20 code\n{text}");
    let mut symbols = Symbols::default();
    symbols.add_table("a.dbg", SymbolTable::from_text(&text).unwrap(), None);
    symbols
}

/// Verify sizes and names of types.
#[test]
fn verify_types() {
    let symbols = load_variables(
        "type 0 u8\ntype 1 array 0 3\ntype 2 array 1 2\ntype 3 pointer 1\n\
         type 4 array 3 5\ntype 5 struct 7 Ball 0:0:x 1:6:next 3:3:row\n\
         type 6 pointer 5\ntype 7 array 7 2\ntype 8 pointer 8\n\
         type 9 future 1 2\ntype 10 char\ntype 11 string 10 6\n\
         type 12 array 11 2\ntype 13 string 10 0\n\
         type 14 string_address 10\ntype 15 array 14 3\n\
         type 16 pointer 11\nvariable 0000 10000 5 address 8000 ball\n",
    );
    let tables = symbols.list_variable_tables(0x8000);
    let table: &VariableTable = tables[0];
    for (number, size, name) in [
        (0, 1, "u8"),
        (1, 3, "u8[3]"),
        (2, 6, "u8[2][3]"),
        (3, 2, "u8[3]*"),
        (4, 10, "u8[3]*[5]"),
        (5, 7, "Ball"),
        (6, 2, "Ball*"),
        // Damaged files with circles must not hang.
        (7, 0, "?"),
        (8, 2, "?"),
        (9, 0, "?"),
        (11, 6, "str[6]"),
        (12, 12, "str[2][6]"),
        // The size of a parameter is not a part of its type.
        (13, 0, "str"),
        (14, 2, "const str"),
        (15, 6, "const str[3]"),
        (16, 2, "str[6]*"),
    ] {
        assert_eq!(table.get_size(number), size, "{number}");
        assert_eq!(table.describe_type(number), name, "{number}");
    }
}

/// Verify where variables are and which code knows them.
#[test]
fn verify_variables() {
    let symbols = load_variables(
        "type 0 u8\nvariable 8002 4 0 frame -3 a\n\
         variable 8006 2 0 reference 4 a\n\
         variable 0000 10000 0 address 9000 a\n\
         variable 8002 4 0 future 1 b\n",
    );
    let tables = symbols.list_variable_tables(0x8000);
    let table = tables[0];
    for (address, expected) in [
        (0x8001, None),
        (0x8002, Some(VariablePlace::Frame(-3))),
        (0x8005, Some(VariablePlace::Frame(-3))),
        (0x8006, Some(VariablePlace::Reference(4))),
        (0x8008, None),
    ] {
        let locals = table.list_locals(address);
        assert!(locals.len() < 2, "{address:04X}");
        let place = locals.first().map(|variable| variable.place);
        assert_eq!(place, expected, "{address:04X}");
    }
    let globals = table.list_globals();
    assert_eq!(globals.len(), 1);
    assert_eq!(globals[0].place, VariablePlace::Address(0x9000));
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
        "zasm-debug 1\nfile x y",
        "zasm-debug 1\nfile 1 y\ncode 8000 1 2 5",
        "zasm-debug 1\nfile 1 y\nused 8000 1 1",
        "zasm-debug 1\ntype x u8",
        "zasm-debug 1\ntype 1 array 2",
        "zasm-debug 1\ntype 1 struct 2 A 0:x",
        "zasm-debug 1\nvariable 8000 1 0 frame x a",
        "zasm-debug 1\nvariable 8000 1 0 frame 1",
    ] {
        assert!(SymbolTable::from_text(text).is_err(), "{text}");
    }
}
