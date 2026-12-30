//! Tests of the choice between a buffer and pieces.

use crate::checker::Checker;
use crate::checker::tests::build_program;

/// What the strings below can use.
const NAMES: &str = "function bool Piece(u8 number, out const char* text); \
    void show(Piece p) {} struct Entry { str[8] title; u16 score; } \
    Entry entry; str[9] line; str[2][9] rows; \
    str[200] large; const str NAME = \"Ada\"; \
    str[9] format_Entry(in Entry e) { return \"\"; } \
    str[4] format_u8(u8 value) { return \"\"; } \
    str[6] format_u16(u16 value) { return \"\"; } \
    str[30] wrap(const str a) { return \"\"; } \
    u8 read(str a) { return 1; } Entry make() { return entry; } ";

/// The function of the library.
const PRODUCER: &str = "bool produce_str(const str a, u8 k, \
    out const char* b) { b = a; return k == 0; } ";

/// Check whether a string goes to a buffer.
///
/// # Arguments
/// * `producer` - The function of the library, or nothing.
/// * `string` - The string.
///
/// # Returns
/// False if it is given in pieces.
fn has_buffer(producer: &str, string: &str) -> bool {
    let source = format!(
        "{NAMES}{producer}\nvoid f(u8 n, u16 w, char c, u8 i) \
         {{ str[9] own = \"\"; Entry* p = &entry; show({string}); }}"
    );
    let program = build_program(&[&source]);
    let checker = Checker::check(&program);
    assert!(checker.collect_problems(0).is_empty(), "{string}");
    let functions = checker.list_functions();
    let text = format!("{:?}", functions.last().unwrap().statements);
    !text.contains("StringPieces(Typed { kind: Concatenation(")
}

/// Verify the limit: the longest constant for which a string still goes to a
/// buffer. With one more character, it is given in pieces.
#[test]
fn verify_limits() {
    for (piece, count) in [
        // The block has an address: 9 + count - 2 <= 80.
        ("{own}", 73),
        ("{p->title}", 74),
        ("{rows[i]}", 73),
        // A value and a piece that is written, 105 bytes: count + 4 - 5.
        ("{n}", 106),
        ("{w}", 107),
        ("{n}{w}", 175),
        // Only the longest piece counts for the place: 13 + count - 1 - 11.
        ("{line,10}{n,2}", 129),
        ("{c}", 80),
        // The bytes of a result and of a copy are in the block.
        ("{wrap(line)}", 80),
        ("{own}{read(own)}", 152),
        ("{entry}", 60),
        ("{(str[5])line}", 80),
        // A struct as a result is somewhere, whatever happens.
        ("{make()}", 105),
    ] {
        for (length, expected) in [(count, true), (count + 1, false)] {
            let string = format!("$\"{piece}{}\"", "x".repeat(length));
            let found = has_buffer(PRODUCER, &string);
            assert_eq!(found, expected, "{piece} and {length} characters");
        }
    }
}

/// Verify strings for which there is no choice.
#[test]
fn verify_forced_choices() {
    for (is_buffer, producer, string) in [
        // Nobody knows its length, or it is too long.
        (false, PRODUCER, "$\"{NAME}{n}\""),
        (
            false,
            PRODUCER,
            "$\"{large}{large}{n}{n}{n}{n}{n}{n}{n}{n}\"",
        ),
        // Without a value, there is no block, which is always better.
        (false, PRODUCER, "$\"{line}!\""),
        (false, PRODUCER, "$\"{entry.title}{line}\""),
        (false, PRODUCER, "$\"{rows[1]}!\""),
        (true, PRODUCER, "$\"{rows[i]}!\""),
        // The library has no function for it, which is no mistake.
        (false, "", "$\"{n}\""),
        (true, PRODUCER, "$\"{n}\""),
        // A cast is a buffer that the program asks for.
        (true, PRODUCER, "(str[20])(NAME + line)"),
    ] {
        assert_eq!(has_buffer(producer, string), is_buffer, "{string}");
    }
}
