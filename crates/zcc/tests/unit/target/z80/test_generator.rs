//! Tests of the generator.
//!
//! Most of them assemble the code, run it on the emulator, and compare the
//! result with that of the interpreter.

use std::path::Path;

use zasm::assembler::assemble;
use zemu::memory::FlatMemory;
use zemu::target::Cpu;

use super::*;
use crate::directives::Definitions;
use crate::interpreter::{Memory, run_call};
use crate::lowering::Translation;
use crate::lowering::tests::translate_file;
use crate::target::verify_code;

/// Where the code of the tests begins.
const START: u16 = 0x8000;
/// Where the stack begins.
const STACK: u16 = 0x7000;
/// Where a function comes back to.
const RETURN_ADDRESS: u16 = 0x1000;
/// What `IX` and `IY` have before a call, and also afterwards.
const KEPT: u16 = 0x1234;
/// How many instructions a function can have.
const MAXIMUM_STEPS: usize = 400_000;

/// Routines in assembly for functions that are `extern`.
const ROUTINES: [(&str, &str); 10] = [
    ("invert_carry", "CCF\nRET"),
    // What comes in a flag goes out in the same one.
    ("keep_flags", "RET"),
    ("add_indexes", "PUSH IY\nPOP BC\nADD IX,BC\nLD IY,0\nRET"),
    // BC = HL + BC, D = A + what is on the stack
    (
        "add_mixed",
        "ADD HL,BC\nLD B,H\nLD C,L\nPOP HL\nPOP DE\nPUSH DE\nPUSH HL\n\
         ADD A,E\nLD D,A\nRET",
    ),
    // Results everywhere: A, HL, DE, BC, IX and the carry.
    (
        "fill_all",
        "LD A,1\nLD HL,2\nLD DE,3\nLD BC,4\nLD IX,5\nLD IY,6\nSCF\nRET",
    ),
    // The arguments were in B, C, H and the carry.
    ("join_halves", "LD A,B\nADC A,C\nLD L,A\nRET"),
    // HL += carry, A' += carry', HL' = BC' + 1, and 1 and 2 more where DE and
    // DE' point to.
    (
        "add_sets",
        "LD BC,0\nADC HL,BC\nEX DE,HL\nINC (HL)\nEX DE,HL\n\
         EXX\nEX DE,HL\nINC (HL)\nINC (HL)\nLD H,B\nLD L,C\nINC HL\nEXX\n\
         EX AF,AF'\nADC A,0\nCP 5\nEX AF,AF'\nRET",
    ),
    // B' = E', C' = D', HL' = IX
    (
        "cross_sets",
        "PUSH IX\nEXX\nLD B,E\nLD C,D\nPOP HL\nEXX\nLD IX,7\nRET",
    ),
    ("use_second", "RET"),
    ("read_second", "EXX\nPUSH HL\nEXX\nPOP HL\nRET"),
];

/// Generate the code of the only function in a source.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// The instructions with a semicolon between them, without notes.
///
/// # Errors
/// Fails with what is missing.
pub(crate) fn list_instructions(source: &str) -> Result<String, &'static str> {
    let program = translate_file(source);
    let function = program.functions[0].as_ref().unwrap();
    let code = generate_function(function).map_err(|gap| gap.text)?;
    let text = code.to_string();
    let lines = text.lines().skip(1).map(str::trim);
    let lines = lines.filter(|line| !line.starts_with(';'));
    Ok(lines.collect::<Vec<_>>().join("; "))
}

/// Assemble a program.
///
/// # Arguments
/// * `program` - The program. All its functions can be generated.
/// * `name` - The function that will be called.
///
/// # Returns
/// The machine code, and the address of the function.
fn assemble_program(program: &Translation, name: &str) -> (Vec<u8>, u16) {
    let mut text = format!("section TEST, start={START}, size=0x4000\n");
    for function in &program.functions {
        let function = function.as_ref().unwrap();
        let code = generate_function(function).unwrap();
        let verified = verify_code(function, &code);
        assert!(verified.is_ok(), "{verified:?} in\n{code}");
        if function.is_inserted() {
            let code = code.to_string();
            let (_, lines) = code.split_once('\n').unwrap();
            let name = &function.name;
            let lines = format!("macro inline_{name}\n{lines}end macro\n");
            text.insert_str(0, &lines);
        } else {
            text += &code.to_string();
        }
    }
    for (name, routine) in ROUTINES {
        let mut functions = program.external_functions.iter();
        if functions.any(|function| function.name == name) {
            text += &format!("{name}:\n{routine}\n");
        }
    }
    for data in &program.data {
        let data = data.as_ref().unwrap();
        text += &match data.location.get_address() {
            Some(address) => format!("{} equ {address}\n", data.name),
            None => format!("{}: space {}\n", data.name, data.size),
        };
    }
    let read_file = |_: &Path| Ok(text.clone().into_bytes());
    let result = assemble(Path::new("test.asm"), &read_file);
    let result = result.unwrap_or_else(|errors| panic!("{errors:?}\n{text}"));
    let address = result.names[name].value;
    let address = u16::try_from(address).unwrap();
    (result.image.unwrap().bytes, address)
}

/// Run a function on the emulator.
///
/// # Arguments
/// * `program` - The program.
/// * `name` - The function.
/// * `arguments` - What it gets, in the order of the source.
///
/// # Returns
/// The result. It is 0 for `void`.
fn run_function(program: &Translation, name: &str, arguments: &[i64]) -> i64 {
    let mut functions = program.functions.iter().flatten();
    let function = functions.find(|function| function.name == name).unwrap();
    let (code, address) = assemble_program(program, name);
    let mut memory = FlatMemory::new();
    memory.load_bytes(START, &code);
    let mut cpu = Cpu::new();
    let registers = &mut cpu.registers;
    // The same rule as in the generator, written in another way.
    let mut words = vec![];
    let mut has_byte = false;
    for (variable, value) in function.variables.iter().zip(arguments) {
        if variable.kind.get_size() == 1 && !has_byte {
            registers.a = *value as u8;
            has_byte = true;
        } else {
            words.push(*value as u16);
        }
    }
    for (index, word) in words.iter().take(3).enumerate() {
        match index {
            0 => registers.set_hl(*word),
            1 => registers.set_de(*word),
            _ => registers.set_bc(*word),
        }
    }
    let mut stack = RETURN_ADDRESS.to_le_bytes().to_vec();
    stack.extend(words.iter().skip(3).flat_map(|word| word.to_le_bytes()));
    memory.load_bytes(STACK, &stack);
    registers.pc = address;
    registers.sp = STACK;
    registers.ix = KEPT;
    registers.iy = KEPT;
    for _ in 0..MAXIMUM_STEPS {
        if cpu.registers.pc == RETURN_ADDRESS {
            break;
        }
        cpu.step(&mut memory);
    }
    let registers = &cpu.registers;
    assert_eq!(registers.pc, RETURN_ADDRESS, "{name} does not come back");
    assert_eq!(registers.sp, STACK + 2, "{name} changes SP");
    assert_eq!((registers.ix, registers.iy), (KEPT, KEPT), "{name}");
    let kind = function.results.first();
    kind.map_or(0, |kind| match kind.get_size() {
        1 => kind.convert_value(registers.a.into()),
        _ => kind.convert_value(registers.get_hl().into()),
    })
}

/// Verify that functions calculate the same as in the interpreter.
///
/// # Arguments
/// * `source` - The program.
/// * `calls` - Names of functions, and what they get.
pub(crate) fn verify_results(source: &str, calls: &[(&str, &[i64])]) {
    let program = translate_file(source);
    for (name, arguments) in calls {
        let texts: Vec<_> = arguments.iter().map(i64::to_string).collect();
        let call = format!("{name}({})", texts.join(", "));
        let mut memory = Memory::new(&program);
        let expected =
            run_call(&call, &program, &Definitions::new(), &mut memory);
        let expected = expected.unwrap().first().copied().unwrap_or(0);
        let found = run_function(&program, name, arguments);
        assert_eq!(found, expected, "{call} in {source}");
    }
}

/// Verify the instructions of whole functions.
#[test]
fn verify_instructions() {
    for (source, expected) in [
        ("void f() {}", "RET"),
        ("u8 f() { return 5; }", "LD A,5; RET"),
        ("i16 f() { return -2; }", "LD HL,65534; RET"),
        (
            "u8 f(u8 a) { return a; }",
            "PUSH IX; LD IX,0; ADD IX,SP; PUSH AF; LD A,(IX-1); LD SP,IX; \
             POP IX; RET",
        ),
        (
            "void f(u16 a) { a++; }",
            "PUSH IX; LD IX,0; ADD IX,SP; PUSH HL; LD DE,1; LD L,(IX-2); \
             LD H,(IX-1); ADD HL,DE; LD (IX-2),L; LD (IX-1),H; LD SP,IX; \
             POP IX; RET",
        ),
        (
            "u8 g; void f(u8 a) { g = a; }",
            "PUSH IX; LD IX,0; ADD IX,SP; PUSH AF; LD A,(IX-1); LD HL,g; \
             LD (HL),A; LD SP,IX; POP IX; RET",
        ),
    ] {
        assert_eq!(list_instructions(source).as_deref(), Ok(expected));
    }
}

/// Verify what is reported as missing.
#[test]
fn verify_gaps() {
    for (source, expected) in [
        ("u8 f(u8 a) { return a * a; }", "* without a function"),
        ("u8 f(u8 a) { return a / 3; }", "/ and % without a function"),
        (
            "void f(H h) { h(1, 2, 3, 4); } function void H(u16 a, u16 b, \
             u16 c, [register(IX)] u16 d);",
            "a function pointer with arguments in BC, DE, HL and IX",
        ),
        (
            "void f() { g(1); } extern void g([register(IXL)] u8 a);",
            "halves of IX and IY",
        ),
        (
            "void f() { g(true, true); } extern void g( \
             [register(CARRY)] bool a, [register(ZERO)] bool b);",
            "arguments in several flags",
        ),
        (
            "void f() { g(true, true); } extern void g( \
             [register(CARRY_)] bool a, [register(ZERO_)] bool b);",
            "arguments in several flags",
        ),
        (
            "void f() { g(1); } extern void g([atreturnaddress] u8 a);",
            "[atreturnaddress]",
        ),
        (
            "void f(out u16 a, out u16 b, out u16 c, out u16 d) \
             { a = 1; b = 1; c = 1; d = 1; }",
            "more results than registers",
        ),
        ("[interrupt] void f() {}", "[interrupt]"),
    ] {
        assert_eq!(list_instructions(source), Err(expected), "{source}");
    }
}

/// Verify calculations with 8 and with 16 bits.
#[test]
fn verify_calculations() {
    for kind in ["u8", "i8", "u16", "i16"] {
        let numbers: &[i64] = match kind {
            "u8" => &[0, 1, 127, 128, 255],
            "i8" => &[0, 1, 127, -128, -1],
            "u16" => &[0, 1, 255, 256, 32768, 65535],
            _ => &[0, 1, 255, 256, -32768, -1],
        };
        for sign in ["+", "-", "&", "|", "^"] {
            let source = format!(
                "{kind} run({kind} a, {kind} b) {{ return a {sign} b; }}"
            );
            for left in numbers {
                let calls: Vec<_> =
                    numbers.iter().map(|right| [*left, *right]).collect();
                let calls: Vec<(_, &[i64])> =
                    calls.iter().map(|call| ("run", &call[..])).collect();
                verify_results(&source, &calls);
            }
        }
        let source = format!(
            "{kind} negate({kind} a) {{ return ({kind})-a; }} \
             {kind} invert({kind} a) {{ return ({kind})~a; }} \
             u8 cut({kind} a) {{ return (u8)a; }} \
             i16 widen({kind} a) {{ return (i16)a; }}"
        );
        for name in ["negate", "invert", "cut", "widen"] {
            let calls: Vec<_> = numbers.iter().map(|n| [*n]).collect();
            let calls: Vec<(_, &[i64])> =
                calls.iter().map(|call| (name, &call[..])).collect();
            verify_results(&source, &calls);
        }
    }
}

/// Verify products with constants, which consist of additions.
#[test]
fn verify_products() {
    for (kind, factors) in [
        ("u8", &[0, 1, 2, 3, 10, 128, 255][..]),
        ("i8", &[0, 1, 3, -1, -7, 127]),
        ("u16", &[0, 1, 2, 3, 10, 32, 257, 0x8000, 0xFFFF]),
        ("i16", &[0, 1, 5, -1, -300, 0x7FFF]),
    ] {
        for factor in factors {
            let source = format!(
                "{kind} left({kind} a) {{ return ({kind}){factor} * a; }} \
                 {kind} right({kind} a) {{ return a * ({kind}){factor}; }}"
            );
            for value in [0, 1, 77, 127] {
                let calls = [("left", &[value][..]), ("right", &[value])];
                verify_results(&source, &calls);
            }
        }
    }
    let source = "u8 f(u8 a) { return a * 10; }";
    let expected = "LD A,(IX-1); LD B,A; ADD A,A; ADD A,A; ADD A,B; ADD A,A";
    let found = list_instructions(source).unwrap();
    assert!(found.contains(expected), "{found}");
}

/// Verify that nothing is added to a naked function.
#[test]
fn verify_naked_functions() {
    let source = "naked u8 f([register(B)] u8 a) {\n    asm {\n\
                  LD A,B ; the result\n    RET\n    }\n}";
    assert_eq!(
        list_instructions(source).as_deref(),
        Ok("LD A,B ; the result; RET")
    );
}

/// Verify that an `asm` block finds the variables of its function, and that
/// labels of the compiler get another name if the block has them.
#[test]
fn verify_assembly() {
    for (source, expected) in [
        (
            "void f(u8 a) { asm { INC (IX+a) } }",
            "PUSH AF; INC (IX-1); LD SP,IX",
        ),
        // The fifth argument is above IX.
        (
            "void f(u16 a, u16 b, u16 c, u16 d) { asm {\n LD L,(IX + d)\n \
             LD H,(IX+1+d)\n } }",
            "LD L,(IX +4); LD H,(IX+1+4)",
        ),
        // Not in comments, and not behind a minus.
        (
            "void f(u8 a) { asm { XOR (IX+a) ; (IX+a)\n } }",
            "XOR (IX-1) ; (IX+a)",
        ),
        // Numbers have no name for the assembler.
        (
            "#define ONE -1\nconst i8 TWO = -2;\nvoid f() { asm {\n\
             LD A,ONE-TWO ; ONE\n LD (IX+ONE),A\n } }",
            "LD A,-1--2 ; ONE; LD (IX+-1),A",
        ),
        // A register can only be a variable where no register is possible.
        ("void f(u8 B) { asm { LD B,(IX+B) } }", "LD B,(IX-1)"),
        (
            "void f() { u8[3] a; asm { LD (IX+a+2),B } }",
            "LD (IX-3+2),B",
        ),
        (
            "void f(u8 a) { while (a > 0) { asm {\n.body: DJNZ .body\n\
             .end_: NOP\n.end: } } }",
            ".body: DJNZ .body; .end_: NOP; .end:; JP .test; .test:",
        ),
        (
            "void f(u8 a) { while (a > 0) { asm {\n.body: DJNZ .body\n\
             .end_: NOP\n.end: } } }",
            "JP C,.body_; JP .end__; .end__:",
        ),
        (
            "void f() { asm { .jump_HL: } F p = &f; p(); } function void F();",
            "CALL .jump_HL_",
        ),
    ] {
        let found = list_instructions(source).unwrap();
        assert!(found.contains(expected), "{expected} is not in\n{found}");
    }
}

/// Verify `asm` blocks on the emulator: they get values of all sizes, give
/// back results, and change all registers.
#[test]
fn verify_assembly_results() {
    let source = "\
        const u8 STEP = 3; u8 last;
        u8 multiply(u8 left, u8 right) {
            u8 result = 0;
            while (right != 0) {
                right--;
                asm {
                    LD   A,(IX+result)
                    ADD  A,(IX+left)
                    LD   (IX+result),A
                    LD   BC,0
                    LD   DE,0
                    LD   HL,0
                    EXX
                }
            }
            return result;
        }
        u16 add(u16 left, u16 right, u16 more, u16 most) {
            u16 result;
            asm {
                LD   L,(IX+left)
                LD   H,(IX+left+1)
                LD   E,(IX+right)
                LD   D,(IX+right+1)
                ADD  HL,DE
                LD   E,(IX+most)
                LD   D,(IX+most+1)
                ADD  HL,DE
                LD   (IX+result),L
                LD   (IX+result+1),H
            }
            return result + more;
        }
        u8 sum(u8 count) {
            u8[5] line;
            u8* place = line;
            for (u8 i = 0; i < 5; i++) { line[i] = i; }
            asm {
                LD   L,(IX+place)
                LD   H,(IX+place+1)
                INC  (HL)
                LD   A,(IX+line+4)
                ADD  A,(IX+count)
                ADD  A,STEP
                LD   (IX+line+1),A
                LD   (last),A
                CALL clear
            }
            return line[0] + line[1] + last;
        }
        void clear() { asm { XOR A } }";
    let program = translate_file(source);
    for (name, arguments, expected) in [
        ("multiply", &[7, 6][..], 42),
        ("multiply", &[7, 0], 0),
        ("add", &[1000, 200, 30, 4], 1234),
        ("sum", &[10], 1 + 17 + 17),
    ] {
        assert_eq!(run_function(&program, name, arguments), expected, "{name}");
    }
}

/// Verify shifts by constants and by variables, also by more bits than there
/// are.
#[test]
fn verify_shifts() {
    for (kind, value) in
        [("u8", 0xA5), ("i8", -91), ("u16", 0xA5C3), ("i16", -23101)]
    {
        for sign in ["<<", ">>"] {
            for count in [0, 1, 7, 8, 15] {
                let source = format!(
                    "{kind} run({kind} a) {{ return a {sign} {count}; }}"
                );
                verify_results(&source, &[("run", &[value])]);
            }
            for (other, counts) in [
                ("u8", [0, 1, 7, 9, 255]),
                ("i8", [0, 1, 7, -1, -128]),
                ("u16", [0, 3, 255, 256, 0xFF00]),
            ] {
                let source = format!(
                    "{kind} run({kind} a, {other} n) {{ return a {sign} n; }}"
                );
                for count in counts {
                    verify_results(&source, &[("run", &[value, count])]);
                }
            }
        }
    }
}

/// Verify loading and storing at addresses, also in the frame.
#[test]
fn verify_memory() {
    let source = "u8 small; u16 large; u8[3] list; \
        u8 change(u8 a) { u8* p = &a; *p += 5; return a; } \
        u16 pass(u16 a) { large = a; u16* p = &large; *p = *p + 1; \
            return large; } \
        u8 pick(u8 i, u8 a) { list[i] = a; list[0] = 7; \
            return list[i] + list[0]; } \
        u8 keep(u8 i, u8 a) { u8[3] m; m[2] = 1; m[i] = a; \
            return m[2] ^ m[i]; } \
        u8 far(u8 a) { u8[300] m; m[0] = 1; m[299] = a; small = m[299]; \
            return small + m[0]; } \
        u16 chain(u16 a) { u16* p = &a; u16** q = &p; **q = 9; return a; }";
    verify_results(
        source,
        &[
            ("change", &[250]),
            ("change", &[255]),
            ("pass", &[0x12FF]),
            ("pick", &[2, 0x34]),
            ("pick", &[0, 0x34]),
            ("keep", &[0, 0xCD]),
            ("keep", &[2, 0xCD]),
            ("far", &[77]),
            ("chain", &[3]),
        ],
    );
}

/// Verify arguments that do not fit into registers.
#[test]
fn verify_arguments() {
    let source = "u16 run(u8 a, u8 b, u16 c, u8 d, u8 e, u16 g, i8 h) \
        { return (u16)a + ((u16)b << 1) + (c << 2) + ((u16)d << 3) \
            + ((u16)e << 4) + (g << 5) + ((u16)h << 6); }";
    verify_results(
        source,
        &[
            ("run", &[1, 2, 3, 4, 5, 6, 7]),
            ("run", &[255, 254, 65535, 253, 252, 65533, -1]),
        ],
    );
}

/// Verify the instructions of calls.
#[test]
fn verify_call_instructions() {
    for (source, expected) in [
        ("void f() { f(); }", "CALL f; RET"),
        (
            "void f() { g(1, 2, 3); } void g(u16 a, u8 b, u8 c) {}",
            "LD HL,1; LD A,2; LD E,3; CALL g; RET",
        ),
        // The last argument is pushed first. BC is free for taking them away.
        (
            "void f() { g(1, 2, 3, 4, 5); } \
             void g(u16 a, u16 b, u16 c, u16 d, u8 e) {}",
            "LD HL,4; PUSH HL; LD HL,1; LD DE,2; LD BC,3; LD A,5; CALL g; \
             POP BC; RET",
        ),
        // The result is written over the argument.
        (
            "void f(u8 a) { a = g(a); } u8 g(u8 a) { return a; }",
            "PUSH IX; LD IX,0; ADD IX,SP; PUSH AF; LD A,(IX-1); CALL g; \
             LD (IX-1),A; LD SP,IX; POP IX; RET",
        ),
    ] {
        let program = translate_file(source);
        let function = program.functions[0].as_ref().unwrap();
        let code = generate_function(function).unwrap();
        let lines = code.lines.iter();
        let lines = lines.filter(|line| matches!(line, Line::Instruction(_)));
        let lines: Vec<_> = lines
            .map(|line| line.to_string().trim().to_string())
            .collect();
        assert_eq!(lines.join("; "), expected, "{source}");
    }
}

/// Verify the instructions of calls through pointers.
#[test]
fn verify_pointer_instructions() {
    let frame = "PUSH IX; LD IX,0; ADD IX,SP";
    let end = "LD SP,IX; POP IX; RET";
    for (source, expected) in [
        // Both calls use the same jump.
        (
            "void f(H h) { h(1); h(2); } function void H(u8 a);",
            "PUSH HL; LD A,1; LD L,(IX-2); LD H,(IX-1); CALL .jump_HL; \
             LD A,2; LD L,(IX-2); LD H,(IX-1); CALL .jump_HL; \
             END; .jump_HL:; JP (HL)",
        ),
        (
            "void f(H h) { h(1); } function void H(u16 a);",
            "PUSH HL; LD HL,1; LD E,(IX-2); LD D,(IX-1); CALL .jump_DE; \
             END; .jump_DE:; PUSH DE; RET",
        ),
        // The frame is out of reach once IX has the address.
        (
            "void f(H h) { h(1, 2, 3); } \
             function void H(u16 a, u16 b, u16 c);",
            "PUSH HL; PUSH IX; LD L,(IX-2); LD H,(IX-1); PUSH HL; LD HL,1; \
             LD DE,2; LD BC,3; POP IX; CALL .jump_IX; POP IX; \
             END; .jump_IX:; JP (IX)",
        ),
    ] {
        let expected = format!("{frame}; {}", expected.replace("END", end));
        assert_eq!(list_instructions(source), Ok(expected));
    }
}

/// Verify the code that writes a callback: `LD HL,line` and `JP get_str_ptr`.
#[test]
fn verify_callback_instructions() {
    let source = "void f(const str line) { show(line); } \
        function bool str_callback(u8 number, out const char* text); \
        void show(str_callback p) {} \
        bool get_str_ptr(const str a, u8 k, out const char* b) { \
        b = a; return k == 0; }";
    let expected = "PUSH IX; LD IX,0; ADD IX,SP; PUSH HL; LD HL,-6; \
        ADD HL,SP; LD SP,HL; LD E,(IX-2); LD D,(IX-1); PUSH IX; POP HL; \
        LD BC,-8; ADD HL,BC; \
        LD (HL),33; INC HL; LD (HL),E; INC HL; LD (HL),D; INC HL; \
        LD (HL),195; LD DE,get_str_ptr; INC HL; LD (HL),E; INC HL; \
        LD (HL),D; PUSH IX; POP HL; LD BC,-8; ADD HL,BC; CALL show; \
        LD SP,IX; POP IX; RET";
    assert_eq!(list_instructions(source).as_deref(), Ok(expected));
}

/// Verify calls through pointers, with the address in each register that is
/// possible, and with arguments on the stack.
#[test]
fn verify_pointers() {
    let source = "function u8 One(u8 a); function u16 Two(u16 a, u8 b); \
        function u16 Three(u16 a, u16 b, u8 c); \
        function u16 Four(u16 a, u16 b, u16 c, u8 d); \
        function u16 Six(u16 a, u16 b, u16 c, u16 d, u16 e, out u16 g); \
        function u16 Named([register(BC)] u16 a, [register(H)] u8 b); \
        function void Empty(); u8 count; \
        u8 invert(u8 a) { return (u8)~a; } \
        u8 increase(u8 a) { return a + 1; } \
        u16 add_two(u16 a, u8 b) { return a + b; } \
        u16 add_three(u16 a, u16 b, u8 c) { return a - b + c; } \
        u16 add_four(u16 a, u16 b, u16 c, u8 d) \
            { return a - b + (c << 1) + d; } \
        u16 add_six(u16 a, u16 b, u16 c, u16 d, u16 e, out u16 g) \
            { g = d - e; return a - b + (c << 1); } \
        u16 add_named([register(BC)] u16 a, [register(H)] u8 b) \
            { return a - b; } \
        void note() { count += 3; } \
        u8 use_one(u8 n, u8 a) { One one = n == 0 ? invert : increase; \
            u8 b = one(a); return one(b) + b; } \
        u16 use_two(u16 a) { Two two = add_two; return two(a, 7) + a; } \
        u16 use_three(u16 a) \
            { Three three = add_three; return three(a, 9, 7) + a; } \
        u16 use_four(u16 a) \
            { Four four = add_four; return four(a, 9, 500, 7) + a; } \
        u16 use_six(u16 a) { Six six = add_six; u16 g; \
            u16 h = six(a, 9, 500, a, 40, out g); return h + g + a; } \
        u16 use_named(u16 a) \
            { Named named = add_named; return named(a, 9) + a; } \
        u8 use_empty(u8 a) { Empty empty = note; count = a; empty(); \
            empty(); return count; } \
        One select(u8 n) { return n == 0 ? invert : increase; } \
        u8 use_result(u8 n, u8 a) { return select(n)(a); } \
        u8 descend(One one, u8 a) \
            { return a == 0 ? one(5) : descend(one, a - 1) + 1; } \
        u8 use_argument(u8 a) { return descend(increase, a); }";
    verify_results(
        source,
        &[
            ("use_one", &[0, 200]),
            ("use_one", &[1, 13]),
            ("use_two", &[0x12FF]),
            ("use_three", &[0x12FF]),
            ("use_four", &[0x12FF]),
            ("use_six", &[0x12FF]),
            ("use_named", &[0x12FF]),
            ("use_empty", &[40]),
            ("use_result", &[0, 9]),
            ("use_result", &[1, 9]),
            ("use_argument", &[6]),
        ],
    );
    let program = translate_file(source);
    for (name, register) in [
        ("use_one", "HL"),
        ("use_two", "DE"),
        ("use_three", "BC"),
        ("use_four", "IX"),
        ("use_six", "IX"),
        ("use_named", "DE"),
    ] {
        let mut functions = program.functions.iter().flatten();
        let function = functions.find(|f| f.name == name).unwrap();
        let text = generate_function(function).unwrap().to_string();
        assert!(text.contains(&format!("CALL .jump_{register}")), "{text}");
        assert_eq!(text.matches("_{register}:").count(), 0, "{text}");
    }
}

/// Verify the instructions of calls with registers from the source.
#[test]
fn verify_named_instructions() {
    for (source, expected) in [
        // The routine keeps all other registers.
        (
            "void f() { g('A'); } \
             [changes(AF)] extern void g([register(A)] char a);",
            "LD A,65; CALL g; RET",
        ),
        (
            "void f() { g(1, 2); } \
             extern void g([register(C)] u8 x, [register(B)] u8 y);",
            "LD C,1; LD B,2; CALL g; RET",
        ),
        // The function has a frame, or its caller has one.
        (
            "void f() { g(); } [changes(IX)] extern void g();",
            "PUSH IX; CALL g; POP IX; RET",
        ),
        (
            "void f() { g(9); } extern void g([register(IY)] u16 a);",
            "PUSH IY; LD HL,9; PUSH HL; POP IY; CALL g; POP IY; RET",
        ),
        // A carry comes first, because LD does not change it.
        (
            "void f() { g(7, true); } extern void g([register(A)] u8 a, \
             [register(CARRY)] bool b);",
            "LD A,1; SRL A; LD A,7; CALL g; RET",
        ),
        (
            "[returns(DE)] u16 f([register(B)] u8 a, [register(C)] u8 b) \
             { return 5; }",
            "PUSH IX; LD IX,0; ADD IX,SP; PUSH BC; LD DE,5; LD SP,IX; \
             POP IX; RET",
        ),
        (
            "bool f() { return g(); } [returns(CARRY)] extern bool g();",
            "PUSH IX; LD IX,0; ADD IX,SP; LD HL,-1; ADD HL,SP; LD SP,HL; \
             CALL g; LD A,1; JR C,.known_1; LD A,0; LD (IX-1),A; \
             LD A,(IX-1); LD SP,IX; POP IX; RET",
        ),
    ] {
        let program = translate_file(source);
        let function = program.functions[0].as_ref().unwrap();
        let code = generate_function(function).unwrap();
        assert_eq!(verify_code(function, &code), Ok(()), "{code}");
        let lines = code.lines.iter();
        let lines = lines.filter(|line| matches!(line, Line::Instruction(_)));
        let lines: Vec<_> = lines
            .map(|line| line.to_string().trim().to_string())
            .collect();
        assert_eq!(lines.join("; "), expected, "{source}");
    }
}

/// Verify routines that take and return values in all kinds of places. The
/// interpreter cannot run them, so the results are given here.
#[test]
fn verify_routines() {
    for (source, calls) in [
        (
            "u8 run(u8 a) { return invert_carry(a == 1) ? 10 : 20; } \
             [returns(CARRY), changes(AF)] extern bool invert_carry( \
             [register(CARRY)] bool a);",
            &[(&[1][..], 20), (&[0], 10)][..],
        ),
        (
            "u16 run(u16 a, u16 b) { u16 c = add_indexes(a, b); \
             return c + a; } \
             [returns(IX)] extern u16 add_indexes([register(IX)] u16 a, \
             [register(IY)] u16 b);",
            &[(&[0x1234, 0x0F0F], 0x3377)],
        ),
        (
            "u16 run(u8 a, u8 b, u16 c, u8 d, u8 e) { u8 g; \
             u16 h = add_mixed(a, b, c, d, e, out g); \
             return h ^ (u16)g << 4; } \
             [returns(BC)] extern u16 add_mixed([register(B)] u8 a, \
             [register(C)] u8 b, u16 c, [stack] u8 d, u8 e, \
             [register(D)] out u8 g);",
            &[(&[0x12, 0x34, 0x0101, 5, 6], 0x1335 ^ 0xB0)],
        ),
        (
            "u16 run(u16 n) { u16 b; u16 c; u16 d; u16 e; bool g; \
             u8 a = fill_all(n, out b, out c, out d, out e, out g); \
             return a + (b << 1) + (c << 2) + (d << 3) + (e << 4) \
             + (g ? 0x100 : 0) + n; } \
             [changes(AF, BC, DE, HL, IX, IY)] \
             extern u8 fill_all([stack] u16 n, [register(HL)] out u16 b, \
             [register(DE)] out u16 c, [register(BC)] out u16 d, \
             [register(IX)] out u16 e, [register(CARRY)] out bool g);",
            &[(&[0x1000], 0x1000 + 1 + 4 + 12 + 32 + 80 + 0x100)],
        ),
        (
            "u16 run(u8 a, u8 b, u8 c, bool d) \
             { return join_halves(a, b, c, d); } \
             extern u16 join_halves([register(B)] u8 a, [register(C)] u8 b, \
             [register(H)] u8 c, [register(CARRY)] bool d);",
            &[(&[1, 2, 3, 0], 0x303), (&[1, 2, 3, 1], 0x304)],
        ),
        // Now IY has a result, and IX only changes.
        (
            "u16 run(u16 n) { return n + fill_all(); } \
             [returns(IY), changes(AF, BC, DE, HL, IX)] \
             extern u16 fill_all();",
            &[(&[0x1000], 0x1006)],
        ),
        // Both halves of a pair have a value of their own.
        (
            "u16 run(u8 a, u8 b, u8 c, u8 d) { return join(a, b, c, d); } \
             u16 join([register(B)] u8 a, [register(C)] u8 b, \
             [register(H)] u8 c, [register(D)] u8 d) { return \
             ((u16)a << 12) + ((u16)b << 8) + ((u16)c << 4) + d; }",
            &[(&[1, 2, 3, 4], 0x1234)],
        ),
        // The lower byte of an address, in the upper half of a pair.
        (
            "u8 run(u8 a) { return invert(&a, (u8)(u16)&a); } \
             u8 invert(u8* p, [register(D)] u8 low) \
             { return (u8)(u16)p - low + *p; }",
            &[(&[77], 77)],
        ),
        // Addresses in the frame need HL and BC before the others get them.
        (
            "u16 run(u8 a, u16 b) { u8 c = change(3, &a, &b); \
             return b + a + c; } \
             [returns(E)] u8 change([register(C)] u8 n, \
             [register(DE)] u8* p, u16* q) \
             { *p += n; *q += 256; return *p; }",
            &[(&[5, 0x1000], 0x1110)],
        ),
    ] {
        let program = translate_file(source);
        for (arguments, expected) in calls {
            let found = run_function(&program, "run", arguments);
            assert_eq!(found, *expected, "{arguments:?} in {source}");
        }
    }
    for flag in [
        "CARRY", "ZERO", "SIGN", "PARITY", "CARRY_", "ZERO_", "SIGN_",
        "PARITY_",
    ] {
        let source = format!(
            "u8 run(u8 a) {{ return keep_flags(a == 1, 9) ? 10 : 20; }} \
             [returns({flag})] extern bool keep_flags( \
             [register({flag})] bool a, [register(A)] u8 b);"
        );
        let program = translate_file(&source);
        assert_eq!(run_function(&program, "run", &[1]), 10, "{flag}");
        assert_eq!(run_function(&program, "run", &[0]), 20, "{flag}");
    }
}

/// Verify arguments and results in the second set, which only `EXX` and `EX
/// AF,AF'` reach.
#[test]
fn verify_second_set() {
    for (source, calls) in [
        // Values, addresses in the frame and flags, in both sets.
        (
            "u16 run(u16 a, u16 b, u8 c, bool d) { u16 g; u8 h; bool i; \
             u16 sum = add_sets(a, b, &a, &b, c, d, !d, out g, out h, out i); \
             return sum + (g << 1) + ((u16)h << 2) + (a << 3) + (b << 4) \
             + (i ? 0x4000 : 0); } \
             [returns(HL), changes(AF, BC, DE, BC_, DE_)] \
             extern u16 add_sets([register(HL)] u16 a, \
             [register(BC_)] u16 b, [register(DE)] u16* p, \
             [register(DE_)] u16* q, [register(A_)] u8 c, \
             [register(CARRY_)] bool d, [register(CARRY)] bool e, \
             [register(HL_)] out u16 g, [register(A_)] out u8 h, \
             [register(ZERO_)] out bool i);",
            &[
                (&[0x10, 0x20, 4, 1][..], 0x10 + 0x42 + 20 + 0x2A8 + 0x4000),
                (&[0x10, 0x20, 4, 0], 0x11 + 0x42 + 16 + 0x2A8),
            ][..],
        ),
        // Halves, together with an index register that changes.
        (
            "u16 run(u8 a, u8 b, u16 c) { u8 d; u16 e; u16 f; \
             u8 g = cross_sets(a, b, c, 1, out d, out e, out f); \
             return ((u16)g << 8) + ((u16)d << 4) + e + f; } \
             [returns(B_), changes(AF, IX)] extern u8 cross_sets( \
             [register(D_)] u8 a, [register(E_)] u8 b, [register(IX)] u16 c, \
             [stack] u16 more, [register(C_)] out u8 d, \
             [register(HL_)] out u16 e, [register(IX)] out u16 f);",
            &[(&[2, 3, 0x1000], 0x1327)],
        ),
        // What no attribute names is as before, here HL'.
        (
            "u16 run(u16 a) { use_second(a, 1); u8 b; \
             u8 c = change_second(a, &b); return read_second(); } \
             [changes(AF)] extern void use_second([register(HL_)] u16 a, \
             [register(A_)] u8 b); \
             [returns(C_), changes(BC_)] naked u8 change_second( \
             [register(BC_)] u16 a, [register(DE_)] u8* p) { asm { \n\
             EXX \n INC C \n EXX \n RET \n } } \
             [changes(HL)] extern u16 read_second();",
            &[(&[0x2758], 0x2758)],
        ),
        // A function of our own, with the names of ZC, called in both ways.
        (
            "[returns(A_)] function u8 Change( \
             [register(A_)] u8 a, [register(HL_)] u16 b); \
             u8 run(u8 a) { Change f = invert; \
             return f(a, 1) + (invert(a, 3) << 1); } \
             [returns(A_)] naked u8 invert([register(A_)] u8 a, \
             [register(HL_)] u16 b) { asm { \n\
             EX AF,AF_ \n EXX \n XOR L \n EXX \n EX AF,AF_ \n RET \n } }",
            &[(&[0x10], 0x11 + 0x26)],
        ),
    ] {
        let program = translate_file(source);
        for (arguments, expected) in calls {
            let found = run_function(&program, "run", arguments);
            assert_eq!(found, *expected, "{arguments:?} in {source}");
        }
    }
}

/// Verify assembly that takes the place of its calls.
#[test]
fn verify_insertions() {
    for (source, arguments, expected) in [
        // Each copy has a label of its own.
        (
            "[changes(AF, B)] naked inline u8 multiply([register(C)] u8 a, \
             [register(B)] u8 b) { asm {\n XOR A\n.next: ADD A,C\n \
             DJNZ .next\n } } \
             u8 run(u8 a, u8 b) { return multiply(multiply(a, b), 3) + a; }",
            &[5, 4][..],
            65,
        ),
        // All kinds of registers, with IX saved.
        (
            "[returns(IX), changes(BC, F)] naked inline u16 add( \
             [register(IX)] u16 a, [register(IY)] u16 b, \
             [register(A_)] u8 c, [register(HL_)] out u16 d) { asm {\n \
             PUSH IY\n POP BC\n ADD IX,BC\n EX AF,AF_\n EXX\n LD L,A\n \
             LD H,0\n EXX\n } } \
             u16 run(u16 a, u16 b, u8 c) { u16 d; u16 e = add(a, b, c, out d); \
             return e + (d << 8) + b; }",
            &[0x1000, 0x0020, 3],
            0x1340,
        ),
        // What does not change is still known: HL has b behind it.
        (
            "[changes(A)] naked inline void touch() { asm { XOR A } } \
             u16 run(u16 a) { u16 b = a + 1; touch(); return b; }",
            &[7],
            8,
        ),
    ] {
        let program = translate_file(source);
        let found = run_function(&program, "run", arguments);
        assert_eq!(found, expected, "{source}");
    }
}

/// Verify what a call changes: what the source lists, and where the results
/// are.
#[test]
fn verify_changes() {
    use effects::{A, B, C, F};
    for (returns, flag, expected) in [
        ("BC", "CARRY", A | F | B | C),
        ("BC_", "CARRY", A | F | (B | C) << SECOND),
        ("BC", "ZERO_", A | F | B | C | F << SECOND),
        ("BC_", "ZERO_", A | F | (B | C | F) << SECOND),
    ] {
        let source = format!(
            "void f() {{ bool b; u16 a = g(out b); }} \
             [returns({returns}), changes(AF)] \
             extern u16 g([register({flag})] out bool b);"
        );
        let program = translate_file(&source);
        let function = program.functions[0].as_ref().unwrap();
        let code = generate_function(function).unwrap();
        let changes = code.lines.iter().find_map(|line| match line {
            Line::Claim(Claim::Calls(_, changes)) => Some(*changes),
            _ => None,
        });
        assert_eq!(changes, Some(expected), "{returns} {flag}");
    }
}

/// Verify calls with results of all kinds, also from the stack and back.
#[test]
fn verify_calls() {
    let source = "u16 total; \
        u16 add(u16 a, u16 b, u16 c, u16 d, u16 e, u8 g, i8 h) \
            { a += b; e -= d; return a + c + e + g + (u16)h; } \
        u16 pass(u16 a) { return add(a, 2, 3, 4, a, 6, -7) + a; } \
        u8 split(u16 a, out u8 low, out u16 same, out u16 next) \
            { low = (u8)a; same = a; next = a + 1; return (u8)(a >> 8); } \
        u16 join(u16 a) { u8 low; u16 same; u16 next; \
            u8 high = split(a, out low, out same, out next); \
            return high + low + same + next; } \
        u16 drop(u16 a) { u16 next; split(a, out, out, out next); \
            return next; } \
        u8 change(u8* p, u16* q) { *p += 1; *q += 256; return *p; } \
        u16 lend(u8 a, u16 b) { u8 c = change(&a, &b); return b + a + c; } \
        void split_all(u16 a, u16 b, u16 c, u16 d, out u16 g, out u16 h, \
            out u16 i) { g = a + d; h = b; i = c; } \
        u16 collect(u16 a) { u16 b; u16 c; \
            split_all(a, 2, 3, a, out total, out b, out c); \
            return total + (b << 1) + (c << 2); } \
        u16 count_ways(u8 a) { if (a < 2) { return 1; } \
            return count_ways(a - 1) + count_ways(a - 2); } \
        u8 nest(u8 a) { return get_less(get_less(a, 1), get_less(9, a)); } \
        u8 get_less(u8 a, u8 b) { return a - b; }";
    verify_results(
        source,
        &[
            ("pass", &[1000]),
            ("join", &[0x12FF]),
            ("drop", &[0x12FF]),
            ("lend", &[255, 0xFF80]),
            ("collect", &[700]),
            ("count_ways", &[11]),
            ("nest", &[200]),
        ],
    );
}

/// Verify that strings arrive with their sizes, in registers and on the stack.
#[test]
fn verify_strings() {
    let source = "str[20] line; str[8] small; \
        void fill(out str text, char c) { u8 i = 0; \
            while (i < sizeof(text) - 1) { text[i] = c; i++; } \
            text[i] = '\\x00'; } \
        u16 weigh(const str text) { u16 sum = 0; \
            for (u8 i = 0; text[i] != '\\x00'; i++) \
            { sum = (sum << 1) + (u8)text[i]; } return sum; } \
        void split(const str text, out str a, out str b) \
            { fill(out a, text[0]); fill(out b, 'y'); } \
        void change(str a, u8 i, str b) { a[i] = b[0]; b[sizeof(b) - 2] = \
            (char)sizeof(a); } \
        u16 run(u8 i) { str[5] own; fill(out small, 'x'); \
            split(small, out line, out own); \
            u16 first = weigh(line) ^ weigh(own); fill(out small, 'q'); \
            change(line, i, small); change(small, i, own); fill(out, '!'); \
            return first ^ weigh(line) + weigh(small) + (weigh(own) << 1); }";
    verify_results(source, &[("run", &[0]), ("run", &[3])]);
}

/// Verify strings as results. The interpreter cannot run the assembly that
/// writes them, so what is expected is given here. Assembly code also has to
/// give back where the string ends.
#[test]
fn verify_string_results() {
    let source = "#pragma warning(C1010, off)\n\
        str[20] line; struct Entry { char before; str[8] name; char after; } \
        Entry entry; \
        function str[6] Maker([register(E)] char c); \
        naked str[6] repeat([register(E)] char c) { asm { \n\
                LD B,A \n DEC B \n JR Z,.end \n\
        .next:  LD (HL),E \n INC HL \n DJNZ .next \n\
        .end:   LD (HL),0 \n LD A,1 \n RET \n } } \
        naked str[20] twice([register(DE)] const str text) { asm { \n\
                LD C,A \n PUSH DE \n CALL .copy \n POP DE \n\
                CALL .copy \n LD A,C \n RET \n\
        .copy:  LD A,(DE) \n LD (HL),A \n OR A \n RET Z \n\
                INC HL \n INC DE \n DEC C \n JR .copy \n } } \
        str[9] pass(char c) { return repeat(c); } \
        u8 count(const str text) { u8 i = 0; \
            while (text[i] != '\\x00') { i++; } return i; } \
        void set(str text) { text = repeat('s'); } \
        u8 run(u8 way) { switch (way) { \
            case 0: line = repeat('a'); return count(line); \
            case 1: return count(repeat('a')); \
            case 2: str own = repeat('a'); return count(own); \
            case 3: str[7] small = pass('a'); return count(small); \
            case 4: return count(pass('a')); \
            case 5: entry.before = '<'; entry.after = '>'; \
                entry.name = repeat('a'); return count(entry.name) + \
                (entry.before == '<' && entry.after == '>' ? 10 : 0); \
            case 6: set(line); set(entry.name); \
                return count(line) + count(entry.name); \
            case 7: Maker maker = repeat; line = maker('a'); \
                return count(line) + count(maker('b')); \
            case 8: str[12] text; text = repeat('b'); text[0] = 'a'; \
                text[3] = '\\x00'; text = twice(text); \
                return count(text) * 10 + \
                (text[3] == 'a' && text[4] == 'b' ? 1 : 0); \
            case 9: line[0] = '\\x00'; repeat('a'); return count(line); \
            default: return 0; } }";
    let program = translate_file(source);
    for (way, expected) in [5, 5, 5, 5, 5, 15, 10, 10, 61, 0].iter().enumerate()
    {
        let found = run_function(&program, "run", &[way as i64]);
        assert_eq!(found, *expected, "way {way}");
    }
}

/// Verify the example for instructions.
#[test]
fn verify_example() {
    let source =
        include_str!("../../../../../../examples/z80/spectrum/instructions.zc");
    let program = translate_file(source);
    for (name, arguments, expected) in [
        ("mix", &[1, 6][..], 49),
        ("move", &[0x4000, 31, -1], 0x401E),
        ("round_down", &[0x5B3C], 0x5B00),
        ("get_mask", &[10], 0x20),
        ("add_all", &[1, 20, 300, 4000], 4321),
        ("count_bits", &[0xF0F1], 9),
        ("is_between", &[-3, -5, 5], 1),
        ("is_between", &[-6, -5, 5], 0),
        ("find_root", &[200], 14),
    ] {
        let found = run_function(&program, name, arguments);
        assert_eq!(found, expected, "{name}");
    }
}

/// Verify the jumps of a condition and of a loop.
#[test]
fn verify_jumps() {
    let frame = "PUSH IX; LD IX,0; ADD IX,SP; PUSH AF; ";
    let end = "LD SP,IX; POP IX; RET";
    for (source, expected) in [
        (
            "void f(u8 a) { if (a < 3) { a = 0; } }",
            "LD A,(IX-1); LD B,3; CP B; JP C,.then; JP .end; .then:; \
             LD A,0; LD (IX-1),A; JP .end; .end:; ",
        ),
        // The first value that is loaded is the second one of the source.
        (
            "void f(u8 a) { while (a > 3) { a--; } }",
            "JP .test; .body:; LD A,(IX-1); LD B,1; SUB B; LD (IX-1),A; \
             JP .test; .test:; LD A,3; LD B,(IX-1); CP B; JP C,.body; \
             JP .end; .end:; ",
        ),
    ] {
        let expected = format!("{frame}{expected}{end}");
        let found = list_instructions(source);
        assert_eq!(found, Ok(expected), "{source}");
    }
    assert_eq!(
        list_instructions("void f() { while (true) {} }").as_deref(),
        Ok("JP .body; .body:; JP .body")
    );
}

/// Verify all comparisons with all types, as a value and as a condition.
#[test]
fn verify_comparisons() {
    for (kind, numbers) in [
        ("u8", &[0, 1, 127, 128, 255][..]),
        ("i8", &[0, 1, 127, -128, -1]),
        ("u16", &[0, 1, 255, 256, 32767, 32768, 65535]),
        ("i16", &[0, 1, 255, 256, 32767, -32768, -1]),
    ] {
        for sign in ["<", "<=", ">", ">=", "==", "!="] {
            let source = format!(
                "bool value({kind} a, {kind} b) {{ return a {sign} b; }} \
                 u8 choose({kind} a, {kind} b) \
                 {{ if (a {sign} b) {{ return 7; }} return 9; }}"
            );
            for left in numbers {
                let calls: Vec<_> =
                    numbers.iter().map(|right| [*left, *right]).collect();
                let calls: Vec<(_, &[i64])> = calls
                    .iter()
                    .flat_map(|call| {
                        [("value", &call[..]), ("choose", &call[..])]
                    })
                    .collect();
                verify_results(&source, &calls);
            }
        }
    }
}

/// Verify loops, also inside of each other, and conditions with `&&` and `||`.
#[test]
fn verify_loops() {
    let source = "u8 count_bits(u16 a) { u8 count = 0; while (a != 0) { \
            if ((a & 1) != 0) { count++; } a >>= 1; } return count; } \
        u16 multiply(u8 a, u8 b) { u16 sum = 0; \
            for (u8 i = 0; i < a; i++) { \
                for (u8 j = 0; j < b; j++) { sum++; } } return sum; } \
        u8 skip(u8 a) { u8 n = 0; do { a--; if (a == 5) { continue; } \
            if (a < 2 || a > 250) { break; } n++; } while (true); \
            return n; } \
        bool is_inside(i8 a, i8 b) { return a > -5 && a < 5 && !(b < a); } \
        i16 get_larger(i16 a, i16 b) { return a > b ? a : b; }";
    verify_results(
        source,
        &[
            ("count_bits", &[0]),
            ("count_bits", &[0xFFFF]),
            ("multiply", &[13, 21]),
            ("multiply", &[0, 21]),
            ("skip", &[10]),
            ("skip", &[1]),
            ("is_inside", &[4, 4]),
            ("is_inside", &[4, 3]),
            ("is_inside", &[-5, 3]),
            ("get_larger", &[-300, 2]),
            ("get_larger", &[-300, -301]),
        ],
    );
}
