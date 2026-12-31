//! Tests of the module `variables`.

use super::*;
use crate::debug::symbols::SymbolTable;
use crate::machine::Machine;
use crate::memory::Memory;

/// Variables of a routine at 8000, whose frame is at 9000.
///
/// `Ball { u8 x; i16 speed; Ball* next; }` stands three times in `balls`.
const DEBUG_FILE: &str = "\
zasm-debug 1
area A000 40 data
label 8000 main
label A000 balls
type 0 array 1 3
type 1 struct 5 Ball 0:2:x 1:3:speed 3:4:next
type 2 u8
type 3 i16
type 4 pointer 1
type 5 pointer 6
type 6 char
type 7 array 6 6
type 8 bool
type 9 i8
type 10 pointer 11
type 11 void
type 12 array 2 20
type 13 array 2 0
type 14 function
type 15 array 7 2
type 16 string 6 6
type 17 string 6 0
type 18 string_address 6
type 19 array 16 2
type 20 struct 7 Entry 0:16:title 6:2:score
variable 8002 10 2 frame -1 index
variable 8002 10 4 frame -3 ball
variable 8002 10 13 reference -5 list
variable 8002 10 9 frame -6 title
variable 8010 2 2 frame -1 later
variable 8020 4 17 reference -8 line
variable 8020 4 2 frame -9 line.size
variable 8020 4 16 address A00F full
variable 8020 4 18 address A031 name
variable 8020 4 19 address A00F rows
variable 8020 4 20 address A00F entry
variable 8022 2 17 reference -8 lost
variable 0000 10000 0 address A000 balls
variable 0000 10000 7 address A00F title
variable 0000 10000 5 address A031 message
variable 0000 10000 8 address A017 is_ready
variable 0000 10000 6 address A018 letter
variable 0000 10000 10 address A019 place
variable 0000 10000 12 address A01B row
variable 0000 10000 14 address A02F handler
variable 0000 10000 15 address A00F names
";

/// Build a debugger that has stopped in the routine.
///
/// # Returns
/// The debugger.
fn build_debugger() -> Debugger {
    let mut machine = Machine::new(1_000_000);
    machine.set_line_end(b'\r');
    machine
        .add_memory_at(0, Memory::create_ram("ram", 0x10000))
        .unwrap();
    machine.cpu.registers.pc = 0x8002;
    machine.cpu.registers.ix = 0x9000;
    let mut poke = |address: u16, bytes: &[u8]| {
        for (offset, &byte) in bytes.iter().enumerate() {
            assert!(machine.poke_memory(address + offset as u16, byte));
        }
    };
    // The size of `line` and its address.
    poke(0x8FF7, &[5, 0x00, 0xB0]);
    poke(0xB000, b"Moon\0other");
    // From the lowest: title, list, ball, index.
    poke(0x8FFA, &[0xFF, 0x1B, 0xA0, 0x05, 0xA0, 2]);
    // The next one of the second ball is the first one.
    poke(0xA000, &[1, 2, 0, 0, 0, 5, 0xFE, 0xFF, 0x00, 0xA0]);
    poke(0xA00F, b"a\"\r\x01\\!");
    poke(0xA017, &[1, b'A', 0x00, 0x80, 10, 11, 12, 13]);
    poke(0xA02F, &[0x00, 0x80, 0x0F, 0xA0]);
    let mut debugger = Debugger::new(machine);
    let table = SymbolTable::from_text(DEBUG_FILE).unwrap();
    debugger.symbols.add_table("test", table, None);
    debugger
}

/// Verify the values of expressions.
#[test]
fn verify_values() {
    let debugger = build_debugger();
    let reader = ObjectReader::new(&debugger, 0);
    let row = "{ 10, 11, 12, 13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, \
               ... 20 in all }";
    let text = "\"a\\\"\\n\\x01\\\\!\"";
    for (expression, expected) in [
        ("index", "2 (0x02)"),
        ("ball", "0xA005 balls+5"),
        ("*ball", "{ x = 5, speed = -2, next = 0xA000 balls }"),
        ("ball->speed", "-2 (0xFFFE)"),
        (" ( * ball ) . x ", "5 (0x05)"),
        ("ball->next->x", "1 (0x01)"),
        ("*ball->next", "{ x = 1, speed = 2, next = 0x0000 }"),
        ("ball[-1].x", "1 (0x01)"),
        ("balls[1].x", "5 (0x05)"),
        ("balls[index].next", "0x0000"),
        ("balls[0x1].next->speed", "2 (0x0002)"),
        ("list", "at 0xA01B"),
        ("list[index]", "12 (0x0C)"),
        ("list[*list]", "0 (0x00)"),
        // The local one hides the global one.
        ("title", "-1 (0xFF)"),
        ("names", &format!("{{ {text}, \"\" }}")),
        ("message", &format!("0xA00F balls+F {text}")),
        ("message[5]", "'!' (33)"),
        ("message[2]", "(13)"),
        ("is_ready", "true"),
        ("letter", "'A' (65)"),
        ("place", "0x8000 main"),
        ("handler", "0x8000 main"),
        ("row", row),
    ] {
        let value =
            reader.format_value(reader.find_object(expression).unwrap());
        assert_eq!(value, expected, "{expression}");
    }
}

/// Verify what is wrong with other expressions.
#[test]
fn verify_mistakes() {
    let debugger = build_debugger();
    let reader = ObjectReader::new(&debugger, 0);
    let brackets = format!("{}index", "(".repeat(5000));
    for (expression, expected) in [
        ("", "a variable is missing"),
        ("other", "no variable other is known here"),
        ("later", "no variable later is known here"),
        ("index index", "index is not expected here"),
        ("balls[3]", "there is no element 3, only 0 to 2"),
        ("balls[-1]", "there is no element -1, only 0 to 2"),
        ("balls[ball]", "a Ball* cannot be an index"),
        ("balls[1a]", "1a is not an index"),
        ("balls[70000]", "70000 is not an index"),
        ("balls[-index]", "only a number can follow a -"),
        ("balls[1", "] is missing"),
        ("balls.x", "a Ball[3] is no struct"),
        ("ball.x", "a Ball* is a pointer, use ->x"),
        ("ball->y", "Ball has no field y"),
        ("*index", "a u8 is no pointer and no array"),
        ("*place", "nobody knows what is there"),
        (&brackets, "there are too many brackets"),
    ] {
        let value = reader.find_object(expression);
        assert_eq!(value, Err(expected.to_string()), "{expression}");
    }
}

/// Verify the lists of variables, and that each place has its own.
#[test]
fn verify_lists() {
    let mut debugger = build_debugger();
    let list_names = |debugger: &Debugger, is_global: bool| {
        let reader = ObjectReader::new(debugger, 0);
        let variables = if is_global {
            reader.list_globals()
        } else {
            reader.list_locals()
        };
        let names = variables.iter().map(|variable| {
            let kind = reader.describe_type(variable.object);
            format!("{kind} {}", variable.name)
        });
        names.collect::<Vec<_>>().join(", ")
    };
    let locals = "u8 index, Ball* ball, u8[] list, i8 title";
    assert_eq!(list_names(&debugger, false), locals);
    let globals = "Ball[3] balls, char[6] title, char* message, \
                   bool is_ready, char letter, void* place, u8[20] row, \
                   function handler, char[2][6] names";
    assert_eq!(list_names(&debugger, true), globals);
    for (address, expected) in [
        (0x8000, ""),
        (
            0x8010,
            "u8 index, Ball* ball, u8[] list, i8 title, u8 later",
        ),
        (0x8012, ""),
    ] {
        debugger.get_machine_mut().cpu.registers.pc = address;
        assert_eq!(list_names(&debugger, false), expected, "{address:04X}");
    }
}

/// Verify that strings are shown as the source writes them, and that nothing
/// is shown that is behind their space.
#[test]
fn verify_strings() {
    let mut debugger = build_debugger();
    debugger.get_machine_mut().cpu.registers.pc = 0x8020;
    let text = "\"a\\\"\\n\\x01\\\\!\"";
    let reader = ObjectReader::new(&debugger, 0);
    let names = reader.list_locals().into_iter().map(|part| part.name);
    // `line.size` is a variable of the compiler.
    let names: Vec<_> = names.collect();
    assert_eq!(names, ["line", "full", "name", "rows", "entry"]);
    for (expression, kind, expected) in [
        ("line", "str[5]", "\"Moon\""),
        ("line[4]", "char", "(0)"),
        ("*line", "char", "'M' (77)"),
        // This one has no 0 at its end.
        ("full", "str[6]", text),
        ("full[5]", "char", "'!' (33)"),
        ("name", "const str", &format!("0xA00F balls+F {text}")),
        ("name[0]", "char", "'a' (97)"),
        ("rows", "str[2][6]", &format!("{{ {text}, \"\" }}")),
        ("rows[0]", "str[6]", text),
        ("rows[1][0]", "char", "(0)"),
        (
            "entry",
            "Entry",
            &format!("{{ title = {text}, score = 0 }}"),
        ),
        ("entry.title", "str[6]", text),
    ] {
        let object = reader.find_object(expression).unwrap();
        assert_eq!(reader.describe_type(object), kind, "{expression}");
        assert_eq!(reader.format_value(object), expected, "{expression}");
    }
    for (expression, expected) in [
        ("line[5]", "there is no element 5, only 0 to 4"),
        ("line[-1]", "there is no element -1, only 0 to 4"),
        ("full[6]", "there is no element 6, only 0 to 5"),
        ("line.size", "a str[5] is no struct"),
    ] {
        let found = reader.find_object(expression);
        assert_eq!(found, Err(expected.to_string()), "{expression}");
    }
    for (expression, count, last) in [
        ("line", Some(5), "line[4]"),
        ("full", Some(6), "full[5]"),
        ("rows", Some(2), "rows[1]"),
        ("name", None, "*name"),
    ] {
        let object = reader.find_object(expression).unwrap();
        assert_eq!(reader.count_elements(object), count, "{expression}");
        let parts = reader.list_parts(object, expression, 0..99);
        assert_eq!(parts.len(), count.unwrap_or(1), "{expression}");
        assert_eq!(parts.last().unwrap().expression, last);
    }

    // The size counts, and not only the 0.
    debugger.get_machine_mut().poke_memory(0x8FF7, 3);
    let reader = ObjectReader::new(&debugger, 0);
    let line = reader.find_object("line").unwrap();
    assert_eq!(reader.describe_type(line), "str[3]");
    assert_eq!(reader.format_value(line), "\"Moo\"");

    // A file without the size still shows the string up to its 0.
    debugger.get_machine_mut().cpu.registers.pc = 0x8022;
    let reader = ObjectReader::new(&debugger, 0);
    let lost = reader.find_object("lost").unwrap();
    assert_eq!(reader.describe_type(lost), "str");
    assert_eq!(reader.format_value(lost), "\"Moon\"");
}

/// Verify new values for whole strings.
#[test]
fn verify_changed_strings() {
    let mut debugger = build_debugger();
    debugger.get_machine_mut().cpu.registers.pc = 0x8020;
    let mut change = |expression: &str, value: &str| {
        let reader = ObjectReader::new(&debugger, 0);
        let object = reader.find_object(expression).unwrap();
        write_object(&mut debugger, 0, object, value)
    };
    // What is shown can be entered again.
    for (expression, value) in [
        ("line", "\"Mars\""),
        ("line", "\"\""),
        ("line", "\"a  b\""),
        ("full", "\"\\\"\\\\\\n\\x7F \""),
        ("rows[1]", "\"three\""),
        ("entry.title", "\"Grace\""),
    ] {
        assert_eq!(change(expression, value), Ok(value.to_string()));
    }
    assert_eq!(change("full", " \"\\'\\x41\" "), Ok("\"'A\"".to_string()));
    let escape = "behind a \\ only n, \", ', \\ and x with two hexadecimal \
                  digits have a meaning";
    for (expression, value, expected) in [
        (
            "line",
            "\"Venus\"",
            "\"Venus\" needs 6 bytes with the 0 at its end, but a str[5] \
             has 5",
        ),
        ("line", "Mars", "Mars is no str[5]: it has to be in quotes"),
        (
            "line",
            "\"Mars",
            "\"Mars is no str[5]: the quote at its end is missing",
        ),
        (
            "line",
            "\"a\" b",
            "\"a\" b is no str[5]: b is not expected here",
        ),
        (
            "line",
            "\"a\"...",
            "\"a\"... is no str[5]: it was not shown to its end, so the rest \
             would be lost; without the ... it is accepted",
        ),
        (
            "line",
            "\"\u{e9}\"",
            "\"\u{e9}\" is no str[5]: \u{e9} is not ASCII, use \\x and its \
             code",
        ),
        (
            "line",
            "\"a\\x00\"",
            "\"a\\x00\" is no str[5]: a 0 would end it",
        ),
        (
            "line",
            "\"\\x4\"",
            &format!("\"\\x4\" is no str[5]: {escape}"),
        ),
        ("lost", "\"a\"", "nobody knows how much space is there"),
        (
            "name",
            "0xA00F balls+F \"other\"",
            "only the address can be changed here, not the characters behind \
             it",
        ),
    ] {
        let place = if expression == "lost" { 0x8022 } else { 0x8020 };
        debugger.get_machine_mut().cpu.registers.pc = place;
        let reader = ObjectReader::new(&debugger, 0);
        let object = reader.find_object(expression).unwrap();
        let shown = write_object(&mut debugger, 0, object, value);
        assert_eq!(shown, Err(expected.to_string()), "{value}");
    }
    // Mistakes change nothing, and nothing behind the strings has changed.
    let machine = debugger.get_machine();
    let read_bytes = |start: u16, size: u16| -> Vec<u8> {
        (start..start + size)
            .map(|address| machine.peek_memory(address))
            .collect()
    };
    assert_eq!(read_bytes(0xB000, 10), b"a  b\0other");
    assert_eq!(read_bytes(0xA00F, 7), b"'A\0ce\0t");
    assert_eq!(read_bytes(0xA01B, 1), [10]);

    // A new address is right with the old characters behind it.
    debugger.get_machine_mut().cpu.registers.pc = 0x8020;
    let reader = ObjectReader::new(&debugger, 0);
    let name = reader.find_object("name").unwrap();
    let value = "0xB000 balls+F \"'A\"";
    let shown = write_object(&mut debugger, 0, name, value).unwrap();
    assert!(shown.ends_with(" \"a  b\""), "{shown}");
}

/// Verify that a text without an end does not fill the screen.
#[test]
fn verify_long_text() {
    let mut debugger = build_debugger();
    for address in 0xB000..0xB100 {
        debugger.get_machine_mut().poke_memory(address, b'x');
    }
    debugger.get_machine_mut().poke_memory(0xA032, 0xB0);
    debugger.get_machine_mut().poke_memory(0xA031, 0x00);
    let reader = ObjectReader::new(&debugger, 0);
    let value = reader.format_value(reader.find_object("message").unwrap());
    assert!(
        value.ends_with(&format!(" \"{}\"...", "x".repeat(32))),
        "{value}"
    );
}

/// Verify what can be unfolded, and that each part has a right expression.
#[test]
fn verify_parts() {
    let debugger = build_debugger();
    let reader = ObjectReader::new(&debugger, 0);
    for (expression, expected) in [
        (
            "balls[1]",
            "x:balls[1].x speed:balls[1].speed next:balls[1].next",
        ),
        ("ball", "x:ball->x speed:ball->speed next:ball->next"),
        ("*ball", "x:(*ball).x speed:(*ball).speed next:(*ball).next"),
        ("balls", "[1]:balls[1] [2]:balls[2]"),
        ("names[0]", "[1]:names[0][1] [2]:names[0][2]"),
        ("message", "*message:*message"),
        // Nothing is known about these, or there is nothing.
        ("list", ""),
        ("place", ""),
        ("handler", ""),
        ("index", ""),
        ("balls[2].next", ""),
    ] {
        let object = reader.find_object(expression).unwrap();
        let parts = reader.list_parts(object, expression, 1..3);
        for part in &parts {
            let found = reader.find_object(&part.expression);
            assert_eq!(found, Ok(part.object), "{}", part.expression);
        }
        let parts: Vec<_> = parts
            .iter()
            .map(|part| format!("{}:{}", part.name, part.expression))
            .collect();
        assert_eq!(parts.join(" "), expected, "{expression}");
    }
}

/// Verify new values for all kinds of variables.
#[test]
fn verify_changes() {
    let mut debugger = build_debugger();
    for (expression, value, expected) in [
        ("index", "255", Ok("255 (0xFF)")),
        ("index", "'A'", Ok("65 (0x41)")),
        ("title", "-128", Ok("-128 (0x80)")),
        ("title", "128", Err("128 does not fit into a i8")),
        ("ball->speed", "-32768", Ok("-32768 (0x8000)")),
        ("ball->speed", "0x7FFF (1)", Ok("32767 (0x7FFF)")),
        ("letter", "'\\n'", Ok("(13)")),
        ("letter", "' '", Ok("' ' (32)")),
        ("letter", "x", Err("x is no value for a char")),
        ("letter", "'\\x7F'", Ok("(127)")),
        ("letter", "'\\''", Ok("''' (39)")),
        ("letter", "'\\0'", Ok("(0)")),
        ("letter", "'\\q'", Err("'\\q' is no value for a char")),
        ("is_ready", "false", Ok("false")),
        ("is_ready", "2", Err("2 does not fit into a bool")),
        ("place", "balls", Ok("0xA000 balls")),
        ("handler", "0x8000", Ok("0x8000 main")),
        ("row", "1", Err("a u8[20] cannot be changed as a whole")),
        ("index", "", Err(" is no value for a u8")),
    ] {
        let reader = ObjectReader::new(&debugger, 0);
        let object = reader.find_object(expression).unwrap();
        let shown = write_object(&mut debugger, 0, object, value);
        let shown = shown.as_deref().map_err(String::as_str);
        assert_eq!(shown, expected, "{expression} = {value}");
    }
    // Only its own bytes have changed.
    let reader = ObjectReader::new(&debugger, 0);
    let ball = reader.format_value(reader.find_object("*ball").unwrap());
    assert_eq!(ball, "{ x = 5, speed = 32767, next = 0xA000 balls }");
}
