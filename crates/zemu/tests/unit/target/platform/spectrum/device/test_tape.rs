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
