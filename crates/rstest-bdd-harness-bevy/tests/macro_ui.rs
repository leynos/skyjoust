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
    target_directory_from(std::env::var_os("CARGO_TARGET_DIR"), cargo_metadata)
}

/// Resolves the target directory from an injected environment and runner.
fn target_directory_from(
    cargo_target_dir: Option<OsString>,
    metadata_runner: impl FnOnce() -> io::Result<Vec<u8>>,
) -> io::Result<PathBuf> {
    if let Some(target) = cargo_target_dir {
        return Ok(PathBuf::from(target));
    }
    let report = metadata_runner()?;
    let metadata: Value = serde_json::from_slice(&report).map_err(io::Error::other)?;
    metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("cargo metadata omitted target_directory"))
}

/// Runs `cargo metadata`, as `trybuild` does when it prepares a crate.
#[expect(
    clippy::disallowed_methods,
    reason = "Cargo's executable and reported metadata are build invariants"
)]
fn cargo_metadata() -> io::Result<Vec<u8>> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("cargo metadata failed"));
    }
    Ok(output.stdout)
}

/// Opens the target directory, creating it and any missing ancestors.
fn open_target_directory() -> io::Result<Dir> { open_target_directory_at(&target_directory()?) }

/// Opens `target`, creating it and any missing ancestors when absent.
///
/// `CARGO_TARGET_DIR` may name a path whose ancestors do not exist yet, such
/// as `fresh/ui-target`. Cargo runs this integration test from the package
/// directory, so opening the immediate parent directly would fail there. The
/// nearest existing ancestor is opened as a capability and the remaining path
/// is created relative to it, so both the fast path and the nested case stay
/// inside a granted directory.
fn open_target_directory_at(target: &Path) -> io::Result<Dir> {
    match Dir::open_ambient_dir(target, ambient_authority()) {
        Ok(dir) => Ok(dir),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            create_missing_directories(target)?;
            Dir::open_ambient_dir(target, ambient_authority())
        }
        Err(error) => Err(error),
    }
}

/// Creates the requested directory and its missing ancestors.
fn create_missing_directories(requested: &Path) -> io::Result<()> {
    create_missing_directories_in(requested, &std::env::current_dir()?)
}

/// Creates `requested` relative to `current_dir` when it is a relative path.
///
/// A relative `CARGO_TARGET_DIR` such as `fresh/ui-target` is resolved against
/// the package directory Cargo runs this test from. Making it absolute before
/// walking ancestors lets an absent leading component still be created from an
/// existing capability.
fn create_missing_directories_in(requested: &Path, current_dir: &Path) -> io::Result<()> {
    let resolved = if requested.is_relative() {
        current_dir.join(requested)
    } else {
        requested.to_path_buf()
    };
    let mut missing: Vec<OsString> = Vec::new();
    let mut current = resolved.as_path();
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
fn prepare_alias_feature() -> io::Result<()> {
    let target = open_target_directory()?;
    mirror_alias_feature(&target)
}

/// Copies the alias feature into `target`'s generated crate root.
///
/// `trybuild` builds each fixture as a binary under
/// `<target>/tests/trybuild/<crate>/`, and the proc macro resolves a relative
/// feature path against that generated crate root. Capability-scoped
/// directories keep the copy within the reviewed source feature and the build
/// target.
fn mirror_alias_feature(target: &Dir) -> io::Result<()> {
    let source = Dir::open_ambient_dir(env!("CARGO_MANIFEST_DIR"), ambient_authority())?;
    let bytes = source.read("tests/ui/features/bevy_alias.feature")?;
    let package = env!("CARGO_PKG_NAME");
    let features = format!("tests/trybuild/{package}/tests/ui/features");
    target.create_dir_all(&features)?;
    target.write(format!("{features}/bevy_alias.feature"), bytes)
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

#[cfg(test)]
mod tests {
    //! Direct tests for target resolution, directory creation, and the mirror.

    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    /// Creates a unique, empty directory under the system temporary directory.
    fn unique_temp_dir() -> io::Result<(Dir, OsString)> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let name = OsString::from(format!(
            "rstest-bdd-macro-ui-{}-{nanos}",
            std::process::id()
        ));
        let temp = Dir::open_ambient_dir(std::env::temp_dir(), ambient_authority())?;
        temp.create_dir(&name)?;
        Ok((temp, name))
    }

    #[test]
    fn cargo_target_dir_takes_precedence() {
        let resolved = target_directory_from(Some(OsString::from("/from/env")), || {
            panic!("cargo metadata must not run when CARGO_TARGET_DIR is set")
        })
        .expect("the injected CARGO_TARGET_DIR resolves");
        assert_eq!(
            resolved,
            PathBuf::from("/from/env"),
            "CARGO_TARGET_DIR must take precedence over cargo metadata",
        );
    }

    #[test]
    fn metadata_target_directory_is_used() {
        let resolved =
            target_directory_from(
                None,
                || Ok(br#"{"target_directory":"/from/meta"}"#.to_vec()),
            )
            .expect("the metadata target resolves");
        assert_eq!(
            resolved,
            PathBuf::from("/from/meta"),
            "the target_directory Cargo reports must be used",
        );
    }

    #[test]
    fn metadata_failures_are_errors() {
        let failed = target_directory_from(None, || Err(io::Error::other("boom")));
        assert!(
            failed.is_err(),
            "a failed cargo metadata run must be an error, got {failed:?}",
        );
        let malformed = target_directory_from(None, || Ok(b"not json".to_vec()));
        assert!(
            malformed.is_err(),
            "malformed metadata must be an error, got {malformed:?}",
        );
        let missing = target_directory_from(None, || Ok(br#"{"packages":[]}"#.to_vec()));
        assert!(
            missing.is_err(),
            "metadata without target_directory must be an error, got {missing:?}",
        );
    }

    #[test]
    fn open_target_directory_at_creates_a_missing_target() {
        let (temp, name) = unique_temp_dir().expect("a unique temp directory is created");
        let temp_path = std::env::temp_dir().join(&name);
        let target = temp_path.join("directly/missing/ui-target");
        let outcome = (|| -> io::Result<()> {
            let dir = open_target_directory_at(&target)?;
            dir.metadata(".")?;
            Ok(())
        })();
        let cleanup = temp.remove_dir_all(&name);
        outcome.expect("the absent target is created and opened");
        cleanup.expect("the temp directory is removed");
    }

    #[test]
    fn a_relative_nested_target_is_created_and_mirrored() {
        let (temp, name) = unique_temp_dir().expect("a unique temp directory is created");
        let temp_path = std::env::temp_dir().join(&name);
        let outcome = (|| -> io::Result<Vec<u8>> {
            create_missing_directories_in(Path::new("fresh/ui-target"), &temp_path)?;
            let target = open_target_directory_at(&temp_path.join("fresh/ui-target"))?;
            mirror_alias_feature(&target)?;
            let package = env!("CARGO_PKG_NAME");
            target.read(format!(
                "tests/trybuild/{package}/tests/ui/features/bevy_alias.feature"
            ))
        })();
        let cleanup = temp.remove_dir_all(&name);
        let bytes = outcome.expect("the mirror is created under the nested target");
        cleanup.expect("the temp directory is removed");
        assert_eq!(
            bytes,
            include_bytes!("ui/features/bevy_alias.feature").to_vec(),
            "the mirror must copy the committed alias feature",
        );
    }
}
