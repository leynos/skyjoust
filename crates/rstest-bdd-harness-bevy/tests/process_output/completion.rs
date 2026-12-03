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
    time::{Duration, Instant},
};

use super::{
    capture::{Capture, CaptureState, CapturedStreams},
    cleanup::{CaptureError, CleanupFailure, JoinOutcome, OwnedChild, Readers, Reaped},
    runner::{CLEANUP_BUDGET, TOTAL_BUDGET},
};

/// The owned resources needed after a child exits or fails.
pub(crate) struct CleanupContext<'a> {
    pub(crate) child: &'a mut OwnedChild,
    pub(crate) state: &'a mut CaptureState,
    pub(crate) readers: &'a mut Readers,
    pub(crate) started: Instant,
}

/// State gathered after a failure, before the original error is composed.
pub(crate) struct Finished {
    reaped: Reaped,
    captured: Box<CapturedStreams>,
    reader: Option<Box<CaptureError>>,
    joined: JoinOutcome,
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
