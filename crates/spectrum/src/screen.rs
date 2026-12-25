//! Turning Spectrum display memory into a picture.
//!
//! The picture shows the memory at one moment.

use emulator::video::Frame;

/// Address of the display memory.
pub const DISPLAY_ADDRESS: u16 = 0x4000;
/// Size of the pixels and colours together.
pub const DISPLAY_SIZE: usize = 6912;
/// Width of the picture in pixels.
pub const WIDTH: usize = 256;
/// Height of the picture in pixels.
pub const HEIGHT: usize = 192;

/// Width of the border on the left and on the right.
pub const BORDER_WIDTH: usize = 32;
/// Height of the border at the top and at the bottom.
pub const BORDER_HEIGHT: usize = 24;

/// Offset of the colours behind the pixels.
const COLOUR_OFFSET: usize = 6144;

/// Red, green and blue of the 8 normal and the 8 bright colours.
const PALETTE: [[u8; 3]; 16] = build_palette();

/// Decode a picture from display memory.
///
/// # Arguments
/// * `memory` - The 6912 bytes of display memory.
/// * `is_flash_inverted` - True in the half of the flash period in which
///   flashing characters swap their colours.
///
/// # Returns
/// The picture without border.
pub fn decode_screen(memory: &[u8], is_flash_inverted: bool) -> Frame {
    assert_eq!(memory.len(), DISPLAY_SIZE, "display size");
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        for column in 0..WIDTH / 8 {
            let bits = memory[compute_row_offset(y) + column];
            let colour = memory[COLOUR_OFFSET + y / 8 * 32 + column];
            let bright = (colour >> 3) & 8;
            let mut ink = (colour & 7) | bright;
            let mut paper = ((colour >> 3) & 7) | bright;
            if colour & 0x80 != 0 && is_flash_inverted {
                std::mem::swap(&mut ink, &mut paper);
            }
            for bit in (0..8).rev() {
                let is_set = (bits >> bit) & 1 != 0;
                pixels.push(if is_set { ink } else { paper });
            }
        }
    }
    Frame {
        width: WIDTH,
        height: HEIGHT,
        pixel_shape: (1, 1),
        palette: PALETTE.to_vec(),
        pixels,
    }
}

/// Add the border to a picture.
///
/// # Arguments
/// * `screen` - Picture without border.
/// * `colour` - Colour of the border, 0 to 7.
///
/// # Returns
/// The larger picture.
pub fn add_border(screen: &Frame, colour: u8) -> Frame {
    let width = screen.width + 2 * BORDER_WIDTH;
    let height = screen.height + 2 * BORDER_HEIGHT;
    let mut pixels = vec![colour; width * height];
    for (y, row) in screen.pixels.chunks(screen.width).enumerate() {
        let start = (y + BORDER_HEIGHT) * width + BORDER_WIDTH;
        pixels[start..start + row.len()].copy_from_slice(row);
    }
    Frame {
        width,
        height,
        pixel_shape: screen.pixel_shape,
        palette: screen.palette.clone(),
        pixels,
    }
}

/// Compute where a row of pixels starts in display memory.
///
/// # Arguments
/// * `y` - Row, 0 at the top.
///
/// # Returns
/// The offset of the first byte.
///
/// # Details
/// The screen consists of three parts. Each part stores the first pixel row
/// of its 8 text lines, then the second row of each, and so on.
fn compute_row_offset(y: usize) -> usize {
    let part = y / 64;
    let line = (y / 8) % 8;
    let row = y % 8;
    part * 2048 + row * 256 + line * 32
}

/// Build the palette.
///
/// # Returns
/// The colours. Bit 0 of the index is blue, bit 1 red, bit 2 green and
/// bit 3 bright.
const fn build_palette() -> [[u8; 3]; 16] {
    let mut palette = [[0; 3]; 16];
    let mut index = 0;
    while index < 16 {
        let level = if index & 8 != 0 { 0xFF } else { 0xD7 };
        if index & 2 != 0 {
            palette[index][0] = level;
        }
        if index & 4 != 0 {
            palette[index][1] = level;
        }
        if index & 1 != 0 {
            palette[index][2] = level;
        }
        index += 1;
    }
    palette
}

#[cfg(test)]
mod tests {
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
        let mut offsets: Vec<usize> =
            (0..HEIGHT).map(compute_row_offset).collect();
        // Known addresses of rows 1, 8, 64 and 191.
        assert_eq!(offsets[1], 0x0100);
        assert_eq!(offsets[8], 0x0020);
        assert_eq!(offsets[64], 0x0800);
        assert_eq!(offsets[191], 0x17E0);
        offsets.sort_unstable();
        let expected: Vec<usize> = (0..HEIGHT).map(|row| row * 32).collect();
        assert_eq!(offsets, expected);
    }
}
