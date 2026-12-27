//! Tests of the module `speed`.

use super::*;

/// Verify waiting, catching up and starting again after a pause.
#[test]
fn verify_delays() {
    let mut pacer = Pacer::new(1000);
    let start = Instant::now();
    let after = |time| start + Duration::from_millis(time);
    let delay = Duration::from_millis;
    assert_eq!(pacer.compute_delay(500, after(0)), delay(0));
    assert_eq!(pacer.compute_delay(520, after(5)), delay(15));
    assert_eq!(pacer.compute_delay(540, after(60)), delay(0));
    assert_eq!(pacer.compute_delay(600, after(61)), delay(39));
    assert_eq!(pacer.compute_delay(620, after(5000)), delay(0));
    assert_eq!(pacer.compute_delay(640, after(5000)), delay(20));
}
