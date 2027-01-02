//! Tests of what `init()` does. That it is right is verified in the emulator,
//! see `tests/integration/spectrum.rs`.

use crate::lowering::tests::translate_file;
use crate::target::write_program;

/// A program and memory that is not stored.
const SECTIONS: &str = "[at(0x8000), size(0x1000), default] \
     section PROGRAM; [at(0xC000), size(0x1000)] extern section RAM; \
     [at(0xE000), size(0x1000)] extern section MORE;\n";

/// Write a program without empty lines and those for the debugger.
///
/// # Arguments
/// * `source` - The program, without sections.
///
/// # Returns
/// The lines for the assembler, without blanks around them.
fn list_lines(source: &str) -> Vec<String> {
    let program = translate_file(&format!("{SECTIONS}{source}"));
    let text = write_program(&program, false);
    let text = text.unwrap_or_else(|faults| panic!("{faults:?}"));
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| {
        !line.is_empty() && !line.starts_with("line") && !line.starts_with(';')
    });
    lines.map(ToString::to_string).collect()
}

/// List the instructions of `init()`.
///
/// # Arguments
/// * `variables` - The variables of the program.
///
/// # Returns
/// The instructions.
fn list_instructions(variables: &str) -> Vec<String> {
    let lines = list_lines(&format!("{variables} void main() {{ init(); }}"));
    assert_eq!(lines[0], "macro inline_init");
    let lines = lines.into_iter().skip(1);
    lines.take_while(|line| line != "end macro").collect()
}

/// Verify both blocks: their variables are behind each other, and the values
/// are stored with the function.
#[test]
fn verify_blocks() {
    let source = "[section(RAM)] u8 a = 3; [section(RAM)] u16 b; \
        [section(RAM)] u8[9] c; [section(RAM)] u16 d = 500; \
        void main() { init(); }";
    let lines = list_lines(source);
    let expected = [
        "macro inline_init",
        "LD HL,b",
        "LD DE,b+1",
        "LD BC,10",
        "LD (HL),0",
        "LDIR",
        "LD HL,init_a_",
        "LD DE,a_",
        "LD BC,3",
        "LDIR",
        "end macro",
        "section PROGRAM, start = 0x8000, size = 0x1000",
        "proc main",
        "inline_init",
        "RET",
        "end proc",
        "init_a_:",
        "byte 3",
        "word 500",
        "section RAM, start = 0xC000, size = 0x1000, extern",
        "b_:",
        "space 2",
        "c_:",
        "space 9",
        "a_:",
        "space 1",
        "d_:",
        "space 2",
    ];
    let expected = expected.map(|line| line.replace("LD HL,b", "LD HL,b_"));
    let expected = expected.map(|line| line.replace("LD DE,b", "LD DE,b_"));
    assert_eq!(lines, expected);
}

/// Verify that `LDIR` is never used for a block where it would be wrong or
/// longer.
#[test]
fn verify_small_blocks() {
    for (variable, expected) in [
        ("u8 zero;", &["XOR A", "LD (zero),A"][..]),
        ("u16 zero;", &["LD HL,0", "LD (zero),HL"]),
        ("u8 one = 1;", &["LD A,(init_one)", "LD (one),A"]),
        ("u16 one = 1;", &["LD HL,(init_one)", "LD (one),HL"]),
    ] {
        let variable = format!("[section(RAM)] {variable}");
        assert_eq!(list_instructions(&variable), expected, "{variable}");
    }
    assert!(list_instructions("u8 stored = 1;").is_empty());
}

/// Verify that each section, and each variable with an address, has blocks of
/// its own.
#[test]
fn verify_many_blocks() {
    let lines = list_instructions(
        "[section(RAM)] u8 first; [section(MORE)] u8 second; \
         [at(0xC080)] u8 third; [section(RAM)] u8 fourth;",
    );
    let expected = [
        "LD HL,0",
        "LD (first),HL",
        "XOR A",
        "LD (third),A",
        "XOR A",
        "LD (second),A",
    ];
    assert_eq!(lines, expected);
}

/// Verify the values if the function with the call has an address, and that
/// their name is free.
#[test]
fn verify_values() {
    let lines = list_lines(
        "[section(RAM)] u8 a1 = 1; u8 init_a1 = 2; \
         [at(0x8100)] void main() { init(); }",
    );
    let index = lines.iter().position(|line| line == "init_a1_:").unwrap();
    assert_eq!(
        lines[index - 1..index + 2],
        ["place", "init_a1_:", "byte 1"]
    );
}

/// Verify that a function with `override` is used instead, and that nothing is
/// written without a call.
#[test]
fn verify_absence() {
    let variable = "[section(RAM)] u8 lives = 1;";
    for source in [
        "void main() { }",
        "override void init() { lives = 1; } void main() { init(); }",
    ] {
        let lines = list_lines(&format!("{variable} {source}"));
        for line in ["macro", "init_lives"] {
            assert!(!lines.iter().any(|l| l.starts_with(line)), "{lines:?}");
        }
    }
    let naked = "[destroys(AF)] override naked inline void init() { asm { \
         XOR A\n } } void main() { init(); }";
    let lines = list_lines(&format!("{variable} {naked}"));
    assert_eq!(lines[..3], ["macro inline_init", "XOR A", "end macro"]);
    let count = lines.iter().filter(|line| line.contains("macro")).count();
    assert_eq!(count, 2);
}
