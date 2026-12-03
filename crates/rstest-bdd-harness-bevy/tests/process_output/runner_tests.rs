//! Unit coverage for bounded capture, termination, reaping, and reader joins.

use std::{
    env,
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use pretty_assertions::assert_eq;

use crate::{
    capture::{CaptureState, StreamError},
    cleanup::{OwnedChild, Readers, poll_until},
    runner::{
        CaptureError,
        Readiness,
        Stream,
        TOTAL_BUDGET,
        decode_stream,
        remaining_budget,
        run_child,
        run_child_after_ready,
        run_child_with_injected_panic,
        run_child_with_spawn_failure,
    },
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
    let outcome = run_child_after_ready(
        &exe,
        &child_args("hang_child"),
        Duration::from_millis(200),
        Readiness {
            marker: "RSTEST_BDD_CAPTURE|kind=ready|value=hang",
            startup: Duration::from_secs(5),
        },
    );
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
        started.elapsed() < Duration::from_secs(10),
        "the startup allowance plus the timeout path must finish promptly, got {:?}",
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

#[test]
fn a_child_that_never_signals_readiness_is_reaped() {
    let exe = test_binary().expect("the test binary path is available");
    let started = Instant::now();
    let outcome = run_child_after_ready(
        &exe,
        &child_args("hang_child"),
        Duration::from_secs(1),
        Readiness {
            marker: "RSTEST_BDD_CAPTURE|kind=never",
            startup: Duration::from_millis(100),
        },
    );
    assert!(
        matches!(outcome, Err(CaptureError::StartupTimeout { .. })),
        "a missing readiness frame must fail startup, got {outcome:?}",
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the startup timeout must be bounded, got {:?}",
        started.elapsed(),
    );
}

#[test]
fn a_reader_failure_before_readiness_is_reported() {
    let exe = test_binary().expect("the test binary path is available");
    let outcome = run_child_after_ready(
        &exe,
        &child_args("overflow_child"),
        Duration::from_secs(1),
        Readiness {
            marker: "RSTEST_BDD_CAPTURE|kind=never",
            startup: Duration::from_secs(5),
        },
    );
    assert!(
        matches!(
            outcome,
            Err(CaptureError::Overflow {
                stream: Stream::Stdout,
                ..
            })
        ),
        "a pre-readiness reader failure must win over StartupTimeout, got {outcome:?}",
    );
}

#[test]
fn unwinding_with_an_owned_child_reaps_it() {
    let exe = test_binary().expect("the test binary path is available");
    let started = Instant::now();
    let result = catch_unwind(AssertUnwindSafe(|| {
        run_child_with_injected_panic(&exe, &child_args("hang_child"), Duration::from_secs(2))
    }));
    let payload = result.expect_err("the injected panic must be preserved");
    let message = payload
        .downcast_ref::<&str>()
        .map(|value| (*value).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    assert!(
        message.contains("injected unwind with owned child"),
        "the original panic message must survive cleanup, got {message:?}",
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "unwind cleanup must stay within the total budget, got {:?}",
        started.elapsed(),
    );
}

#[test]
fn a_reader_spawn_failure_reaps_the_child() {
    let exe = test_binary().expect("the test binary path is available");
    let started = Instant::now();
    let outcome =
        run_child_with_spawn_failure(&exe, &child_args("hang_child"), Duration::from_secs(2));
    assert!(
        matches!(
            outcome,
            Err(CaptureError::ReaderSpawn {
                stream: Stream::Stderr,
                ..
            })
        ),
        "a failed reader spawn must be reported, got {outcome:?}",
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "spawn-failure cleanup must stay within the total budget, got {:?}",
        started.elapsed(),
    );
}

#[test]
fn budget_caps_cannot_exceed_the_total() {
    let started = Instant::now()
        .checked_sub(Duration::from_secs(29))
        .expect("the synthetic start is representable");
    let capped = remaining_budget(started, Duration::from_secs(25));
    assert!(
        capped <= Duration::from_secs(1),
        "a phase budget must not exceed the remaining total budget, got {capped:?}",
    );
}

#[test]
fn completion_waits_for_the_other_reader_after_a_failure() {
    let (sender, receiver) = mpsc::channel();
    let delayed = sender.clone();
    sender
        .send((
            Stream::Stdout,
            Err(StreamError::Io(io::Error::other("boom"))),
        ))
        .expect("the first reader reports");
    let reporter = thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        delayed
            .send((Stream::Stderr, Ok(vec![b'x'])))
            .expect("the second reader reports");
    });
    let mut state = CaptureState::new(receiver);
    let started = Instant::now();
    let outcome = state.complete(started);
    assert!(
        matches!(
            outcome,
            Err(CaptureError::Read {
                stream: Stream::Stdout,
                ..
            })
        ),
        "the first reader failure must survive, got {outcome:?}",
    );
    assert_eq!(
        state.reported(),
        [true, true],
        "completion must wait for both readers, not stop at the first error",
    );
    assert!(
        started.elapsed() >= Duration::from_millis(40),
        "completion must actually wait for the delayed report, got {:?}",
        started.elapsed(),
    );
    reporter.join().expect("the delayed reader thread exits");
}

#[test]
fn joining_does_not_wait_for_a_reported_but_unfinished_reader() {
    let (release_sender, release_receiver) = mpsc::channel::<()>();
    let blocked = thread::spawn(move || {
        let _released = release_receiver.recv();
    });
    let finished = thread::spawn(|| {});
    let mut readers = Readers::new(blocked, finished);
    let started = Instant::now();
    let outcome = readers.join([true, false], Duration::from_millis(100));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "joining must stay within the budget, got {:?}",
        started.elapsed(),
    );
    assert!(
        outcome.unjoined.contains(&Stream::Stdout),
        "an unfinished reported reader must be recorded, got {outcome:?}",
    );
    release_sender
        .send(())
        .expect("the blocked reader is released");
}

#[test]
fn dropping_readers_during_unwind_does_not_block() {
    let (release_sender, release_receiver) = mpsc::channel::<()>();
    let started = Instant::now();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let blocked = thread::spawn(move || {
            let _released = release_receiver.recv();
        });
        let finished = thread::spawn(|| {});
        let _readers = Readers::new(blocked, finished);
        panic!("unwind with readers owned");
    }));
    assert!(result.is_err(), "the closure must unwind");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the unwind guard must not block, got {:?}",
        started.elapsed(),
    );
    release_sender
        .send(())
        .expect("the blocked reader is released");
}
