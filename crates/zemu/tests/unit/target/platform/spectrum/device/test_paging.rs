//! Tests of the module `paging`.

use super::*;
use crate::memory::{Memory, MemoryMap};

/// Build a paging with its memories.
///
/// # Arguments
/// * `rom_count` - 2 for the 128, 4 for the +3.
///
/// # Returns
/// The paging and its memories: `rom0` and so on, and `0` to `7`.
fn build_paging(rom_count: usize) -> (Paging, MemoryMap) {
    let mut map = MemoryMap::new();
    let mut add = |name: String| {
        map.add_memory(Memory::create_ram(&name, 0x4000)).unwrap()
    };
    let roms = (0..rom_count).map(|number| add(format!("rom{number}")));
    let roms = roms.collect();
    let banks = std::array::from_fn(|number| add(number.to_string()));
    (Paging::new(roms, banks), map)
}

/// List the names of what the CPU sees, from the lowest address on.
///
/// # Arguments
/// * `paging` - The paging.
/// * `map` - Its memories.
///
/// # Returns
/// The names, separated by spaces. The last one is the displayed memory.
fn describe_memories(paging: &Paging, map: &MemoryMap) -> String {
    let mappings = paging.list_mappings();
    let starts: Vec<u16> = mappings.iter().map(|one| one.first).collect();
    assert_eq!(starts, [0, 0x4000, 0x8000, 0xC000]);
    let mut names: Vec<&str> = mappings
        .iter()
        .map(|one| map.get_view(one.memory).name)
        .collect();
    let screen = paging.get_displayed_memory().unwrap();
    names.push(map.get_view(screen).name);
    names.join(" ")
}

/// Verify what each bit of the port selects.
#[test]
fn verify_bits() {
    let (mut paging, map) = build_paging(2);
    assert_eq!(describe_memories(&paging, &map), "rom0 5 2 0 5");
    for (value, expected) in [
        (0x03, "rom0 5 2 3 5"),
        (0x0F, "rom0 5 2 7 7"),
        (0x10, "rom1 5 2 0 5"),
        (0xC5, "rom0 5 2 5 5"),
    ] {
        let effect = paging.write_port(0x7FFD, value, 0);
        assert!(matches!(effect, Effect::Changed));
        assert_eq!(describe_memories(&paging, &map), expected);
    }
}

/// Verify that only A15 and A1 are looked at.
#[test]
fn verify_ports() {
    let (mut paging, map) = build_paging(2);
    for port in [0xFFFD, 0x7FFE, 0xBFFD, 0x00FE] {
        paging.write_port(port, 0x01, 0);
        assert_eq!(describe_memories(&paging, &map), "rom0 5 2 0 5");
    }
    for (port, value) in [(0x0000, 1), (0x7FFC, 2), (0x3FFD, 3)] {
        paging.write_port(port, value, 0);
        let expected = format!("rom0 5 2 {value} 5");
        assert_eq!(describe_memories(&paging, &map), expected);
    }
}

/// Verify that the lock stops programs until a reset, but not the user.
#[test]
fn verify_lock() {
    let (mut paging, map) = build_paging(2);
    paging.write_port(0x7FFD, 0x31, 0);
    paging.write_port(0x7FFD, 0x00, 0);
    assert_eq!(describe_memories(&paging, &map), "rom1 5 2 1 5");
    assert!(paging.set_register("bank", 4));
    assert_eq!(describe_memories(&paging, &map), "rom1 5 2 4 5");
    paging.reset();
    assert_eq!(describe_memories(&paging, &map), "rom0 5 2 0 5");
    paging.write_port(0x7FFD, 0x06, 0);
    assert_eq!(describe_memories(&paging, &map), "rom0 5 2 6 5");
}

/// Verify the registers, and that impossible values are refused.
#[test]
fn verify_registers() {
    let (mut paging, _) = build_paging(2);
    for (name, value) in [("rom", 1), ("bank", 6), ("screen", 7), ("locked", 1)]
    {
        assert!(paging.set_register(name, value));
    }
    let registers = paging.list_registers();
    let values: Vec<u32> = registers.iter().map(|one| one.value).collect();
    assert_eq!(values, [1, 6, 7, 1]);
    assert!(paging.set_register("screen", 5));
    assert_eq!(paging.list_registers()[2].value, 5);
    for (name, value) in [
        ("rom", 2),
        ("bank", 8),
        ("screen", 6),
        ("locked", 2),
        ("x", 0),
    ] {
        assert!(!paging.set_register(name, value), "{name}");
    }
}

/// Verify the address lines that the +3 looks at, for both ports.
#[test]
fn verify_ports_of_plus3() {
    let (mut paging, map) = build_paging(4);
    // The first three are ports of the 128.
    for port in [0x0000, 0x3FFD, 0x2FFD, 0xFFFD, 0x7FFF, 0x1FFF, 0x9FFD] {
        let effect = paging.write_port(port, 0x01, 0);
        assert_eq!(effect, Effect::None, "{port:04X}");
    }
    paging.write_port(0x4000, 0x16, 0);
    assert_eq!(describe_memories(&paging, &map), "rom1 5 2 6 5");
    paging.write_port(0x1000, 0x04, 0);
    assert_eq!(describe_memories(&paging, &map), "rom3 5 2 6 5");
    paging.write_port(0x1FFC, 0x07, 0);
    assert_eq!(describe_memories(&paging, &map), "4 7 6 3 5");
}

/// Verify the registers of the +3, and when they cannot be changed.
#[test]
fn verify_registers_of_plus3() {
    let (mut paging, map) = build_paging(4);
    for rom in 0..4 {
        assert!(paging.set_register("rom", rom));
        let expected = format!("rom{rom} 5 2 0 5");
        assert_eq!(describe_memories(&paging, &map), expected);
        assert_eq!(paging.list_registers()[0].value, rom);
    }
    assert!(!paging.set_register("rom", 4));
    for (number, expected) in [
        (1, "0 1 2 3 5"),
        (2, "4 5 6 7 5"),
        (3, "4 5 6 3 5"),
        (4, "4 7 6 3 5"),
    ] {
        assert!(paging.set_register("ram_only", number));
        assert_eq!(describe_memories(&paging, &map), expected);
        assert_eq!(paging.list_registers()[4].value, number);
        assert!(!paging.set_register("rom", 0), "there is none");
    }
    assert!(!paging.set_register("ram_only", 5));
    assert!(paging.set_register("ram_only", 0));
    assert_eq!(describe_memories(&paging, &map), "rom1 5 2 0 5");
    let (mut paging, _) = build_paging(2);
    assert!(!paging.set_register("ram_only", 1));
}

/// Verify that the usual place of a bank comes before its special ones.
#[test]
fn verify_possible_places() {
    for (rom_count, expected) in
        [(2, [0xC000].as_slice()), (4, &[0xC000, 0x0000])]
    {
        let (paging, _) = build_paging(rom_count);
        let mappings = paging.list_possible_mappings().into_iter();
        let places = mappings.filter(|one| one.memory == paging.banks[0]);
        let places: Vec<u16> = places.map(|one| one.first).collect();
        assert_eq!(places, expected);
    }
}
