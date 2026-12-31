//! Tests of the module `contention`.

use super::*;

/// The timing of the 48K Spectrum.
const TIMING: FrameTiming = FrameTiming {
    frame_length: 69_888,
    line_length: 224,
    first_delay: 14_335,
};

/// Verify the first and the last delays of the first and the last line.
#[test]
fn verify_lines() {
    let table = build_delay_table(&TIMING);
    let list_delays = |start: u64, count: u64| -> Vec<u64> {
        (start..start + count)
            .map(|clock| table.get_delay(clock))
            .collect()
    };
    let last_line = 14_335 + 191 * 224;
    for start in [14_335, 14_335 + 224, last_line, last_line + 69_888] {
        let expected = [0, 6, 5, 4, 3, 2, 1, 0, 0, 6, 5];
        assert_eq!(list_delays(start - 1, 11), expected);
        let expected = [2, 1, 0, 0, 0, 0, 0, 0];
        assert_eq!(list_delays(start + 124, 8), expected);
    }
    let total: u64 = list_delays(0, 69_888).iter().sum();
    assert_eq!(total, 192 * 16 * 21, "nothing in the border");
}

/// Verify the four kinds of ports.
#[test]
fn verify_port_stops() {
    let table = build_delay_table(&TIMING);
    let describe_stops = |port| {
        let stops = table.find_port_stops(port);
        stops.map(|is_stopped| if is_stopped { 'C' } else { 'N' })
    };
    assert_eq!(describe_stops(0xBFFE), ['N', 'C', 'N', 'N']);
    assert_eq!(describe_stops(0x3FFF), ['N'; 4]);
    assert_eq!(describe_stops(0x40FE), ['C', 'C', 'N', 'N']);
    assert_eq!(describe_stops(0x7FFD), ['C'; 4]);
    assert_eq!(describe_stops(0xC0FE), ['N', 'C', 'N', 'N']);
}
