//! Pictures from any kind of video hardware.

/// A frame is one complete picture on the screen of a machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Width and height of one pixel in relation to each other. Square
    /// pixels have `(1, 1)`.
    pub pixel_shape: (u32, u32),
    /// Red, green and blue of up to 256 colours.
    pub palette: Vec<[u8; 3]>,
    /// One palette index per pixel, row by row from the top left.
    pub pixels: Vec<u8>,
}

impl Frame {
    /// Pack the pixels into as few bits as the number of colours allows.
    ///
    /// # Returns
    /// Bits per pixel, which is 1, 2, 4 or 8, and the packed rows. The first
    /// pixel is in the highest bits. Each row starts with a new byte.
    pub fn pack_pixels(&self) -> (usize, Vec<u8>) {
        let bits = match self.palette.len() {
            0..=2 => 1,
            3..=4 => 2,
            5..=16 => 4,
            _ => 8,
        };
        let mut packed = Vec::new();
        for row in self.pixels.chunks(self.width) {
            for group in row.chunks(8 / bits) {
                let mut byte = 0;
                for (position, pixel) in group.iter().enumerate() {
                    byte |= pixel << (8 - bits * (position + 1));
                }
                packed.push(byte);
            }
        }
        (bits, packed)
    }
}
