//! Compile-time coverage for the `rstest-bdd` attribute-macro contract.

use std::{
    io,
    path::{Path, PathBuf},
};

use cap_std::{ambient_authority, fs::Dir};

/// Returns the target directory Cargo used for this build.
///
/// `CARGO_TARGET_DIR` wins when Cargo exports it. Otherwise the running test
/// binary's nearest ancestor carrying Cargo's `CACHEDIR.TAG` marks the target
/// root, which also covers an external `build.target-dir` and `--target`
/// layouts. The workspace's ordinary `target/` remains the final fallback.
#[expect(
    clippy::disallowed_methods,
    reason = "the target directory is a build invariant Cargo reports to the test"
)]
fn target_directory() -> io::Result<PathBuf> {
    if let Some(target) = std::env::var_os("CARGO_TARGET_DIR") {
        return Ok(PathBuf::from(target));
    }
    let exe = std::env::current_exe()?;
    let marked = exe
        .ancestors()
        .find(|ancestor| ancestor.join("CACHEDIR.TAG").is_file());
    Ok(marked.map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("target")
        },
        Path::to_path_buf,
    ))
}

/// Opens the target directory, creating the ordinary fallback when absent.
fn open_target_directory() -> io::Result<Dir> {
    let target = target_directory()?;
    match Dir::open_ambient_dir(&target, ambient_authority()) {
        Ok(dir) => Ok(dir),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let workspace = Dir::open_ambient_dir(&root, ambient_authority())?;
            workspace.create_dir_all("target")?;
            Dir::open_ambient_dir(&target, ambient_authority())
        }
        Err(error) => Err(error),
    }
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
    let target = open_target_directory()?;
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
