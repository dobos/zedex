//! Tests of the module `ula`.

use super::*;
use crate::device::memory::MemoryBlock;
use crate::machine::Machine;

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
    machine.add_device(MemoryBlock::create_rom("rom", 0, rom).unwrap());
    machine.add_device(Ula::default());
    machine
}

/// Verify one interrupt per frame at the documented time.
#[test]
fn verify_interrupts() {
    // LD SP,8000; IM 1; EI; HALT; JR to HALT
    let program = [0x31, 0x00, 0x80, 0xED, 0x56, 0xFB, 0x76, 0x18, 0xFD];
    let mut machine = build_machine(&program);
    machine.run_cycles(FRAME_LENGTH - 10);
    assert_eq!(machine.cpu.registers.l, 0);
    machine.run_cycles(100);
    assert_eq!(machine.cpu.registers.l, 1);
    machine.run_cycles(99 * FRAME_LENGTH);
    assert_eq!(machine.cpu.registers.l, 100);
}

/// Verify that an interrupt which nobody accepts goes away.
#[test]
fn verify_missed_interrupt() {
    let mut machine = build_machine(&[0x18, 0xFE]);
    machine.run_cycles(FRAME_LENGTH + INTERRUPT_LENGTH + 4);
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
    machine.run_cycles(FRAME_LENGTH);
    let frame = machine.get_frame().unwrap();
    assert_eq!(frame.pixels[0], 2);
    let first = 24 * 320 + 32;
    assert_eq!(frame.pixels[first + 5..first + 8], [7, 4, 7]);
}

/// Verify the exchange of colors after 16 frames.
#[test]
fn verify_flashing() {
    let mut machine = build_machine(&[0x18, 0xFE]);
    machine.poke_memory(0x5800, 0x80 | 4);
    let first = 24 * 320 + 32;
    machine.run_cycles(16 * FRAME_LENGTH + 100);
    assert_eq!(machine.get_frame().unwrap().pixels[first], 0);
    machine.run_cycles(FRAME_LENGTH);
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
