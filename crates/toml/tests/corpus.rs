//! Replays the fuzzer's saved corpus as an ordinary test (TS-16), without nightly.

use std::path::Path;

mod support;

#[test]
fn the_corpus_reads_as_toml_reads_it() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/toml");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) => panic!("corpus {} unreadable: {e}", dir.display()),
    };
    let (mut inputs, mut read) = (0, 0);
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => panic!("corpus entry unreadable: {e}"),
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => panic!("{} unreadable: {e}", path.display()),
        };
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        match support::check(text) {
            Ok(was_read) => read += usize::from(was_read),
            Err(e) => panic!("{}: {e}", path.display()),
        }
        inputs += 1;
    }
    // A corpus gone missing or empty would pass while replaying nothing (TS-6), and one where the
    // reader refused everything would still replay every file.
    assert!(inputs >= 300, "only {inputs} toml corpus inputs");
    assert!(read >= 30, "only {read} toml corpus inputs read");
    assert!(read < inputs, "every toml corpus input read, the refused ones too");
}
