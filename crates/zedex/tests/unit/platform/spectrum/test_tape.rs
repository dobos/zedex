//! Tests of the module `tape`.

use super::*;

/// Verify that blocks are read as they were written.
#[test]
fn verify_blocks() {
    let mut file = Vec::new();
    add_block(&mut file, DATA_KIND, &[1, 2, 4]);
    assert_eq!(file, [5, 0, 0xFF, 1, 2, 4, 0xF8]);
    add_block(&mut file, HEADER_KIND, &[]);
    let blocks = split_blocks(&file).unwrap();
    assert_eq!(blocks, [&[0xFF, 1, 2, 4, 0xF8][..], &[0, 0]]);
    let mut file = Vec::new();
    add_block(&mut file, 0, &vec![0; LARGEST_SIZE.into()]);
    assert_eq!(split_blocks(&file).unwrap()[0].len(), 0xFFFF);
}

/// Verify that files which are not tapes are refused.
#[test]
fn verify_damaged_files() {
    let read_error = |bytes: &[u8]| split_blocks(bytes).unwrap_err();
    assert_eq!(read_error(&[]), TapeError::Empty);
    assert_eq!(read_error(b"ZXTape!\x1A"), TapeError::OtherFormat);
    assert_eq!(read_error(&[1]), TapeError::DamagedBlock(0));
    assert_eq!(read_error(&[0, 0]), TapeError::DamagedBlock(0));
    let cut_off = [2, 0, 0, 0, 3, 0, 1, 2];
    assert_eq!(read_error(&cut_off), TapeError::DamagedBlock(4));
}

/// Verify the bytes of a header, in both directions.
#[test]
fn verify_headers() {
    let header = Header {
        kind: FileKind::Code,
        name: *b"screen    ",
        size: 6912,
        parameters: [0x4000, 0x8000],
    };
    let bytes: [u8; HEADER_SIZE] = header.to_bytes().try_into().unwrap();
    assert_eq!(&bytes, b"\x03screen    \x00\x1B\x00\x40\x00\x80");
    assert_eq!(Header::from_bytes(&bytes), Some(header));
    for kind in 0..=255 {
        let mut bytes = bytes;
        bytes[0] = kind;
        let header = Header::from_bytes(&bytes);
        assert_eq!(header.map(|it| it.kind as u8), (kind < 4).then_some(kind));
    }
}
