//! Checks the machine code against the disassembler and the CPU.
//!
//! Both belong to the emulator and share no code with the assembler.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use assembler::assembler::{Program, assemble};
use assembler::timing::measure_time;
use emulator::cpu::Cpu;
use emulator::disassembler::Disassembly;
use emulator::flat_memory::FlatMemory;

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Address of the instructions in these tests.
const ADDRESS: u16 = 0x8000;

/// Assemble a source text.
///
/// # Arguments
/// * `source` - The text.
///
/// # Returns
/// The program.
fn assemble_text(source: &str) -> Program {
    let read_file = |_: &Path| Ok(source.as_bytes().to_vec());
    match assemble(Path::new("test.asm"), &read_file) {
        Ok(program) => program,
        Err(errors) => panic!("{}", errors[0]),
    }
}

/// Disassemble the first instruction of some bytes.
///
/// # Arguments
/// * `bytes` - The bytes, at `ADDRESS`.
///
/// # Returns
/// The instruction.
fn disassemble_bytes(bytes: &[u8]) -> Disassembly {
    let read = |address: u16| {
        let index = usize::from(address.wrapping_sub(ADDRESS));
        bytes.get(index).copied().unwrap_or(0)
    };
    Disassembly::decode(&read, ADDRESS)
}

/// Build every instruction of the Z80 once.
///
/// # Returns
/// The instructions, without bytes that have no meaning.
fn build_instructions() -> Vec<Disassembly> {
    let mut starts: Vec<Vec<u8>> = Vec::new();
    for opcode in 0..=0xFF {
        starts.push(vec![opcode]);
        starts.push(vec![0xCB, opcode]);
        starts.push(vec![0xED, opcode]);
        for prefix in [0xDD, 0xFD] {
            starts.push(vec![prefix, opcode]);
            starts.push(vec![prefix, 0xCB, 0x85, opcode]);
        }
    }
    starts
        .into_iter()
        .map(|mut bytes| {
            bytes.extend([0x12, 0x34, 0x56]);
            disassemble_bytes(&bytes)
        })
        .filter(|instruction| !instruction.text.starts_with("DEFB"))
        .collect()
}

/// Verify the code of every instruction.
#[test]
fn verify_instructions() {
    let instructions = build_instructions();
    assert!(instructions.len() > 1600);
    for instruction in &instructions {
        let text = &instruction.text;
        let program = assemble_text(&format!("org {ADDRESS}\n{text}"));
        let bytes = program.build_image().unwrap().bytes;
        if bytes == instruction.bytes {
            continue;
        }
        // Some instructions exist twice: with a prefix that has no effect,
        // among those with ED, and BIT with an index register.
        assert_eq!(disassemble_bytes(&bytes).text, *text);
        let is_known = match instruction.bytes[..] {
            [0xED, ..] | [_, 0xCB, _, 0x40..=0x7F] => true,
            // Relative jumps differ in the distance, not in the target.
            [0xDD | 0xFD, ref rest @ ..] => {
                bytes[0] == rest[0] && bytes.len() == rest.len()
            }
            _ => false,
        };
        assert!(is_known, "{text}: {bytes:02X?}");
    }
}

/// Verify that the original ROM can be assembled again.
#[test]
fn verify_rom() {
    let rom = fs::read(ROM_FILE).expect("ROM");
    let read = |address: u16| rom.get(usize::from(address)).copied();
    let mut source = String::from("org 0\n");
    let mut address = 0;
    while usize::from(address) < rom.len() {
        let read = |address| read(address).unwrap_or(0);
        let instruction = Disassembly::decode(&read, address);
        address = instruction.get_end();
        let is_unique = {
            let text =
                format!("org {}\n{}", instruction.address, instruction.text);
            let image = assemble_text(&text).build_image().unwrap();
            image.bytes == instruction.bytes
        };
        if is_unique {
            source += &instruction.text;
        } else {
            let bytes: Vec<_> =
                instruction.bytes.iter().map(u8::to_string).collect();
            source += &format!("byte {}", bytes.join(","));
        }
        source.push('\n');
    }
    let image = assemble_text(&source).build_image().unwrap();
    assert_eq!(image.start, 0);
    assert!(image.bytes[..rom.len()] == rom, "the ROM is different");
}

/// Measure an instruction with the CPU.
///
/// # Arguments
/// * `bytes` - The instruction.
/// * `flags` - Value of `F`.
/// * `counter` - Value of `BC`.
///
/// # Returns
/// Its T-states.
fn run_instruction(bytes: &[u8], flags: u8, counter: u16) -> u32 {
    let mut memory = FlatMemory::new();
    memory.load_bytes(ADDRESS, bytes);
    let mut cpu = Cpu::new();
    cpu.registers.pc = ADDRESS;
    cpu.registers.f = flags;
    cpu.registers.set_bc(counter);
    cpu.registers.set_hl(0x9000);
    cpu.step(&mut memory);
    memory.clock as u32
}

/// Verify the time of every instruction.
#[test]
fn verify_times() {
    for instruction in build_instructions() {
        let mut times = BTreeSet::new();
        for flags in [0x00, 0xFF] {
            for counter in [0x0001, 0x0101, 0x0202] {
                let bytes = &instruction.bytes;
                times.insert(run_instruction(bytes, flags, counter));
            }
        }
        let time = measure_time(&instruction.bytes);
        let expected = BTreeSet::from([time.short, time.long]);
        assert_eq!(expected, times, "{}", instruction.text);
    }
}
