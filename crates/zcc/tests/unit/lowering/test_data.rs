//! Tests of data and their start values.

use crate::lowering::tests::translate_file;

/// Describe the data of a program.
///
/// # Arguments
/// * `source` - The program.
///
/// # Returns
/// One line for each variable, constant or string, or for its gap.
fn describe_data(source: &str) -> Vec<String> {
    let data = translate_file(source).data.into_iter();
    let texts = data.map(|data| match data {
        Ok(data) => data.to_string(),
        Err(gap) => gap.to_string(),
    });
    texts.collect()
}

/// Verify start values and what is added to them.
#[test]
fn verify_values() {
    for (source, expected) in [
        ("u8 a;", "variable a, 1 byte"),
        ("u8[3] a = { 1, 2, 3 };", "variable a, 3 bytes: u8 1, 2, 3"),
        ("u8* a = (u8*)(i16)-2;", "variable a, 2 bytes: u16 65534"),
        ("i16 a = -5;", "variable a, 2 bytes: i16 -5"),
        ("u16[4] a = { 7 };", "variable a, 8 bytes: u16 7, 6 zeros"),
        (
            "u8[2][3] a = { { 1, 2 }, { 3 } };",
            "variable a, 6 bytes: u8 1, 2, 1 zero, u8 3, 2 zeros",
        ),
        (
            "const char[6] a = \"ab\\n\";",
            "constant a, 6 bytes: \"ab\\r\", 3 zeros",
        ),
        ("[at(0x5C08)] extern u8 a;", "extern a, 1 byte, at 23560"),
        (
            "[at(0x8000)] u8 a = 1;",
            "variable a, 1 byte, at 32768: u8 1",
        ),
    ] {
        assert_eq!(describe_data(source), [expected], "{source}");
    }
    // A number is no data, it stands in the steps.
    assert_eq!(describe_data("const u8 A = 5;"), [""; 0]);
}

/// Verify start values with addresses.
#[test]
fn verify_addresses() {
    let source = "u8[2][3] a; u8* p = a[1]; u8* q = &a[1][2] - 1; \
        u16 n = (u16)a; i16 m = (i16)&a[0][2]; \
        const char*[2] t = { \"x\", \"yz\" }; \
        void f() { { static u8 c = 1; } { static u8* c = &a[0][1]; } }";
    let expected = [
        "variable a, 6 bytes",
        "variable p, 2 bytes: &a + 3",
        "variable q, 2 bytes: &a + 4",
        "variable n, 2 bytes: &a",
        "variable m, 2 bytes: &a + 2",
        "constant string.1, 2 bytes: \"x\", 1 zero",
        "constant string.2, 3 bytes: \"yz\", 1 zero",
        "variable t, 4 bytes: &string.1, &string.2",
        "variable f.c, 1 byte: u8 1",
        "variable f.c.2, 2 bytes: &a + 1",
    ];
    assert_eq!(describe_data(source), expected);
}

/// Verify what cannot be translated yet.
#[test]
fn verify_gaps() {
    let source = "u8 a; u8* b = &a + (u16)&a; \
        void f() { static u8* c = &a + (u16)&a; }";
    let expected = [
        "variable a, 1 byte",
        "b, line 1: a start value from several addresses cannot be \
         translated yet",
        "f.c, line 1: a start value from several addresses cannot be \
         translated yet",
    ];
    assert_eq!(describe_data(source), expected);
}
