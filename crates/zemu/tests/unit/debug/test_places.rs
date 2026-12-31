//! Tests of the module `places`.

use super::*;
use crate::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use crate::target::platform::spectrum::model::spectrum128::SPECTRUM_128;

/// Build a 128 with empty ROMs.
///
/// # Returns
/// The machine.
fn build_machine() -> Machine {
    SPECTRUM_128.build_machine(vec![0; 0x8000]).unwrap()
}

/// Find a memory.
///
/// # Arguments
/// * `machine` - The machine.
/// * `name` - Name of the memory.
///
/// # Returns
/// The memory.
fn find_memory(machine: &Machine, name: &str) -> MemoryHandle {
    machine.get_memory_map().find_memory(name).unwrap()
}

/// Verify which places the CPU is at, for each bank at `C000`.
#[test]
fn verify_reached_places() {
    let mut machine = build_machine();
    let memory = find_memory(&machine, "5");
    let visible = Place::Visible {
        address: 0xC123,
        memory,
    };
    let stored = Place::Stored {
        memory,
        offset: 0x0123,
    };
    let addresses = stored.list_addresses(machine.get_memory_map());
    assert_eq!(addresses, [0x4123, 0xC123]);
    for (bank, expected) in [(4, [false, false]), (5, [true, true])] {
        machine.write_port(0x7FFD, bank);
        let map = machine.get_memory_map();
        assert!(Place::Address(0xC123).is_reached(map, 0xC123));
        assert!(!Place::Address(0xC123).is_reached(map, 0x4123));
        let actual = [visible, stored].map(|one| one.is_reached(map, 0xC123));
        assert_eq!(actual, expected);
        assert!(!visible.is_reached(map, 0x4123));
        assert!(stored.is_reached(map, 0x4123));
        assert_eq!(visible.is_visible(map), expected[0]);
        assert!(stored.is_visible(map));
    }
}

/// Verify that a hidden place gets the layout in which it would be visible.
#[test]
fn verify_layouts() {
    let mut machine = build_machine();
    let memory = find_memory(&machine, "3");
    let place = Place::Stored { memory, offset: 1 };
    let map = machine.get_memory_map();
    let (address, layout) = place.build_layout(map).unwrap();
    assert_eq!(address, 0xC001);
    assert_eq!(layout.find_byte(0xC001), Some((memory, 1)));
    assert_eq!(layout.locate(0x8000), map.get_layout().locate(0x8000));
    machine.write_port(0x7FFD, 3);
    let map = machine.get_memory_map();
    let (_, layout) = place.build_layout(map).unwrap();
    assert_eq!(&layout, map.get_layout());
}

/// Verify the texts, which are what the user can enter.
#[test]
fn verify_texts() {
    let machine = build_machine();
    let map = machine.get_memory_map();
    let memory = find_memory(&machine, "rom1");
    let place = Place::Stored { memory, offset: 8 };
    let visible = Place::Visible { address: 8, memory };
    let texts = [Place::Address(8), visible, place].map(|one| one.format(map));
    assert_eq!(texts, ["0008", "rom1:0008", "rom1@0008"]);
    let build_text = |value| Condition { place, value }.format(map);
    assert_eq!(build_text(None), "if rom1@0008");
    assert_eq!(build_text(Some(5)), "if rom1@0008 == 05");
}

/// Verify that a machine without banks has only addresses.
#[test]
fn verify_machine_without_banks() {
    let machine = SPECTRUM_48.build_machine(vec![0; 0x4000]).unwrap();
    let map = machine.get_memory_map();
    let memory = find_memory(&machine, "high");
    let place = Place::Stored { memory, offset: 5 };
    assert_eq!(place.strip_memory(map), Place::Address(0x8005));
    let machine = build_machine();
    assert_eq!(place.strip_memory(machine.get_memory_map()), place);
}

/// Verify the conditions, also for a byte in a hidden bank.
#[test]
fn verify_conditions() {
    let mut machine = build_machine();
    let memory = find_memory(&machine, "3");
    let place = Place::Visible {
        address: 0xC000,
        memory,
    };
    let get_states = |machine: &Machine| {
        let conditions = [
            (place, None),
            (place, Some(7)),
            (Place::Address(0xC000), Some(7)),
        ];
        conditions
            .map(|(place, value)| Condition { place, value }.is_met(machine))
    };
    assert_eq!(get_states(&machine), [false, false, false]);
    machine.change_memory(memory, 0, 7);
    assert_eq!(get_states(&machine), [false, true, false]);
    machine.write_port(0x7FFD, 3);
    assert_eq!(get_states(&machine), [true, true, true]);
}
