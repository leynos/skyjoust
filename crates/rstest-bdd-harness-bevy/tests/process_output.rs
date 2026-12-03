//! Process-level coverage for the Bevy harness failure contract.
//!
//! The crate's unit tests prove what the harness formats; this binary proves
//! what a real scenario process emits. Child scenario tests are `#[ignore]`d
//! and are selected only by exact name from a parent test that captures both
//! pipes with a bounded runner. The parent asserts semantic fields before
//! snapshotting bounded, normalized regions, and negative controls prove that
//! a zero-match selector, an unrelated panic, and a broken capture are all
//! rejected rather than accepted as evidence.

use std::{
    io::{self, Write},
    time::Duration,
};

#[path = "process_output/capture.rs"]
mod capture;
#[path = "process_output/child.rs"]
mod child;
#[path = "process_output/cleanup.rs"]
mod cleanup;
#[path = "process_output/completion.rs"]
mod completion;
#[path = "process_output/diagnostics.rs"]
mod diagnostics;
#[path = "process_output/expectations.rs"]
mod expectations;
#[path = "process_output/runner.rs"]
mod runner;
#[path = "process_output/runner_tests.rs"]
mod runner_tests;
#[path = "process_output/tests.rs"]
mod tests;
#[path = "process_output/unit_tests.rs"]
mod unit_tests;

/// Independent oracle for the failing feature's declaration line.
pub(crate) const PANIC_FEATURE: &str = include_str!("features/bevy_panic.feature");
/// Independent oracle for the outline feature's declaration line.
pub(crate) const OUTLINE_FEATURE: &str = include_str!("features/bevy_panic_outline.feature");

/// Declares one ignored child scenario binding in its own module.
///
/// Each binding needs a distinct module because the macro derives the test
/// function name from the feature and scenario names, which repeat across
/// profiles. `$profile` selects the probe profile's cleanup behaviour.
macro_rules! child_scenario {
    ($module:ident, $feature:literal, $index:literal, $profile:ident) => {
        mod $module {
            use rstest_bdd_harness_bevy::BevyAttributePolicy;
            use rstest_bdd_macros::scenario;

            use super::child::{RecordingHarness, $profile};

            #[scenario(
                                                        path = $feature,
                                                        index = $index,
                                                        harness = RecordingHarness<$profile>,
                                                        attributes = BevyAttributePolicy
                                                    )]
            #[ignore = "process-output child; run only by its parent test"]
            fn child_case() {}
        }
    };
}

child_scenario!(
    step_panic_child,
    "tests/features/bevy_panic.feature",
    0,
    CleanProbe
);
child_scenario!(
    cleanup_error_child,
    "tests/features/bevy_panic.feature",
    0,
    FailingCleanupProbe
);
mod outline_child {
    //! Child fixture for the two failing outline rows.

    use rstest_bdd_harness_bevy::BevyAttributePolicy;
    use rstest_bdd_macros::scenario;

    use super::child::{CleanProbe, RecordingHarness};

    #[scenario(
        path = "tests/features/bevy_panic_outline.feature",
        index = 0,
        harness = RecordingHarness<CleanProbe>,
        attributes = BevyAttributePolicy
    )]
    #[ignore = "process-output child; run only by its parent test"]
    fn child_case(row: &'static str, marker: &'static str) { let _ = (row, marker); }
}

mod outline_cleanup_error_child {
    //! Child fixture for a failing outline row whose cleanup also fails.

    use rstest_bdd_harness_bevy::BevyAttributePolicy;
    use rstest_bdd_macros::scenario;

    use super::child::{FailingCleanupProbe, RecordingHarness};

    #[scenario(
        path = "tests/features/bevy_panic_outline.feature",
        index = 0,
        harness = RecordingHarness<FailingCleanupProbe>,
        attributes = BevyAttributePolicy
    )]
    #[ignore = "process-output child; run only by its parent test"]
    fn child_case(row: &'static str, marker: &'static str) { let _ = (row, marker); }
}
child_scenario!(
    outline_success_child,
    "tests/features/bevy_panic_outline.feature",
    1,
    CleanProbe
);

/// Produces standard output without bound so the runner must reject it.
#[ignore = "child fixture for the bounded runner"]
#[test]
fn overflow_child() {
    let chunk = [b'x'; 8192];
    let mut stdout = io::stdout();
    loop {
        if stdout.write_all(&chunk).is_err() {
            return;
        }
    }
}

/// Signals readiness, then sleeps so the runner must kill and reap it.
#[ignore = "child fixture for the bounded runner"]
#[test]
fn hang_child() {
    let mut stdout = io::stdout();
    let ready = "\nRSTEST_BDD_CAPTURE|kind=ready|value=hang\n";
    if stdout.write_all(ready.as_bytes()).is_err() {
        return;
    }
    if stdout.flush().is_err() {
        return;
    }
    std::thread::sleep(Duration::from_secs(60));
}

/// Panics without the harness message so the parent must reject it.
#[ignore = "negative control for the process-output tests"]
#[test]
fn unrelated_panic_child() {
    panic!("unrelated boom");
}
