//! Failure-path coverage for the bounded runner.

use std::{
    env,
    path::PathBuf,
    time::{Duration, Instant},
};

use super::runner::{CaptureError, Stream, TOTAL_BUDGET, decode_stream, run_child};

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
    let reaped = match outcome {
        Err(CaptureError::Timeout { reaped, .. }) => reaped,
        other => panic!("a hanging child must time out, got {other:?}"),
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
