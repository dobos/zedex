//! Tests of the module `paging`.

use super::*;
use crate::memory::{Memory, MemoryMap};

/// Build a paging with small memories.
///
/// # Returns
/// The paging and its memories: `rom0`, `rom1` and `0` to `7`.
fn build_paging() -> (Paging, MemoryMap) {
    let mut map = MemoryMap::new();
    let mut add = |name: String| {
        map.add_memory(Memory::create_ram(&name, 0x4000)).unwrap()
    };
    let roms = std::array::from_fn(|number| add(format!("rom{number}")));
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
    let (mut paging, map) = build_paging();
    assert_eq!(describe_memories(&paging, &map), "rom0 5 2 0 5");
    for (value, expected) in [
        (0x03, "rom0 5 2 3 5"),
        (0x0F, "rom0 5 2 7 7"),
        (0x10, "rom1 5 2 0 5"),
        (0xC5, "rom0 5 2 5 5"),
    ] {
        let effect = paging.write_port(USUAL_PORT, value, 0);
        assert!(matches!(effect, Effect::Changed));
        assert_eq!(describe_memories(&paging, &map), expected);
    }
}

/// Verify that only A15 and A1 are looked at.
#[test]
fn verify_ports() {
    let (mut paging, map) = build_paging();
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
    let (mut paging, map) = build_paging();
    paging.write_port(USUAL_PORT, 0x31, 0);
    paging.write_port(USUAL_PORT, 0x00, 0);
    assert_eq!(describe_memories(&paging, &map), "rom1 5 2 1 5");
    assert!(paging.set_register("bank", 4));
    assert_eq!(describe_memories(&paging, &map), "rom1 5 2 4 5");
    paging.reset();
    assert_eq!(describe_memories(&paging, &map), "rom0 5 2 0 5");
    paging.write_port(USUAL_PORT, 0x06, 0);
    assert_eq!(describe_memories(&paging, &map), "rom0 5 2 6 5");
}

/// Verify the registers, and that impossible values are refused.
#[test]
fn verify_registers() {
    let (mut paging, _) = build_paging();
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
