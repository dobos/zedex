//! Tests of the places for pieces.

use super::*;

/// Verify the first gap that is large enough.
#[test]
fn verify_gaps() {
    let taken = [(0, 3), (8, 2), (9, 1), (20, 4)];
    for (start, size, expected) in [
        (0, 5, 3),
        (0, 6, 10),
        (0, 10, 10),
        (0, 11, 24),
        (4, 4, 4),
        (4, 5, 10),
        (21, 1, 24),
        (30, 1, 30),
    ] {
        assert_eq!(find_gap(&taken, start, size), expected, "{start} {size}");
    }
    assert_eq!(find_gap(&[], 7, 100), 7);
}
