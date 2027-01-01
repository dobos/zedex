//! Tests of what a function does to the registers.

use super::*;

/// Build a promise.
///
/// # Arguments
/// * `destroys` - The names behind `destroys`, with a space between them.
///   Nothing if it is not there.
/// * `restores` - The same for `restores`.
///
/// # Returns
/// The promise.
fn build_promise(
    destroys: Option<&'static str>,
    restores: Option<&'static str>,
) -> Promise {
    let split = |names: Option<&'static str>| {
        names.map(|names| names.split_whitespace().collect::<Vec<_>>())
    };
    let (destroys, restores) = (split(destroys), split(restores));
    Promise::read(destroys.as_deref(), restores.as_deref())
}

/// Verify which registers are not valid after the call.
#[test]
fn verify_destroyed_registers() {
    let all = ["A", "F", "BC", "DE", "HL", "AF_", "BC_", "DE_", "HL_"];
    for (destroys, restores, expected) in [
        (None, None, &all[..]),
        (Some("AF BC"), None, &["A", "F", "BC"]),
        (Some(""), None, &all),
        (None, Some(""), &[]),
        (None, Some("BC DE HL AF_ BC_ DE_ HL_"), &["A", "F"]),
        // What neither of them names is destroyed.
        (Some("A"), Some("BC DE HL AF_ BC_ DE_ HL_"), &["A", "F"]),
        (
            Some("AF"),
            Some("F_ BC_ DE_ HL_ A"),
            &["F", "BC", "DE", "HL", "A_"],
        ),
    ] {
        let found = build_promise(destroys, restores).find_destroyed();
        let parts = expected.iter().map(|name| find_register(name).unwrap());
        let parts = parts.fold(0, |all, register| all | register.parts);
        assert_eq!(found, parts, "{destroys:?} {restores:?}");
        assert_eq!(found & !get_promised_parts(), 0);
    }
}

/// Verify registers that are in both lists.
#[test]
fn verify_conflicts() {
    for (destroys, restores, expected) in [
        (None, Some("A"), None),
        (Some(""), None, None),
        (Some("AF B"), Some("C DE"), None),
        (Some("AF B"), Some("DE BC"), Some("BC")),
        (Some("A"), Some(""), Some("A")),
        (Some(""), Some("HL"), Some("HL")),
        (Some(""), Some(""), Some("every register")),
    ] {
        let found = build_promise(destroys, restores).find_conflict();
        assert_eq!(found, expected, "{destroys:?} {restores:?}");
    }
}

/// Verify how a promise is shown.
#[test]
fn verify_texts() {
    for (destroys, restores, expected) in [
        (None, None, ""),
        (Some("AF B"), None, "destroys AF, B"),
        (Some("AF"), Some("BC DE"), "destroys AF, restores BC, DE"),
        (None, Some(""), "restores all"),
    ] {
        let promise = build_promise(destroys, restores);
        assert_eq!(promise.to_string(), expected);
        assert_eq!(promise.is_given(), !expected.is_empty());
    }
}

/// Verify what a promise allows that another one does not.
#[test]
fn verify_excess() {
    for (own, allowed, expected) in [
        ((Some("AF"), None), (None, Some("BC")), None),
        ((None, None), (None, None), None),
        ((Some("AF BC"), None), (None, Some("C")), Some("C")),
        ((None, Some("BC")), (Some("AF"), None), Some("DE")),
        ((Some("BC_"), None), (Some("AF"), None), Some("BC_")),
        ((None, None), (None, Some("A")), Some("every register")),
    ] {
        let own = build_promise(own.0, own.1);
        let allowed = build_promise(allowed.0, allowed.1);
        let found = own.find_excess(&allowed);
        let name = found.as_deref().and_then(|t| t.split("destroy ").nth(1));
        assert_eq!(name, expected, "{own}; {allowed}");
    }
}
