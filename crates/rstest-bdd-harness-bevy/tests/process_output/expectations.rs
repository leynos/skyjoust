//! Semantic assertions shared by the process-output parent tests.
//!
//! Assertions run before any snapshot so the pinned text cannot substitute for
//! checking scenario identity, phase, level, step index, and payload markers.

use googletest::prelude::*;

use super::{diagnostics::Frame, tests::OutlineRow};

/// Feature path used by the single-scenario panic fixture.
pub(crate) const PANIC_FEATURE_PATH: &str = "tests/features/bevy_panic.feature";
/// Scenario name used by the single-scenario panic fixture.
pub(crate) const PANIC_SCENARIO: &str = "A failing step reports its scenario";
/// Feature path used by the outline fixture.
pub(crate) const OUTLINE_FEATURE_PATH: &str = "tests/features/bevy_panic_outline.feature";
/// Outline scenario name used by the outline fixture.
pub(crate) const OUTLINE_SCENARIO: &str = "A failing row retains its own payload";

/// The scenario identity every augmented failure must retain.
pub(crate) struct ScenarioIdentity<'a> {
    pub(crate) feature_path: &'a str,
    pub(crate) scenario_line: u32,
    pub(crate) scenario_name: &'a str,
}

/// Asserts the cleanup witness written by the probe profile.
pub(crate) fn expect_cleanup_witness(cleanup: &Frame, row: &str, marker: &str) {
    expect_that!(cleanup.field("state"), eq(Some("present")));
    expect_that!(cleanup.field("row"), eq(Some(row)));
    expect_that!(cleanup.field("marker"), eq(Some(marker)));
    expect_that!(cleanup.field("cleanup_calls"), eq(Some("1")));
    expect_that!(cleanup.field("fresh"), eq(Some("true")));
}

/// Asserts the panic's phase, feature declaration, scenario name, and index.
pub(crate) fn expect_panic_identity(
    panic: &str,
    identity: &ScenarioIdentity<'_>,
    step_index: usize,
) {
    // Each field is matched with its trailing delimiter so a longer value
    // such as `phase=steps_extra` or a scenario line of `:30` cannot satisfy
    // the assertion for `steps` or `:3`.
    let feature = format!(
        "feature={}:{},",
        identity.feature_path, identity.scenario_line
    );
    let scenario = format!("scenario=\"{}\":", identity.scenario_name);
    let step = format!("Step failed at index \u{2068}{step_index}\u{2069}:");
    expect_that!(panic, contains_substring("phase=steps,"));
    expect_that!(panic, contains_substring(feature.as_str()));
    expect_that!(panic, contains_substring(scenario.as_str()));
    expect_that!(panic, contains_substring(step.as_str()));
}

/// Asserts the step-failure event's level, phase, and scenario identity.
pub(crate) fn expect_event_identity(event: &Frame, identity: &ScenarioIdentity<'_>) {
    let line = identity.scenario_line.to_string();
    expect_that!(event.field("phase"), eq(Some("steps")));
    expect_that!(event.field("level"), eq(Some("ERROR")));
    expect_that!(event.field("feature_path"), eq(Some(identity.feature_path)));
    expect_that!(event.field("scenario_line"), eq(Some(line.as_str())));
    expect_that!(
        event.field("scenario_name"),
        eq(Some(identity.scenario_name))
    );
}

/// Asserts the cleanup-error event's level, phase, and scenario identity.
pub(crate) fn expect_cleanup_event_identity(event: &Frame, identity: &ScenarioIdentity<'_>) {
    let line = identity.scenario_line.to_string();
    expect_that!(event.field("phase"), eq(Some("cleanup")));
    expect_that!(event.field("level"), eq(Some("ERROR")));
    expect_that!(event.field("feature_path"), eq(Some(identity.feature_path)));
    expect_that!(event.field("scenario_line"), eq(Some(line.as_str())));
    expect_that!(
        event.field("scenario_name"),
        eq(Some(identity.scenario_name))
    );
}

/// Asserts one outline row's identity, marker, event, and cleanup witness.
pub(crate) fn expect_outline_identity(
    row: &OutlineRow,
    row_number: &str,
    marker: &str,
    absent: &str,
) {
    let identity = ScenarioIdentity {
        feature_path: OUTLINE_FEATURE_PATH,
        scenario_line: row.scenario_line,
        scenario_name: OUTLINE_SCENARIO,
    };
    expect_panic_identity(&row.panic, &identity, 1);
    expect_that!(row.panic.as_str(), contains_substring(marker));
    expect_that!(row.panic.as_str(), not(contains_substring(absent)));
    expect_that!(row.events.len(), eq(1));
    let Some(event) = row.events.first() else {
        panic!("the row panic emits one event");
    };
    expect_event_identity(event, &identity);
    expect_that!(
        event.field("error").unwrap_or_default(),
        contains_substring(marker)
    );
    expect_cleanup_witness(&row.cleanup, row_number, marker);
}
