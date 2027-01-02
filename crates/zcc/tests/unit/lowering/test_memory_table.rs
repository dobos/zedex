//! Tests of the table. That it is right is verified in the emulator, see
//! `tests/integration/spectrum.rs`.

use crate::lowering::Translation;
use crate::lowering::tests::translate_file;
use crate::target::write_program;

/// A program and memory that is not stored.
const SECTIONS: &str = "[at(0x8000), size(0x1000), default] \
     section PROGRAM; [at(0xC000), size(0x1000)] extern section RAM; \
     [at(0xE000), size(0x1000)] extern section MORE; \
     struct memory_block { u8* target; const u8* source; u16 size; } \
     extern const memory_block[] MEMORY_TABLE; \
     [at(0x1000)] extern void set(const memory_block* block); ";

/// A use of the table.
const USE: &str = "const memory_block* get() { return MEMORY_TABLE; }";

/// Translate a program with the sections.
///
/// # Arguments
/// * `source` - The rest of the program.
///
/// # Returns
/// Its translation.
fn translate(source: &str) -> Translation {
    translate_file(&format!("{SECTIONS}{source}"))
}

/// List the data of the table and what is in them.
///
/// # Arguments
/// * `source` - The program, without the sections.
///
/// # Returns
/// The lines for the assembler behind each name, from `MEMORY_TABLE` up to the
/// first section that is not stored.
fn list_table(source: &str) -> Vec<String> {
    let text = write_program(&translate(source), false);
    let text = text.unwrap_or_else(|faults| panic!("{faults:?}"));
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let lines = lines.skip_while(|line| *line != "MEMORY_TABLE:").skip(1);
    let lines = lines.take_while(|line| !line.starts_with("section"));
    lines.map(ToString::to_string).collect()
}

/// Describe the blocks.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// For each block its section, its variables, its size, and whether it has
/// values.
fn describe_blocks(program: &Translation) -> Vec<String> {
    let blocks = program.memory_blocks.iter().map(|block| {
        let names = block.variables.join(" ");
        let word = if block.values.is_some() {
            "copied"
        } else {
            "cleared"
        };
        format!("{}: {names}, {} {word}", block.section, block.size)
    });
    blocks.collect()
}

/// Verify both kinds of blocks: their variables are behind each other, and the
/// values are in the program.
#[test]
fn verify_blocks() {
    let source = "[section(RAM)] u8 first = 3; [section(RAM)] u16 second; \
        [section(RAM)] u8[9] third; [section(RAM)] u16 fourth = 500; \
        u8 stored = 1;";
    let program = translate(&format!("{source}{USE}"));
    let expected = [
        "RAM: second third, 11 cleared",
        "RAM: first fourth, 3 copied",
    ];
    assert_eq!(describe_blocks(&program), expected);
    let expected = [
        "word second, 0, 11, first, MEMORY_TABLE_first, 3, 0, 0",
        "word 0",
        "MEMORY_TABLE_first:",
        "byte 3",
        "word 500",
    ];
    assert_eq!(list_table(&format!("{source}{USE}")), expected);
    let text = write_program(&program, false).unwrap();
    let places = ["second:", "third:", "first:", "fourth:"]
        .map(|name| text.find(&format!("\n{name}\n")).unwrap());
    assert!(places.is_sorted(), "{text}");
}

/// Verify blocks of `static` variables, of several sections, and of variables
/// with an address.
#[test]
fn verify_many_blocks() {
    let source = "[section(MORE)] u8 a; [at(0xC080)] u8 b = 1; \
        [section(RAM)] u8 c; [at(0xC090)] u16 d; \
        void f() { [section(RAM)] static u8 e = 2; e++; }";
    let found = describe_blocks(&translate(&format!("{source}{USE}")));
    let expected = [
        "RAM: c, 1 cleared",
        "RAM: f.e, 1 copied",
        "RAM: b, 1 copied",
        "RAM: d, 2 cleared",
        "MORE: a, 1 cleared",
    ];
    assert_eq!(found, expected);
}

/// Verify start values that contain addresses, also of other variables in the
/// same section.
#[test]
fn verify_addresses() {
    let source = "[section(RAM)] const char* text = \"Hi\"; \
        [section(RAM)] u8 a = 1; [section(RAM)] u8* place = &a;";
    let lines = list_table(&format!("{source}{USE}"));
    let index = lines.iter().position(|line| line == "MEMORY_TABLE_text:");
    let lines = &lines[index.unwrap() + 1..];
    assert_eq!(lines[..3], ["word string_1", "byte 1", "word a_"]);
}

/// Verify that the table only exists if something uses it, and that it has its
/// end without any variable.
#[test]
fn verify_uses() {
    let variable = "[section(RAM)] u8 a = 1;";
    for source in [
        USE,
        "void main() { set(MEMORY_TABLE); }",
        "void main() { u16 n = MEMORY_TABLE[0].size; }",
        "const memory_block* table = MEMORY_TABLE;",
        "naked void f() { asm { LD HL,MEMORY_TABLE\n RET\n } }",
    ] {
        let found = translate(&format!("{variable}{source}"));
        assert_eq!(found.memory_blocks.len(), 1, "{source}");
        assert_eq!(list_table(source), ["word 0, 0, 0"], "{source}");
    }
    let program = translate(&format!("{variable} void main() {{ }}"));
    assert!(program.memory_blocks.is_empty());
    let mut data = program.data.iter().flatten();
    assert!(data.all(|data| data.name != "MEMORY_TABLE"));
}

/// Verify that only a declaration without an address is filled. A program
/// without it can use the name for something else.
#[test]
fn verify_declarations() {
    let sections = "[at(0x8000), size(0x1000), default] section PROGRAM; \
        [at(0xC000), size(0x1000)] extern section RAM; \
        [section(RAM)] u8 a = 1; ";
    for (declaration, line) in [
        ("[at(0x1234)] extern const u8[] MEMORY_TABLE;", "= 0x1234"),
        ("const u8[2] MEMORY_TABLE = { 5, 6 };", "byte 5, 6"),
    ] {
        let source = "const u8* get() { return MEMORY_TABLE; }";
        let program =
            translate_file(&format!("{sections}{declaration}{source}"));
        assert!(program.memory_blocks.is_empty(), "{declaration}");
        let text = write_program(&program, false).unwrap();
        assert!(text.contains(line), "{text}");
        assert!(!text.contains("MEMORY_TABLE_a"), "{text}");
    }
}

/// Verify that the table is in the section of what uses it first, even if this
/// has an address.
#[test]
fn verify_place() {
    let source = "[at(0x9000), size(0x100)] section OTHER; \
        [section(RAM)] u8 a = 1; \
        [at(0x9080)] void main() { set(MEMORY_TABLE); }";
    let program = translate(source);
    let data = program.data.iter().flatten();
    let data = data.filter(|data| data.name.starts_with("MEMORY_TABLE"));
    let places: Vec<_> = data
        .map(|d| (d.location.get_section(), d.location.get_address()))
        .collect();
    assert_eq!(places, [(Some("OTHER"), None); 2]);
}
