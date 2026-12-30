//! Tests of what is shorter on the Z80.

use super::*;

/// Verify the largest buffer that is better than pieces.
#[test]
fn verify_buffers() {
    for (values, stored, written, longest, expected) in [
        // One address.
        (1, 2, 0, 0, 82),
        // One number with 8 bits, then two different ones.
        (1, 1, 1, 4, 110),
        (2, 3, 2, 6, 184),
        // A struct outside of functions.
        (0, 0, 1, 9, 69),
        // Without a block, pieces are always better.
        (0, 0, 0, 0, 0),
    ] {
        let is_better = |size: &i64| {
            is_buffer_smaller(&StringNeeds {
                size: *size,
                values,
                stored,
                written,
                longest,
            })
        };
        let size = (0..=255).take_while(is_better).last();
        assert_eq!(size, Some(expected), "{values} values, {written} written");
        assert!(!is_better(&(expected + 1)));
    }
}

/// Verify when a function writes the callbacks.
#[test]
fn verify_callback_functions() {
    let found = [0, 1, 2, 3].map(is_callback_function_shorter);
    assert_eq!(found, [false, false, true, true]);
}
