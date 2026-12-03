//! Bounded child-process execution for the harness process-output tests.
//!
//! The diagnostics under test come from a real test process, so the parent
//! spawns its own compiled test binary and captures both pipes. This module
//! owns the orchestration: spawn, concurrent draining, an independent byte
//! bound per stream, a deadline, bounded termination and reaping, reader
//! joining, and composition of the original failure with any cleanup failure.
//! It parses no test output.

use std::{
    fmt,
    io::{self, Read},
    path::Path,
    process::ExitStatus,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

pub(crate) use super::cleanup::{CaptureError, CapturedStreams};
use super::cleanup::{CleanupFailure, JoinOutcome, OwnedChild, Readers, Reaped};

pub(crate) const STREAM_LIMIT: usize = 1024 * 1024;
/// Deadline for one child run before it is terminated.
pub(crate) const CHILD_DEADLINE: Duration = Duration::from_secs(25);
/// Total budget covering execution, termination, reaping, and readers.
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

/// A child run that completed within its budget.
#[derive(Debug)]
pub(crate) struct Capture {
    /// Exit status reported by the operating system.
    pub(crate) status: ExitStatus,
    /// Captured standard output, decoded as UTF-8.
    pub(crate) stdout: String,
    /// Captured standard error, decoded as UTF-8.
    pub(crate) stderr: String,
}

type ReaderMessage = (Stream, Result<Vec<u8>, StreamError>);

/// Why a stream reader stopped before reporting a complete stream.
#[derive(Debug)]
enum StreamError {
    Io(io::Error),
    Overflow { limit: usize },
}

impl StreamError {
    fn into_capture(self, stream: Stream) -> CaptureError {
        match self {
            Self::Io(source) => CaptureError::Read { stream, source },
            Self::Overflow { limit } => CaptureError::Overflow { stream, limit },
        }
    }
}

/// Reports received from the two reader threads.
struct CaptureState {
    receiver: Receiver<ReaderMessage>,
    stdout: Option<Vec<u8>>,
    stderr: Option<Vec<u8>>,
    reports: usize,
    reported: [bool; 2],
}

impl CaptureState {
    const fn new(receiver: Receiver<ReaderMessage>) -> Self {
        Self {
            receiver,
            stdout: None,
            stderr: None,
            reports: 0,
            reported: [false, false],
        }
    }

    fn insert(&mut self, stream: Stream, bytes: Vec<u8>) {
        match stream {
            Stream::Stdout => self.stdout = Some(bytes),
            Stream::Stderr => self.stderr = Some(bytes),
        }
        self.mark_reported(stream);
    }

    fn mark_reported(&mut self, stream: Stream) {
        if let Some(slot) = self.reported.get_mut(stream.index()) {
            *slot = true;
        }
    }

    fn drain(&mut self) -> Option<CaptureError> {
        while let Ok((stream, result)) = self.receiver.try_recv() {
            if let Some(failure) = self.accept(stream, result) {
                return Some(failure);
            }
        }
        None
    }

    fn accept(
        &mut self,
        stream: Stream,
        result: Result<Vec<u8>, StreamError>,
    ) -> Option<CaptureError> {
        self.reports += 1;
        self.mark_reported(stream);
        match result {
            Ok(bytes) => {
                self.insert(stream, bytes);
                None
            }
            Err(error) => Some(error.into_capture(stream)),
        }
    }

    fn complete(&mut self, started: Instant) -> Result<(), CaptureError> {
        while self.reports < 2 {
            let remaining = TOTAL_BUDGET.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(CaptureError::ReaderCompletion { remaining });
            }
            let Ok((stream, result)) = self.receiver.recv_timeout(remaining) else {
                return Err(CaptureError::ReaderCompletion { remaining });
            };
            self.reports += 1;
            self.mark_reported(stream);
            self.insert(stream, result.map_err(|error| error.into_capture(stream))?);
        }
        Ok(())
    }

    const fn reported(&self) -> [bool; 2] { self.reported }

    const fn take_streams(&mut self) -> CapturedStreams {
        CapturedStreams {
            stdout: self.stdout.take(),
            stderr: self.stderr.take(),
        }
    }

    fn decode(&mut self, status: ExitStatus) -> Result<Capture, CaptureError> {
        let stdout = decode_stream(Stream::Stdout, self.stdout.take())?;
        let stderr = decode_stream(Stream::Stderr, self.stderr.take())?;
        Ok(Capture {
            status,
            stdout,
            stderr,
        })
    }
}

/// Decodes one reported stream, rejecting a missing reader or invalid UTF-8.
pub(crate) fn decode_stream(
    stream: Stream,
    bytes: Option<Vec<u8>>,
) -> Result<String, CaptureError> {
    let Some(buffer) = bytes else {
        return Err(CaptureError::Terminate(io::Error::other(format!(
            "the {stream} reader did not report"
        ))));
    };
    String::from_utf8(buffer).map_err(|_| CaptureError::InvalidUtf8 { stream })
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
    let started = Instant::now();
    let mut child = OwnedChild::spawn(exe, args).map_err(CaptureError::Spawn)?;
    let (sender, receiver) = mpsc::channel();
    let stdout = child.take_stdout();
    let stderr = child.take_stderr();
    let mut readers = Readers::new(
        spawn_reader(Stream::Stdout, stdout, sender.clone()),
        spawn_reader(Stream::Stderr, stderr, sender),
    );
    let mut state = CaptureState::new(receiver);
    let outcome = wait_for_child(&mut child, &mut state, started, deadline);
    let mut context = CleanupContext {
        child: &mut child,
        state: &mut state,
        readers: &mut readers,
        started,
    };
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
    let joined = context.readers.join(reported);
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
    let joined = context.readers.join(reported);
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

/// Starts one reader thread that reports its stream exactly once.
fn spawn_reader<P: Read + Send + 'static>(
    stream: Stream,
    pipe: Option<P>,
    sender: Sender<ReaderMessage>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let result = pipe.map_or_else(
            || {
                Err(StreamError::Io(io::Error::other(format!(
                    "the {stream} pipe was not captured"
                ))))
            },
            read_bounded,
        );
        drop(sender.send((stream, result)));
    })
}

/// Reads `pipe` until EOF, rejecting output beyond the retained byte bound.
fn read_bounded(mut pipe: impl Read) -> Result<Vec<u8>, StreamError> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let read = pipe.read(&mut chunk).map_err(StreamError::Io)?;
        if read == 0 {
            return Ok(buffer);
        }
        let Some(bytes) = chunk.get(..read) else {
            return Err(StreamError::Overflow {
                limit: STREAM_LIMIT,
            });
        };
        if buffer.len().saturating_add(bytes.len()) > STREAM_LIMIT {
            return Err(StreamError::Overflow {
                limit: STREAM_LIMIT,
            });
        }
        buffer.extend_from_slice(bytes);
    }
}
