//! Tests of the module `pictures`.

use super::*;

/// Verify pictures with all pixel sizes and rows that end within a byte.
#[test]
fn verify_encoding() {
    for colours in [2, 4, 16, 256] {
        let pixels: Vec<u8> =
            (0..15).map(|index| (index * 7 % colours) as u8).collect();
        let frame = Frame {
            width: 5,
            height: 3,
            pixel_shape: (1, 2),
            palette: (0..colours).map(|red| [red as u8, 1, 2]).collect(),
            pixels: pixels.clone(),
        };
        let file = encode_frame(&frame).unwrap();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut bytes).unwrap();
        let expected: Vec<u8> =
            pixels.iter().flat_map(|red| [*red, 1, 2]).collect();
        assert_eq!(bytes, expected);
    }
}
