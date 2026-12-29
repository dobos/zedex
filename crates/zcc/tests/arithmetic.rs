//! Runs the functions of `import <arithmetic.zc>` on the emulator, and compares
//! them with the operators of Rust: those for the Z80, and those for every
//! processor, which have no assembly.

use std::fs;
use std::path::{Path, PathBuf};

use assembler::assembler::assemble;
use assembler::program::Program as Assembly;
use emulator::cpu::Cpu;
use emulator::flat_memory::FlatMemory;
use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::libraries::list_directories;
use zcc::lowering::translate_program;
use zcc::program::Program;
use zcc::target::write_program;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The platform, and how many of its values are tested: all.
const ASSEMBLY: (Option<&str>, usize) = (Some("z80"), 1);
/// The same functions without assembly. They are slow, so one of 37 values is
/// tested.
const PURE: (Option<&str>, usize) = (None, 37);

/// Where the program begins.
const START: u16 = 0x8000;
/// Where the stack begins, with the return address.
const STACK: u16 = 0x7000;
/// Where a function comes back to.
const RETURN_ADDRESS: u16 = 0x1000;

/// Uses all functions of the library, so that none is left out.
const SOURCE: &str = "import <arithmetic.zc>;
    section TEST { start = 0x8000; size = 0x1000; default; }
    u8 a(u8 x, u8 y) { return x * y; }
    u8 b(u8 x, u8 y) { return x / y; }
    i8 c(i8 x, i8 y) { return x / y; }
    u16 d(u16 x, u16 y) { return x * y; }
    u16 e(u16 x, u16 y) { return x / y; }
    i16 f(i16 x, i16 y) { return x / y; }";

/// Compile a program that uses the library.
///
/// # Arguments
/// * `name` - The name of the file.
/// * `platform` - Whose version of the functions is taken.
/// * `source` - The program.
///
/// # Returns
/// Its code.
fn compile(name: &str, platform: Option<&str>, source: &str) -> Assembly {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).unwrap();
    let libraries = [PathBuf::from(PROJECT).join("library")];
    let libraries = list_directories(&libraries, platform).unwrap();
    let program =
        Program::read(&path, &Definitions::new(), &libraries).unwrap();
    assert!(!program.has_errors());
    let checker = Checker::check(&program);
    for index in 0..program.sources.len() {
        let problems = checker.collect_problems(index);
        assert_eq!(problems, [], "file {index}");
    }
    let text = write_program(&translate_program(&checker), false).unwrap();
    let read_file = |_: &Path| Ok(text.clone().into_bytes());
    let code = assemble(Path::new("library.asm"), &read_file);
    code.unwrap_or_else(|errors| panic!("{}", errors[0]))
}

/// A runner calls functions of the library.
struct Runner {
    code: Assembly,
    cpu: Cpu,
    memory: FlatMemory,
    /// One of so many values is tested.
    step: usize,
}

impl Runner {
    /// Build a runner with all functions.
    ///
    /// # Arguments
    /// * `name` - The name for the program. Each test has its own.
    /// * `version` - The platform, and one of how many values is tested.
    ///
    /// # Returns
    /// The runner.
    fn new(name: &str, version: (Option<&str>, usize)) -> Self {
        let (platform, step) = version;
        let code = compile(name, platform, SOURCE);
        let mut memory = FlatMemory::new();
        memory.load_bytes(START, &code.image.as_ref().unwrap().bytes);
        Self {
            code,
            cpu: Cpu::new(),
            memory,
            step,
        }
    }

    /// Call a function.
    ///
    /// # Arguments
    /// * `address` - Where it is.
    /// * `is_byte` - Whether its values have 8 bits.
    /// * `left` - The first value.
    /// * `right` - The second value.
    ///
    /// # Returns
    /// The result, and what is where the rest of a division comes back.
    fn run(
        &mut self,
        address: u16,
        is_byte: bool,
        left: u16,
        right: u16,
    ) -> (u16, u16) {
        let return_address = RETURN_ADDRESS.to_le_bytes();
        self.memory.load_bytes(STACK, &return_address);
        let registers = &mut self.cpu.registers;
        registers.pc = address;
        registers.sp = STACK;
        registers.set_bc(0xA55A);
        if is_byte {
            registers.a = left as u8;
            registers.set_hl(0x5500 | right);
            registers.set_de(0xC33C);
        } else {
            registers.a = 0x99;
            registers.set_hl(left);
            registers.set_de(right);
        }
        while self.cpu.registers.pc != RETURN_ADDRESS {
            self.cpu.step(&mut self.memory);
        }
        let registers = &self.cpu.registers;
        assert_eq!(registers.sp, STACK + 2);
        if is_byte {
            (registers.a.into(), registers.get_hl() & 0xFF)
        } else {
            (registers.get_hl(), registers.get_de())
        }
    }

    /// Verify a function with many values.
    ///
    /// # Arguments
    /// * `name` - The function.
    /// * `is_byte` - Whether its values have 8 bits.
    /// * `values` - Pairs of values.
    /// * `calculate` - The right result, and the rest if there is one.
    fn verify(
        &mut self,
        name: &str,
        is_byte: bool,
        values: impl Iterator<Item = (u16, u16)>,
        calculate: impl Fn(u16, u16) -> (u16, Option<u16>),
    ) {
        let (start, mut calls) = (self.memory.clock, 0);
        let address = self.code.names[name].value as u16;
        for (left, right) in values.step_by(self.step) {
            calls += 1;
            let (result, rest) = self.run(address, is_byte, left, right);
            let expected = calculate(left, right);
            let rest = expected.1.map(|_| rest);
            assert_eq!((result, rest), expected, "{name}({left}, {right})");
        }
        println!("{name}: {} T-states", (self.memory.clock - start) / calls);
    }
}

/// List all pairs of two bytes.
///
/// # Returns
/// The pairs.
fn list_bytes() -> impl Iterator<Item = (u16, u16)> {
    (0..=0xFFFF).map(|pair: u16| (pair >> 8, pair & 0xFF))
}

/// List pairs of words: all of some that are special, and others by chance.
///
/// # Returns
/// The pairs.
fn list_words() -> impl Iterator<Item = (u16, u16)> {
    let special = [
        0, 1, 2, 3, 7, 10, 127, 128, 255, 256, 257, 0x7FFF, 0x8000, 0x8001,
        0xFF00, 0xFFFE, 0xFFFF,
    ];
    let pairs = special
        .into_iter()
        .flat_map(move |left| special.map(|right| (left, right)));
    let mut state = 1u32;
    let others = (0..60_000).map(move |index| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (left, right) = ((state >> 16) as u16, state as u16 >> 3);
        // Small numbers are more usual in programs.
        match index % 3 {
            0 => (left, right.wrapping_mul(9)),
            1 => (left, right & 0xFF),
            _ => (left & 0xFF, right & 0x3F),
        }
    });
    pairs.chain(others)
}

/// Verify all products and quotients with 8 bits.
///
/// # Arguments
/// * `runner` - The library.
fn check_bytes(mut runner: Runner) {
    runner.verify("multiply_u8", true, list_bytes(), |a, b| {
        ((a * b) & 0xFF, None)
    });
    runner.verify("divide_u8", true, list_bytes(), |a, b| {
        // This is what a division by 0 gives.
        let result = a.checked_div(b).unwrap_or(0xFF);
        (result, Some(a.checked_rem(b).unwrap_or(a)))
    });
    let values = list_bytes().filter(|(_, b)| *b != 0);
    runner.verify("divide_i8", true, values, |a, b| {
        let (a, b) = (a as u8 as i8, b as u8 as i8);
        let result = a.wrapping_div(b) as u8;
        (result.into(), Some((a.wrapping_rem(b) as u8).into()))
    });
}

/// Verify products and quotients with 16 bits.
///
/// # Arguments
/// * `runner` - The library.
fn check_words(mut runner: Runner) {
    runner.verify("multiply_u16", false, list_words(), |a, b| {
        (a.wrapping_mul(b), None)
    });
    runner.verify("divide_u16", false, list_words(), |a, b| {
        let result = a.checked_div(b);
        // The first 8 rounds can be left out. The quotient is shorter then.
        let without = if a < 0x100 { 0xFF } else { 0xFFFF };
        let rest = a.checked_rem(b).unwrap_or(a);
        (result.unwrap_or(without), Some(rest))
    });
    let values = list_words().filter(|(_, b)| *b != 0);
    runner.verify("divide_i16", false, values, |a, b| {
        let (a, b) = (a as i16, b as i16);
        let result = a.wrapping_div(b) as u16;
        (result, Some(a.wrapping_rem(b) as u16))
    });
}

/// Verify the library.
#[test]
fn verify_assembly() {
    check_bytes(Runner::new("arithmetic_bytes.zc", ASSEMBLY));
    check_words(Runner::new("arithmetic_words.zc", ASSEMBLY));
}

/// Verify the functions without assembly.
#[test]
fn verify_pure() {
    check_bytes(Runner::new("pure_bytes.zc", PURE));
    check_words(Runner::new("pure_words.zc", PURE));
}

/// Verify that a program has only the functions that it uses.
#[test]
fn verify_size() {
    let source = |body: &str| {
        format!(
            "import <arithmetic.zc>;
            section TEST {{ start = 0x8000; size = 0x1000; default; }}
            {body}"
        )
    };
    let names = |body: &str| {
        let code = compile("arithmetic_size.zc", ASSEMBLY.0, &source(body));
        let names = code.names.keys();
        let names = names.filter(|n| n.contains("_u") && !n.contains('.'));
        names.cloned().collect::<Vec<_>>()
    };
    assert_eq!(names("u8 f(u8 a) { return a * 10; }").len(), 0);
    assert_eq!(names("u8 f(u8 a) { return a / 10; }"), ["divide_u8"]);
}
