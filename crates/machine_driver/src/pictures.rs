//! Saving pictures as PNG files.

use std::error::Error;
use std::path::Path;

use emulator::machine::Machine;
use emulator::video::Frame;

use crate::running::write_file;

/// Save what the screen of a machine shows.
///
/// # Arguments
/// * `machine` - The machine.
/// * `path` - The file. An existing file is replaced.
///
/// # Errors
/// Fails if the machine has no video device or the file cannot be written.
pub fn save_screenshot(
    machine: &Machine,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    let frame = machine
        .get_frame()
        .ok_or("this machine has no video device")?;
    save_frame(&frame, path)
}

/// Save a picture as a PNG file.
///
/// # Arguments
/// * `frame` - The picture.
/// * `path` - The file. An existing file is replaced.
///
/// # Errors
/// Fails if the PNG library reports an error or the file cannot be written.
pub fn save_frame(frame: &Frame, path: &Path) -> Result<(), Box<dyn Error>> {
    Ok(write_file(path, &encode_png(frame)?)?)
}

/// Encode a picture as a PNG file.
///
/// # Arguments
/// * `frame` - The picture.
///
/// # Returns
/// The contents of the file.
///
/// # Errors
/// Fails if the PNG library reports an error.
///
/// # Details
/// Each pixel takes as few bits as the number of colours allows.
fn encode_png(frame: &Frame) -> Result<Vec<u8>, png::EncodingError> {
    let (depth, bits) = match frame.palette.len() {
        0..=2 => (png::BitDepth::One, 1),
        3..=4 => (png::BitDepth::Two, 2),
        5..=16 => (png::BitDepth::Four, 4),
        _ => (png::BitDepth::Eight, 8),
    };
    let mut packed = Vec::new();
    for row in frame.pixels.chunks(frame.width) {
        for group in row.chunks(8 / bits) {
            let mut byte = 0;
            for (position, pixel) in group.iter().enumerate() {
                byte |= pixel << (8 - bits * (position + 1));
            }
            packed.push(byte);
        }
    }
    let mut file = Vec::new();
    let (width, height) = (frame.width as u32, frame.height as u32);
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(depth);
    encoder.set_palette(frame.palette.as_flattened());
    let (pixel_width, pixel_height) = frame.pixel_shape;
    if pixel_width != pixel_height {
        // PNG stores how many pixels fit into a length, so wide pixels have
        // the smaller number in the horizontal direction.
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: pixel_height,
            yppu: pixel_width,
            unit: png::Unit::Unspecified,
        }));
    }
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&packed)?;
    writer.finish()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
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
            let file = encode_png(&frame).unwrap();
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
}
