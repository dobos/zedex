//! Tests of the module `macros`.

use super::*;
use crate::lexer::read_tokens;

/// Verify where values get brackets.
#[test]
fn verify_brackets() {
    let read = |text: &str| read_tokens(text.as_bytes()).unwrap();
    let values = MacroValues::from([
        ("x".to_string(), read("1+2")),
        ("y".to_string(), read("(HL)")),
        ("z".to_string(), read("5")),
    ]);
    for (line, expected) in [
        ("LD A,x", "LD A,1+2"),
        ("LD A,(x)", "LD A,(1+2)"),
        ("LD A,x*2", "LD A,(1+2)*2"),
        ("LD A,(IX+x)", "LD A,(IX+(1+2))"),
        ("LD A,-x", "LD A,-(1+2)"),
        ("LD y,B", "LD (HL),B"),
        ("LD A,z*2", "LD A,5*2"),
        ("byte \"x\", 'x', low(x)", "byte \"x\", 'x', low(1+2)"),
        ("const X = x", "const X = 1+2"),
    ] {
        let result = insert_values(&read(line), &values);
        assert_eq!(result, read(expected), "{line}");
    }
}
