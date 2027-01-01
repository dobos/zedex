//! Tests of the names in `asm` blocks.

use super::*;

/// List the names in a text.
///
/// # Arguments
/// * `text` - The text.
///
/// # Returns
/// The names. Where a variable in the frame is possible, with what is replaced.
fn list_names(text: &str) -> Vec<&str> {
    let names = read_assembly(text.as_bytes()).names.into_iter();
    let names = names.map(|found| {
        assert_eq!(text[found.range.clone()], found.name);
        &text[found.sign.unwrap_or(found.range.start)..found.range.end]
    });
    names.collect()
}

/// Verify which names are found.
#[test]
fn verify_names() {
    for (text, expected) in [
        ("LD A,(border)", &["border"][..]),
        ("LD A,(IX+a)", &["+a"]),
        ("ld a,(ix + count + 1)", &["+ count"]),
        ("LD A,(IX+1+count)", &["+count"]),
        ("LD A,(IX+B)", &["+B"]),
        // Nothing here is a distance from IX.
        ("LD A,(IX-count)", &["count"]),
        ("LD A,(IY+count)", &["count"]),
        ("LD A,(IX+(1+count))", &["count"]),
        ("LD A,IX+count", &["count"]),
        ("LD A,(1+count)", &["count"]),
        // Registers, conditions, functions, labels, texts and comments.
        ("LD B,(HL)\nJP NZ,.next\nLD A,low(table) ; old", &["table"]),
        (".loop: LD A,'x'\n text \"a b\", c_2", &["c_2"]),
        ("EX AF,AF'", &[]),
        ("DJNZ $", &[]),
        // What the block defines itself.
        ("next: LD A,size\nJP next\nsize equ 5", &[]),
        ("const SIZE = COUNT\nLD A,SIZE", &["COUNT"]),
        // A line with a wrong character is for the assembler.
        ("LD A,\u{e9}count\nLD A,b2", &["b2"]),
        ("LD A,x\r\nLD B,y\r\n", &["x", "y"]),
        ("", &[]),
    ] {
        assert_eq!(list_names(text), expected, "{text}");
    }
}

/// Verify instructions that go back, and labels.
#[test]
fn verify_returns() {
    let text = ".a: RET\n  ret NZ ; RET\nback:RETI\nCALL RET2\n.b_2:\nRETN";
    let reading = read_assembly(text.as_bytes());
    let found: Vec<_> = reading.returns.iter().map(|f| f.1).collect();
    assert_eq!(found, [4, 10, 28, text.len() - 4]);
    let words: Vec<_> = reading.returns.iter().map(|f| &*f.0).collect();
    assert_eq!(words, ["RET", "RET", "RETI", "RETN"]);
    let labels: Vec<_> = reading.labels.into_iter().collect();
    assert_eq!(labels, ["a", "b_2"]);
}

/// Verify which jumps leave the block.
#[test]
fn verify_exits() {
    for (text, expected) in [
        ("JP main", &["JP"][..]),
        ("start: jr nz,main", &["JR"]),
        ("JP (HL)\nJP 0\njump Z,main", &["JP", "JP", "JUMP"]),
        ("DJNZ main+1", &["DJNZ"]),
        // These stay inside, or come back.
        (".a: JP NZ,.a\nJR .a\nDJNZ .a\nDJNZ $\nJR $+2", &[]),
        ("next: JP next\nJP C,last\nlast:", &[]),
        ("CALL main\nRST 8\n; JP main\nRET", &[]),
        ("JP", &[]),
    ] {
        let reading = read_assembly(text.as_bytes());
        let words = reading.exits.iter().map(|(word, _)| &**word);
        assert_eq!(words.collect::<Vec<_>>(), expected, "{text}");
    }
    assert_eq!(read_assembly(b"NOP\n.a: JP b").exits[0].1, 8);
}
