//! Tests of the module `ula`.

use super::*;
use crate::machine::Machine;
use crate::memory::Memory;

/// Build a machine with a ULA.
///
/// # Arguments
/// * `program` - Bytes at the start of the ROM.
///
/// # Returns
/// The machine.
fn build_machine(program: &[u8]) -> Machine {
    let mut rom = vec![0; 0x4000];
    rom[..program.len()].copy_from_slice(program);
    // INC HL; EI; RET
    rom[0x38..0x3B].copy_from_slice(&[0x23, 0xFB, 0xC9]);
    let mut machine = Machine::new(3_500_000);
    machine
        .add_memory_at(0, Memory::create_rom("rom", rom))
        .unwrap();
    let screen = Memory::create_ram("low", 0x4000).set_contended(true);
    let screen = machine.add_memory_at(0x4000, screen).unwrap();
    machine.add_device(Ula::new(screen, ULA_48, true));
    machine
}

/// Verify one interrupt per frame at the documented time.
#[test]
fn verify_interrupts() {
    // LD SP,8000; IM 1; EI; HALT; JR to HALT
    let program = [0x31, 0x00, 0x80, 0xED, 0x56, 0xFB, 0x76, 0x18, 0xFD];
    let mut machine = build_machine(&program);
    machine.run_cycles(ULA_48.frame_length - 10);
    assert_eq!(machine.cpu.registers.l, 0);
    machine.run_cycles(100);
    assert_eq!(machine.cpu.registers.l, 1);
    machine.run_cycles(99 * ULA_48.frame_length);
    assert_eq!(machine.cpu.registers.l, 100);
}

/// Verify that an interrupt which nobody accepts goes away.
#[test]
fn verify_missed_interrupt() {
    let mut machine = build_machine(&[0x18, 0xFE]);
    machine.run_cycles(ULA_48.frame_length + INTERRUPT_LENGTH + 4);
    machine.cpu.registers.sp = 0x7000;
    machine.cpu.registers.pc = 0x0039; // EI; RET
    machine.run_cycles(1000);
    assert_eq!(machine.cpu.registers.l, 0);
}

/// Verify that a frame shows memory and border at its end.
#[test]
fn verify_frame() {
    // LD A,2; OUT (FE),A; LD (4000),A; JR to itself
    let program = [0x3E, 2, 0xD3, 0xFE, 0x32, 0x00, 0x40, 0x18, 0xFE];
    let mut machine = build_machine(&program);
    machine.poke_memory(0x5800, 0x38 | 4);
    machine.run_cycles(1000);
    assert_eq!(machine.get_frame().unwrap().pixels[0], 0, "no frame yet");
    assert_eq!(machine.draw_picture().unwrap().pixels[0], 2);
    machine.run_cycles(ULA_48.frame_length);
    let frame = machine.get_frame().unwrap();
    assert_eq!(frame.pixels[0], 2);
    let first = 24 * 320 + 32;
    assert_eq!(frame.pixels[first + 5..first + 8], [7, 4, 7]);
}

/// Verify that the ULA draws from its memory, not from what the CPU sees.
#[test]
fn verify_hidden_screen() {
    let mut machine = Machine::new(3_500_000);
    let mut display = vec![0; 0x4000];
    display[0x1800] = 0x38 | 4;
    display[0] = 2;
    let hidden = Memory::create_rom("hidden", display);
    let hidden = machine.add_memory(hidden).unwrap();
    let visible = Memory::create_ram("visible", 0x4000);
    machine.add_memory_at(0x4000, visible).unwrap();
    machine.add_device(Ula::new(hidden, ULA_48, true));
    let first = 24 * 320 + 32;
    let expected = [7, 4, 7];
    let picture = machine.draw_picture().unwrap();
    assert_eq!(picture.pixels[first + 5..first + 8], expected);
    machine.run_cycles(ULA_48.frame_length + 10);
    let frame = machine.get_frame().unwrap();
    assert_eq!(frame.pixels[first + 5..first + 8], expected);
}

/// Verify the exchange of colors after 16 frames.
#[test]
fn verify_flashing() {
    let mut machine = build_machine(&[0x18, 0xFE]);
    machine.poke_memory(0x5800, 0x80 | 4);
    let first = 24 * 320 + 32;
    machine.run_cycles(16 * ULA_48.frame_length + 100);
    assert_eq!(machine.get_frame().unwrap().pixels[first], 0);
    machine.run_cycles(ULA_48.frame_length);
    assert_eq!(machine.get_frame().unwrap().pixels[first], 4);
}

/// Verify that the program can read a key.
#[test]
fn verify_key_port() {
    // LD A,BF; IN A,(FE); JR to the start
    let mut machine = build_machine(&[0x3E, 0xBF, 0xDB, 0xFE, 0x18, 0xFA]);
    machine.press_key(Key::Enter);
    machine.run_cycles(18);
    assert_eq!(machine.cpu.registers.a, 0xBE);
    machine.release_key(Key::Enter);
    machine.run_cycles(30);
    assert_eq!(machine.cpu.registers.a, 0xBF);
}

/// Verify the first and the last delays of the first and the last line.
#[test]
fn verify_delays() {
    let table = build_delay_table(&ULA_48);
    let list_delays = |start: u64, count: u64| -> Vec<u64> {
        (start..start + count)
            .map(|clock| table.get_delay(clock))
            .collect()
    };
    let last_line = 14_335 + 191 * 224;
    for start in [14_335, 14_335 + 224, last_line, last_line + 69_888] {
        let expected = [0, 6, 5, 4, 3, 2, 1, 0, 0, 6, 5];
        assert_eq!(list_delays(start - 1, 11), expected);
        let expected = [2, 1, 0, 0, 0, 0, 0, 0];
        assert_eq!(list_delays(start + 124, 8), expected);
    }
    let total: u64 = list_delays(0, 69_888).iter().sum();
    assert_eq!(total, 192 * 16 * 21, "nothing in the border");
}

/// Verify that the delays of the 128 are those of the 48K at other times.
#[test]
fn verify_delays_of_128() {
    let table = build_delay_table(&ULA_128);
    let last_line = 14_361 + 191 * 228;
    for start in [14_361, 14_361 + 228, last_line, last_line + 70_908] {
        let delays = (start - 1..start + 8).map(|clock| table.get_delay(clock));
        assert!(delays.eq([0, 6, 5, 4, 3, 2, 1, 0, 0]));
        assert_eq!(table.get_delay(start + 125), 1);
        assert_eq!(table.get_delay(start + 128), 0);
    }
    let total: u64 = (0..70_908).map(|clock| table.get_delay(clock)).sum();
    assert_eq!(total, 192 * 16 * 21, "nothing in the border");
}

/// Verify the delays of the +3 at both ends of a line, and that neither ports
/// nor internal work are delayed.
#[test]
fn verify_delays_of_plus3() {
    let table = build_delay_table(&ULA_PLUS3);
    let last_line = 14_361 + 191 * 228;
    for start in [14_361, 14_361 + 228, last_line, last_line + 70_908] {
        let delays =
            (start - 1..start + 10).map(|clock| table.get_delay(clock));
        assert!(delays.eq([0, 1, 0, 7, 6, 5, 4, 3, 2, 1, 0]));
        let delays =
            (start + 126..start + 131).map(|clock| table.get_delay(clock));
        assert!(delays.eq([3, 2, 1, 0, 0]));
    }
    let total: u64 = (0..70_908).map(|clock| table.get_delay(clock)).sum();
    assert_eq!(total, 192 * (16 * 28 + 1), "nothing in the border");
    for port in [0x40FE, 0x7FFD] {
        assert_eq!(table.find_port_stops(port, true), [false; 4]);
    }
    assert!(!table.has_internal_delays());
    assert!(build_delay_table(&ULA_128).has_internal_delays());
}

/// Verify what the tape input gives without a tape.
#[test]
fn verify_tape_input() {
    for (model, expected) in [
        (ULA_48, [0xBF, 0xFF]),
        (ULA_128, [0xBF, 0xFF]),
        (ULA_PLUS3, [0xBF, 0xBF]),
    ] {
        let mut machine = Machine::new(3_500_000);
        let screen = Memory::create_ram("low", 0x4000);
        let screen = machine.add_memory_at(0x4000, screen).unwrap();
        machine.add_device(Ula::new(screen, model, true));
        let inputs = [0x00, SPEAKER_BIT].map(|output| {
            machine.write_port(0x00FE, output);
            machine.read_port(0xFFFE)
        });
        assert_eq!(inputs, expected);
    }
}

/// Verify that a frame of the 128 is longer.
#[test]
fn verify_frame_of_128() {
    let mut machine = Machine::new(3_546_900);
    let screen = Memory::create_ram("low", 0x4000);
    let screen = machine.add_memory_at(0x4000, screen).unwrap();
    machine.add_device(Ula::new(screen, ULA_128, true));
    machine.poke_memory(0x5800, 4 << 3);
    let first = 24 * 320 + 32;
    for (cycles, color) in [(70_800, 0), (200, 4)] {
        machine.run_cycles(cycles);
        assert_eq!(machine.get_frame().unwrap().pixels[first], color);
    }
}

/// Verify the four kinds of ports.
#[test]
fn verify_port_stops() {
    let table = build_delay_table(&ULA_48);
    let describe_stops = |port, is_like_memory| {
        let stops = table.find_port_stops(port, is_like_memory);
        stops.map(|is_stopped| if is_stopped { 'C' } else { 'N' })
    };
    assert_eq!(describe_stops(0xBFFE, false), ['N', 'C', 'N', 'N']);
    assert_eq!(describe_stops(0x3FFF, false), ['N'; 4]);
    assert_eq!(describe_stops(0x40FE, true), ['C', 'C', 'N', 'N']);
    assert_eq!(describe_stops(0x7FFD, true), ['C'; 4]);
    assert_eq!(describe_stops(0xC0FE, false), ['N', 'C', 'N', 'N']);
    assert_eq!(describe_stops(0xC0FE, true), ['C', 'C', 'N', 'N']);
}
