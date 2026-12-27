//! Tests of the module `screen`.

use super::*;

/// Verify the order of rows, the colours and flashing.
#[test]
fn verify_decoding() {
    let mut memory = vec![0; DISPLAY_SIZE];
    // Second pixel row, first character: only the leftmost pixel is set.
    memory[256] = 0x80;
    // Flashing, bright, red paper, green ink.
    memory[COLOUR_OFFSET] = 0xC0 | (2 << 3) | 4;
    let picture = decode_screen(&memory, false);
    assert_eq!(picture.pixels[WIDTH..WIDTH + 2], [12, 10]);
    assert_eq!(picture.pixels[0], 10);
    let picture = decode_screen(&memory, true);
    assert_eq!(picture.pixels[WIDTH..WIDTH + 2], [10, 12]);

    let picture = add_border(&picture, 3);
    assert_eq!((picture.width, picture.height), (320, 240));
    assert_eq!(picture.pixels.len(), 320 * 240);
    let first = BORDER_HEIGHT * 320 + BORDER_WIDTH;
    assert_eq!(picture.pixels[first - 1..first + 1], [3, 12]);
    assert!(picture.pixels[..first].iter().all(|pixel| *pixel == 3));
}

/// Verify that every row of display memory is used exactly once.
#[test]
fn verify_row_offsets() {
    let mut offsets: Vec<usize> = (0..HEIGHT).map(compute_row_offset).collect();
    // Known addresses of rows 1, 8, 64 and 191.
    assert_eq!(offsets[1], 0x0100);
    assert_eq!(offsets[8], 0x0020);
    assert_eq!(offsets[64], 0x0800);
    assert_eq!(offsets[191], 0x17E0);
    offsets.sort_unstable();
    let expected: Vec<usize> = (0..HEIGHT).map(|row| row * 32).collect();
    assert_eq!(offsets, expected);
}
