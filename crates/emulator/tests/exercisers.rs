//! Runs the Z80 instruction exercisers ZEXDOC and ZEXALL.
//!
//! These take long, so they run only on request:
//! `cargo test --release --test exercisers -- --ignored`

use std::{fs, thread};

use emulator::cpu::Cpu;
use emulator::flat_memory::FlatMemory;

const DIRECTORY: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../third_party/zexall/");

/// Address at which CP/M loads programs.
const PROGRAM: u16 = 0x0100;
/// Address that programs call for CP/M services.
const SERVICE: u16 = 0x0005;
/// Value for the top of memory, where the stack starts.
const MEMORY_TOP: u16 = 0xF000;
/// Address of the list of tests in both exercisers.
const TEST_LIST: usize = 0x013A;
/// Number of threads that share the tests of one exerciser.
const THREAD_COUNT: usize = 6;

/// Run an exerciser with a part of its tests.
///
/// # Arguments
/// * `program` - The CP/M program.
/// * `part` - Which part, from 0 to `THREAD_COUNT - 1`.
///
/// # Returns
/// The text printed by the program, and the number of tests selected.
fn run_part(program: &[u8], part: usize) -> (String, usize) {
    let mut memory = FlatMemory::new();
    memory.load_bytes(PROGRAM, program);
    memory.load_bytes(SERVICE, &[0xC9]);
    memory.load_bytes(SERVICE + 1, &MEMORY_TOP.to_le_bytes());

    let list = &memory.bytes[TEST_LIST..];
    let tests: Vec<[u8; 2]> = list
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .take_while(|pair| *pair != [0, 0])
        .collect();
    let mut selected: Vec<u8> = tests
        .iter()
        .skip(part)
        .step_by(THREAD_COUNT)
        .flatten()
        .copied()
        .collect();
    let count = selected.len() / 2;
    selected.extend([0, 0]);
    memory.load_bytes(TEST_LIST as u16, &selected);

    let mut cpu = Cpu::new();
    cpu.registers.pc = PROGRAM;
    let mut text = String::new();
    while cpu.registers.pc != 0 {
        if cpu.registers.pc == SERVICE {
            print_output(&cpu, &memory, &mut text);
        }
        cpu.step(&mut memory);
    }
    (text, count)
}

/// Perform the CP/M print services.
///
/// # Arguments
/// * `cpu` - CPU that called the service.
/// * `memory` - Its memory.
/// * `text` - Text to extend.
fn print_output(cpu: &Cpu, memory: &FlatMemory, text: &mut String) {
    match cpu.registers.c {
        2 => text.push(cpu.registers.e.into()),
        9 => {
            let start = usize::from(cpu.registers.get_de());
            let characters = memory.bytes[start..]
                .iter()
                .take_while(|&&byte| byte != b'$');
            text.extend(characters.map(|&byte| char::from(byte)));
        }
        _ => {}
    }
}

/// Run all tests of an exerciser and check its report.
///
/// # Arguments
/// * `name` - File name of the program.
fn check_exerciser(name: &str) {
    let program = fs::read(format!("{DIRECTORY}{name}")).expect("program");
    let program = &program;
    thread::scope(|scope| {
        let parts: Vec<_> = (0..THREAD_COUNT)
            .map(|part| scope.spawn(move || run_part(program, part)))
            .collect();
        let mut total = 0;
        for part in parts {
            let (text, count) = part.join().expect("exerciser thread");
            println!("{text}");
            assert!(!text.contains("ERROR"), "{name} found errors");
            assert_eq!(text.matches("OK").count(), count, "tests passed");
            total += count;
        }
        assert_eq!(total, 67, "number of tests in {name}");
    });
}

/// Verify the documented behaviour of all instructions.
#[test]
#[ignore = "slow; run with --release -- --ignored"]
fn verify_zexdoc() {
    check_exerciser("zexdoc.com");
}

/// Verify all behaviour, including the undocumented flags.
#[test]
#[ignore = "slow; run with --release -- --ignored"]
fn verify_zexall() {
    check_exerciser("zexall.com");
}
