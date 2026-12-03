//! Compile-pass fixture for a harness type alias selected by `#[scenario]`.
//!
//! `trybuild` builds this file as a binary, and rstest would normally place the
//! generated scenario body inside a `#[test]` function that a binary build
//! discards. The explicit `#[test_attr(allow(dead_code))]` below replaces that
//! test attribute with an inert one, so the generated function and its complete
//! harness invocation stay compiled and type-checked in the binary. `main`
//! remains trivial: this is compile-contract evidence, not proof that the
//! generated test function ran. Runtime alias coverage remains in
//! `tests/headless_scenario.rs`.

use bevy::app::App;
use rstest_bdd_harness::{HarnessResult, ScenarioMetadata};
use rstest_bdd_harness_bevy::{BevyAttributePolicy, BevyHarness, BevyProfile, add_minimal_plugins};
use rstest_bdd_macros::scenario;

/// Toy profile proving the alias's type argument resolves.
enum AliasProfile {}

impl BevyProfile for AliasProfile {
    fn configure(app: &mut App, _metadata: &ScenarioMetadata) -> HarnessResult<()> {
        add_minimal_plugins(app);
        Ok(())
    }
}

/// The alias a downstream project declares for its own profile.
type TestBevyHarness = BevyHarness<AliasProfile>;

/// Keeps the fixture's feature tracked as a rebuild dependency.
const _: &str = include_str!("features/bevy_alias.feature");

#[scenario(
    path = "tests/ui/features/bevy_alias.feature",
    index = 0,
    harness = TestBevyHarness,
    attributes = BevyAttributePolicy
)]
// Replaces rstest's default `#[test]`, which a trybuild binary would discard.
#[test_attr(allow(dead_code))]
fn alias_selects_the_harness() {}

fn main() {}
