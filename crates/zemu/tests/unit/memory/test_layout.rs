//! Tests of the module `layout`.

use super::*;

/// Build a mapping of a memory with 512 bytes.
///
/// # Arguments
/// * `number` - Number of the memory.
/// * `first` - First address.
///
/// # Returns
/// The mapping.
fn build_mapping(number: usize, first: u16) -> Mapping {
    Mapping {
        first,
        last: first + 0x1FF,
        memory: MemoryHandle(number),
        offset: 0,
    }
}

/// Verify that a later mapping covers an earlier one.
#[test]
fn verify_mappings() {
    let mappings = [build_mapping(0, 0x1000), build_mapping(1, 0x1100)];
    let layout = MemoryLayout::new(&mappings);
    for (address, expected) in [
        (0x0FFF, None),
        (0x10FF, Some((MemoryHandle(0), 0xFF))),
        (0x1100, Some((MemoryHandle(1), 0))),
        (0x12FF, Some((MemoryHandle(1), 0x1FF))),
        (0x1300, None),
    ] {
        assert_eq!(layout.find_byte(address), expected);
        let memory = expected.map(|(memory, _)| memory);
        assert_eq!(layout.locate(address), Location { address, memory });
    }
}

/// Verify that a part of a layout can be taken over in whole pages.
#[test]
fn verify_copied_part() {
    let mut layout = MemoryLayout::new(&[build_mapping(0, 0x1000)]);
    let other = MemoryLayout::new(&[build_mapping(1, 0x1000)]);
    layout.copy_part(&other, 0x1180, 0x1181);
    assert_eq!(layout.find_byte(0x10FF), Some((MemoryHandle(0), 0xFF)));
    assert_eq!(layout.find_byte(0x1100), Some((MemoryHandle(1), 0x100)));
}
