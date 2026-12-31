//! Types on the keyboard and enters BASIC lines into the original ROM.

use crate::target::platform::spectrum::spectrum48::{
    get_path, read_png, run_commands,
};

/// Verify that the ROM executes a BASIC line that was typed.
#[test]
fn verify_typed_program() {
    // The ROM turns B into BORDER and P into PRINT.
    let (lines, output) =
        run_commands("typed.png", "type b2:p7*6\npress enter\ndevices");
    assert_eq!(lines[0].trim_end(), "42");
    assert_eq!(lines[23].trim_end(), "0 OK, 0:2");
    assert!(output.contains("register ula.border: 2\n"));
    assert_eq!(read_png(&get_path("typed.png")).pixels[0], 2);
}

/// Verify every character that has a key, and repeated characters.
#[test]
fn verify_all_characters() {
    let text = "abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ  \
                0011223344 56789 !@#$%&'()_<>;-+=:?/*,.";
    let commands = format!("type p\"{text}\"\npress enter");
    let (lines, _) = run_commands("characters.png", &commands);
    let shown = lines[..5].concat();
    assert_eq!(shown.trim_end(), text);
}

/// Verify symbols of the extended mode and Enter within a text.
#[test]
fn verify_escapes() {
    let commands = "type p\"[]{}~|\\\\\u{a9}\"\\np1\\n\ntype a\\b";
    let (lines, output) = run_commands("escapes.png", commands);
    assert_eq!(lines[0].trim_end(), "[]{}~|\\(c)");
    assert_eq!(lines[1].trim_end(), "1");
    assert!(output.contains("! write \\\\ for a backslash\n"));
}

/// Verify that every keyword is entered as itself.
#[test]
fn verify_keywords() {
    // The ROM rejects these lines, so they stay in the editor.
    let commands = "NEW: BORDER: CONTINUE: DIM: FOR: GO TO: GO SUB: \
         INPUT: LOAD: LIST: LET: PAUSE: NEXT: POKE: PRINT: PLOT: RUN: SAVE: \
         RANDOMIZE: IF: CLS: DRAW: CLEAR: RETURN: COPY";
    let others = "PRINT STOP STEP >= TO THEN: PRINT AT <= NOT OR <> AND \
         READ BIN LPRINT DATA TAN SGN ABS SQR CODE VAL LEN USR PI INKEY$ \
         PEEK TAB SIN INT RESTORE RND CHR$ LLIST COS EXP STR$ LN BRIGHT \
         PAPER ATN CIRCLE IN VAL$ SCREEN$ ATTR INVERSE OVER OUT ASN VERIFY \
         MERGE FLASH ACS INK BEEP FORMAT DEF FN FN LINE OPEN # CLOSE # MOVE \
         ERASE POINT CAT: REM Quite PRINT";
    for (name, line) in [("commands.png", commands), ("others.png", others)] {
        let (lines, output) = run_commands(name, &format!("basic {line}"));
        assert!(output.contains("! syntax error"), "{output}");
        let shown = lines[2..].concat().replace([' ', '?'], "");
        // The last character is the cursor.
        let expected = line.replace(' ', "") + "L";
        assert!(shown.ends_with(&expected), "{shown}");
    }
}

/// Verify a program, correction of an error, and input.
#[test]
fn verify_basic_program() {
    let (lines, output) = run_commands(
        "program.png",
        "press shift 2\nbasic 10 FOR n=1 TO 3: PRINT n;\" TO  \";: NEXT n\n\
         basic 20 PRIN\nbasic 20 INPUT a$: PRINT a$: IF a$=\"Ab\" THEN STOP\n\
         basic RUN\nbasic Ab\nbasic print 1\nbasic LET a=LET",
    );
    assert_eq!(lines[0].trim_end(), "1 TO  2 TO  3 TO  Ab");
    let message = "! the ROM expects a command here; not entered: ";
    assert!(output.contains(&format!("{message}PRIN\n")));
    assert!(output.contains(&format!("{message}print 1\n")));
    assert!(output.contains("no command here; not entered: LET\n"));
}

/// Verify that a running program and another ROM are reported.
#[test]
fn verify_basic_errors() {
    let (_, output) = run_commands(
        "errors.png",
        "basic 10 GOTO 10\nbasic RUN\nbasic RUN\npoke 15DE 0\nbasic RUN",
    );
    assert!(output.contains("entered, the program is still running\n"));
    assert!(output.contains("! the ROM does not wait for input\n"));
    assert!(output.contains("! basic needs the original 48K ROM"));
}

/// Verify Backspace, a held key at a breakpoint, and unknown keys.
#[test]
fn verify_single_keys() {
    let (lines, output) = run_commands(
        "keys.png",
        "type p12\npress backspace\npress enter\ntype a\u{e4}\npress foo\n\
         break 028E\npress a\ndelete all\ndisassemble 0\nrelease",
    );
    assert_eq!(lines[0].trim_end(), "1");
    assert!(output.contains("! this machine has no key for \u{e4}\n"));
    assert!(output.contains("! there is no key foo\n"));
    assert!(output.contains("keys may still be pressed"));
    assert!(output.contains("all keys released\n"));
}
