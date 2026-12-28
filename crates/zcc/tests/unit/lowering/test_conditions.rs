//! Tests of conditions, loops and `switch`.

use crate::lowering::tests::translate_text;

/// Draw the blocks of a function.
///
/// # Arguments
/// * `body` - Its statements. They can use `a`, `b`, `c` and `d`.
///
/// # Returns
/// Each block in one line, without the lines of the source.
fn draw_blocks(body: &str) -> String {
    let source = format!("void f(u8 a, u8 b, bool c, bool d) {{ {body} }}");
    let functions = translate_text(&source);
    let text = functions[0].as_ref().unwrap().to_string();
    let (_, blocks) = text.split_once("start:\n").unwrap();
    let mut result = "start:".to_string();
    for line in blocks.lines() {
        let line = line.split("  line ").next().unwrap_or_default();
        if line.starts_with(' ') {
            let mark = if result.ends_with(':') { " " } else { "; " };
            result += mark;
            result += line.trim();
        } else {
            result += "\n";
            result += line;
        }
    }
    result
}

/// Verify that conditions are only jumps.
#[test]
fn verify_conditions() {
    for (condition, expected) in [
        ("a < b", "start: if a < b go to then, else end"),
        ("!(a < b)", "start: if a < b go to end, else then"),
        ("c", "start: if c != 0 go to then, else end"),
        ("(bool)a", "start: if a != 0 go to then, else end"),
        (
            "c && d",
            "start: if c != 0 go to and, else end\n\
             and: if d != 0 go to then, else end",
        ),
        (
            "c || d",
            "start: if c != 0 go to then, else or\n\
             or: if d != 0 go to then, else end",
        ),
        (
            "!(c || !d)",
            "start: if c != 0 go to end, else or\n\
             or: if d != 0 go to then, else end",
        ),
        (
            "c ? d : a == 1",
            "start: if c != 0 go to then, else else\n\
             then: if d != 0 go to then.2, else end\n\
             else: if a == 1 go to then.2, else end",
        ),
    ] {
        let name = if condition.contains('?') {
            "then.2"
        } else {
            "then"
        };
        let expected =
            format!("{expected}\n{name}: a = 1; go to end\nend: return");
        let found = draw_blocks(&format!("if ({condition}) {{ a = 1; }}"));
        assert_eq!(found, expected, "{condition}");
    }
}

/// Verify a chain of conditions.
#[test]
fn verify_branches() {
    let found = draw_blocks("if (c) a = 1; else if (d) a = 2; else a = 3;");
    let expected = "\
start: if c != 0 go to then, else else
then: a = 1; go to end
else: if d != 0 go to then.2, else else.2
then.2: a = 2; go to end
else.2: a = 3; go to end
end: return";
    assert_eq!(found, expected);
    // If both ways return, nothing follows.
    let found = draw_blocks("if (c) { return; } else { return; }");
    let expected = "\
start: if c != 0 go to then, else else
then: return
else: return";
    assert_eq!(found, expected);
}

/// Verify conditions whose value is needed.
#[test]
fn verify_values() {
    let expected = "\
start: if c != 0 go to and, else false
and: if d != 0 go to true, else false
true: c = 1; go to end
false: c = 0; go to end
end: return";
    assert_eq!(draw_blocks("c = c && d;"), expected);
    let expected = "\
start: if c != 0 go to then, else else
then: a = b + 1; go to end
else: a = 5; go to end
end: return";
    assert_eq!(draw_blocks("a = c ? b + 1 : 5;"), expected);
    // The old value is saved, even if only one way changes it.
    let expected = "\
start: t1 = a; if c != 0 go to then, else else
then: t3 = a; a = a + 1; t2 = t3; go to end
else: t2 = 0; go to end
end: b = t1 + t2; return";
    assert_eq!(draw_blocks("b = a + (c ? a++ : 0);"), expected);
}

/// Verify the loops.
#[test]
fn verify_loops() {
    for (body, expected) in [
        (
            "while (c) { a++; }",
            "start: go to test\nbody: a = a + 1; go to test\n\
             test: if c != 0 go to body, else end\nend: return",
        ),
        (
            "do { a++; } while (c);",
            "start: go to body\nbody: a = a + 1; go to test\n\
             test: if c != 0 go to body, else end\nend: return",
        ),
        (
            "for (a = 0; a < 9; a++) { if (c) continue; break; }",
            "start: a = 0; go to test\nbody: if c != 0 go to then, else end\n\
             then: go to next\nend: go to end.2\n\
             next: a = a + 1; go to test\n\
             test: if a < 9 go to body, else end.2\nend.2: return",
        ),
        (
            "while (true) { a++; }",
            "start: go to body\nbody: a = a + 1; go to body",
        ),
        (
            "while (true) {} a++;",
            "start: go to body\nbody: go to body",
        ),
        (
            "while (false) { a++; }",
            "start: go to test\ntest: go to end\nend: return",
        ),
        (
            "do { return; } while (c); a++;",
            "start: go to body\nbody: return",
        ),
    ] {
        assert_eq!(draw_blocks(body), expected, "{body}");
    }
}

/// Verify `switch`, with a jump out of a loop in it.
#[test]
fn verify_cases() {
    let found = draw_blocks(
        "while (c) { switch (a) { case 1: continue; case 2, 3: goto case 5; \
         case 4: case 5: b = 1; break; default: goto case 1; } b = 2; }",
    );
    let expected = "\
start: go to test
body: switch a; 1: go to case 1; 2: go to case 2; 3: go to case 2; \
4: go to case 4; 5: go to case 5; else go to default
case 1: go to test
case 2: go to case 5
case 4: go to case 5
case 5: b = 1; go to end
default: go to case 1
end: b = 2; go to test
test: if c != 0 go to body, else end.2
end.2: return";
    assert_eq!(found, expected);
    // Without a default, the others go on behind it.
    let found = draw_blocks(
        "switch (c) { case true: a = 1; break; case false: a = 2; break; }",
    );
    let expected = "\
start: switch c; 1: go to case 1; 0: go to case 0; else go to end
case 1: a = 1; go to end
case 0: a = 2; go to end
end: return";
    assert_eq!(found, expected);
}
