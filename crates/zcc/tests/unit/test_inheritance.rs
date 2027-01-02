//! Tests of what an override takes over.

use super::*;
use crate::checker::tests::build_program;

/// List the attributes of the override in the second file, after those of the
/// first one were copied.
///
/// # Arguments
/// * `old` - A function.
/// * `new` - The same function with `override`.
///
/// # Returns
/// Its names, with `!` if they are taken away, and then those of its
/// parameters. Each stands with the column of its place.
fn list_attributes(old: &str, new: &str) -> String {
    let program = build_program(&[old, new]);
    let DeclarationKind::Function(function) =
        &program.sources[1].file.declarations[0].kind
    else {
        panic!("{new}");
    };
    let parameters = function.parameters.iter();
    let parameters = parameters.flat_map(|parameter| &parameter.attributes);
    let all = function.attributes.iter().chain(parameters);
    let names = all.map(|attribute| {
        let sign = if attribute.is_removed { "!" } else { "" };
        for value in &attribute.values {
            assert_eq!(value.place.line, 1);
        }
        format!("{sign}{} {}", attribute.name, attribute.place.column)
    });
    names.collect::<Vec<_>>().join(", ")
}

/// Verify which attributes are copied, and where they seem to be.
#[test]
fn verify_copies() {
    let old = "[at(5), section(A), interrupt, noreturn, returns(BC), \
               destroys(A), restores(B), careful, banana, unknown] \
               extern u16 f([register(HL)] u16 a, u8 b, [stack] u8 c);";
    for (new, expected) in [
        (
            "override u16 f(u16 x, u8 y, u8 z) { return 1; }",
            "interrupt 14, noreturn 14, returns 14, register 20, stack 32",
        ),
        // What is there already stays, also with a `!`.
        (
            "[!interrupt, returns(DE)] override u16 f([stack] u16 x, \
             [register(A)] u8 y, [register(C)] u8 z) { return 1; }",
            "!interrupt 3, returns 14, noreturn 40, stack 43, \
             register 58, register 78",
        ),
        // Other parameters are a mistake, which the checker finds.
        (
            "override u16 f(u16 x) { return 1; }",
            "interrupt 14, noreturn 14, returns 14, register 20",
        ),
        // Without `override`, it is only a second one.
        ("u16 f(u16 x, u8 y, u8 z) { return 1; }", ""),
        ("override u16 g(u16 x, u8 y, u8 z) { return 1; }", ""),
    ] {
        assert_eq!(list_attributes(old, new), expected, "{new}");
    }
    // Nobody knows which of two is meant.
    let twice = "[interrupt] void f() {} [noreturn] void f() {}";
    assert_eq!(list_attributes(twice, "override void f() {}"), "");
}
