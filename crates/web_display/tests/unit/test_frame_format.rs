//! Tests of the module `frame_format`.

use super::*;

/// Verify the bytes of a small frame.
#[test]
fn verify_format() {
    let frame = Frame {
        width: 3,
        height: 2,
        pixel_shape: (1, 2),
        palette: vec![[1, 2, 3], [4, 5, 6], [7, 8, 9]],
        pixels: vec![0, 1, 2, 2, 1, 0],
    };
    let expected = [
        3,
        0,
        2,
        0,
        1,
        0,
        2,
        0,
        2,
        2,
        1,
        2,
        3,
        4,
        5,
        6,
        7,
        8,
        9,
        0b0001_1000,
        0b1001_0000,
    ];
    assert_eq!(encode_frame(&frame), expected);
}
