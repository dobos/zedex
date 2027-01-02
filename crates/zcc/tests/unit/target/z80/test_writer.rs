//! Tests of the writer. `zasm` has to accept what it writes.

use std::path::PathBuf;

use zasm::assembler::assemble;
use zasm::debug_file::build_debug_file;
use zasm::program::Program;

use super::*;
use crate::lowering::tests::translate_file;

/// A section for all that says nothing else.
const SECTION: &str = "[at(0x8000), size(0x1000), default] section PROGRAM;\n";

/// Write a source that has a section already, without the first line.
///
/// # Arguments
/// * `source` - The source, without a section.
///
/// # Returns
/// The text for the assembler.
fn write_source(source: &str) -> String {
    let program = translate_file(&format!("{SECTION}{source}"));
    let text =
        write_program(&program, true).unwrap_or_else(|f| panic!("{f:?}"));
    text.split_once('\n').unwrap().1.to_string()
}

/// Assemble a text.
///
/// # Arguments
/// * `text` - The text.
///
/// # Returns
/// The program.
fn assemble_text(text: &str) -> Program {
    let read_file = |_: &Path| Ok(text.as_bytes().to_vec());
    let result = assemble(Path::new("test.asm"), &read_file);
    result.unwrap_or_else(|errors| panic!("{errors:?}\n{text}"))
}

/// List what is wrong with a program.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// The number of the line and the text for each mistake, and for each gap.
fn list_faults(source: &str) -> Vec<(usize, String)> {
    let faults = write_program(&translate_file(source), true).unwrap_err();
    let faults = faults.into_iter().map(|fault| match fault {
        Fault::Gap(gap) => (gap.place.line, gap.text.to_string()),
        Fault::Code(mistake) => panic!("{mistake:?}"),
        Fault::Mistake(source, problem) => {
            let kinds =
                [MessageKind::MissingPlace, MessageKind::MissingOperator];
            assert!(source == 0 && kinds.contains(&problem.kind));
            (problem.place.line, problem.text)
        }
    });
    faults.collect()
}

/// Verify the text of a whole program.
#[test]
fn verify_program() {
    let source = "u8 border = 2;\nvoid main() {\n    border = 4;\n}\n";
    let program = translate_file(&format!("{SECTION}{source}"));
    let path = find_whole_path(&program.paths[0]);
    let text = write_program(&program, true).unwrap();
    let expected = format!(
        "\
section PROGRAM, start = 0x8000, size = 0x1000

proc main
    line {0}, 3
    line {0}, 4
    ; store u8 4 at &border                   line 4
    LD A,4
    LD HL,border
    LD (HL),A
    ; return                                  line 4
    RET
end proc

border:
    byte 2

; For the debugger
debug_type 0, \"u8\"
debug_variable \"border\", 0, address, border
",
        write_path(&path)
    );
    assert_eq!(text.split_once("\n\n").unwrap().1, expected);
    let program = assemble_text(&text);
    assert_eq!(program.names["main"].value, 0x8000);
    // The debugger will find the line of the source.
    let mut origins =
        program.lines.iter().filter_map(|line| line.origin.as_ref());
    let last = origins.next_back().unwrap();
    assert_eq!(last, &(PathBuf::from(path), 4));
}

/// Verify that the debug file says where variables are, and from where on.
#[test]
fn verify_variables() {
    let source = "u16 total = 1;\nvoid main() {\n    u8 first = 5;\n    \
                  for (u8 round = 0; round < 3; round++) {\n        \
                  total += first;\n    }\n    total++;\n}\n";
    let program = translate_file(&format!("{SECTION}{source}"));
    let text = write_program(&program, true).unwrap();
    let debug_file = build_debug_file(&assemble_text(&text), false);
    let variables: Vec<Vec<&str>> = debug_file
        .lines()
        .filter(|line| line.starts_with("variable "))
        .map(|line| line.split(' ').collect())
        .collect();
    let read_number = |word| u32::from_str_radix(word, 16).unwrap();
    let find_range = |name| {
        let mut found = variables.iter().filter(|words| words[6] == name);
        let words = found.next().unwrap();
        assert_eq!(found.next(), None, "{debug_file}");
        let start = read_number(words[1]);
        (words[4], start, start + read_number(words[2]))
    };
    let (home, first, end) = find_range("first");
    assert_eq!(home, "frame");
    let (home, round, round_end) = find_range("round");
    assert_eq!(home, "frame");
    assert!(first < round && round_end < end, "{debug_file}");
    assert_eq!(find_range("total"), ("address", 0, 0x10000));
    // Who does not ask for it, does not get it.
    let text = write_program(&program, false).unwrap();
    assert!(!text.contains("debug_"), "{text}");
}

/// Verify the start values of all kinds: they have to be the bytes that the
/// interpreter has, too.
#[test]
fn verify_data() {
    let text = write_source(
        "i8[3] small = { -1, 2 };\n\
         i16 large = -300;\n\
         u8[20] row = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, \
         16, 17, 18, 19, 20 };\n\
         u8* place = &row[3];\n\
         const char* message = \"Say \\\"a\\\\b\\\"\\n\";\n\
         u16 nothing;\n",
    );
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    for line in [
        "byte -1, 2",
        "space 1",
        "word -300",
        "byte 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16",
        "byte 17, 18, 19, 20",
        "word row+3",
        "word string_1",
        "text \"Say \", 34, \"a\", 92, \"b\", 34, 13",
        "space 2",
    ] {
        assert!(lines.contains(&line), "{line}\n{text}");
    }
    let program = assemble_text(&text);
    let get_address = |name: &str| program.names[name].value as usize - 0x8000;
    let bytes = &program.image.as_ref().unwrap().bytes;
    let start = get_address("string_1");
    assert_eq!(&bytes[start..start + 11], b"Say \"a\\b\"\r\0");
    let start = get_address("large");
    assert_eq!(bytes[start..start + 2], [0xD4, 0xFE]);
    let row = 0x8000 + get_address("row") as u16;
    let start = get_address("place");
    assert_eq!(bytes[start..start + 2], (row + 3).to_le_bytes());
}

/// Verify a constant that is a callback: a `CALL` stands in front of it.
#[test]
fn verify_callback_data() {
    const SOURCE: &str = "\
         function bool str_callback(u8 a, out const char* b);\n\
         bool get_str_ptr(const str a, u8 k, out const char* b) {\n\
         b = a; return k == 0; }\n\
         bool get_const_str_ptr(u8 k, out const char* b) {\n\
         b = \"\"; return false; }\n\
         void show(str_callback p) {}\n\
         void main() { show(\"Ada\"); }\n";
    let text = write_source(SOURCE);
    let program = assemble_text(&text);
    // The code belongs to its size.
    let steps = translate_file(SOURCE);
    let mut data = steps.data.iter().flatten();
    let found = data.find(|data| data.name == "string.2").unwrap();
    assert_eq!(found.size, 7);
    let get_address = |name: &str| program.names[name].value as u16;
    let start = usize::from(get_address("string_2") - 0x8000);
    let bytes = &program.image.as_ref().unwrap().bytes[start..start + 7];
    let [low, high] = get_address("get_const_str_ptr").to_le_bytes();
    assert_eq!(bytes, [0xCD, low, high, b'A', b'd', b'a', 0]);
}

/// Verify the code of a callback in the program, also for a string inside of
/// other data and outside of the program.
#[test]
fn verify_fixed_callbacks() {
    let text = write_source(
        "function bool str_callback(u8 a, out const char* b);\n\
         bool get_str_ptr(const str a, u8 k, out const char* b) {\n\
         b = a; return k == 0; }\n\
         str[3][5] rows; [at(0x5C00)] extern str[8] far;\n\
         void show(str_callback p) {}\n\
         void main() { show(rows[2]); show(far); show(rows[2]); }\n",
    );
    let program = assemble_text(&text);
    let get_address = |name: &str| program.names[name].value as u16;
    let [low, high] = get_address("get_str_ptr").to_le_bytes();
    let bytes = &program.image.as_ref().unwrap().bytes;
    for (name, address) in [
        ("callback_1", get_address("rows") + 10),
        ("callback_2", 0x5C00),
    ] {
        let start = usize::from(get_address(name) - 0x8000);
        let [first, second] = address.to_le_bytes();
        let expected = [0x21, first, second, 0xC3, low, high];
        assert_eq!(bytes[start..start + 6], expected, "{name}");
    }
    assert!(!program.names.contains_key("callback_3"));
}

/// Verify that a callback goes with the function that needs it, so two
/// functions only share one if they are in the same section.
#[test]
fn verify_callback_sections() {
    let source = format!(
        "{SECTION}[at(0x9000), size(0x100)] section OTHER;\n\
         function bool str_callback(u8 a, out const char* b);\n\
         bool get_str_ptr(const str a, u8 k, out const char* b) {{\n\
         b = a; return k == 0; }}\n\
         str[5] line; void show(str_callback p) {{}}\n\
         void f() {{ show(line); }}\n\
         [section(OTHER)] void g() {{ show(line); }}\n\
         void h() {{ show(line); }}\n"
    );
    let text = write_program(&translate_file(&source), true).unwrap();
    let (first, other) = text.split_once("section OTHER").unwrap();
    assert_eq!(first.matches("jp get_str_ptr").count(), 1, "{text}");
    assert_eq!(other.matches("jp get_str_ptr").count(), 1, "{text}");
}

/// Verify that all characters come out of the assembler as they went in.
#[test]
fn verify_characters() {
    let bytes: Vec<u8> = (0..=255).chain(0..=255).collect();
    let text = write_string(&bytes);
    let program = assemble_text(&format!("org 0x8000\n{text}"));
    assert_eq!(program.image.unwrap().bytes, bytes);
    assert!(text.lines().all(|line| line.len() < 250));
}

/// Verify names that the assembler does not allow, or that somebody else has.
#[test]
fn verify_names() {
    let text = write_source(
        "u8 a = 1;\n\
         u8 a_ = 2;\n\
         u8 low = 3;\n\
         u8 count_total = 4;\n\
         u8 PROGRAM = 5;\n\
         u8 count() { static u8 total = 6; total++; return total + a; }\n",
    );
    let program = assemble_text(&text);
    let bytes = &program.image.as_ref().unwrap().bytes;
    for (name, value) in [
        ("a__", 1),
        ("a_", 2),
        ("low_", 3),
        ("count_total", 4),
        ("PROGRAM", 5),
        ("count_total_", 6),
    ] {
        let address = program.names[name].value as usize - 0x8000;
        assert_eq!(bytes[address], value, "{name}\n{text}");
    }
    assert!(text.contains("section PROGRAM_, "), "{text}");
    assert!(text.contains("LD HL,a__\n"), "{text}");
}

/// Verify that words of the assembler can be names of variables, functions
/// and things outside of the program.
#[test]
fn verify_words() {
    let words = "org line section proc end text byte word space struct macro \
                 repeat include include_binary incbin export changes jump \
                 equ size file ld LD call db ds zero_text \
                 counted_text marked_text add nop halt af hl ix iy ixh nz \
                 po pe m p i r high low sizeof mod and or xor not shl shr";
    for word in words.split_whitespace() {
        // Some are words of ZC, too, or no names.
        let is_name = crate::lexer::read_tokens(word.as_bytes());
        let is_name = matches!(
            is_name.0.first().map(|token| &token.kind),
            Some(crate::lexer::TokenKind::Name(_))
        );
        if !is_name || word == "section" || word == "asm" {
            continue;
        }
        for source in [
            format!("u8 {word} = 1; u8 test() {{ return {word}; }}\n"),
            format!(
                "function void Test(); \
                 void {word}() {{ }} Test test = &{word};\n"
            ),
            format!(
                "[at(0x5C00)] extern u8 {word}; \
                 void test() {{ {word} = 1; }}\n"
            ),
        ] {
            assemble_text(&write_source(&source));
        }
    }
}

/// Verify that only what is used from outside is written.
#[test]
fn verify_externals() {
    let text = write_source(
        "[at(0x5C48)] extern u8 border;\n\
         [at(0x5C00)] extern u8 unused;\n\
         extern u8 nowhere;\n\
         [at(0x0D6B)] extern void clear();\n\
         function void Handler();\n\
         Handler handler = &clear;\n\
         void main() { border = 1; }\n",
    );
    let lines: Vec<_> = text.lines().take(3).collect();
    let expected = ["", "extern border = 0x5C48", "extern clear = 0x0D6B"];
    assert_eq!(lines, expected);
    let program = assemble_text(&text);
    let bytes = program.image.unwrap().bytes;
    assert_eq!(bytes[bytes.len() - 2..], [0x6B, 0x0D]);
}

/// Verify names in `asm` blocks: external ones get their address, changed ones
/// their new name.
#[test]
fn verify_assembly_names() {
    let text = write_source(
        "[at(0x5C48)] extern u8 border;\n\
         [at(0x5C00)] extern u8 unused;\n\
         [at(0x0D6B)] extern void clear();\n\
         u8 low;\n\
         naked void go() { asm {\n JP clear ; unused\n } }\n\
         void main() { static u8 total; asm {\n\
         LD HL,(border)\n LD (total),A\n CALL go\n } }\n",
    );
    let lines: Vec<_> = text.lines().take(3).collect();
    let expected = ["", "extern border = 0x5C48", "extern clear = 0x0D6B"];
    assert_eq!(lines, expected);
    for expected in ["LD (main_total),A", "CALL go", "JP clear ; unused"] {
        assert!(text.contains(expected), "{text}");
    }
    assemble_text(&text);
}

/// Verify that lines of `asm` blocks are found in the source, and no others.
#[test]
fn verify_assembly_sources() {
    let source = "void f(u8 a) {\n    a++; asm { LD B,1 }\n\
                  [destroys(C)]\n    asm\n    {\n\n LD C,2\n LD D,3 }\n}\n\
                  naked void main() { asm { LD E,4\n RET } }";
    let program = translate_file(&format!("{SECTION}{source}"));
    for has_variables in [false, true] {
        let text = write_program(&program, has_variables).unwrap();
        let found: Vec<_> = (1..)
            .zip(text.lines())
            // The assembler never finds a mistake in the others.
            .filter(|(_, line)| !line.contains([';', '"']))
            .filter_map(|(number, line)| {
                let (path, place) =
                    find_assembly_source(&program, &text, number)?;
                assert_eq!(path, program.paths[0]);
                // The section is in front of the first line.
                let first = SECTION.matches('\n').count();
                Some((line.trim().to_string(), place - first))
            })
            .collect();
        let expected = [
            ("LD B,1", 2),
            ("LD C,2", 7),
            ("LD D,3", 8),
            ("LD E,4", 10),
            ("RET", 11),
        ];
        let expected = expected.map(|(text, line)| (text.to_string(), line));
        assert_eq!(found, expected, "{text}");
    }
}

/// Verify that `naked inline` functions become macros, also with the name of an
/// instruction, and only those that are used.
#[test]
fn verify_insertions() {
    let text = write_source(
        "naked inline void halt() { asm { HALT } }\n\
         naked inline void unused() { asm { NOP } }\n\
         [destroys(B)] naked inline void wait([register(B)] u8 rounds) {\n\
         asm {\n .next: DJNZ .next\n } }\n\
         void main() { halt(); wait(2); wait(3); halt(); }\n",
    );
    assert!(!text.contains("unused"), "{text}");
    assert_eq!(text.matches("DJNZ").count(), 1);
    // The lines of main go on behind each macro.
    let parts: Vec<_> = text.split("    inline_").skip(1).collect();
    assert_eq!(parts.len(), 4);
    for part in parts {
        let next = part.lines().nth(1).unwrap();
        assert!(
            next.starts_with("    line ") && next.ends_with(", 8"),
            "{text}"
        );
    }
    let bytes = assemble_text(&text).image.unwrap().bytes;
    let expected = [0x76, 6, 2, 0x10, 0xFE, 6, 3, 0x10, 0xFE, 0x76, 0xC9];
    assert_eq!(bytes, expected);
}

/// Verify operators whose functions are inserted, and functions whose address
/// the compiler needs.
#[test]
fn verify_inserted_operators() {
    let text = write_source(
        "[destroys(AF)] naked inline u8 multiply_u8([register(A)] u8 left,\n\
         [register(L)] u8 right) { asm { SUB L } }\n\
         u8 main(u8 a, u8 b) { return a * b; }\n",
    );
    assert!(text.contains("    inline_multiply_u8\n"), "{text}");
    assert!(!text.contains("CALL"), "{text}");
    assemble_text(&text);
    let source = "function bool str_callback(u8 number, out const char* text); \
         [returns(CARRY)] naked inline bool get_str_ptr( \
         [register(HL)] const str text, [register(E)] u8 number, \
         [register(DE)] out const char* piece) { asm { NOP } } \
         void show(str_callback text) { } \
         void main(const str a) { show(a); }";
    let program = translate_file(&format!("{SECTION}{source}"));
    let faults = write_program(&program, false).unwrap_err();
    assert!(faults.iter().any(|fault| matches!(fault,
        Fault::Mistake(0, problem)
            if problem.kind == MessageKind::InlineAddress)));
}

/// Verify that everything goes to its section, and that an empty one is left
/// out.
#[test]
fn verify_sections() {
    let text = write_source(
        "[at(0xA000), size(0x100)] section TABLES;\n\
         [at(0xB000), size(0x100)] section EMPTY;\n\
         [at(0xC000), size(0x100), file(\"a.bin\")] section LEVEL;\n\
         [section(TABLES)] const u8[2] table = { 1, 2 };\n\
         [section(LEVEL)] const char* get_name() { return \"Moon\"; }\n\
         u8 main() { return table[1]; }\n",
    );
    assert!(!text.contains("EMPTY"));
    let program = assemble_text(&text);
    assert_eq!(program.names["main"].value, 0x8000);
    assert_eq!(program.names["table"].value, 0xA000);
    // A text goes with its function.
    assert_eq!(program.parts.len(), 1);
    assert_eq!(program.parts[0].file, "a.bin");
    assert!(program.parts[0].image.bytes.ends_with(b"Moon\0"));
}

/// Verify that all goes around what has a fixed address.
#[test]
fn verify_fixed_addresses() {
    let text = write_source(
        "[at(0x8000)] naked void start() { asm { JP main } }\n\
         [at(0x8006)] naked void tick() { asm { RET } }\n\
         [at(0x8004)] const u8[1] LIMITS = { 4 };\n\
         u8 small; u16 pair = 5;\n\
         void main() { small = LIMITS[0]; }\n",
    );
    let program = assemble_text(&text);
    for (name, address) in [
        ("start", 0x8000),
        ("LIMITS", 0x8004),
        ("tick", 0x8006),
        ("main", 0x8007),
        // The gaps in front are large enough for one byte each.
        ("small", 0x8003),
    ] {
        assert_eq!(program.names[name].value, address, "{name}\n{text}");
    }
    let image = program.image.unwrap();
    assert_eq!((image.start, image.bytes[4]), (0x8000, 4));
    // Without a fixed address, nothing is different.
    assert!(!write_source("void main() { }").contains("place"));
    let faults = list_faults(&format!(
        "{SECTION}[at(0x1000)] u8 a;\n[at(0x1000)] void f() {{ }}\n"
    ));
    assert_eq!(faults.len(), 2);
    for (_, text) in faults {
        assert!(text.starts_with("0x1000 is in no section"), "{text}");
    }
}

/// Verify where constant lists of functions go.
#[test]
fn verify_local_constants() {
    let function = "u8 f(u8 a) { const u8[2] LIST = { 7, 8 }; \
        return LIST[a]; }";
    let text = write_source(function);
    assert!(text.contains("7, 8"), "{text}");
    assemble_text(&text);
    // It goes with the function, not to the default section.
    let source = format!(
        "{SECTION}[at(0x9000), size(0x100)] section OTHER;\n\
         [section(OTHER)] {function}"
    );
    let text = write_program(&translate_file(&source), true).unwrap();
    let other = text.split_once("section OTHER").unwrap().1;
    assert!(other.contains("7, 8"), "{text}");
}

/// Verify the message for what has no section.
#[test]
fn verify_missing_places() {
    let faults = list_faults(
        "extern u8 border;\n\
         u8 count;\n\
         void main() { border = count; }\n",
    );
    let lines: Vec<_> = faults.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [3, 2, 1]);
    assert!(faults[0].1.starts_with("there is no section for main; "));
    assert!(faults[1].1.starts_with("there is no section for count; "));
    assert!(faults[2].1.starts_with("the program uses border, "));
    let faults =
        list_faults("extern void f();\nfunction void F();\nF g = &f;\n");
    assert_eq!(faults.len(), 2);
}

/// Verify what is not possible yet, all of it at once.
#[test]
fn verify_gaps() {
    let source = "u8 multiply(u8 x) { return x * x; }\n\
                  u8 divide(u8 x) { return x / 3; }\n";
    let faults = list_faults(&format!("{SECTION}{source}"));
    let lines: Vec<_> = faults.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [2, 3]);
}

/// Verify variables in an `extern` section: they have addresses, also fixed
/// ones, but no bytes.
#[test]
fn verify_external_section() {
    let ram = "[at(0xA000), size(0x1800)] extern section RAM;\n";
    let variables = "[section(RAM)] u8[0x1000] buffer;\n\
                     [section(RAM)] u16 zero = 0;\n\
                     [section(RAM)] str[4] label = \"\";\n\
                     [section(RAM)] u8[3] values = { 0, 0 };\n";
    let main = "void main() { zero = 1; buffer[2] = f(); }\n\
                u8 f() { [section(RAM)] static u8 count; return count; }\n";
    let text = write_source(&format!("{ram}{variables}{main}"));
    let program = assemble_text(&text);
    for (name, address) in [
        ("buffer", 0xA000),
        ("zero", 0xB000),
        ("label", 0xB002),
        ("values", 0xB006),
        ("f_count", 0xB009),
    ] {
        assert_eq!(program.names[name].value, address, "{name}\n{text}");
    }
    let image = program.image.unwrap();
    assert_eq!(image.start, 0x8000);
    assert!(image.bytes.len() < 200, "{}", image.bytes.len());
    // The address goes into the instructions.
    let source = format!(
        "{ram}[at(0xA001)] u8 fixed;\n[section(RAM)] u8[2] pair;\n\
         [section(RAM)] u8 small;\nvoid main() {{ fixed = pair[0]; }}\n"
    );
    let text = write_source(&source);
    let program = assemble_text(&text);
    let addresses =
        ["fixed", "pair", "small"].map(|name| program.names[name].value);
    assert_eq!(addresses, [0xA001, 0xA002, 0xA000], "{text}");
    let bytes = program.image.unwrap().bytes;
    assert!(bytes.windows(2).any(|pair| pair == [0x01, 0xA0]), "{text}");
    // Strings have to be stored somewhere.
    let source = format!("{ram}[section(RAM)] const char* message = \"Hi\";\n");
    let program = translate_file(&format!("{SECTION}{source}"));
    assert!(write_program(&program, true).is_ok());
    let faults = list_faults(&format!("use section RAM;\n{source}"));
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].1.contains("RAM, which is extern"), "{faults:?}");
}

/// Verify that functions of a library can be left out, but not if they have an
/// address: the hardware may need them.
#[test]
fn verify_optional_functions() {
    let source = "void free() { }\n[at(0x8038)] void fixed() { }\n";
    let mut program = translate_file(&format!("{SECTION}{source}"));
    for (is_library, expected) in [
        (false, ["\nproc free\n", "\nproc fixed\n"]),
        (true, ["\noptional proc free\n", "\nproc fixed\n"]),
    ] {
        if is_library {
            program.libraries.insert(0);
        }
        let text = write_program(&program, false).unwrap();
        for line in expected {
            assert!(text.contains(line), "{line}: {text}");
        }
    }
}

/// Verify paths with characters that have a meaning in a text.
#[test]
fn verify_paths() {
    assert_eq!(write_path("a b.zc"), "\"a b.zc\"");
    let path = "C:\\new\\\"é\".zc";
    let quoted = write_path(path);
    assert_eq!(quoted, "\"C:\\\\new\\\\\\\"\\xC3\\xA9\\\".zc\"");
    let program = assemble_text(&format!("line {quoted}, 7\norg 0\nNOP\n"));
    let origin = program.lines.last().unwrap().origin.as_ref().unwrap();
    assert_eq!(origin, &(PathBuf::from(path), 7));
}

/// Verify that only a function called `main` starts a tape.
#[test]
fn verify_start() {
    assert_eq!(find_start(&translate_file("void main() { }")), None);
    for source in ["void start() { }", "u8 main;"] {
        let fault = find_start(&translate_file(source)).unwrap();
        let Fault::Mistake(0, problem) = fault else {
            panic!("{fault:?}");
        };
        assert_eq!(problem.kind, MessageKind::MissingStart);
    }
}
