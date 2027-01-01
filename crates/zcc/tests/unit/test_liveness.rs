//! Tests of the module `liveness`.

use super::*;
use crate::lowering::tests::translate_text;

/// Describe which temporary variables cannot share a place.
///
/// # Arguments
/// * `source` - The function.
///
/// # Returns
/// The pairs, such as `t1-t2`.
fn describe_conflicts(source: &str) -> String {
    let functions = translate_text(source);
    let function = functions[0].as_ref().unwrap();
    let conflicts = find_conflicts(function);
    let mut pairs = Vec::new();
    for (first, others) in conflicts.iter().enumerate() {
        for second in others.range(first + 1..) {
            assert!(conflicts[*second].contains(&first), "{source}");
            let [one, two] = [first, *second].map(|v| &function.variables[v]);
            if one.is_temporary && two.is_temporary {
                pairs.push(format!("{}-{}", one.name, two.name));
            }
        }
    }
    pairs.join(" ")
}

/// Verify values in one block: the example of the module and others.
#[test]
fn verify_steps() {
    for (source, expected) in [
        (
            "u8 f(u8 a, u8 b, u8 c, u8 d, u8 e) \
             { return (a + b) ^ (c + d) ^ e; }",
            "t1-t2",
        ),
        ("u8 f(u8 a) { return a + 1 + 2 + 3 + 4; }", ""),
        // t1 waits for all others.
        (
            "u8 f(u8 a, u8 b) { return (a + b) ^ ((a - b) ^ (a & b)); }",
            "t1-t2 t1-t3 t1-t4 t2-t3",
        ),
        // The value is not needed, but t2 is written in any case.
        ("u8 f(u8 a) { return a + 1 ^ a++; }", "t1-t2"),
    ] {
        assert_eq!(describe_conflicts(source), expected, "{source}");
    }
}

/// Verify a value that is needed behind other blocks, and around a loop.
#[test]
fn verify_blocks() {
    let source = "u8 f(u8 a, u8 b) { return (a + b) ^ (a > b ? a : b); }";
    let conflicts = describe_conflicts(source);
    // t1 is calculated before the branch and read behind it.
    assert_eq!(conflicts, "t1-t2");

    let functions = translate_text(
        "u8 f(u8 a) { u8 b = 1; u8 c = 0; \
         while (c < a) { c = b; b = a; } return c; }",
    );
    let function = functions[0].as_ref().unwrap();
    let conflicts = find_conflicts(function);
    let find = |name| {
        let mut variables = function.variables.iter();
        variables
            .position(|variable| variable.name == name)
            .unwrap()
    };
    // In the source, b is not read behind its last assignment. It is in the
    // next round.
    assert!(conflicts[find("b")].contains(&find("a")));
    assert!(conflicts[find("b")].contains(&find("c")));
}

/// Verify calls and `asm`, which can write more than one variable.
#[test]
fn verify_many_results() {
    let source = "u8 f(u8 a) { u8 b; u8 c = g(a, out b); \
                  return (b + a) ^ c; } extern u8 g(u8 a, out u8 b);";
    let functions = translate_text(source);
    let function = functions[0].as_ref().unwrap();
    let conflicts = find_conflicts(function);
    let calls = function.blocks[0].steps.iter().find_map(|step| {
        let StepKind::Call(call) = &step.kind else {
            return None;
        };
        Some(call.results.clone())
    });
    let results: Vec<_> = calls.unwrap().into_iter().flatten().collect();
    assert_eq!(results.len(), 2);
    assert!(conflicts[results[0]].contains(&results[1]));

    // Without asm, or if that does not name it, nobody needs b behind a = 2.
    for (text, is_needed) in [
        ("asm { NOP }", false),
        ("asm { INC (IX+a) }", false),
        ("asm { INC (IX+b) }", true),
    ] {
        let source =
            format!("u8 f(u8 a) {{ u8 b = 1; a = 2; {text} return a; }}");
        let functions = translate_text(&source);
        let conflicts = find_conflicts(functions[0].as_ref().unwrap());
        assert_eq!(conflicts[0].contains(&1), is_needed, "{text}");
    }
}
