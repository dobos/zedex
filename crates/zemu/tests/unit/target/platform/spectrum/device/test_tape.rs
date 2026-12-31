//! Tests of the module `tape`.

use super::*;

/// Verify the blocks of a file.
#[test]
fn verify_blocks() {
    let mut tape = Tape::from_bytes(&[2, 0, 0, 0, 3, 0, 1, 2, 3]).unwrap();
    assert_eq!(tape.read_block(), Some(&[0, 0][..]));
    assert_eq!(tape.read_block(), Some(&[1, 2, 3][..]));
    assert_eq!(tape.read_block(), None);
    assert_eq!(tape.position, 2);
}

/// Verify that files which are not tapes are refused.
#[test]
fn verify_damaged_files() {
    let read_error = |bytes: &[u8]| Tape::from_bytes(bytes).unwrap_err();
    assert_eq!(read_error(&[]), TapeError::Empty);
    assert_eq!(read_error(b"ZXTape!\x1A"), TapeError::OtherFormat);
    assert_eq!(read_error(&[1]), TapeError::DamagedBlock(0));
    assert_eq!(read_error(&[0, 0]), TapeError::DamagedBlock(0));
    let cut_off = [2, 0, 0, 0, 3, 0, 1, 2];
    assert_eq!(read_error(&cut_off), TapeError::DamagedBlock(4));
}
