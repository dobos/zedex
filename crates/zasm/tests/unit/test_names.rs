//! Tests of the module `names`.

use super::*;

/// Verify reserved names.
#[test]
fn verify_reserved_names() {
    for name in ["hl", "NZ", "c", "Low", "ixh"] {
        assert!(is_reserved(name), "{name}");
    }
    for name in ["byte", "text", "hlx", "pc", "set"] {
        assert!(!is_reserved(name), "{name}");
    }
}
