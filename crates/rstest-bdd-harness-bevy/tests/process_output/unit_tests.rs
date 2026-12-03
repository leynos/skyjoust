//! Unit and property coverage for the process-output runner and diagnostics
//! helpers.

use std::{
    collections::BTreeMap,
    env,
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use crate::{
    cleanup::{OwnedChild, poll_until},
    diagnostics::{
        DiagnosticError,
        FRAME_PREFIX,
        Frame,
        escape_field,
        normalized_panic,
        parse_frame_line,
        tests_run,
    },
    runner::{CaptureError, Stream, TOTAL_BUDGET, decode_stream, run_child},
};

fn test_binary() -> std::io::Result<PathBuf> { env::current_exe() }

const fn child_args(name: &str) -> [&str; 5] {
    [
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
        name,
    ]
}

#[test]
fn invalid_utf8_is_rejected() {
    let outcome = decode_stream(Stream::Stdout, Some(vec![0xff, 0xfe]));
    assert!(
        matches!(outcome, Err(CaptureError::InvalidUtf8 { .. })),
        "invalid UTF-8 must be a capture failure, got {outcome:?}",
    );
}

#[test]
fn a_stream_beyond_the_byte_bound_is_rejected() {
    let exe = test_binary().expect("the test binary path is available");
    let started = Instant::now();
    let outcome = run_child(&exe, &child_args("overflow_child"), Duration::from_secs(10));
    assert!(
        matches!(
            outcome,
            Err(CaptureError::Overflow {
                stream: Stream::Stdout,
                ..
            })
        ),
        "unbounded output must be rejected, got {outcome:?}",
    );
    assert!(
        started.elapsed() < TOTAL_BUDGET,
        "the rejected run must still finish within the total budget",
    );
}

#[test]
fn a_child_beyond_its_deadline_is_killed_and_reaped() {
    let exe = test_binary().expect("the test binary path is available");
    let started = Instant::now();
    let outcome = run_child(&exe, &child_args("hang_child"), Duration::from_millis(200));
    let reaped_status = match outcome {
        Err(CaptureError::Timeout {
            reaped, captured, ..
        }) => {
            let stdout = captured
                .stdout
                .as_deref()
                .map_or_else(String::new, |bytes| {
                    String::from_utf8_lossy(bytes).into_owned()
                });
            assert!(
                stdout.contains("kind=ready"),
                "the child must reach its readiness point before termination, got {stdout:?}",
            );
            assert!(
                stdout.contains("value=hang"),
                "the readiness frame must identify the hang fixture, got {stdout:?}",
            );
            assert!(
                captured.stderr.is_some(),
                "both readers must complete before the timeout is reported",
            );
            reaped
        }
        other => panic!("a hanging child must time out, got {other:?}"),
    };
    let Some(reaped) = reaped_status else {
        panic!("the timed-out child must be reaped, got {reaped_status:?}");
    };
    assert!(
        !reaped.success(),
        "the reaped status must not report success, got {reaped:?}",
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the timeout path must terminate promptly, got {:?}",
        started.elapsed(),
    );
}

#[test]
fn a_poll_budget_ends_without_a_status() {
    let started = Instant::now();
    let outcome = poll_until(Duration::from_millis(50), || Ok::<_, io::Error>(None::<u8>));
    assert!(
        matches!(outcome, Ok(None)),
        "an expired poll budget must report no status, got {outcome:?}",
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the poll budget must bound the wait, got {:?}",
        started.elapsed(),
    );
}

#[test]
fn a_poll_error_is_returned_immediately() {
    let outcome = poll_until(Duration::from_secs(5), || {
        Err::<Option<u8>, _>(io::Error::other("poll failed"))
    });
    assert!(
        matches!(outcome, Err(ref error) if error.kind() == io::ErrorKind::Other),
        "a poll error must be returned rather than retried, got {outcome:?}",
    );
}

#[test]
fn a_running_child_is_killed_and_reaped_within_the_cleanup_budget() {
    let exe = test_binary().expect("the test binary path is available");
    let mut child =
        OwnedChild::spawn(&exe, &child_args("hang_child")).expect("the hang child spawns");
    let reaped = child.kill_and_reap(Duration::from_secs(2));
    assert!(
        reaped.failure.is_empty(),
        "cleanup must report no failure, got {}",
        reaped.failure,
    );
    let status = reaped.status.expect("the killed child must be reaped");
    assert!(
        !status.success(),
        "the killed child must not report success, got {status:?}",
    );
}

#[test]
fn an_already_reaped_child_reports_no_cleanup_failure() {
    let exe = test_binary().expect("the test binary path is available");
    let mut child = OwnedChild::spawn(&exe, &["--list"]).expect("the list child spawns");
    let status = poll_until(Duration::from_secs(10), || child.try_wait())
        .expect("polling the list child succeeds")
        .expect("the list child exits");
    let reaped = child.kill_and_reap(Duration::from_millis(50));
    assert_eq!(
        reaped.status.and_then(|exited| exited.code()),
        status.code(),
        "an already reaped child must keep its status",
    );
    assert!(
        reaped.failure.is_empty(),
        "an already reaped child needs no cleanup, got {}",
        reaped.failure,
    );
}

#[rstest]
#[case::plain("outline-one")]
#[case::special("a|b\\c\nd")]
fn frames_round_trip_each_escaped_value(#[case] value: &str) {
    let line = format!("{FRAME_PREFIX}|kind=event|error={}", escape_field(value));
    let frame = parse_frame_line(&line).expect("a rendered frame parses");
    assert_eq!(
        frame.field("error"),
        Some(value),
        "escape and unescape must round-trip exactly",
    );
    assert_eq!(frame.kind, "event", "the kind is parsed from the frame");
}

#[rstest]
#[case::bare_prefix(FRAME_PREFIX.to_owned())]
#[case::no_kind(format!("{FRAME_PREFIX}|error=x"))]
#[case::missing_separator(format!("{FRAME_PREFIX}|kind=event|error"))]
#[case::repeated_field(format!("{FRAME_PREFIX}|kind=event|error=a|error=b"))]
#[case::trailing_escape(format!("{FRAME_PREFIX}|kind=event|error=a\\"))]
fn malformed_frames_are_rejected(#[case] line: String) {
    let outcome = parse_frame_line(&line);
    assert!(
        matches!(outcome, Err(DiagnosticError::MalformedFrame { .. })),
        "a malformed frame must be rejected, got {outcome:?}",
    );
}

#[rstest]
#[case::one("running 1 test\n", Some(1))]
#[case::zero("running 0 tests\n", Some(0))]
#[case::absent("test result: ok. 0 passed\n", None)]
fn libtest_test_counts_are_read(#[case] stdout: &str, #[case] expected: Option<u32>) {
    assert_eq!(
        tests_run(stdout),
        expected,
        "libtest's running line must supply the test count",
    );
}

const STDERR_WITH_FAILURE: &str = concat!(
    "thread 'child::case_1' (12345) panicked at crates/demo/src/failure.rs:224:5:\n",
    "rstest-bdd-harness-bevy scenario panicked: phase=steps, ",
    "feature=tests/features/demo.feature:3, scenario=\"Demo\": boom\n",
    "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
    "test result: FAILED. 0 passed; 1 failed; finished in 0.00s\n",
);

#[test]
fn the_panic_region_drops_libtest_chatter() {
    let normalized = normalized_panic(STDERR_WITH_FAILURE).expect("the stderr carries a panic");
    let expected = concat!(
        "thread 'child::case_1' panicked at <source-location>:\n",
        "rstest-bdd-harness-bevy scenario panicked: phase=steps, ",
        "feature=tests/features/demo.feature:3, scenario=\"Demo\": boom",
    );
    assert_eq!(
        normalized, expected,
        "only the bounded panic region is retained",
    );
    assert!(
        !normalized.contains("finished in"),
        "elapsed libtest timing must not be snapshotted",
    );
}

#[test]
fn an_unrelated_panic_is_rejected() {
    let stderr = "thread 'child' panicked at demo.rs:1:1:\nunrelated boom\n";
    let outcome = normalized_panic(stderr);
    assert!(
        matches!(outcome, Err(DiagnosticError::MissingPanic(_))),
        "a panic without the crate prefix must be rejected, got {outcome:?}",
    );
}

/// Produces arbitrary frame text with a bias towards protocol delimiters.
fn field_text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![Just('|'), Just('\\'), Just('\n'), Just('\r'), any::<char>()],
        0..64,
    )
    .prop_map(|characters| characters.into_iter().collect())
}

proptest! {
    #[test]
    fn escaping_removes_every_frame_delimiter(value in field_text()) {
        let escaped = escape_field(&value);
        prop_assert!(
            !escaped.contains('|'),
            "escaped text must not carry a field separator"
        );
        prop_assert!(
            !escaped.contains('\n'),
            "escaped text must not carry a newline"
        );
        prop_assert!(
            !escaped.contains('\r'),
            "escaped text must not carry a carriage return"
        );
    }

    #[test]
    fn a_rendered_frame_round_trips_its_value(value in field_text()) {
        let frame = Frame {
            kind: "event".to_owned(),
            fields: BTreeMap::from([("value".to_owned(), value.clone())]),
        };
        let parsed = parse_frame_line(&frame.render()).expect("a rendered frame parses");
        prop_assert_eq!(parsed.kind.as_str(), "event");
        prop_assert_eq!(parsed.field("value"), Some(value.as_str()));
    }
}
