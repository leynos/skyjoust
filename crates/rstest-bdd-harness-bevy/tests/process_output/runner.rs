//! Bounded child-process execution for the harness process-output tests.
//!
//! Owns spawn, the optional readiness handshake, deadlines, and orchestration;
//! completion and cleanup live in the sibling modules. It parses no output.

use std::{
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    process::ExitStatus,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

pub(crate) use super::{
    capture::{Capture, decode_stream},
    cleanup::CaptureError,
};
use super::{
    capture::{CaptureState, ReaderSpec, spawn_reader},
    cleanup::{OwnedChild, Readers},
    completion::{
        CleanupContext,
        finish_child,
        finish_exited,
        finish_spawn_error,
        finish_timeout,
        finish_with_original,
        resume_after_cleanup,
    },
};

/// Deadline for one child run before it is terminated.
pub(crate) const CHILD_DEADLINE: Duration = Duration::from_secs(25);
/// Total budget covering startup, execution, termination, reaping, and readers.
pub(crate) const TOTAL_BUDGET: Duration = Duration::from_secs(30);
/// Time reserved for termination, reaping, and reader completion.
pub(crate) const CLEANUP_BUDGET: Duration = Duration::from_secs(5);
/// Startup plus execution; the other 5 seconds of the total are the reserve.
pub(crate) const PRE_CLEANUP_BUDGET: Duration = Duration::from_secs(25);

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Caps a requested phase budget by the pre-cleanup budget still available.
pub(crate) fn remaining_budget(started: Instant, requested: Duration) -> Duration {
    requested.min(PRE_CLEANUP_BUDGET.saturating_sub(started.elapsed()))
}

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
    run_child_inner(exe, args, deadline, &RunOptions::default())
}

/// A readiness marker and the bound on waiting for it.
#[derive(Clone, Copy)]
pub(crate) struct Readiness<'a> {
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
    let options = RunOptions {
        readiness: Some((readiness.marker, readiness.startup)),
        injection: Injection::None,
        unwind: None,
    };
    run_child_inner(exe, args, deadline, &options)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Injection {
    #[default]
    None,
    Panic,
    SpawnFailure,
}

/// Test-only injection point: a panic with the child and readers owned.
fn apply_injection(injection: Injection) {
    assert_ne!(
        injection,
        Injection::Panic,
        "injected unwind with owned child"
    );
}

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
    pub(crate) cleanup_injected: bool,
}

impl UnwindWitness {
    pub(crate) fn stdout_reported(&self) -> bool { self.reported.first().copied().unwrap_or(false) }

    pub(crate) fn stderr_reported(&self) -> bool { self.reported.get(1).copied().unwrap_or(false) }
}

#[derive(Default)]
struct RunOptions<'a> {
    readiness: Option<(&'a str, Duration)>,
    injection: Injection,
    unwind: Option<UnwindInjection>,
}

fn run_child_inner(
    exe: &Path,
    args: &[&str],
    deadline: Duration,
    options: &RunOptions<'_>,
) -> Result<Capture, CaptureError> {
    let process_started = Instant::now();
    let mut child = OwnedChild::spawn(exe, args).map_err(CaptureError::Spawn)?;
    let (sender, receiver) = mpsc::channel();
    let (ready_sender, ready_receiver) = mpsc::channel();
    let mut ready_signal = None;
    let stdout_ready = options.readiness.map(|(marker, budget)| {
        ready_signal = Some((ready_receiver, budget));
        (marker.to_owned(), ready_sender)
    });
    let stdout = child.take_stdout();
    let stderr = child.take_stderr();
    let stdout_handle = match spawn_reader(
        ReaderSpec {
            stream: Stream::Stdout,
            ready: stdout_ready,
            stack: None,
        },
        stdout,
        sender.clone(),
    ) {
        Ok(handle) => handle,
        Err(source) => {
            let original = CaptureError::ReaderSpawn {
                stream: Stream::Stdout,
                source,
            };
            return finish_spawn_error(
                &mut child,
                Readers::from_handles(Vec::new()),
                process_started,
                original,
            );
        }
    };
    let stderr_stack = (options.injection == Injection::SpawnFailure).then_some(usize::MAX);
    let stderr_handle = match spawn_reader(
        ReaderSpec {
            stream: Stream::Stderr,
            ready: None,
            stack: stderr_stack,
        },
        stderr,
        sender,
    ) {
        Ok(handle) => handle,
        Err(source) => {
            let original = CaptureError::ReaderSpawn {
                stream: Stream::Stderr,
                source,
            };
            let readers = Readers::from_handles(vec![(Stream::Stdout, stdout_handle)]);
            return finish_spawn_error(&mut child, readers, process_started, original);
        }
    };
    let mut readers = Readers::from_handles(vec![
        (Stream::Stdout, stdout_handle),
        (Stream::Stderr, stderr_handle),
    ]);
    let mut state = CaptureState::new(receiver);
    let mut phase = Phase {
        child: &mut child,
        state: &mut state,
        readers: &mut readers,
        ready: &ready_signal,
        injection: options.injection,
        started: process_started,
        deadline,
    };
    run_caught(&mut phase, options.unwind.as_ref())
}

/// Runs a phase, cleaning up owned resources before resuming any unwind.
fn run_caught(
    phase: &mut Phase<'_>,
    unwind: Option<&UnwindInjection>,
) -> Result<Capture, CaptureError> {
    match catch_unwind(AssertUnwindSafe(|| run_phase(phase))) {
        Ok(outcome) => outcome,
        Err(payload) => {
            let mut context = CleanupContext {
                child: &mut *phase.child,
                state: &mut *phase.state,
                readers: &mut *phase.readers,
                started: phase.started,
            };
            let mut finished = finish_child(&mut context);
            if let Some(injection) = unwind {
                if injection.fail_cleanup {
                    finished.joined.unjoined.push(Stream::Stdout);
                }
                if let Some(sender) = &injection.witness {
                    let witness = UnwindWitness {
                        reaped: finished.reaped.status.is_some(),
                        reported: [
                            finished.captured.stdout.is_some(),
                            finished.captured.stderr.is_some(),
                        ],
                        cleanup_injected: injection.fail_cleanup,
                    };
                    let _sent = sender.send(witness);
                }
            }
            resume_after_cleanup(payload, finished)
        }
    }
}

/// The owned resources and settings for one run phase.
struct Phase<'a> {
    child: &'a mut OwnedChild,
    state: &'a mut CaptureState,
    readers: &'a mut Readers,
    ready: &'a Option<(Receiver<()>, Duration)>,
    injection: Injection,
    started: Instant,
    deadline: Duration,
}

fn run_phase(phase: &mut Phase<'_>) -> Result<Capture, CaptureError> {
    apply_injection(phase.injection);
    let mut execution_started = phase.started;
    if let Some((ready_rx, budget)) = phase.ready {
        match wait_for_ready(phase.state, ready_rx, phase.started, *budget) {
            Ok(()) => execution_started = Instant::now(),
            Err(original) => {
                let mut context = CleanupContext {
                    child: &mut *phase.child,
                    state: &mut *phase.state,
                    readers: &mut *phase.readers,
                    started: phase.started,
                };
                return finish_with_original(&mut context, original);
            }
        }
    }
    let execution_budget = remaining_budget(phase.started, phase.deadline);
    let outcome = wait_for_child(
        &mut *phase.child,
        &mut *phase.state,
        execution_started,
        execution_budget,
    );
    let mut context = CleanupContext {
        child: &mut *phase.child,
        state: &mut *phase.state,
        readers: &mut *phase.readers,
        started: phase.started,
    };
    match outcome {
        Ok(ChildOutcome::Exited(status)) => finish_exited(&mut context, status),
        Ok(ChildOutcome::ReaderFailed(original)) | Err(original) => {
            finish_with_original(&mut context, original)
        }
        Ok(ChildOutcome::TimedOut) => finish_timeout(&mut context, execution_budget),
    }
}

/// Waits for readiness while watching for a reader failure or the budget.
fn wait_for_ready(
    state: &mut CaptureState,
    receiver: &Receiver<()>,
    started: Instant,
    budget: Duration,
) -> Result<(), CaptureError> {
    let cap = remaining_budget(started, budget);
    let wait_started = Instant::now();
    loop {
        if let Some(failure) = state.drain() {
            return Err(failure);
        }
        let remaining = cap.saturating_sub(wait_started.elapsed());
        if remaining.is_zero() {
            return Err(state
                .drain()
                .unwrap_or(CaptureError::StartupTimeout { budget }));
        }
        match receiver.recv_timeout(POLL_INTERVAL.min(remaining)) {
            Ok(()) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(state
                    .drain()
                    .unwrap_or(CaptureError::StartupTimeout { budget }));
            }
        }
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

#[cfg(test)]
pub(crate) fn run_child_with_injected_panic(
    exe: &Path,
    args: &[&str],
    deadline: Duration,
    unwind: Option<UnwindInjection>,
) -> Result<Capture, CaptureError> {
    let options = RunOptions {
        readiness: None,
        injection: Injection::Panic,
        unwind,
    };
    run_child_inner(exe, args, deadline, &options)
}

#[cfg(test)]
pub(crate) fn run_child_with_spawn_failure(
    exe: &Path,
    args: &[&str],
    deadline: Duration,
) -> Result<Capture, CaptureError> {
    let options = RunOptions {
        readiness: None,
        injection: Injection::SpawnFailure,
        unwind: None,
    };
    run_child_inner(exe, args, deadline, &options)
}
