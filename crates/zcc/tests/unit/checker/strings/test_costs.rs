//! Tests of the choice between a buffer and pieces.

use crate::checker::Checker;
use crate::checker::tests::build_program;
use crate::target::{POINTER_SIZE, StringNeeds, is_buffer_smaller};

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

/// Verify what is counted for each kind of piece. With a constant behind it,
/// the string goes to a buffer as long as the target finds it better.
#[test]
fn verify_needs() {
    // The characters of the piece, then the values and their bytes, and the
    // pieces that are written and the bytes of the longest one.
    for (piece, length, values, stored, written, longest) in [
        // Its address.
        ("{own}", 8, 1, POINTER_SIZE, 0, 0),
        ("{p->title}", 7, 1, POINTER_SIZE, 0, 0),
        ("{rows[i]}", 8, 1, POINTER_SIZE, 0, 0),
        ("{n}", 3, 1, 1, 1, 4),
        ("{w}", 5, 1, 2, 1, 6),
        ("{n}{w}", 8, 2, 3, 2, 6),
        ("{line,10}{n,2}", 12, 1, 1, 2, 11),
        // With a 0 behind it.
        ("{c}", 1, 1, 2, 0, 0),
        // The bytes of a result and of a copy are in the block.
        ("{wrap(line)}", 29, 1, 30, 0, 0),
        ("{own}{read(own)}", 11, 2, 10, 1, 4),
        ("{(str[5])line}", 4, 1, 5, 0, 0),
        ("{entry}", 8, 0, 0, 1, 9),
        // A struct as a result is somewhere, whatever happens.
        ("{make()}", 8, 1, 0, 1, 9),
    ] {
        let is_better = |count: &usize| {
            is_buffer_smaller(&StringNeeds {
                size: length + *count as i64 + 1,
                values,
                stored,
                written,
                longest,
            })
        };
        let limit = (1..200).take_while(is_better).last().unwrap();
        for (count, expected) in [(limit, true), (limit + 1, false)] {
            let string = format!("$\"{piece}{}\"", "x".repeat(count));
            let found = has_buffer(PRODUCER, &string);
            assert_eq!(found, expected, "{piece} and {count} characters");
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
