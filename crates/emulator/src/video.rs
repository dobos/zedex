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
