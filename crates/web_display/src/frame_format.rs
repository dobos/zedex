//! The form in which frames travel to the browser.

use emulator::video::Frame;

/// Encode a frame for the browser.
///
/// # Arguments
/// * `frame` - The frame.
///
/// # Returns
/// The bytes to send.
///
/// # Details
/// 16-bit numbers have the low byte first.
///
/// | Bytes | Contents |
/// |---|---|
/// | 0-3 | width and height |
/// | 4-7 | width and height of a pixel in relation to each other |
/// | 8 | bits per pixel: 1, 2, 4 or 8 |
/// | 9 | number of colours less 1 |
/// | then | red, green and blue of each colour |
/// | then | palette indexes; each row starts with a new byte |
pub fn encode_frame(frame: &Frame) -> Vec<u8> {
    let (bits, pixels) = frame.pack_pixels();
    let (pixel_width, pixel_height) = frame.pixel_shape;
    let numbers = [
        frame.width as u16,
        frame.height as u16,
        pixel_width as u16,
        pixel_height as u16,
    ];
    let mut bytes: Vec<u8> = numbers
        .iter()
        .flat_map(|number| number.to_le_bytes())
        .collect();
    bytes.push(bits as u8);
    bytes.push((frame.palette.len() - 1) as u8);
    bytes.extend_from_slice(frame.palette.as_flattened());
    bytes.extend_from_slice(&pixels);
    bytes
}

#[cfg(test)]
mod tests {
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
}
