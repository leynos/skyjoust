//! Compile-time coverage for the `rstest-bdd` attribute-macro contract.

use std::{
    io,
    path::{Path, PathBuf},
};

use cap_std::{ambient_authority, fs::Dir};

/// Returns the Cargo target directory used for this test build.
///
/// Reading `CARGO_TARGET_DIR` keeps the mirror aligned with the directory
/// `trybuild` itself discovers through `cargo metadata`; the fallback is this
/// workspace's ordinary `target/` beside the crate root.
#[expect(
    clippy::disallowed_methods,
    reason = "the target directory is a build invariant Cargo reports to the test"
)]
fn target_directory() -> PathBuf {
    if let Some(target) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(target);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("target")
}

/// Mirrors the alias fixture's feature into the generated `trybuild` crate.
///
/// `trybuild` builds each fixture as a binary under
/// `<target>/tests/trybuild/<crate>/`, and the proc macro resolves a relative
/// feature path against that generated crate root. Capability-scoped
/// directories keep the copy within the reviewed source feature and the build
/// target.
fn prepare_alias_feature() -> io::Result<()> {
    let source = Dir::open_ambient_dir(env!("CARGO_MANIFEST_DIR"), ambient_authority())?;
    let bytes = source.read("tests/ui/features/bevy_alias.feature")?;
    let package = env!("CARGO_PKG_NAME");
    let features = format!("tests/trybuild/{package}/tests/ui/features");
    let target = Dir::open_ambient_dir(target_directory(), ambient_authority())?;
    target.create_dir_all(&features)?;
    target.write(format!("{features}/bevy_alias.feature"), bytes)?;
    Ok(())
}

#[test]
fn bdd_macro_contract_has_pass_and_failure_cases() {
    prepare_alias_feature().expect("the alias feature mirrors into the trybuild crate");
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/bdd_macro_contract.rs");
    cases.pass("tests/ui/harness_alias.rs");
    cases.compile_fail("tests/ui/missing_feature_file.rs");
    cases.compile_fail("tests/ui/missing_include_file.rs");
}
