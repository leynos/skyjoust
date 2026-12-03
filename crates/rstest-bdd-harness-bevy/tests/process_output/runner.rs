//! Bounded child-process execution for the harness process-output tests.
//!
//! The diagnostics under test come from a real test process, so the parent
//! spawns its own compiled test binary and captures both pipes. This module
//! owns the orchestration: spawn, an optional readiness handshake, concurrent
//! draining, an independent byte bound per stream, a deadline, bounded
//! termination and reaping, reader joining, and composition of the original
//! failure with any cleanup failure. It parses no test output.

use std::{
    fmt,
    path::Path,
    process::ExitStatus,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(crate) use super::{
    capture::{Capture, CapturedStreams, decode_stream},
    cleanup::CaptureError,
};
use super::{
    capture::{CaptureState, spawn_reader},
    cleanup::{CleanupFailure, JoinOutcome, OwnedChild, Readers, Reaped},
};

/// Deadline for one child run before it is terminated.
pub(crate) const CHILD_DEADLINE: Duration = Duration::from_secs(25);
/// Total budget covering startup, execution, termination, reaping, and readers.
pub(crate) const TOTAL_BUDGET: Duration = Duration::from_secs(30);
/// Time reserved for termination, reaping, and reader completion.
pub(crate) const CLEANUP_BUDGET: Duration = Duration::from_secs(5);

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// A captured child output stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

impl Stream {
    /// The index of this stream in the two-element report arrays.
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Stdout => 0,
            Self::Stderr => 1,
        }
    }
}

impl fmt::Display for Stream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        })
    }
}

enum ChildOutcome {
    Exited(ExitStatus),
    ReaderFailed(CaptureError),
    TimedOut,
}

/// Runs `exe` with `args`, capturing bounded standard output and error.
pub(crate) fn run_child(
    exe: &Path,
    args: &[&str],
    deadline: Duration,
) -> Result<Capture, CaptureError> {
    run_child_with(exe, args, deadline, None)
}

/// A readiness marker and the bound on waiting for it.
#[derive(Clone, Copy)]
pub(crate) struct Readiness<'a> {
    /// Bytes that prove the child reached the intended point.
    pub(crate) marker: &'a str,
    /// Bound on the startup wait, contained by the total budget.
    pub(crate) startup: Duration,
}

/// Runs a child whose execution deadline starts only after a readiness frame.
pub(crate) fn run_child_after_ready(
    exe: &Path,
    args: &[&str],
    deadline: Duration,
    readiness: Readiness<'_>,
) -> Result<Capture, CaptureError> {
    run_child_with(
        exe,
        args,
        deadline,
        Some((readiness.marker, readiness.startup)),
    )
}

fn run_child_with(
    exe: &Path,
    args: &[&str],
    deadline: Duration,
    readiness: Option<(&str, Duration)>,
) -> Result<Capture, CaptureError> {
    let process_started = Instant::now();
    let mut child = OwnedChild::spawn(exe, args).map_err(CaptureError::Spawn)?;
    let (sender, receiver) = mpsc::channel();
    let (ready_sender, ready_receiver) = mpsc::channel();
    let mut ready_signal = None;
    let stdout_ready = readiness.map(|(marker, budget)| {
        ready_signal = Some((ready_receiver, budget));
        (marker.to_owned(), ready_sender)
    });
    let stdout = child.take_stdout();
    let stderr = child.take_stderr();
    let mut readers = Readers::new(
        spawn_reader(Stream::Stdout, stdout, sender.clone(), stdout_ready),
        spawn_reader(Stream::Stderr, stderr, sender, None),
    );
    let mut state = CaptureState::new(receiver);
    let mut context = CleanupContext {
        child: &mut child,
        state: &mut state,
        readers: &mut readers,
        started: process_started,
    };
    let mut execution_started = process_started;
    if let Some((ready_rx, budget)) = ready_signal {
        if let Ok(()) = ready_rx.recv_timeout(budget) {
            execution_started = Instant::now();
        } else {
            let original = CaptureError::StartupTimeout { budget };
            return finish_with_original(&mut context, original);
        }
    }
    let outcome = wait_for_child(
        &mut *context.child,
        &mut *context.state,
        execution_started,
        deadline,
    );
    match outcome {
        Ok(ChildOutcome::Exited(status)) => finish_exited(&mut context, status),
        Ok(ChildOutcome::ReaderFailed(original)) | Err(original) => {
            finish_with_original(&mut context, original)
        }
        Ok(ChildOutcome::TimedOut) => finish_timeout(&mut context, deadline),
    }
}

/// The owned resources needed after a child exits or fails.
struct CleanupContext<'a> {
    child: &'a mut OwnedChild,
    state: &'a mut CaptureState,
    readers: &'a mut Readers,
    started: Instant,
}

/// State gathered after a failure, before the original error is composed.
struct Finished {
    reaped: Reaped,
    captured: Box<CapturedStreams>,
    reader: Option<Box<CaptureError>>,
    joined: JoinOutcome,
}

/// Terminates and reaps the child, completes readers, and joins them.
fn finish_child(context: &mut CleanupContext<'_>) -> Finished {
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
fn finish_with_original(
    context: &mut CleanupContext<'_>,
    original: CaptureError,
) -> Result<Capture, CaptureError> {
    let finished = finish_child(context);
    let Reaped { failure, .. } = finished.reaped;
    fold_cleanup(original, failure, finished.joined, finished.reader)
}

/// Completes cleanup after a deadline and reports the captured readiness data.
fn finish_timeout(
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
fn finish_exited(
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

/// Polls the child until it exits, fails a stream, or exceeds its deadline.
fn wait_for_child(
    child: &mut OwnedChild,
    state: &mut CaptureState,
    started: Instant,
    deadline: Duration,
) -> Result<ChildOutcome, CaptureError> {
    loop {
        if let Some(failure) = state.drain() {
            return Ok(ChildOutcome::ReaderFailed(failure));
        }
        match child.try_wait().map_err(CaptureError::Wait)? {
            Some(status) => return Ok(ChildOutcome::Exited(status)),
            None if started.elapsed() >= deadline => return Ok(ChildOutcome::TimedOut),
            None => thread::sleep(POLL_INTERVAL),
        }
    }
}
