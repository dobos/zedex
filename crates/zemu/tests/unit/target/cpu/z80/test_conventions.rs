//! Checks how instructions are recognized.

use super::*;

/// Verify which routines are only a jump to a register.
#[test]
fn verify_jumps() {
    for (bytes, expected) in [
        ([0xE9, 0xC9], 1),
        ([0xDD, 0xE9], 1),
        ([0xFD, 0xE9], 1),
        ([0xC5, 0xC9], 2),
        ([0xD5, 0xC9], 2),
        ([0xE5, 0xC9], 2),
        // PUSH AF, which is no address; PUSH HL and POP HL; PUSH IX; RET
        ([0xF5, 0xC9], 0),
        ([0xE5, 0xE1], 0),
        ([0xDD, 0xE5], 0),
        ([0xC9, 0xC9], 0),
    ] {
        assert_eq!(count_jump_steps(bytes), expected, "{bytes:02X?}");
    }
}

/// Verify which instruction sets the frame pointer.
#[test]
fn verify_frame_start() {
    assert!(is_frame_start([0xDD, 0x39]));
    // ADD IY,SP; ADD IX,DE; ADD HL,SP
    for bytes in [[0xFD, 0x39], [0xDD, 0x19], [0x39, 0xDD]] {
        assert!(!is_frame_start(bytes), "{bytes:02X?}");
    }
}
