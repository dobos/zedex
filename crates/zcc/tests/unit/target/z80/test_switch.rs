//! Tests of the code for `switch`.

use super::super::generator::tests::{list_instructions, verify_results};
use super::*;

/// Write a function with a `switch`.
///
/// # Arguments
/// * `kind` - The type of the value.
/// * `numbers` - The cases. The function returns the place of the case on
///   this list, beginning with 1, and 99 for all other values.
///
/// # Returns
/// The source.
fn write_choice(kind: &str, numbers: &[i64]) -> String {
    let mut source = format!("u8 select({kind} a) {{ switch (a) {{ ");
    for (index, number) in numbers.iter().enumerate() {
        source += &format!("case {number}: return {}; ", index + 1);
    }
    source + "default: return 99; } }"
}

/// Verify the comparisons.
#[test]
fn verify_comparisons() {
    let start = "PUSH IX; LD IX,0; ADD IX,SP; ";
    let source = write_choice("u8", &[1, 200]);
    let code = list_instructions(&source).unwrap();
    let expected = format!(
        "{start}PUSH AF; LD A,(IX-1); CP 1; JP Z,.case_1; CP 200; \
         JP Z,.case_200; JP .default; "
    );
    assert!(code.starts_with(&expected), "{code}");
    let source = write_choice("i16", &[-2]);
    let code = list_instructions(&source).unwrap();
    let expected = format!(
        "{start}PUSH HL; LD L,(IX-2); LD H,(IX-1); LD A,L; CP 254; \
         JR NZ,.skip_1; LD A,H; CP 255; JP Z,.case_minus_2; .skip_1:; \
         JP .default; "
    );
    assert!(code.starts_with(&expected), "{code}");
}

/// Verify the table.
#[test]
fn verify_table() {
    // One is missing.
    let numbers: Vec<_> = (3..16).filter(|number| *number != 5).collect();
    let end = "ADD HL,HL; LD DE,.table_1; ADD HL,DE; LD A,(HL); INC HL; \
               LD H,(HL); LD L,A; JP (HL); .table_1:; \
               word .case_3, .case_4, .default, .case_6; \
               word .case_7, .case_8, .case_9, .case_10; \
               word .case_11, .case_12, .case_13, .case_14; \
               word .case_15; ";
    let code = list_instructions(&write_choice("u8", &numbers)).unwrap();
    let expected = format!(
        "LD A,(IX-1); SUB 3; CP 13; JP NC,.default; LD L,A; LD H,0; {end}"
    );
    assert!(code.contains(&expected), "{code}");
    let code = list_instructions(&write_choice("u16", &numbers)).unwrap();
    let expected = format!(
        "LD DE,65533; ADD HL,DE; LD A,H; OR A; JP NZ,.default; LD A,L; \
         CP 13; JP NC,.default; {end}"
    );
    assert!(code.contains(&expected), "{code}");
}

/// Verify which way is taken.
#[test]
fn verify_choice() {
    let build_cases = |first: i64, count: i64, step: i64| -> Vec<_> {
        (0..count).map(|index| (first + index * step, 0)).collect()
    };
    for (kind, first, count, step, expected) in [
        (NumberType::U8, 0, 8, 1, false),
        (NumberType::U8, 0, 9, 1, true),
        // Now it needs SUB.
        (NumberType::U8, 1, 9, 1, false),
        (NumberType::U8, 1, 10, 1, true),
        // Faster, but too large.
        (NumberType::U8, 0, 12, 5, false),
        (NumberType::I8, -128, 256, 1, true),
        (NumberType::U16, 1, 6, 1, false),
        (NumberType::U16, 1, 8, 1, true),
        (NumberType::U16, 0, 100, 3, false),
        (NumberType::U16, 0, 0, 1, false),
    ] {
        let cases = build_cases(first, count, step);
        let found = is_table_better(kind, &cases);
        assert_eq!(found, expected, "{kind:?} {first} {count} {step}");
    }
}

/// Verify the results of both ways, also at the ends of each type.
#[test]
fn verify_values() {
    let list = |range: std::ops::Range<i64>| range.collect::<Vec<_>>();
    for (kind, numbers) in [
        ("u8", vec![]),
        ("u8", vec![0, 7, 128, 255]),
        ("u8", list(0..12)),
        ("u8", list(244..256)),
        ("i8", vec![-128, -1, 0, 127]),
        ("i8", list(-6..6)),
        ("i8", list(-128..-116)),
        ("u16", vec![]),
        ("u16", vec![0, 1, 256, 257, 65535]),
        ("u16", list(250..262)),
        ("u16", list(65524..65536)),
        ("i16", vec![-32768, -256, -1, 0, 32767]),
        ("i16", list(-6..6)),
        ("i16", list(-32768..-32756)),
    ] {
        let (low, high) = match kind {
            "u8" => (0, 255),
            "i8" => (-128, 127),
            "u16" => (0, 65535),
            _ => (-32768, 32767),
        };
        // All cases, their neighbours, and values with one equal byte.
        let near = [0, -1, 1, -256, 256, 128, 32767];
        let mut values = vec![low, high, 0];
        for number in &numbers {
            values.extend(near.iter().map(|distance| number + distance));
        }
        values.retain(|value| (low..=high).contains(value));
        values.sort_unstable();
        values.dedup();
        let values: Vec<_> = values.into_iter().map(|v| [v]).collect();
        let calls = values.iter().map(|value| ("select", &value[..]));
        let calls: Vec<(_, &[i64])> = calls.collect();
        verify_results(&write_choice(kind, &numbers), &calls);
    }
}

/// Verify a table with an address for each value of a byte.
#[test]
fn verify_full_table() {
    for (kind, low) in [("u8", 0), ("i8", -128)] {
        let mut source = format!("u8 g; u8 select({kind} a) {{ switch (a) {{ ");
        for number in low..low + 256 {
            let result = (number * 7 + 3) & 0xFF;
            source += &format!("case {number}: return {result}; ");
        }
        source += "} }";
        let code = list_instructions(&source).unwrap();
        assert!(!code.contains("CP "), "{code}");
        let values: Vec<_> = (low..low + 256).map(|value| [value]).collect();
        let calls = values.iter().map(|value| ("select", &value[..]));
        let calls: Vec<(_, &[i64])> = calls.collect();
        verify_results(&source, &calls);
    }
}

/// Verify other forms: `bool`, a constant, several cases for one block,
/// `goto case`, and `switch` in a loop.
#[test]
fn verify_forms() {
    let source = "u8 choose(bool a) { switch (a) { case true: return 1; \
            case false: return 2; } } \
        u8 decide() { switch ((u8)3) { case 2: return 1; case 3: return 2; \
            default: return 3; } } \
        u8 miss() { switch ((u8)9) { case 2: return 1; case 3: return 2; \
            default: return 3; } } \
        u8 count(u8 a) { u8 sum = 0; for (u8 i = 0; i < a; i++) { \
            switch (i) { case 1: case 4: sum += 10; break; \
            case 2: sum++; goto case 1; case 7: continue; \
            default: sum += 3; break; } sum++; } return sum; } \
        u8 add(u16 a) { u8 sum = 0; for (u16 i = 250; i < a; i++) { \
            switch (i) { case 256: sum += 10; break; case 300: continue; \
            case 257: sum++; break; default: break; } sum += 2; } \
            return sum; }";
    verify_results(
        source,
        &[
            ("choose", &[0]),
            ("choose", &[1]),
            ("decide", &[]),
            ("miss", &[]),
            ("count", &[0]),
            ("count", &[10]),
            ("add", &[310]),
        ],
    );
}
