//! Tests of the module `files`.

use super::*;

/// Verify that both prefixes work without a client.
#[test]
fn verify_prefixes() {
    let files = FileAccess::default();
    let file = files.locate("a/b.tap");
    assert_eq!(files.locate("local:a/b.tap"), file);
    assert_eq!(files.locate("remote:a/b.tap"), file);
    assert_eq!(files.describe(&file), "a/b.tap");
    assert_eq!(files.describe(&file.get_debug_file()), "a/b.dbg");
    assert_eq!(files.describe(&file.get_neighbour("c")), "a/c");
    let file = files.locate("local:remote:x");
    assert_eq!(files.describe(&file), "local:remote:x");
    assert_eq!(files.check(&files.locate("missing")), Ok(None));
}
