//! Pictures as PNG files.

use std::error::Error;

use crate::device::video::Frame;
use crate::machine::Machine;

/// Encode what the screen of a machine shows as a PNG file.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// The contents of the file.
///
/// # Errors
/// Fails if the machine has no video device.
pub fn encode_screenshot(machine: &Machine) -> Result<Vec<u8>, Box<dyn Error>> {
    let frame = machine
        .get_frame()
        .ok_or("this machine has no video device")?;
    Ok(encode_frame(&frame)?)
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
pub fn encode_frame(frame: &Frame) -> Result<Vec<u8>, png::EncodingError> {
    let (bits, packed) = frame.pack_pixels();
    let depth = match bits {
        1 => png::BitDepth::One,
        2 => png::BitDepth::Two,
        4 => png::BitDepth::Four,
        _ => png::BitDepth::Eight,
    };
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
#[path = "../../tests/unit/host/test_pictures.rs"]
mod tests;
