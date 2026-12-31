//! Tests of the module `memory`.

use super::*;

/// Build a map with a ROM at 0, a contended RAM at `4000` and a hidden RAM.
///
/// # Returns
/// The map, and the handles in this order.
fn build_map() -> (MemoryMap, [MemoryHandle; 3]) {
    let mut map = MemoryMap::new();
    let rom = Memory::create_rom("rom", vec![0x11; 0x4000]);
    let screen = Memory::create_ram("screen", 0x4000).set_contended(true);
    let bank = Memory::create_ram("bank", 0x4000);
    let handles =
        [rom, screen, bank].map(|memory| map.add_memory(memory).unwrap());
    map.place_memory(0x0000, handles[0]).unwrap();
    map.place_memory(0x4000, handles[1]).unwrap();
    map.refresh([]);
    (map, handles)
}

/// Build a mapping of 16K.
///
/// # Arguments
/// * `first` - First address of the CPU.
/// * `memory` - The memory.
///
/// # Returns
/// The mapping, from the start of the memory.
fn build_mapping(first: u16, memory: MemoryHandle) -> Mapping {
    Mapping {
        first,
        last: first + 0x3FFF,
        memory,
        offset: 0,
    }
}

/// Verify ROM, RAM and addresses without memory.
#[test]
fn verify_access() {
    let (mut map, [rom, screen, _]) = build_map();
    for address in [0x0123, 0x4123, 0x8123] {
        map.write_byte(address, 0x55);
    }
    assert_eq!(map.read_byte(0x0123), 0x11);
    assert_eq!(map.read_byte(0x4123), 0x55);
    assert_eq!(map.read_byte(0x8123), 0xFF);
    let writable = [0x3FFF, 0x4000, 0x7FFF, 0x8000];
    let writable = writable.map(|address| map.is_writable(address));
    assert_eq!(writable, [false, true, true, false]);
    assert!(map.poke_byte(0x0123, 0x66), "the debugger changes ROM");
    assert!(!map.poke_byte(0x8123, 0x66));
    assert_eq!(map.get_bytes(rom)[0x0123], 0x66);
    assert_eq!(map.get_bytes(screen)[0x0123], 0x55);
    assert_eq!(map.read_byte(0x8123), 0xFF);
}

/// Verify that one memory can be visible twice, and slow in both places.
#[test]
fn verify_double_visibility() {
    let (mut map, [_, screen, bank]) = build_map();
    map.refresh([build_mapping(0xC000, screen)]);
    map.write_byte(0xC123, 0x55);
    assert_eq!(map.read_byte(0x4123), 0x55);
    assert!(map.is_contended(0x4000) && map.is_contended(0xFFFF));
    let expected =
        [build_mapping(0x4000, screen), build_mapping(0xC000, screen)];
    assert_eq!(map.list_mappings(screen), expected);
    assert_eq!(map.locate_address(0xC123), Some((screen, 0x0123)));

    map.refresh([build_mapping(0xC000, bank)]);
    assert_eq!(map.read_byte(0xC123), 0);
    assert!(!map.is_contended(0xC000));
    assert_eq!(map.list_mappings(screen).len(), 1);
    assert_eq!(map.locate_address(0x8000), None);
}

/// Verify that a RAM can be hidden under a ROM.
#[test]
fn verify_ram_below_rom() {
    let (mut map, [rom, _, bank]) = build_map();
    map.refresh([build_mapping(0x8000, bank), build_mapping(0x8000, rom)]);
    map.write_byte(0x8123, 0x55);
    assert_eq!(map.read_byte(0x8123), 0x11);
    assert_eq!(map.get_bytes(bank)[0x0123], 0x55);
}

/// Verify a mapping of a part that is not at the start.
#[test]
fn verify_offset() {
    let (mut map, [_, _, bank]) = build_map();
    let mapping = Mapping {
        first: 0x8000,
        last: 0x81FF,
        memory: bank,
        offset: 0x1000,
    };
    map.refresh([mapping]);
    map.write_byte(0x81FF, 0x55);
    assert_eq!(map.get_bytes(bank)[0x11FF], 0x55);
    assert_eq!(map.list_mappings(bank), [mapping]);
    assert_eq!(map.locate_address(0x8200), None);
}

/// Verify the errors for memory that does not fit.
#[test]
fn verify_sizes() {
    let mut map = MemoryMap::new();
    for size in [0, 255, 257] {
        let error = map.add_memory(Memory::create_ram("ram", size));
        assert_eq!(error, Err(MemorySizeError { size }));
    }
    let size = 0x4100;
    let memory = map.add_memory(Memory::create_ram("ram", size)).unwrap();
    let error = Err(MemorySizeError { size });
    assert_eq!(map.place_memory(0xC000, memory), error);
    assert_eq!(map.place_memory(0x8080, memory), error);
    assert_eq!(map.place_memory(0xBF00, memory), Ok(()));
    assert_eq!(map.find_memory("ram"), Some(memory));
    assert_eq!(map.find_memory("rom"), None);
}
