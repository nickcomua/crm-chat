//! A build that may send on Signal (`library-mended`) must have the changed
//! libsignal-service: the unchanged one makes wrong contacts on the phone
//! (`src/sending.rs`). What Cargo builds with is in the workspace's lock file.

use std::path::Path;

const LIBRARY: &str = "name = \"libsignal-service\"";
const MENDED: &str = "source = \"git+https://github.com/nickcomua/libsignal-service-rs?rev=8214f3e6a6cfb1328132415a9ec7cbfa8b944231#8214f3e6a6cfb1328132415a9ec7cbfa8b944231\"";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_LIBRARY_MENDED").is_none() {
        return;
    }
    let here = std::env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo");
    let lock = Path::new(&here).join("../../Cargo.lock");
    println!("cargo::rerun-if-changed={}", lock.display());
    let lock = std::fs::read_to_string(&lock)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", lock.display()));
    let found: Vec<&str> = lock
        .split("[[package]]")
        .filter(|package| package.lines().any(|line| line == LIBRARY))
        .collect();
    let mended = |package: &&str| package.lines().any(|line| line == MENDED);
    assert!(
        matches!(found[..], [one] if mended(&one)),
        "`library-mended` is on, but the build does not have the changed \
         libsignal-service, and only that one (docs/research/signal-sent-copies.md)"
    );
}
