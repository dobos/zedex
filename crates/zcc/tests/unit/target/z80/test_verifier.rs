//! Tests of the verifier.

use super::*;
use crate::lowering::tests::translate_file;
use crate::operators::prepare_functions;
use crate::target::generate_function;

/// Generate the code of a function.
///
/// # Arguments
/// * `source` - The function.
///
/// # Returns
/// The function in steps, and its code.
fn generate_source(source: &str) -> (Function, Code) {
    let functions = prepare_functions(&translate_file(source));
    let function = functions[0].clone().unwrap();
    let code = generate_function(&function).unwrap();
    (function, code)
}

/// Replace one instruction.
///
/// # Arguments
/// * `code` - The code.
/// * `old` - The instruction. Only the first one like this is replaced.
/// * `new` - The instructions of another function that come instead.
fn exchange_instruction(code: &mut Code, old: &str, new: &[Instruction]) {
    let mut lines = code.lines.iter();
    let place = lines.position(|line| line.to_string().trim() == old);
    let place = place.unwrap_or_else(|| panic!("{old} is not in\n{code}"));
    let new = new.iter().cloned().map(Line::Instruction);
    code.lines.splice(place..=place, new);
}

/// Find a mistake.
///
/// # Arguments
/// * `function` - The function.
/// * `code` - Its code.
///
/// # Returns
/// What is wrong, or an empty text.
fn find_mistake(function: &Function, code: &Code) -> String {
    let result = verify_code(function, code);
    result.err().map_or(String::new(), |mistake| mistake.text)
}

/// Verify that nothing is known about registers behind an `asm` block, and
/// that it needs the variables that it names.
#[test]
fn verify_assembly() {
    let source = "u8 f(u8 a, u8 b) { a = b; asm { INC (IX+a) } return a; }";
    let (function, mut code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
    let text = describe_contents(&function, &code);
    // It is not equal to b any more.
    assert!(text.contains("LD A,(IX-1)         ; A = a\n"), "{text}");
    // Without the last load, A would be the value from before the block.
    exchange_instruction(&mut code, "LD A,(IX-1)", &[]);
    let expected = "A should hold a, but it holds ?";
    assert_eq!(find_mistake(&function, &code), expected);
    // The block would find the old value.
    let (function, mut code) = generate_source(source);
    exchange_instruction(&mut code, "LD (IX-1),A", &[]);
    let expected = "(IX-1) should hold a, but it holds ?";
    assert_eq!(find_mistake(&function, &code), expected);
}

/// Verify mistakes that an optimizer could make.
#[test]
fn verify_mistakes() {
    use Operation as O;
    use RegisterName as R;
    let load = |target: Operand, source: Operand| Instruction {
        operation: O::Load,
        operands: vec![target, source],
    };
    let source = "u8 f(u8 a, u8 b) { return (a + b) ^ (a - b); }";
    let (function, code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
    for (old, new, expected) in [
        // The value is left out, though the register has something else.
        ("LD B,(IX-4)", vec![], "B should hold b, but it holds ?"),
        // The wrong variable.
        (
            "LD A,(IX-1)",
            vec![load(R::A.into(), Operand::Frame(-4))],
            "A should hold a, but it holds b",
        ),
        // t1 is where t2 is stored.
        (
            "LD (IX-6),A",
            vec![load(Operand::Frame(-5), R::A.into())],
            "A should hold t1, but it holds t2",
        ),
        // Between loading and using, something else changes the register.
        (
            "LD B,(IX-4)",
            vec![
                load(R::B.into(), Operand::Frame(-4)),
                Instruction {
                    operation: O::Increment,
                    operands: vec![R::B.into()],
                },
            ],
            "B should hold b, but it holds ?",
        ),
        // An address below the stack.
        (
            "LD (IX-6),A",
            vec![load(Operand::Frame(-7), R::A.into())],
            "LD (IX-7),A: this is 1 bytes below the stack",
        ),
        (
            "LD SP,HL",
            vec![],
            "LD (IX-5),A: this is 1 bytes below the stack",
        ),
        (
            "LD SP,IX",
            vec![],
            "SP is -6 from where it was at the start",
        ),
        ("POP IX", vec![], "SP is -2 from where it was at the start"),
        (
            "POP IX",
            vec![Instruction {
                operation: O::Pop,
                operands: vec![R::HL.into()],
            }],
            "IX is not restored",
        ),
        (
            "LD (IX-6),A",
            vec![load(Operand::Frame(2), R::A.into())],
            "B should hold t2, but it holds ?",
        ),
        ("RET", vec![], "the code goes on behind its end"),
    ] {
        let mut changed = code.clone();
        exchange_instruction(&mut changed, old, &new);
        let found = find_mistake(&function, &changed);
        assert_eq!(found, expected, "{old} in\n{code}");
    }
}

/// Verify flags: between a comparison and its jump, nothing may change them.
#[test]
fn verify_flags() {
    let source = "bool f(u16 a, u16 b) { return a < b; }";
    let (function, code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
    // XOR A is shorter than LD A,0, but it changes the flags. Behind the jump,
    // nobody needs them any more.
    let clear = Instruction {
        operation: Operation::ExclusiveOr,
        operands: vec![RegisterName::A.into()],
    };
    for (old, expected) in [
        (
            "LD A,1",
            "C should hold the result before it, but it holds 0",
        ),
        ("LD A,0", ""),
        // Without OR A, SBC would also subtract an unknown carry.
        ("OR A", "C should hold 0, but it holds ?"),
    ] {
        let mut changed = code.clone();
        let new = if old == "OR A" {
            vec![]
        } else {
            vec![clear.clone()]
        };
        exchange_instruction(&mut changed, old, &new);
        assert_eq!(find_mistake(&function, &changed), expected, "{old}");
    }
}

/// Verify that the contents of both sets change places.
#[test]
fn verify_second_set() {
    let source = "bool f(u16 a, u8 b, bool c) { return mix(a, b, c, a); } \
        [returns(CARRY_)] extern bool mix([register(BC_)] u16 a, \
        [register(A_)] u8 b, [register(ZERO_)] bool c, \
        [register(BC)] u16 d);";
    let (function, code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
    let text = describe_contents(&function, &code);
    let expected = "; BC = a, E = c, HL = IX-7, A' = b, BC' = a\n";
    assert!(text.contains(expected), "{text}");
    let load = Instruction {
        operation: Operation::Load,
        operands: vec![RegisterName::A.into(), Operand::Frame(-3)],
    };
    let count = Instruction {
        operation: Operation::Increment,
        operands: vec![RegisterName::E.into()],
    };
    for (old, new, expected) in [
        // Shorter, and also right: BC goes over with the second EXX.
        ("EXX", vec![], ""),
        ("LD C,(IX-2)", vec![], "BC' should hold a, but it holds ?"),
        ("EX AF,AF'", vec![], "A' should hold b, but it holds ?"),
        // INC changes the flag.
        (
            "LD A,(IX-3)",
            vec![load, count],
            "Z' should hold the result before it, but it holds ?",
        ),
    ] {
        let mut changed = code.clone();
        exchange_instruction(&mut changed, old, &new);
        assert_eq!(find_mistake(&function, &changed), expected, "{old}");
    }
}

/// Verify that something is only known in a loop if all rounds agree.
#[test]
fn verify_loops() {
    let source = "u8 f(u8 a) { u8 n = 0; while (a != 0) { a--; n++; } \
                  return n; }";
    let (function, code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
    // At the first look, the test needs no new value: A still has the
    // argument. Only the way from the end of the loop shows the mistake.
    let mut changed = code.clone();
    let mut lines = code.lines.iter().enumerate();
    let test = Line::Label("test".into());
    let (start, _) = lines.find(|(_, line)| **line == test).unwrap();
    let (load, _) = lines
        .find(|(_, line)| matches!(line, Line::Instruction(_)))
        .unwrap();
    assert!(start < load);
    let removed = changed.lines.remove(load);
    assert_eq!(removed.to_string().trim(), "LD A,(IX-1)");
    let found = find_mistake(&function, &changed);
    assert!(found.starts_with("A should hold a"), "{found}");
}

/// Verify that a string of unknown length only changes its own place.
#[test]
fn verify_string_copies() {
    let source = "#pragma warning(C1010, off)\n\
        u8 f(char c, u8 n) { str[20] a = \"x\"; a = \"\" + c + a; \
        return n + (u8)a[0]; } \
        char* append_str(char* position, u8 size, const str text, \
        out u8 left) { left = size; return position; } \
        char* append_char(char* position, u8 size, char character, \
        out u8 left) { left = size; return position; }";
    let (function, code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
    let claim = |most| Line::Claim(Claim::Copies(most));
    let place = code.lines.iter().position(|line| *line == claim(20));
    // With more bytes, the parameters behind the place could be gone.
    for (lines, expected) in [
        (vec![claim(200)], "should hold n, but it holds ?"),
        (vec![], "nobody knows how many bytes these are"),
    ] {
        let mut changed = code.clone();
        changed.lines.splice(place.unwrap()..=place.unwrap(), lines);
        let found = find_mistake(&function, &changed);
        assert!(found.contains(expected), "{found} in\n{code}");
    }
}

/// Verify variables without a value, which `#pragma unassigned` allows.
#[test]
fn verify_unassigned() {
    let source = "#pragma unassigned on\n\
        u8 f(u8 a) { u8 b; if (a > 3) { b = 1; } return b; }";
    let (function, code) = generate_source(source);
    assert_eq!(find_mistake(&function, &code), "");
}

/// Verify that an inserted function changes the registers that it names.
#[test]
fn verify_insertion_changes() {
    for (changes, expected) in
        [("B", "B should hold b, but it holds ?"), ("A", "")]
    {
        let source = format!(
            "void main(u8 b) {{ wait(b); wait(b); }} [destroys({changes})] \
             naked inline void wait([register(B)] u8 a) {{ asm {{ NOP }} }}"
        );
        let (function, mut code) = generate_source(&source);
        assert_eq!(find_mistake(&function, &code), "");
        // The second call needs the value again, if the first has changed it.
        let lines = code.lines.iter();
        let place = lines
            .rev()
            .position(|line| line.to_string().trim().starts_with("LD B,(IX"));
        code.lines.remove(code.lines.len() - 1 - place.unwrap());
        assert_eq!(find_mistake(&function, &code), expected, "{changes}");
    }
}

/// Verify how many missing instructions are found. A change that only makes
/// a calculation wrong is not the work of the verifier.
#[test]
fn verify_missing_instructions() {
    let sources = [
        "u16 f(u16 a, u8 b, i8 c) { return (a - b) ^ (a >> b) + c; }",
        "u8 f(i16 a, i16 b) { u8 n = 0; while (a < b) { a++; n++; } \
         return n; }",
        "u8 f(u8 i, u8 a) { u8[9] m; m[i] = a; u8* p = &a; *p += 5; \
         return m[i] + a; }",
    ];
    let (mut count, mut missed) = (0, vec![]);
    for source in sources {
        let (function, code) = generate_source(source);
        assert_eq!(find_mistake(&function, &code), "", "{source}");
        for (index, line) in code.lines.iter().enumerate() {
            let Line::Instruction(instruction) = line else {
                continue;
            };
            let mut changed = code.clone();
            changed.lines.remove(index);
            count += 1;
            if find_mistake(&function, &changed).is_empty() {
                missed.push(instruction.to_string());
            }
        }
    }
    println!("{} of {count} missed: {missed:?}", missed.len());
    // Moving something is never missed, except for what is there already.
    let moves = missed.iter().filter(|text| {
        ["PUSH", "POP", "EX", "LD SP"]
            .iter()
            .any(|n| text.starts_with(n))
    });
    assert_eq!(moves.count(), 0, "{missed:?}");
    assert!(missed.len() * 2 < count, "{missed:?}");
}

/// Verify the text about the contents.
#[test]
fn verify_description() {
    let source = "u16 g; u16 f(u16 a) { return g + a; }";
    let (function, code) = generate_source(source);
    let text = describe_contents(&function, &code);
    for expected in [
        "    LD HL,g             ; HL = &g\n",
        "    ADD IX,SP           ; HL = a\n",
        "    INC HL\n",
        "    LD E,(IX-2)         ; E = low a, HL = t1\n",
        "    ADD HL,DE           ; DE = a\n",
        "    LD (IX-4),L         ; DE = a, HL = t2\n",
        "    RET\n",
    ] {
        assert!(text.contains(expected), "{expected} is not in\n{text}");
    }
    assert!(!text.contains("Needs"));
}

/// Verify mistakes around the table of a `switch`.
#[test]
fn verify_switch_mistakes() {
    let mut source = "u8 f(u8 a) { switch (a) { ".to_string();
    for number in 0..12 {
        source += &format!("case {number}: return a ^ {number}; ");
    }
    source += "default: return 99; } }";
    let (function, code) = generate_source(&source);
    assert_eq!(find_mistake(&function, &code), "");
    // The table leads to the blocks, so a mistake in one of them is found.
    let mut changed = code.clone();
    exchange_instruction(&mut changed, "LD B,3", &[]);
    let found = find_mistake(&function, &changed);
    assert!(found.starts_with("B should hold 3"), "{found}");
    // Without the jump, the addresses would be run as instructions.
    let mut changed = code.clone();
    exchange_instruction(&mut changed, "JP (HL)", &[]);
    let found = find_mistake(&function, &changed);
    assert_eq!(found, "the code runs into a table");
    // The value has to be there when it is used.
    let mut changed = code;
    let wrong = Instruction {
        operation: Operation::Load,
        operands: vec![RegisterName::A.into(), Operand::Number(1)],
    };
    exchange_instruction(&mut changed, "LD A,(IX-1)", &[wrong]);
    let found = find_mistake(&function, &changed);
    assert!(found.starts_with("A should hold a"), "{found}");
}
