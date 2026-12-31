//! Compares the delays by the ULA with the table of the FAQ.
//!
//! The FAQ of comp.sys.sinclair lists what each instruction does, such as
//! `pc:4,hl:3`: the CPU waits if PC is in slow memory, works for 4 T-states,
//! waits if HL is in slow memory, and works for 3 T-states.

use zemu::machine::Machine;
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;

/// First T-state of a frame with a delay.
const FIRST_DELAY: u64 = 14_335;

/// Bytes of an instruction and what it does. `2x1` is `1 x 2` in the FAQ: two
/// times 1 T-state. `n` is the address `NN`, `io` a port access.
const INSTRUCTIONS: [(&[u8], &str); 59] = [
    (&[0x00], "pc:4"),                                     // NOP
    (&[0x78], "pc:4"),                                     // LD A,B
    (&[0xE9], "pc:4"),                                     // JP (HL)
    (&[0xCB, 0x00], "pc:4 pc+1:4"),                        // RLC B
    (&[0xED, 0x44], "pc:4 pc+1:4"),                        // NEG
    (&[0xED, 0x57], "pc:4 pc+1:5"),                        // LD A,I
    (&[0x03], "pc:6"),                                     // INC BC
    (&[0xF9], "pc:6"),                                     // LD SP,HL
    (&[0x09], "pc:11"),                                    // ADD HL,BC
    (&[0xED, 0x4A], "pc:4 pc+1:11"),                       // ADC HL,BC
    (&[0x3E, 0], "pc:4 pc+1:3"),                           // LD A,0
    (&[0x7E], "pc:4 hl:3"),                                // LD A,(HL)
    (&[0x77], "pc:4 hl:3"),                                // LD (HL),A
    (&[0x12], "pc:4 de:3"),                                // LD (DE),A
    (&[0xDD, 0x7E, 1], "pc:4 pc+1:4 pc+2:3 pc+2:5x1 i:3"), // LD A,(IX+1)
    (&[0xDD, 0x77, 1], "pc:4 pc+1:4 pc+2:3 pc+2:5x1 i:3"), // LD (IX+1),A
    (&[0xCB, 0x46], "pc:4 pc+1:4 hl:3 hl:1"),              // BIT 0,(HL)
    (
        &[0xDD, 0xCB, 1, 0x46], // BIT 0,(IX+1)
        "pc:4 pc+1:4 pc+2:3 pc+3:3 pc+3:2x1 i:3 i:1",
    ),
    (&[0x01, 0, 0], "pc:4 pc+1:3 pc+2:3"), // LD BC,0
    (&[0xC3, 0, 0], "pc:4 pc+1:3 pc+2:3"), // JP 0
    (&[0x36, 0], "pc:4 pc+1:3 hl:3"),      // LD (HL),0
    (
        &[0xDD, 0x36, 1, 0], // LD (IX+1),0
        "pc:4 pc+1:4 pc+2:3 pc+3:3 pc+3:2x1 i:3",
    ),
    (&[0x3A, NN, NN], "pc:4 pc+1:3 pc+2:3 n:3"), // LD A,(nn)
    (&[0x22, NN, NN], "pc:4 pc+1:3 pc+2:3 n:3 n:3"), // LD (nn),HL
    (
        &[0xED, 0x43, NN, NN], // LD (nn),BC
        "pc:4 pc+1:4 pc+2:3 pc+3:3 n:3 n:3",
    ),
    (&[0x34], "pc:4 hl:3 hl:1 hl:3"), // INC (HL)
    (&[0xCB, 0xC6], "pc:4 pc+1:4 hl:3 hl:1 hl:3"), // SET 0,(HL)
    (
        &[0xDD, 0x34, 1], // INC (IX+1)
        "pc:4 pc+1:4 pc+2:3 pc+2:5x1 i:3 i:1 i:3",
    ),
    (
        &[0xDD, 0xCB, 1, 0xC6], // SET 0,(IX+1)
        "pc:4 pc+1:4 pc+2:3 pc+3:3 pc+3:2x1 i:3 i:1 i:3",
    ),
    (&[0xC1], "pc:4 sp:3 sp:3"), // POP BC
    (&[0xC9], "pc:4 sp:3 sp:3"), // RET
    (&[0xED, 0x4D], "pc:4 pc+1:4 sp:3 sp:3"), // RETI
    (&[0xC0], "pc:5 sp:3 sp:3"), // RET NZ, taken
    (&[0xC8], "pc:5"),           // RET Z, not taken
    (&[0xC5], "pc:5 sp:3 sp:3"), // PUSH BC
    (&[0xCF], "pc:5 sp:3 sp:3"), // RST 8
    (&[0xCD, 0, 0], "pc:4 pc+1:3 pc+2:3 pc+2:1 sp:3 sp:3"), // CALL 0
    (&[0xCC, 0, 0], "pc:4 pc+1:3 pc+2:3"), // CALL Z,0, not taken
    (&[0x18, 0], "pc:4 pc+1:3 pc+1:5x1"), // JR
    (&[0x28, 0], "pc:4 pc+1:3"), // JR Z, not taken
    (&[0x10, 0], "pc:5 pc+1:3 pc+1:5x1"), // DJNZ, taken
    (&[0xED, 0x67], "pc:4 pc+1:4 hl:3 hl:4x1 hl:3"), // RRD
    (&[0xDB, 0xFE], "pc:4 pc+1:3 io"), // IN A,(FE)
    (&[0xD3, 0xFE], "pc:4 pc+1:3 io"), // OUT (FE),A
    (&[0xD3, 0xFF], "pc:4 pc+1:3 io"), // OUT (FF),A
    (&[0xED, 0x78], "pc:4 pc+1:4 io"), // IN A,(C)
    (&[0xED, 0x79], "pc:4 pc+1:4 io"), // OUT (C),A
    (&[0xE3], "pc:4 sp:3 sp:4 sp:3 sp:3 sp:2x1"), // EX (SP),HL
    (&[0xED, 0xA0], "pc:4 pc+1:4 hl:3 de:3 de:2x1"), // LDI
    (&[0xED, 0xB0], "pc:4 pc+1:4 hl:3 de:3 de:2x1 de:5x1"), // LDIR
    (&[0xED, 0xB8], "pc:4 pc+1:4 hl:3 de:3 de:2x1 de:5x1"), // LDDR
    (&[0xED, 0xA1], "pc:4 pc+1:4 hl:3 hl:5x1"), // CPI
    (&[0xED, 0xB1], "pc:4 pc+1:4 hl:3 hl:5x1 hl:5x1"), // CPIR
    (&[0xED, 0xA2], "pc:4 pc+1:5 io hl:3"), // INI
    (&[0xED, 0xB2], "pc:4 pc+1:5 io hl:3 hl:5x1"), // INIR
    (&[0xED, 0xA3], "pc:4 pc+1:5 hl:3 io"), // OUTI
    (&[0xED, 0xB3], "pc:4 pc+1:5 hl:3 io hl:5x1"), // OTIR
    (&[0xDD, 0x00], "pc:4 pc+1:4"), // prefix without effect
    (&[0xDD, 0xE9], "pc:4 pc+1:4"), // JP (IX)
];

/// Stands for both bytes of the address `NN`. The test fills it in.
const NN: u8 = 0xAA;

/// Get the delay of the FAQ.
///
/// # Arguments
/// * `clock` - T-state of the first frame.
///
/// # Returns
/// T-states to wait.
fn get_delay(clock: u64) -> u64 {
    let Some(time) = clock.checked_sub(FIRST_DELAY) else {
        return 0;
    };
    let (line, position) = (time / 224, time % 224);
    if line >= 192 || position >= 128 {
        return 0;
    }
    6_u64.saturating_sub(position % 8)
}

/// Calculate from the FAQ when an instruction ends.
///
/// # Arguments
/// * `text` - What the instruction does.
/// * `clock` - When it begins.
/// * `is_code_slow` - True if the program is in slow memory.
/// * `is_data_slow` - True if all other addresses are.
/// * `port` - The port of `io`.
///
/// # Returns
/// The T-state behind it.
fn calculate_end(
    text: &str,
    mut clock: u64,
    is_code_slow: bool,
    is_data_slow: bool,
    port: u16,
) -> u64 {
    for part in text.split(' ') {
        if part == "io" {
            let is_high = port & 0xC000 == 0x4000;
            let stops = match (is_high, port & 1) {
                (false, 0) => "NCNN",
                (false, _) => "NNNN",
                (true, 0) => "CCNN",
                (true, _) => "CCCC",
            };
            for stop in stops.chars() {
                clock += if stop == 'C' { get_delay(clock) } else { 0 };
                clock += 1;
            }
            continue;
        }
        let (place, time) = part.split_once(':').unwrap();
        let (count, time) = time.split_once('x').unwrap_or(("1", time));
        let is_code = place.starts_with("pc");
        let is_slow = if is_code { is_code_slow } else { is_data_slow };
        for _ in 0..count.parse().unwrap() {
            clock += if is_slow { get_delay(clock) } else { 0 };
            clock += time.parse::<u64>().unwrap();
        }
    }
    clock
}

/// Run one instruction at a certain moment.
///
/// # Arguments
/// * `code` - Its bytes.
/// * `start` - The moment, in T-states since the machine started.
/// * `program` - Address of the instruction.
/// * `data` - Address in all register pairs.
///
/// # Returns
/// The T-state behind it.
fn run_instruction(code: &[u8], start: u64, program: u16, data: u16) -> u64 {
    let mut machine = SPECTRUM_48.build_machine(vec![0; 0x4000]).unwrap();
    // LD A,0 takes 7 T-states and all others are NOP, so any time can be met.
    let long_count =
        (0..4).find(|n| (start - n * 7).is_multiple_of(4)).unwrap();
    for number in 0..long_count {
        machine.poke_memory(number as u16 * 2, 0x3E);
    }
    machine.run_cycles(start);
    assert_eq!(machine.get_clock(), start);
    let mut bytes = code.to_vec();
    if let Some(place) = code.iter().position(|byte| *byte == NN) {
        bytes[place..place + 2].copy_from_slice(&data.to_le_bytes());
    }
    for (address, byte) in (program..).zip(bytes) {
        machine.poke_memory(address, byte);
    }
    let registers = &mut machine.cpu.registers;
    registers.pc = program;
    registers.sp = data;
    registers.ix = data;
    [registers.b, registers.c] = data.to_be_bytes();
    [registers.d, registers.e] = data.to_be_bytes();
    [registers.h, registers.l] = data.to_be_bytes();
    // No flag is set, and A is the high byte of the port of IN A,(n).
    registers.f = 0;
    registers.a = data.to_be_bytes()[0];
    finish_instruction(&mut machine);
    machine.get_clock()
}

/// Run one instruction with all its prefixes.
///
/// # Arguments
/// * `machine` - The machine at the instruction.
fn finish_instruction(machine: &mut Machine) {
    let start = machine.cpu.registers.pc;
    machine.step();
    // The CPU may take a prefix without effect as an instruction.
    if machine.peek_memory(start) == 0xDD
        && machine.cpu.registers.pc == start + 1
    {
        machine.step();
    }
}

/// Verify the time of each kind of instruction at 8 moments and with program
/// and data in slow and in fast memory.
#[test]
fn verify_instructions() {
    for (code, text) in INSTRUCTIONS {
        for moment in FIRST_DELAY - 1..FIRST_DELAY + 8 {
            for (program, data) in [
                (0x6000, 0x7080),
                (0x6000, 0x9080),
                (0x8000, 0x7080),
                (0x8000, 0x9080),
            ] {
                let is_code_slow = program < 0x8000;
                let is_data_slow = data < 0x8000;
                let port = find_port(code, data);
                let end = calculate_end(
                    text,
                    moment,
                    is_code_slow,
                    is_data_slow,
                    port,
                );
                assert_eq!(
                    run_instruction(code, moment, program, data) - moment,
                    end - moment,
                    "{code:02X?} at {program:04X} with {data:04X}, {moment}"
                );
            }
        }
    }
}

/// Find the port that an instruction uses.
///
/// # Arguments
/// * `code` - Its bytes.
/// * `data` - The address in all register pairs.
///
/// # Returns
/// The port. Without a meaning if the instruction uses none.
fn find_port(code: &[u8], data: u16) -> u16 {
    match code {
        [0xDB | 0xD3, low] => data & 0xFF00 | u16::from(*low),
        // OUTI and OTIR count B down before the access.
        [0xED, 0xA3 | 0xB3] => data - 0x100,
        _ => data,
    }
}

/// Verify the two examples of the FAQ: `LD (HL),A` at 25000 and at 40000.
#[test]
fn verify_examples() {
    assert_eq!(run_instruction(&[0x77], 14_335, 25_000, 26_000), 14_352);
    assert_eq!(run_instruction(&[0x77], 14_335, 40_000, 26_000), 14_344);
}
