//! Completion and cleanup after a child exits, fails, or spawns a reader badly.
//!
//! Every path terminates and reaps the owned child, completes and joins the
//! readers within the remaining total budget, and composes the original
//! failure with anything cleanup could not do. An unwind path preserves the
//! original panic and reports cleanup failures alongside it.

use std::{
    any::Any,
    panic::resume_unwind,
    process::ExitStatus,
    sync::mpsc,
    time::{Duration, Instant},
};

use super::{
    capture::{Capture, CaptureState, CapturedStreams},
    cleanup::{CaptureError, CleanupFailure, JoinOutcome, OwnedChild, Readers, Reaped},
    runner::{CLEANUP_BUDGET, TOTAL_BUDGET},
};

/// Test-only unwind instrumentation.
pub(crate) struct UnwindInjection {
    pub(crate) witness: Option<mpsc::Sender<UnwindWitness>>,
    pub(crate) fail_cleanup: bool,
}

/// Independent evidence that unwind cleanup reaped the child and readers.
#[derive(Debug)]
pub(crate) struct UnwindWitness {
    pub(crate) reaped: bool,
    pub(crate) reported: [bool; 2],
    pub(crate) unjoined: usize,
    pub(crate) panicked: usize,
    pub(crate) reader_failed: bool,
    pub(crate) cleanup_injected: bool,
}

impl UnwindWitness {
    pub(crate) fn stdout_reported(&self) -> bool { self.reported.first().copied().unwrap_or(false) }

    pub(crate) fn stderr_reported(&self) -> bool { self.reported.get(1).copied().unwrap_or(false) }
}

/// The owned resources needed after a child exits or fails.
pub(crate) struct CleanupContext<'a> {
    pub(crate) child: &'a mut OwnedChild,
    pub(crate) state: &'a mut CaptureState,
    pub(crate) readers: &'a mut Readers,
    pub(crate) started: Instant,
}

/// State gathered after a failure, before the original error is composed.
pub(crate) struct Finished {
    pub(crate) reaped: Reaped,
    pub(crate) captured: Box<CapturedStreams>,
    pub(crate) reader: Option<Box<CaptureError>>,
    pub(crate) joined: JoinOutcome,
}

/// Terminates and reaps the child, completes readers, and joins them.
pub(crate) fn finish_child(context: &mut CleanupContext<'_>) -> Finished {
    let budget = CLEANUP_BUDGET.min(TOTAL_BUDGET.saturating_sub(context.started.elapsed()));
    let reaped = context.child.kill_and_reap(budget);
    let reader = context.state.complete(context.started).err().map(Box::new);
    let reported = context.state.reported();
    let remaining = TOTAL_BUDGET.saturating_sub(context.started.elapsed());
    let joined = context.readers.join(reported, remaining);
    let captured = Box::new(context.state.take_streams());
    Finished {
        reaped,
        captured,
        reader,
        joined,
    }
}

/// Completes cleanup after a known failure and preserves that failure.
pub(crate) fn finish_with_original(
    context: &mut CleanupContext<'_>,
    original: CaptureError,
) -> Result<Capture, CaptureError> {
    let finished = finish_child(context);
    let Reaped { failure, .. } = finished.reaped;
    fold_cleanup(original, failure, finished.joined, finished.reader)
}

/// Completes cleanup after a deadline and reports the captured readiness data.
pub(crate) fn finish_timeout(
    context: &mut CleanupContext<'_>,
    deadline: Duration,
) -> Result<Capture, CaptureError> {
    let finished = finish_child(context);
    let Reaped { status, failure } = finished.reaped;
    let original = CaptureError::Timeout {
        deadline,
        reaped: status,
        captured: finished.captured,
    };
    fold_cleanup(original, failure, finished.joined, finished.reader)
}

/// Handles a child that exited on its own; only readers need completion.
pub(crate) fn finish_exited(
    context: &mut CleanupContext<'_>,
    status: ExitStatus,
) -> Result<Capture, CaptureError> {
    let reader = context.state.complete(context.started).err().map(Box::new);
    let reported = context.state.reported();
    let remaining = TOTAL_BUDGET.saturating_sub(context.started.elapsed());
    let joined = context.readers.join(reported, remaining);
    let cleanup = CleanupFailure::default();
    if let Some(error) = reader {
        return fold_cleanup(*error, cleanup, joined, None);
    }
    if !joined.unjoined.is_empty() || !joined.panicked.is_empty() {
        let original = joined.panicked.first().copied().map_or(
            CaptureError::ReaderCompletion {
                remaining: Duration::ZERO,
            },
            |stream| CaptureError::ReaderPanicked { stream },
        );
        return fold_cleanup(original, cleanup, joined, None);
    }
    context.state.decode(status)
}

/// Cleans up after a reader could not be spawned.
pub(crate) fn finish_spawn_error(
    child: &mut OwnedChild,
    mut readers: Readers,
    started: Instant,
    original: CaptureError,
) -> Result<Capture, CaptureError> {
    let budget = CLEANUP_BUDGET.min(TOTAL_BUDGET.saturating_sub(started.elapsed()));
    let reaped = child.kill_and_reap(budget);
    let remaining = TOTAL_BUDGET.saturating_sub(started.elapsed());
    let joined = readers.join([true, true], remaining);
    let mut cleanup = reaped.failure;
    cleanup.unjoined = joined.unjoined;
    cleanup.panicked = joined.panicked;
    if cleanup.is_empty() {
        Err(original)
    } else {
        Err(CaptureError::Cleanup {
            original: Box::new(original),
            cleanup,
            reader: None,
        })
    }
}

/// Preserves the original panic, reporting cleanup failures alongside it.
pub(crate) fn resume_after_cleanup(payload: Box<dyn Any + Send>, finished: Finished) -> ! {
    let Reaped { failure, .. } = finished.reaped;
    let mut cleanup = failure;
    cleanup.unjoined = finished.joined.unjoined;
    cleanup.panicked = finished.joined.panicked;
    if cleanup.is_empty() && finished.reader.is_none() {
        resume_unwind(payload);
    }
    let original = panic_message(payload.as_ref());
    let reader = finished.reader.map_or_else(String::new, |error| {
        format!("; reader completion failed: {error}")
    });
    panic!("the child run panicked: {original}; cleanup also failed: {cleanup}{reader}");
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_owned())
}

/// Folds join failures into the cleanup report and composes the final error.
fn fold_cleanup(
    original: CaptureError,
    mut cleanup: CleanupFailure,
    joined: JoinOutcome,
    reader: Option<Box<CaptureError>>,
) -> Result<Capture, CaptureError> {
    cleanup.unjoined = joined.unjoined;
    cleanup.panicked = joined.panicked;
    if cleanup.is_empty() && reader.is_none() {
        Err(original)
    } else {
        Err(CaptureError::Cleanup {
            original: Box::new(original),
            cleanup,
            reader,
        })
    }
}

#[cfg(test)]
mod tests {
    //! Unwind and budget coverage for the completion paths.

    use std::{
        env,
        panic::{AssertUnwindSafe, catch_unwind},
        path::PathBuf,
        sync::mpsc,
        time::{Duration, Instant},
    };

    use super::UnwindInjection;
    use crate::{
        cleanup::CaptureError,
        runner::{
            Stream,
            remaining_budget,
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
    fn unwinding_with_an_owned_child_reaps_it() {
        let exe = test_binary().expect("the test binary path is available");
        let started = Instant::now();
        let (witness_tx, witness_rx) = mpsc::channel();
        let result = catch_unwind(AssertUnwindSafe(|| {
            run_child_with_injected_panic(
                &exe,
                &child_args("hang_child"),
                Duration::from_secs(2),
                Some(UnwindInjection {
                    witness: Some(witness_tx),
                    fail_cleanup: false,
                }),
            )
        }));
        let payload = result.expect_err("the injected panic must be preserved");
        let message = panic_text(payload.as_ref());
        assert!(
            message.contains("injected unwind with owned child"),
            "the original panic message must survive cleanup, got {message:?}",
        );
        assert!(
            !message.contains("cleanup also failed"),
            "the success path must not compose a cleanup failure, got {message:?}",
        );
        let witness = witness_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("cleanup reports an independent witness");
        assert!(witness.reaped, "unwind cleanup must reap the child");
        assert!(
            witness.stdout_reported(),
            "unwind cleanup must complete the stdout reader",
        );
        assert!(
            witness.stderr_reported(),
            "unwind cleanup must complete the stderr reader",
        );
        assert_eq!(
            (witness.unjoined, witness.panicked),
            (0, 0),
            "both readers must join successfully",
        );
        assert!(
            !witness.reader_failed,
            "reader completion must not report a failure",
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "unwind cleanup must stay within the total budget, got {:?}",
            started.elapsed(),
        );
    }

    #[test]
    fn an_unwind_cleanup_failure_is_reported() {
        let exe = test_binary().expect("the test binary path is available");
        let (witness_tx, witness_rx) = mpsc::channel();
        let result = catch_unwind(AssertUnwindSafe(|| {
            run_child_with_injected_panic(
                &exe,
                &child_args("hang_child"),
                Duration::from_secs(2),
                Some(UnwindInjection {
                    witness: Some(witness_tx),
                    fail_cleanup: true,
                }),
            )
        }));
        let payload = result.expect_err("the injected panic must be preserved");
        let message = panic_text(payload.as_ref());
        assert!(
            message.contains("injected unwind with owned child"),
            "the report must retain the original panic, got {message:?}",
        );
        assert!(
            message.contains("cleanup also failed") && message.contains("stdout"),
            "the report must also carry the injected cleanup failure, got {message:?}",
        );
        let witness = witness_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("cleanup reports an independent witness");
        assert!(
            witness.cleanup_injected,
            "the witness must identify the injected cleanup failure",
        );
        assert!(
            witness.unjoined > 0,
            "the injected failure must appear as an unjoined reader",
        );
    }

    fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
        payload
            .downcast_ref::<&str>()
            .map(|value| (*value).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default()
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
    fn budget_caps_reserve_cleanup() {
        let started = Instant::now()
            .checked_sub(Duration::from_secs(24))
            .expect("the synthetic start is representable");
        let capped = remaining_budget(started, Duration::from_secs(25));
        assert!(
            capped <= Duration::from_secs(1),
            "a phase budget must not exceed the remaining pre-cleanup budget, got {capped:?}",
        );
        let fresh = remaining_budget(Instant::now(), Duration::from_secs(30));
        assert!(
            fresh <= Duration::from_secs(25),
            "startup plus execution must leave the cleanup reserve, got {fresh:?}",
        );
    }
}
