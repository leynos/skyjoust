//! Compile-time coverage for the `rstest-bdd` attribute-macro contract.
//!
//! The pass and failure cases run through `trybuild`, which builds each
//! fixture as a binary in a generated crate. Two pieces of build support keep
//! that crate usable: this module resolves the target directory Cargo reports
//! (`CARGO_TARGET_DIR` first, then `cargo metadata`) and mirrors
//! `tests/ui/features/bevy_alias.feature` into the generated crate, because
//! the pass case in `tests/ui/harness_alias.rs` binds that relative feature
//! path. The mirror is capability-scoped and fails loudly rather than skipping
//! the UI cases.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::Command,
};

use cap_std::{ambient_authority, fs::Dir};
use serde_json::Value;

/// Returns the target directory Cargo reports for this workspace.
///
/// `CARGO_TARGET_DIR` wins when Cargo exports it. Otherwise this asks Cargo
/// metadata, as `trybuild` does, so an external `build.target-dir`, a coverage
/// `--target-dir`, and `--target` layouts all resolve to the directory where
/// the generated `trybuild` crate will be prepared.
#[expect(
    clippy::disallowed_methods,
    reason = "the target directory is a build invariant Cargo reports to the test"
)]
fn target_directory() -> io::Result<PathBuf> {
    if let Some(target) = std::env::var_os("CARGO_TARGET_DIR") {
        return Ok(PathBuf::from(target));
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("cargo metadata failed"));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).map_err(io::Error::other)?;
    metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("cargo metadata omitted target_directory"))
}

/// Opens the target directory, creating it and any missing ancestors.
///
/// `CARGO_TARGET_DIR` may name a path whose ancestors do not exist yet, such
/// as `fresh/ui-target`. Cargo runs this integration test from the package
/// directory, so opening the immediate parent directly would fail there. The
/// nearest existing ancestor is opened as a capability and the remaining path
/// is created relative to it, so both the fast path and the nested case stay
/// inside a granted directory.
fn open_target_directory() -> io::Result<Dir> {
    let target = target_directory()?;
    match Dir::open_ambient_dir(&target, ambient_authority()) {
        Ok(dir) => Ok(dir),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            create_missing_directories(&target)?;
            Dir::open_ambient_dir(&target, ambient_authority())
        }
        Err(error) => Err(error),
    }
}

/// Creates the requested directory and its missing ancestors.
fn create_missing_directories(requested: &Path) -> io::Result<()> {
    // A relative CARGO_TARGET_DIR such as `fresh/ui-target` is resolved
    // against the package directory Cargo runs this test from. Make it
    // absolute before walking ancestors so an absent leading component still
    // has an existing capability to create it from.
    let absolute = if requested.is_relative() {
        Some(std::env::current_dir()?.join(requested))
    } else {
        None
    };
    let resolved = absolute.as_deref().unwrap_or(requested);
    let mut missing: Vec<OsString> = Vec::new();
    let mut current = resolved;
    loop {
        match Dir::open_ambient_dir(current, ambient_authority()) {
            Ok(ancestor) => {
                let mut relative = PathBuf::new();
                for component in missing.iter().rev() {
                    relative.push(component.as_os_str());
                }
                return ancestor.create_dir_all(&relative);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let name = current.file_name().ok_or_else(|| {
                    io::Error::other("the target directory has no existing ancestor")
                })?;
                missing.push(name.to_owned());
                current = current.parent().ok_or_else(|| {
                    io::Error::other("the target directory has no existing ancestor")
                })?;
            }
            Err(error) => return Err(error),
        }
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
