//! Random programs, calculated in different ways.
//!
//! * `verify_emulator`: the code for the Z80 on the emulator against the
//!   interpreter.
//! * `verify_interpreter`: the interpreter against GCC.
//!
//! So a mistake in the generator is found by the first, and one in the parser,
//! the checker or the steps by the second. The programs are the same each
//! time. For more of them, or to repeat one:
//!
//! ```text
//! ZEDEX_RANDOM_PROGRAMS=200 cargo test -p zcc --test random
//! ZEDEX_RANDOM_SEED=17 ZEDEX_RANDOM_PROGRAMS=1 cargo test -p zcc --test random
//! ```
//!
//! They are left in `target/tmp/random`.

mod numbers;
mod writer;

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use assembler::assembler::assemble;
use assembler::program::Program as Assembly;
use emulator::cpu::Cpu;
use emulator::flat_memory::FlatMemory;
use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::intermediate::{Function, NumberType};
use zcc::interpreter::{Memory, run_call};
use zcc::libraries::list_directories;
use zcc::lowering::{Translation, translate_program};
use zcc::program::Program;
use zcc::target::{generate_function, write_program};

use writer::{Call, RandomProgram, get_size};

/// Where the code begins, as the programs say.
const START: usize = 0x4000;
/// Where the stack begins.
const STACK: u16 = 0x3000;
/// Bytes above the arguments, which no function may change.
const ABOVE: Range<usize> = 0x3020..0x3100;
/// Where a function comes back to.
const RETURN_ADDRESS: u16 = 0x1000;
/// What `IX` and `IY` have before a call, and also afterwards.
const KEPT: (u16, u16) = (0x1234, 0x4321);
/// How many instructions a call can have.
const MAXIMUM_STEPS: usize = 2_000_000;

/// The code of a program for the Z80.
struct MachineCode {
    /// The functions that could be generated.
    functions: BTreeMap<String, Function>,
    assembly: Assembly,
}

/// Get a number from the environment.
///
/// # Arguments
/// * `name` - The variable.
/// * `default` - The number if it is not there.
///
/// # Returns
/// The number.
fn get_setting(name: &str, default: u64) -> u64 {
    let text = env::var(name).ok();
    text.map_or(default, |text| text.parse().expect("a number"))
}

/// List the programs to be tested.
///
/// # Arguments
/// * `count` - How many, if nobody says anything else.
///
/// # Returns
/// Their seeds.
fn list_seeds(count: u64) -> Range<u64> {
    let first = get_setting("ZEDEX_RANDOM_SEED", 1);
    first..first + get_setting("ZEDEX_RANDOM_PROGRAMS", count)
}

/// Write a file for a test.
///
/// # Arguments
/// * `name` - Its name.
/// * `text` - What is in it.
///
/// # Returns
/// Its path.
fn write_file(name: &str, text: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("random");
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join(name);
    fs::write(&path, text).unwrap();
    path
}

/// Translate a program into steps.
///
/// # Arguments
/// * `path` - Its file.
///
/// # Returns
/// The steps of all functions.
fn translate_file(path: &Path) -> Translation {
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
    let libraries = [PathBuf::from(library)];
    let libraries = list_directories(&libraries, Some("z80")).unwrap();
    let program = Program::read(path, &Definitions::new(), &libraries).unwrap();
    let checker = Checker::check(&program);
    let problems = checker.collect_problems(0);
    let mut errors = problems.iter().filter(|found| !found.kind.is_warning());
    if let Some(error) = errors.next() {
        panic!("{}:{error}", path.display());
    }
    assert!(!program.has_errors(), "{}", path.display());
    translate_program(&checker)
}

/// Run one call in the interpreter.
///
/// # Arguments
/// * `program` - The random program.
/// * `steps` - The same, translated.
/// * `call` - The call.
///
/// # Returns
/// The result, and then what is in each observed place.
fn execute_call(
    program: &RandomProgram,
    steps: &Translation,
    call: &Call,
) -> Vec<i64> {
    let mut memory = Memory::new(steps);
    let mut run = |text: &str| {
        let results = run_call(text, steps, &Definitions::new(), &mut memory);
        results.unwrap_or_else(|error| panic!("{text}: {error}"))[0]
    };
    let mut values = vec![run(&describe_call(call))];
    let places = 0..program.places.len();
    values.extend(places.map(|index| run(&format!("see{index}()"))));
    values
}

/// Describe a call.
///
/// # Arguments
/// * `call` - The call.
///
/// # Returns
/// How it is written in ZC.
fn describe_call(call: &Call) -> String {
    let arguments = call.arguments.iter().map(ToString::to_string);
    let arguments: Vec<_> = arguments.collect();
    format!("{}({})", call.name, arguments.join(", "))
}

/// Generate the code for the Z80.
///
/// # Arguments
/// * `steps` - The program. Functions that are too large are taken away.
/// * `change` - Changes the text before it is assembled.
///
/// # Returns
/// The code.
fn generate_code(
    steps: &mut Translation,
    change: fn(String) -> String,
) -> MachineCode {
    let operators = &steps.operators;
    steps.functions.retain(|function| {
        let function = function.as_ref().unwrap();
        let prepared = operators.prepare_function(function, true).unwrap();
        let gap = generate_function(&prepared).err();
        // Anything else that is missing would be a mistake of the test.
        gap.inspect(|gap| assert!(gap.text.contains("128"), "{}", gap.text))
            .is_none()
    });
    let text = write_program(steps, false);
    let text = text.unwrap_or_else(|faults| panic!("{:?}", faults[0]));
    let text = change(text);
    let read_file = |_: &Path| Ok(text.clone().into_bytes());
    let assembly = assemble(Path::new("random.asm"), &read_file)
        .unwrap_or_else(|errors| panic!("{:?}", errors[0]));
    let functions = steps.functions.iter().flatten();
    MachineCode {
        functions: functions
            .map(|function| (function.name.clone(), function.clone()))
            .collect(),
        assembly,
    }
}

/// Run one call on the emulator.
///
/// # Arguments
/// * `program` - The random program.
/// * `code` - Its code.
/// * `call` - The call.
///
/// # Returns
/// The same as `execute_call`.
///
/// # Errors
/// Fails if the function changed anything that it must not change.
fn run_code(
    program: &RandomProgram,
    code: &MachineCode,
    call: &Call,
) -> Result<Vec<i64>, String> {
    let function = &code.functions[&call.name];
    let names = &code.assembly.names;
    let get_address = |name: &str| names[name].value as usize;
    let image = &code.assembly.image.as_ref().unwrap().bytes;
    let mut memory = FlatMemory::new();
    memory.load_bytes(START as u16, image);
    memory.bytes[ABOVE].fill(0xEE);
    let mut cpu = Cpu::new();
    load_arguments(function, &call.arguments, &mut cpu, &mut memory);
    cpu.registers.pc = get_address(&call.name) as u16;
    let mut count = 0;
    while cpu.registers.pc != RETURN_ADDRESS {
        cpu.step(&mut memory);
        count += 1;
        if count > MAXIMUM_STEPS {
            return Err("it does not come back".into());
        }
    }

    let registers = &cpu.registers;
    if registers.sp != STACK + 2 {
        return Err(format!("SP is {:#06X}", registers.sp));
    }
    if (registers.ix, registers.iy) != KEPT {
        return Err("IX or IY has changed".into());
    }
    if memory.bytes[ABOVE].iter().any(|byte| *byte != 0xEE) {
        return Err("the stack of the caller has changed".into());
    }
    let result = function.results[0];
    let mut values = vec![result.convert_value(match result.get_size() {
        1 => registers.a.into(),
        _ => registers.get_hl().into(),
    })];
    let mut end = memory.bytes[START..START + image.len()].to_vec();
    for place in &program.places {
        let address = get_address(place.name) + place.offset;
        let bytes = address..address + get_size(place.kind);
        let value = i64::from(memory.bytes[address]);
        let high = i64::from(memory.bytes[address + 1]);
        values.push(match place.kind {
            "u8" => value,
            "i8" => NumberType::I8.convert_value(value),
            "u16" => value + 256 * high,
            _ => NumberType::I16.convert_value(value + 256 * high),
        });
        // The rest must be as it was.
        let bytes = bytes.start - START..bytes.end - START;
        end[bytes.clone()].copy_from_slice(&image[bytes]);
    }
    if end != *image {
        return Err("the program has changed itself".into());
    }
    Ok(values)
}

/// Load the arguments of a call, by the same rule as in the generator, but
/// written in another way.
///
/// # Arguments
/// * `function` - The function.
/// * `arguments` - Its arguments.
/// * `cpu` - The processor.
/// * `memory` - The memory with the stack.
fn load_arguments(
    function: &Function,
    arguments: &[i64],
    cpu: &mut Cpu,
    memory: &mut FlatMemory,
) {
    let registers = &mut cpu.registers;
    // Nobody may expect anything in a register without an argument.
    registers.a = 0x99;
    registers.f = 0xFF;
    let mut words = [0x5555, 0xBEEF, 0xDEAD].to_vec();
    let mut count = 0;
    let mut has_byte = false;
    for (variable, value) in function.variables.iter().zip(arguments) {
        let is_byte = variable.kind.get_size() == 1;
        if is_byte && !has_byte {
            registers.a = *value as u8;
            has_byte = true;
            continue;
        }
        // The unused half of a word can be anything, too.
        let word = *value as u16;
        let word = if is_byte { word & 0xFF | 0xA700 } else { word };
        if count < words.len() {
            words[count] = word;
        } else {
            words.push(word);
        }
        count += 1;
    }
    registers.set_hl(words[0]);
    registers.set_de(words[1]);
    registers.set_bc(words[2]);
    let mut stack = RETURN_ADDRESS.to_le_bytes().to_vec();
    stack.extend(words[3..].iter().flat_map(|word| word.to_le_bytes()));
    memory.load_bytes(STACK, &stack);
    registers.sp = STACK;
    (registers.ix, registers.iy) = KEPT;
}

/// Compare the emulator with the interpreter.
///
/// # Arguments
/// * `name` - How the files begin. Tests run at the same time, so each needs
///   its own: a file that another one is just writing would look empty.
/// * `seed` - The program.
/// * `change` - Changes the text for the assembler.
///
/// # Returns
/// How many functions were compared, and how many the program has.
///
/// # Errors
/// Fails with the first difference.
fn check_emulator(
    name: &str,
    seed: u64,
    change: fn(String) -> String,
) -> Result<(usize, usize), String> {
    let program = writer::write_program(seed);
    let path = write_file(&format!("{name}_{seed}.zc"), &program.zc);
    let mut steps = translate_file(&path);
    let code = generate_code(&mut steps, change);
    let calls = program.calls.iter();
    for call in calls.filter(|call| code.functions.contains_key(&call.name)) {
        let expected = Ok(execute_call(&program, &steps, call));
        let found = run_code(&program, &code, call);
        if found != expected {
            let names = "interpreter and emulator";
            let values = format!("{expected:?}\n{found:?}");
            return Err(describe_difference(&program, call, names, &values));
        }
    }
    // The others are helpers, or show what is in the observed places.
    let names = code.functions.keys();
    let count = names.filter(|name| name.starts_with("fun")).count();
    Ok((count, program.functions.len()))
}

/// Describe a difference.
///
/// # Arguments
/// * `program` - The program.
/// * `call` - The call.
/// * `names` - What was compared.
/// * `values` - The results of both, with those of the observed places.
///
/// # Returns
/// The text, with the function.
fn describe_difference(
    program: &RandomProgram,
    call: &Call,
    names: &str,
    values: &str,
) -> String {
    let index: usize = call.name["fun".len()..].parse().unwrap();
    let function = &program.functions[index];
    let call = describe_call(call);
    format!("{call}: {names} differ\n{values}\n{function}")
}

/// Verify the code for the Z80.
#[test]
fn verify_emulator() {
    let (mut count, mut all) = (0, 0);
    for seed in list_seeds(8) {
        let found = check_emulator("emulator", seed, |text| text);
        let found = found
            .unwrap_or_else(|text| panic!("ZEDEX_RANDOM_SEED={seed}: {text}"));
        count += found.0;
        all += found.1;
    }
    // Some may be too large for a frame, but not many.
    println!("{count} of {all} functions compared");
    assert!(count * 10 >= all * 9, "only {count} of {all} functions fit");
}

/// Verify that a mistake would be found.
#[test]
fn verify_mistakes() {
    let changes: [fn(String) -> String; 3] = [
        |text| text.replace("XOR E", "OR E"),
        |text| text.replace("SBC HL,DE", "ADD HL,DE"),
        |text| text.replace("LD SP,IX", "NOP"),
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let mut seeds = 1..=8;
        let is_found =
            seeds.any(|seed| check_emulator("mistake", seed, change).is_err());
        assert!(is_found, "change {index}");
    }
}

/// Verify the interpreter, and so all that comes before the generator.
#[test]
fn verify_interpreter() {
    let compiler = "g++";
    if Command::new(compiler).arg("--version").output().is_err() {
        println!("skipped, because there is no {compiler}");
        return;
    }
    for seed in list_seeds(4) {
        let program = writer::write_program(seed);
        let path = write_file(&format!("gcc_{seed}.zc"), &program.zc);
        let steps = translate_file(&path);
        let source = write_file(&format!("gcc_{seed}.cpp"), &program.c);
        let result = source.with_extension("out");
        let output = Command::new(compiler)
            .args(["-w", "-O0", "-std=gnu++17", "-o"])
            .args([&result, &source])
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "seed {seed}: {errors}");
        let output = Command::new(&result).output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.lines().count(), program.calls.len());
        for (call, expected) in program.calls.iter().zip(text.lines()) {
            let values = execute_call(&program, &steps, call);
            let values: Vec<_> =
                values.iter().map(ToString::to_string).collect();
            let found = values.join(" ");
            let values = format!("{expected}\n{found}");
            let names = "GCC and interpreter";
            assert!(
                found == expected,
                "ZEDEX_RANDOM_SEED={seed}: {}",
                describe_difference(&program, call, names, &values)
            );
        }
    }
}
