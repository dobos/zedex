//! Turning Spectrum display memory into a picture.
//!
//! This stands in for the display part of the ULA and the television until
//! they are emulated. The picture shows the memory at one moment.

/// Address of the display memory.
pub const DISPLAY_ADDRESS: u16 = 0x4000;
/// Size of the pixels and colours together.
pub const DISPLAY_SIZE: u16 = 6912;
/// Width of the picture in pixels.
pub const WIDTH: usize = 256;
/// Height of the picture in pixels.
pub const HEIGHT: usize = 192;

/// Offset of the colours behind the pixels.
const COLOUR_OFFSET: usize = 6144;

/// Red, green and blue of the 8 normal and the 8 bright colours.
const PALETTE: [[u8; 3]; 16] = build_palette();

/// A picture holds one palette index per pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Palette indexes, 0 to 15, row by row from the top left.
    pub pixels: Vec<u8>,
}

impl Picture {
    /// Decode a picture from display memory.
    ///
    /// # Arguments
    /// * `memory` - The 6912 bytes of display memory.
    /// * `is_flash_inverted` - True in the half of the flash period in which
    ///   flashing characters swap their colours.
    ///
    /// # Returns
    /// The picture.
    pub fn decode(memory: &[u8], is_flash_inverted: bool) -> Self {
        assert_eq!(memory.len(), usize::from(DISPLAY_SIZE), "display size");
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
        Self { pixels }
    }

    /// Encode the picture as a PNG file.
    ///
    /// # Returns
    /// The contents of the file.
    ///
    /// # Errors
    /// Fails if the PNG library reports an error.
    pub fn encode_png(&self) -> Result<Vec<u8>, png::EncodingError> {
        let mut file = Vec::new();
        let mut encoder =
            png::Encoder::new(&mut file, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Four);
        encoder.set_palette(PALETTE.as_flattened());
        let packed: Vec<u8> = self
            .pixels
            .chunks(2)
            .map(|pair| (pair[0] << 4) | pair[1])
            .collect();
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&packed)?;
        writer.finish()?;
        Ok(file)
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
        let mut memory = vec![0; usize::from(DISPLAY_SIZE)];
        // Second pixel row, first character: only the leftmost pixel is set.
        memory[256] = 0x80;
        // Flashing, bright, red paper, green ink.
        memory[COLOUR_OFFSET] = 0xC0 | (2 << 3) | 4;
        let picture = Picture::decode(&memory, false);
        assert_eq!(picture.pixels[WIDTH..WIDTH + 2], [12, 10]);
        assert_eq!(picture.pixels[0], 10);
        let picture = Picture::decode(&memory, true);
        assert_eq!(picture.pixels[WIDTH..WIDTH + 2], [10, 12]);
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
