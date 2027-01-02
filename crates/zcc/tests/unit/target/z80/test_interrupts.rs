//! Tests of interrupt functions: what they save, and that the program goes on
//! as if nothing had happened.

use std::path::Path;

use zasm::assembler::assemble;
use zemu::memory::FlatMemory;
use zemu::target::{Bus, Cpu};

use super::*;
use crate::lowering::tests::translate_file;
use crate::operators::prepare_functions;
use crate::target::{verify_code, write_program};

/// Where the program is when the interrupt comes. There are only `NOP`s.
const INTERRUPTED: u16 = 0x9000;
/// Where the stack is then.
const STACK: u16 = 0xF000;
/// How many instructions an interrupt function can have.
const MAXIMUM_STEPS: usize = 10_000;

/// A section from the start of the memory, for a program like a ROM.
const SECTION: &str = "[at(0), size(0x4000), default] section ROM; \
    [at(0x8000)] extern u8 border; [at(0x8002)] extern u16 frames; ";

/// A test bus is a memory with one interrupt, which comes at once.
struct TestBus {
    memory: FlatMemory,
    /// Whether the interrupt is still to come.
    is_waiting: bool,
    /// Whether `DI` would not stop it.
    is_forced: bool,
}

impl Bus for TestBus {
    fn fetch_opcode(&mut self, address: u16) -> u8 {
        self.memory.fetch_opcode(address)
    }

    fn read_memory(&mut self, address: u16) -> u8 {
        self.memory.read_memory(address)
    }

    fn write_memory(&mut self, address: u16, value: u8) {
        self.memory.write_memory(address, value);
    }

    fn read_port(&mut self, port: u16) -> u8 {
        self.memory.read_port(port)
    }

    fn write_port(&mut self, port: u16, value: u8) {
        self.memory.write_port(port, value);
    }

    fn wait(&mut self, address: u16, cycles: u32) {
        self.memory.wait(address, cycles);
    }

    fn is_interrupt_requested(&self) -> bool {
        self.is_waiting && !self.is_forced
    }

    fn acknowledge_interrupt(&mut self) -> u8 {
        self.is_waiting = false;
        0xFF
    }

    fn take_nonmaskable_interrupt(&mut self) -> bool {
        self.is_forced && std::mem::take(&mut self.is_waiting)
    }
}

/// Generate the code of the last function in a source.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// The instructions with a semicolon between them, without notes.
fn list_last_instructions(source: &str) -> String {
    let functions = prepare_functions(&translate_file(source));
    let mut codes = generate_functions(&functions);
    for generated in &codes {
        let (function, code) = generated.as_ref().unwrap();
        assert_eq!(verify_code(function, code), Ok(()), "{source}\n{code}");
    }
    let (_, code) = codes.pop().unwrap().unwrap();
    let text = code.to_string();
    let lines = text.lines().skip(1).map(str::trim);
    let lines = lines.filter(|line| !line.starts_with(';'));
    lines.collect::<Vec<_>>().join("; ")
}

/// Verify the instructions of whole functions.
#[test]
fn verify_instructions() {
    for (source, expected) in [
        ("[interrupt] void f() { }", "EI; RETI"),
        ("[interrupt, at(0x66)] void f() { }", "RETN"),
        (
            "u8 a; [interrupt] void f() { a = 1; }",
            "PUSH AF; PUSH HL; LD A,1; LD HL,a; LD (HL),A; POP HL; POP AF; \
             EI; RETI",
        ),
        (
            "u8 a; [interrupt, at(0x66)] void f() { a = 1; }",
            "PUSH AF; PUSH HL; LD A,1; LD HL,a; LD (HL),A; POP HL; POP AF; \
             RETN",
        ),
        // There is one end, and only the first return has to jump to it.
        (
            "u8 a; [interrupt] void f() { if (a == 1) { return; } a = 2; }",
            "PUSH AF; PUSH BC; PUSH HL; PUSH IX; LD IX,0; ADD IX,SP; \
             LD HL,-1; ADD HL,SP; LD SP,HL; LD HL,a; LD A,(HL); \
             LD (IX-1),A; LD A,(IX-1); LD B,1; CP B; JP Z,.then; JP .end; \
             .then:; JP .exit; .end:; LD A,2; LD HL,a; LD (HL),A; .exit:; \
             LD SP,IX; POP IX; POP HL; POP BC; POP AF; EI; RETI",
        ),
        // A label of the block has the name.
        (
            "[interrupt] void f() { asm { .exit: NOP } }",
            ".exit: NOP; EI; RETI",
        ),
        // It never comes back, so nobody needs the registers.
        (
            "u8 a; [interrupt, noreturn] void f() { a = 1; while (true) { } }",
            "LD A,1; LD HL,a; LD (HL),A; JP .body; .body:; JP .body",
        ),
        // The assembly does all itself.
        ("[interrupt] naked void f() { asm { RETI } }", "RETI"),
    ] {
        assert_eq!(list_last_instructions(source), expected, "{source}");
    }
}

/// Verify which registers are saved, in the order of `PUSH`.
#[test]
fn verify_saved_registers() {
    const BOTH: &str = "AF BC DE HL AF BC DE HL";
    for (source, expected) in [
        // Calls are followed, also in a circle, and through several functions.
        ("void g() { } [interrupt] void f() { g(); }", ""),
        (
            "u8 a; void h() { a = 1; } void g() { h(); } \
             [interrupt] void f() { g(); }",
            "AF HL",
        ),
        (
            "u8 a; void g() { if (a == 0) { h(); } } void h() { g(); } \
             [interrupt] void f() { h(); }",
            "AF BC HL",
        ),
        // Nobody knows what these do.
        ("extern void g(); [interrupt] void f() { g(); }", BOTH),
        (
            "naked void g() { asm { RET } } [interrupt] void f() { g(); }",
            BOTH,
        ),
        (
            "function void G(); G g; [interrupt] void f() { g(); }",
            BOTH,
        ),
        // A promise says it.
        (
            "[destroys(DE)] extern void g(); [interrupt] void f() { g(); }",
            "DE",
        ),
        (
            "[destroys(B)] naked inline void g() { asm { LD B,1 } } \
             [interrupt] void f() { g(); }",
            "BC",
        ),
        (
            "[destroys(C_)] extern void g(); [interrupt] void f() { g(); }",
            BOTH,
        ),
        // In a function with assembly, it counts for the block. The rest of
        // the function changes more.
        (
            "u8 a; [destroys(E)] void g() { a = 1; asm { LD E,1 } } \
             [interrupt] void f() { g(); }",
            "AF DE HL",
        ),
        (
            "u8 a; [restores] void g() { a = 1; asm { CALL 5 } } \
             [interrupt] void f() { g(); }",
            "AF HL",
        ),
        (
            "[destroys(E)] void g() { asm { LD B,1 } } \
             [interrupt] void f() { g(); }",
            "DE",
        ),
        // What is in an asm block is known if nothing leaves it.
        ("[interrupt] void f() { asm { NOP } }", ""),
        ("[interrupt] void f() { asm { LD B,5 } }", "BC"),
        (
            "[interrupt] void f() { asm {\n.x: INC HL ; LD D,1\n} }",
            "HL",
        ),
        ("[interrupt] void f() { asm {\n.x:\n DJNZ .x\n} }", "BC"),
        ("[interrupt] void f() { asm {\n.x:\n jump .x\n} }", ""),
        ("[interrupt] void f() { asm { EXX } }", BOTH),
        ("[interrupt] void f() { asm { CALL 5 } }", BOTH),
        ("[interrupt] void f() { asm { rst 8 } }", BOTH),
        ("[interrupt] void f() { asm { JP 5 } }", BOTH),
        ("[interrupt] void f() { asm { JP (HL) } }", BOTH),
        ("[interrupt] void f() { asm { byte 5 } }", BOTH),
        (
            "u8 lives; [interrupt] void f() { asm { LD A,(lives) } }",
            "AF",
        ),
        (
            "[interrupt] void f() { [destroys(C)] asm { CALL 5 } }",
            "BC",
        ),
        ("[interrupt] void f() { [restores] asm { CALL 5 } }", ""),
        // IX is not among them, as the function keeps it.
        ("[interrupt] void f() { u8 x; }", "HL"),
    ] {
        let text = list_last_instructions(source);
        let words = text.split("; ").filter_map(|i| i.strip_prefix("PUSH "));
        let words: Vec<_> = words.filter(|name| *name != "IX").collect();
        // ADD HL,SP for a frame changes the flags, too.
        let expected = match source.contains("u8 x;") {
            true => "AF HL",
            false => expected,
        };
        assert_eq!(words.join(" "), expected, "{source}\n{text}");
    }
}

/// Verify that a program goes on with the same registers, and that the function
/// did its work.
#[test]
fn verify_registers() {
    let swapping = "naked void g() { asm { EXX\n EX AF,AF'\n LD A,1\n LD \
                    BC,2\n LD DE,3\n LD HL,4\n RET } } ";
    for (source, result) in [
        ("void handle() { border = 7; frames++; }", (7, 0x100)),
        (
            "void handle() { for (u8 i = 0; i < 5; i++) { \
             if (i == 3) { border = i; return; } frames += 2; } }",
            (3, 0x105),
        ),
        (
            "void handle() { add(3); border = get(); } \
             void add(u16 a) { frames += a; } u8 get() { return 9; }",
            (9, 0x102),
        ),
        // The sets are not in order after this one.
        (
            &format!("void handle() {{ g(); frames++; }} {swapping}"),
            (1, 0x100),
        ),
        (
            "void handle() { asm { LD E,8\n LD A,E\n LD (border),A } }",
            (8, 0xFF),
        ),
    ] {
        for (address, is_forced) in [(0x38, false), (0x66, true)] {
            let text = format!("{SECTION}[interrupt, at({address})] {source}");
            let enabled: &[bool] =
                if is_forced { &[true, false] } else { &[true] };
            for is_enabled in enabled {
                let found = run_interrupt(&text, is_forced, *is_enabled);
                assert_eq!(found, result, "{text}");
            }
        }
    }
}

/// Run an interrupt function in a program whose registers all have values.
///
/// # Arguments
/// * `source` - The program.
/// * `is_forced` - Whether it is the interrupt that `DI` does not stop.
/// * `is_enabled` - Whether others are allowed. This has to stay so.
///
/// # Returns
/// `border` and `frames` afterwards. They were 1 and 0xFF.
fn run_interrupt(source: &str, is_forced: bool, is_enabled: bool) -> (u8, u16) {
    let text = write_program(&translate_file(source), false).unwrap();
    let read_file = |_: &Path| Ok(text.clone().into_bytes());
    let result = assemble(Path::new("test.asm"), &read_file);
    let result = result.unwrap_or_else(|errors| panic!("{errors:?}\n{text}"));
    let mut memory = FlatMemory::new();
    memory.load_bytes(0, &result.image.unwrap().bytes);
    memory.load_bytes(0x8000, &[1, 0, 0xFF, 0]);
    let mut bus = TestBus {
        memory,
        is_waiting: true,
        is_forced,
    };
    let mut cpu = Cpu::new();
    let registers = &mut cpu.registers;
    (registers.a, registers.f) = (0x11, 0xD7);
    registers.set_bc(0x2233);
    registers.set_de(0x4455);
    registers.set_hl(0x6677);
    registers.alternate_af = 0x8828;
    registers.alternate_bc = 0x99AA;
    registers.alternate_de = 0xBBCC;
    registers.alternate_hl = 0xDDEE;
    (registers.ix, registers.iy) = (0x1234, 0x5678);
    (registers.sp, registers.pc) = (STACK, INTERRUPTED);
    (registers.iff1, registers.iff2) = (is_enabled, is_enabled);
    registers.interrupt_mode = 1;
    let mut expected = registers.clone();
    for _ in 0..MAXIMUM_STEPS {
        cpu.step(&mut bus);
        if !bus.is_waiting && cpu.registers.pc == INTERRUPTED {
            break;
        }
    }
    // These two always go on.
    expected.r = cpu.registers.r;
    expected.memptr = cpu.registers.memptr;
    assert_eq!(cpu.registers, expected, "{text}");
    let mut read = |address| bus.read_memory(address);
    (
        read(0x8000),
        u16::from_le_bytes([read(0x8002), read(0x8003)]),
    )
}

/// Verify that the verifier finds what is not saved.
#[test]
fn verify_mistakes() {
    let source = "u8 a; void g() { a = 1; } [interrupt] void f() { g(); }";
    let functions = prepare_functions(&translate_file(source));
    for (old, expected) in [
        ("PUSH AF", "SP is +2 from where it was at the start"),
        ("POP HL", "SP is -2 from where it was at the start"),
        ("RETI", "the code goes on behind its end"),
    ] {
        let mut code = generate_functions(&functions)[1].clone().unwrap().1;
        let is_old = |line: &Line| line.to_string().trim() == old;
        let place = code.lines.iter().position(is_old).unwrap();
        code.lines.remove(place);
        let found = verify_code(functions[1].as_ref().unwrap(), &code);
        assert_eq!(found.unwrap_err().text, expected, "{old}");
    }
    let function = functions[1].as_ref().unwrap();
    let code = generate_functions(&functions)[1].clone().unwrap().1;
    let build = |operation, register: RegisterName| {
        Line::Instruction(Instruction {
            operation,
            operands: vec![register.into()],
        })
    };
    for (old, new, expected) in [
        // Both are saved, but one comes back to the wrong place.
        ("POP HL", build(Operation::Pop, DE), "DE is not restored"),
        ("PUSH AF", build(Operation::Push, BC), "AF is not restored"),
        (
            "RETI",
            Line::Instruction(Instruction {
                operation: Operation::Return,
                operands: vec![],
            }),
            "this is not the right way back",
        ),
    ] {
        let mut code = code.clone();
        let is_old = |line: &&mut Line| line.to_string().trim() == old;
        *code.lines.iter_mut().find(is_old).unwrap() = new;
        let found = verify_code(function, &code);
        assert_eq!(found.unwrap_err().text, expected, "{old}");
    }
}

/// Verify that `zasm` may move an interrupt function, and only that.
#[test]
fn verify_places() {
    let source = format!(
        "{SECTION}[at(0x38), interrupt] void tick() {{ }} \
         [at(0x66), interrupt] naked void stop() {{ asm {{ RETN }} }} \
         [at(0x80)] void other() {{ }} [interrupt] void free() {{ }}"
    );
    let text = write_program(&translate_file(&source), false).unwrap();
    for (place, name) in [
        ("place 0x0038, jump", "tick"),
        ("place 0x0066, jump", "stop"),
        ("place 0x0080", "other"),
        ("place", "free"),
    ] {
        let expected = format!("\n{place}\nproc {name}\n");
        assert!(text.contains(&expected), "{expected}{text}");
    }
}
