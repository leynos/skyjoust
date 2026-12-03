//! Compile-pass fixture for a harness type alias selected by `#[scenario]`.
//!
//! `trybuild` builds this file as a binary, so the generated test function is
//! test-gated and dormant. The macro's sibling trait assertion is active, and
//! it type-checks the alias from the real `harness = ...` argument against
//! `HarnessAdapter + Default`. The full invocation compiles and runs for an
//! alias in `tests/headless_scenario.rs`.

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
fn alias_selects_the_harness() {}

fn main() {}
