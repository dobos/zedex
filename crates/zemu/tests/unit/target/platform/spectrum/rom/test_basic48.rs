//! Tests of the module `basic48`.

use super::*;
use crate::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use crate::target::platform::spectrum::rom::ROM_SIZE;

/// Verify which blocks are headers when the ROM saves them.
#[test]
fn verify_saved_headers() {
    let mut machine = SPECTRUM_48.build_machine(vec![0; ROM_SIZE]).unwrap();
    let bytes = b"\x03\x60 screen  \x00\x1B\x00\x40\x00\x80";
    for (address, byte) in (0x9000..).zip(bytes) {
        machine.poke_memory(address, *byte);
    }
    let expected = Header {
        kind: "Bytes",
        name: "\u{a3} screen".to_string(),
        size: 6912,
    };
    for (kind, size, header) in [
        (0, 17, Some(expected)),
        // The data of a file can also have 17 bytes.
        (0xFF, 17, None),
        (0, 18, None),
    ] {
        let registers = &mut machine.cpu.registers;
        registers.a = kind;
        registers.ix = 0x9000;
        [registers.d, registers.e] = [0, size];
        assert_eq!(Basic48.read_saved_header(&machine), header);
    }
    machine.cpu.registers.e = 17;
    machine.poke_memory(0x9000, 4);
    assert_eq!(Basic48.read_saved_header(&machine), None);
}
