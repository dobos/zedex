//! Tests of the module `drive`.

use super::*;
use crate::memory::Memory;
use crate::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use crate::target::platform::spectrum::rom::ROM_SIZE;

/// Load a block as the ROM would.
///
/// # Arguments
/// * `address` - Where to load it.
/// * `size` - Number of bytes that the program expects.
/// * `flags` - Value of F, with carry to load.
/// * `block` - The block. The program expects the kind FF.
///
/// # Returns
/// The machine afterwards.
fn load(address: u16, size: u16, flags: u8, block: &[u8]) -> Machine {
    let mut machine = SPECTRUM_48.build_machine(vec![0; ROM_SIZE]).unwrap();
    machine.poke_memory(0x8000, 5);
    let registers = &mut machine.cpu.registers;
    registers.a = 0xFF;
    registers.f = flags;
    registers.ix = address;
    [registers.d, registers.e] = size.to_be_bytes();
    load_block(&mut machine, block);
    machine
}

/// Check whether the ROM would report success.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// True if carry is set.
fn is_successful(machine: &Machine) -> bool {
    machine.cpu.registers.f & CARRY_BIT != 0
}

/// Verify the results of good and bad blocks.
#[test]
fn verify_loading() {
    let block = [0xFF, 1, 2, 0xFF ^ 3];
    let machine = load(0x8000, 2, CARRY_BIT, &block);
    assert!(is_successful(&machine));
    assert_eq!(machine.copy_memory(0x8000, 3), [1, 2, 0]);
    assert_eq!(machine.cpu.registers.ix, 0x8002);
    assert_eq!(machine.cpu.registers.e, 0);

    let bad_checksum = [0xFF, 1, 2, 0];
    assert!(!is_successful(&load(0x8000, 2, CARRY_BIT, &bad_checksum)));
    assert!(!is_successful(&load(0x8000, 1, CARRY_BIT, &block)));
    assert!(!is_successful(&load(0x8000, 9, CARRY_BIT, &block)));

    let other_kind = load(0x8000, 2, CARRY_BIT, &[0, 1, 2, 3]);
    assert!(!is_successful(&other_kind));
    assert_eq!(other_kind.peek_memory(0x8000), 5);
    assert_eq!(other_kind.cpu.registers.e, 2);
}

/// Verify that a block does not change the ROM.
#[test]
fn verify_loading_into_rom() {
    let block = [0xFF, 1, 2, 0xFF ^ 3];
    let machine = load(0x3FFF, 2, CARRY_BIT, &block);
    assert!(is_successful(&machine));
    assert_eq!(machine.copy_memory(0x3FFF, 2), [0, 2]);
}

/// Verify that a block is loaded wherever there is RAM.
#[test]
fn verify_loading_into_low_ram() {
    let mut machine = Machine::new(1);
    machine
        .add_memory_at(0, Memory::create_ram("ram", 0x4000))
        .unwrap();
    let registers = &mut machine.cpu.registers;
    [registers.a, registers.f, registers.e] = [0xFF, CARRY_BIT, 2];
    registers.d = 0;
    registers.ix = 0x3FFF;
    load_block(&mut machine, &[0xFF, 1, 2, 0xFF ^ 3]);
    assert!(is_successful(&machine));
    assert_eq!(machine.copy_memory(0x3FFF, 2), [1, 0xFF]);
}

/// Verify the comparison with the memory.
#[test]
fn verify_comparing() {
    assert!(is_successful(&load(0x8000, 1, 0, &[0xFF, 5, 0xFA])));
    let machine = load(0x8000, 1, 0, &[0xFF, 6, 0xF9]);
    assert!(!is_successful(&machine));
    assert_eq!(machine.peek_memory(0x8000), 5);
}
