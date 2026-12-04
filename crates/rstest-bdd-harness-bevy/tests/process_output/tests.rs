//! Parent-side assertions over the captured child processes.
//!
//! Each test selects one ignored child by exact name, captures it through the
//! bounded runner, and asserts the semantic contract before snapshotting a
//! bounded region. Negative controls prove that unusable captures are rejected.

use std::{path::PathBuf, time::Duration};

use googletest::prelude::*;

use super::{
    OUTLINE_FEATURE,
    PANIC_FEATURE,
    diagnostics::{
        DiagnosticError,
        Frame,
        error_events,
        frames_of_kind,
        list_cases,
        module_cases,
        normalized_panic,
        parse_frames,
        render_frames,
        require_no_capture_failure,
        require_single_test,
        single_frame,
        tests_run,
    },
    expectations::{
        OUTLINE_FEATURE_PATH,
        OUTLINE_SCENARIO,
        PANIC_FEATURE_PATH,
        PANIC_SCENARIO,
        ScenarioIdentity,
        expect_cleanup_event_identity,
        expect_cleanup_witness,
        expect_event_identity,
        expect_outline_identity,
        expect_panic_identity,
    },
    runner::{CHILD_DEADLINE, Capture, CaptureError, run_child},
};

/// A parent-side failure that makes a child capture unusable as evidence.
#[derive(Debug)]
enum ParentError {
    Runner(CaptureError),
    Diagnostic(DiagnosticError),
    Lookup(String),
}

impl From<CaptureError> for ParentError {
    fn from(error: CaptureError) -> Self { Self::Runner(error) }
}

impl From<DiagnosticError> for ParentError {
    fn from(error: DiagnosticError) -> Self { Self::Diagnostic(error) }
}

impl std::fmt::Display for ParentError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Runner(error) => write!(formatter, "{error}"),
            Self::Diagnostic(error) => write!(formatter, "{error}"),
            Self::Lookup(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ParentError {}

/// The semantic outcomes of one failing child run.
#[derive(Debug)]
struct FailedChild {
    panic: String,
    events: Vec<Frame>,
    cleanup: Frame,
}

/// The semantic outcomes of one outline row.
#[derive(Debug)]
pub(crate) struct OutlineRow {
    pub(crate) panic: String,
    pub(crate) events: Vec<Frame>,
    pub(crate) cleanup: Frame,
    pub(crate) scenario_line: u32,
}

fn test_binary() -> Result<PathBuf, ParentError> {
    std::env::current_exe()
        .map_err(|error| ParentError::Lookup(format!("the test binary is unavailable: {error}")))
}

const fn child_args(case: &str) -> [&str; 5] {
    [
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
        case,
    ]
}

fn capture_child(case: &str) -> Result<Capture, ParentError> {
    let exe = test_binary()?;
    run_child(&exe, &child_args(case), CHILD_DEADLINE).map_err(ParentError::Runner)
}

fn ignored_cases() -> Result<Vec<String>, ParentError> {
    let exe = test_binary()?;
    let capture = run_child(&exe, &["--list", "--ignored"], Duration::from_secs(10))
        .map_err(ParentError::Runner)?;
    Ok(list_cases(&capture.stdout))
}

fn select_case(module: &str, matches: impl Fn(&str) -> bool) -> Result<String, ParentError> {
    let cases = ignored_cases()?;
    let mut matching = module_cases(&cases, module)
        .into_iter()
        .filter(|case| matches(case));
    let Some(case) = matching.next() else {
        return Err(ParentError::Lookup(format!(
            "module {module} registered no matching ignored test"
        )));
    };
    if matching.next().is_some() {
        return Err(ParentError::Lookup(format!(
            "module {module} registered several matching ignored tests"
        )));
    }
    Ok(case.to_owned())
}

fn run_failed_child(case: &str) -> Result<FailedChild, ParentError> {
    let capture = capture_child(case)?;
    require_no_capture_failure(&capture.stdout, &capture.stderr)?;
    if capture.status.code() != Some(101) {
        return Err(DiagnosticError::NotFailed(capture.status.code()).into());
    }
    require_single_test(&capture.stdout)?;
    let panic = normalized_panic(&capture.stderr)?;
    let frames = parse_frames(&capture.stdout)?;
    let events = error_events(&frames).into_iter().cloned().collect();
    let cleanup = single_frame(&frames, "cleanup")?.clone();
    Ok(FailedChild {
        panic,
        events,
        cleanup,
    })
}

fn outline_row(suffix: &str) -> Result<OutlineRow, ParentError> {
    let case = select_case("outline_child", |case| case.ends_with(suffix))?;
    let report = run_failed_child(&case)?;
    let Some(scenario_line) = declared_line(
        OUTLINE_FEATURE,
        "Scenario Outline: A failing row retains its own payload",
    ) else {
        return Err(ParentError::Lookup(
            "the outline feature declares no expected scenario".to_owned(),
        ));
    };
    Ok(OutlineRow {
        panic: report.panic,
        events: report.events,
        cleanup: report.cleanup,
        scenario_line,
    })
}

fn declared_line(feature: &str, declaration: &str) -> Option<u32> {
    feature
        .lines()
        .position(|line| line.trim() == declaration)
        .and_then(|position| u32::try_from(position + 1).ok())
}

/// Asserts a snapshot in the crate's shared `tests/snapshots` directory.
fn assert_snapshot(name: &str, value: &str) {
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path("../snapshots");
    settings.bind(|| insta::assert_snapshot!(name, value));
}

#[gtest]
fn a_successful_child_emits_no_harness_error() {
    let case = select_case("outline_success_child", |_| true)
        .expect("the outline success child is registered");
    let capture = capture_child(&case).expect("the success child is captured");
    assert_eq!(
        capture.status.code(),
        Some(0),
        "a successful child must exit zero; stderr: {}",
        capture.stderr,
    );
    expect_that!(tests_run(&capture.stdout), eq(Some(1)));
    assert!(
        !capture.stderr.contains("panicked"),
        "a successful child must not panic; stderr: {}",
        capture.stderr,
    );
    let frames = parse_frames(&capture.stdout).expect("every emitted frame parses");
    let events = frames_of_kind(&frames, "event");
    expect_that!(events.len(), eq(1));
    expect_that!(
        events.first().and_then(|frame| frame.field("level")),
        eq(Some("DEBUG"))
    );
    expect_that!(error_events(&frames).len(), eq(0));
    let cleanup = single_frame(&frames, "cleanup").expect("one cleanup witness");
    expect_cleanup_witness(cleanup, "3", "");
}

#[gtest]
fn a_step_panic_carries_its_scenario_identity_to_stderr() {
    let case = select_case("step_panic_child", |_| true).expect("the step child is registered");
    let report = run_failed_child(&case).expect("the failing child is captured");
    let line = declared_line(
        PANIC_FEATURE,
        "Scenario: A failing step reports its scenario",
    )
    .expect("the panic feature declares the scenario");
    let identity = ScenarioIdentity {
        feature_path: PANIC_FEATURE_PATH,
        scenario_line: line,
        scenario_name: PANIC_SCENARIO,
    };
    expect_panic_identity(&report.panic, &identity, 1);
    expect_that!(
        report.panic.as_str(),
        contains_substring("deliberate failure")
    );
    expect_that!(report.events.len(), eq(1));
    let event = report.events.first().expect("the panic emits one event");
    expect_event_identity(event, &identity);
    expect_that!(
        event.field("error").unwrap_or_default(),
        contains_substring("deliberate failure")
    );
    expect_cleanup_witness(&report.cleanup, "", "deliberate failure");
    assert_snapshot("step_panic_stderr", &report.panic);
    assert_snapshot("step_panic_tracing", &render_frames(&report.events));
}

#[gtest]
fn a_cleanup_error_is_recorded_without_masking_the_step_failure() {
    let case =
        select_case("cleanup_error_child", |_| true).expect("the cleanup child is registered");
    let report = run_failed_child(&case).expect("the failing child is captured");
    let line = declared_line(
        PANIC_FEATURE,
        "Scenario: A failing step reports its scenario",
    )
    .expect("the panic feature declares the scenario");
    let identity = ScenarioIdentity {
        feature_path: PANIC_FEATURE_PATH,
        scenario_line: line,
        scenario_name: PANIC_SCENARIO,
    };
    expect_panic_identity(&report.panic, &identity, 1);
    expect_that!(
        report.panic.as_str(),
        contains_substring("deliberate failure")
    );
    expect_that!(
        report.panic.as_str(),
        not(contains_substring("cleanup sentinel"))
    );
    expect_that!(report.events.len(), eq(2));
    let steps = report.events.first().expect("the step failure is first");
    expect_event_identity(steps, &identity);
    expect_that!(
        steps.field("error").unwrap_or_default(),
        contains_substring("deliberate failure")
    );
    let cleanup = report.events.get(1).expect("the cleanup error is second");
    expect_cleanup_event_identity(cleanup, &identity);
    expect_that!(
        cleanup.field("error").unwrap_or_default(),
        contains_substring("cleanup sentinel")
    );
    expect_cleanup_witness(&report.cleanup, "", "deliberate failure");
    assert_snapshot("cleanup_error_stderr", &report.panic);
    assert_snapshot("cleanup_error_tracing", &render_frames(&report.events));
}

#[gtest]
fn outline_row_one_retains_its_own_payload() {
    let report = outline_row("::case_1").expect("outline row one is captured");
    expect_outline_identity(&report, "1", "outline-one", "outline-two");
    assert_snapshot("outline_row_one_stderr", &report.panic);
    assert_snapshot("outline_row_one_tracing", &render_frames(&report.events));
}

#[gtest]
fn outline_row_two_retains_its_own_payload() {
    let report = outline_row("::case_2").expect("outline row two is captured");
    expect_outline_identity(&report, "2", "outline-two", "outline-one");
    assert_snapshot("outline_row_two_stderr", &report.panic);
    assert_snapshot("outline_row_two_tracing", &render_frames(&report.events));
}

#[gtest]
fn an_outline_cleanup_error_keeps_the_row_failure() {
    let case = select_case("outline_cleanup_error_child", |case| {
        case.ends_with("::case_1")
    })
    .expect("the outline cleanup child is registered");
    let report = run_failed_child(&case).expect("the failing row is captured");
    let line = declared_line(
        OUTLINE_FEATURE,
        "Scenario Outline: A failing row retains its own payload",
    )
    .expect("the outline feature declares the scenario");
    let identity = ScenarioIdentity {
        feature_path: OUTLINE_FEATURE_PATH,
        scenario_line: line,
        scenario_name: OUTLINE_SCENARIO,
    };
    expect_panic_identity(&report.panic, &identity, 1);
    expect_that!(report.panic.as_str(), contains_substring("outline-one"));
    expect_that!(
        report.panic.as_str(),
        not(contains_substring("cleanup sentinel"))
    );
    expect_that!(report.events.len(), eq(2));
    let steps = report.events.first().expect("the step failure is first");
    expect_event_identity(steps, &identity);
    expect_that!(
        steps.field("error").unwrap_or_default(),
        contains_substring("outline-one")
    );
    let cleanup = report.events.get(1).expect("the cleanup error is second");
    expect_cleanup_event_identity(cleanup, &identity);
    expect_that!(
        cleanup.field("error").unwrap_or_default(),
        contains_substring("cleanup sentinel")
    );
    expect_cleanup_witness(&report.cleanup, "1", "outline-one");
}

#[test]
fn the_child_inventory_matches_the_fixtures() {
    let cases = ignored_cases().expect("the child inventory lists");
    let expected = [
        ("step_panic_child", 1),
        ("cleanup_error_child", 1),
        ("outline_success_child", 1),
        ("outline_child", 2),
        ("outline_cleanup_error_child", 2),
    ];
    for (module, count) in expected {
        assert_eq!(
            module_cases(&cases, module).len(),
            count,
            "module {module} must register exactly {count} ignored child test(s)",
        );
    }
}

#[test]
fn negative_controls_are_rejected() {
    let missing = capture_child("definitely_not_a_child").expect("the no-match child is captured");
    assert_eq!(
        missing.status.code(),
        Some(0),
        "a zero-match libtest run exits successfully",
    );
    let count_error =
        require_single_test(&missing.stdout).expect_err("a zero-match run is no evidence");
    assert!(
        matches!(count_error, DiagnosticError::UnexpectedTestCount(Some(0))),
        "the rejection must name the zero test count, got {count_error:?}",
    );

    let unrelated =
        capture_child("unrelated_panic_child").expect("the unrelated child is captured");
    assert_eq!(
        unrelated.status.code(),
        Some(101),
        "the unrelated child must fail normally",
    );
    let panic_error = run_failed_child("unrelated_panic_child")
        .expect_err("a panic without the crate prefix is no evidence");
    assert!(
        matches!(
            panic_error,
            ParentError::Diagnostic(DiagnosticError::MissingPanic(_))
        ),
        "the rejection must name the missing panic, got {panic_error:?}",
    );
}
