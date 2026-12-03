//! Bounded child-process execution for the harness process-output tests.
//!
//! The diagnostics under test come from a real test process, so the parent
//! spawns its own compiled test binary and captures both pipes. This module
//! owns only process mechanics: spawn, concurrent draining, an independent
//! byte bound per stream, a deadline, and termination and reaping of the owned
//! child on every failure path. It parses no test output.

use std::{
    fmt,
    io::{self, Read},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

pub(crate) const STREAM_LIMIT: usize = 1024 * 1024;
/// Deadline for one child run before it is terminated.
pub(crate) const CHILD_DEADLINE: Duration = Duration::from_secs(25);
/// Total budget covering execution, termination, reaping, and readers.
pub(crate) const TOTAL_BUDGET: Duration = Duration::from_secs(30);

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// A captured child output stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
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

/// A child run that cannot supply usable evidence.
#[derive(Debug)]
pub(crate) enum CaptureError {
    Spawn(io::Error),
    Wait(io::Error),
    Read {
        stream: Stream,
        source: io::Error,
    },
    Overflow {
        stream: Stream,
        limit: usize,
    },
    InvalidUtf8 {
        stream: Stream,
    },
    Timeout {
        deadline: Duration,
        reaped: ExitStatus,
    },
    ReaderCompletion {
        remaining: Duration,
    },
    Terminate(io::Error),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn(error) => write!(formatter, "the child could not be spawned: {error}"),
            Self::Wait(error) => write!(formatter, "waiting for the child failed: {error}"),
            Self::Read { stream, source } => {
                write!(formatter, "reading the child's {stream} failed: {source}")
            }
            Self::Overflow { stream, limit } => {
                write!(
                    formatter,
                    "the child's {stream} exceeded the {limit}-byte limit"
                )
            }
            Self::InvalidUtf8 { stream } => {
                write!(formatter, "the child's {stream} was not valid UTF-8")
            }
            Self::Timeout { deadline, .. } => {
                write!(formatter, "the child exceeded its {deadline:?} deadline")
            }
            Self::ReaderCompletion { remaining } => write!(
                formatter,
                "a reader did not complete within the remaining {remaining:?}"
            ),
            Self::Terminate(error) => {
                write!(
                    formatter,
                    "terminating or reaping the child failed: {error}"
                )
            }
        }
    }
}

impl std::error::Error for CaptureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn(error) | Self::Wait(error) | Self::Read { source: error, .. } => {
                Some(error)
            }
            Self::Terminate(error) => Some(error),
            _ => None,
        }
    }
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

/// An owned child that is terminated and reaped if dropped unreaped.
struct OwnedChild {
    child: Child,
    status: Option<ExitStatus>,
}

impl OwnedChild {
    fn spawn(exe: &Path, args: &[&str]) -> Result<Self, CaptureError> {
        let mut command = Command::new(exe);
        command
            .args(args)
            .env("RUST_BACKTRACE", "0")
            .env("NO_COLOR", "1")
            .env("CLICOLOR", "0")
            .env("CARGO_TERM_COLOR", "never")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = command.spawn().map_err(CaptureError::Spawn)?;
        Ok(Self {
            child,
            status: None,
        })
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if let Some(exited) = status {
            self.status = Some(exited);
        }
        Ok(status)
    }

    fn kill_and_reap(&mut self) -> io::Result<ExitStatus> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        // A kill error is harmless once the wait succeeds: the wait proves the
        // child is reaped, including when it had already exited.
        drop(self.child.kill());
        let status = self.child.wait()?;
        self.status = Some(status);
        Ok(status)
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if self.status.is_none() {
            drop(self.child.kill());
            drop(self.child.wait());
        }
    }
}

/// Reader threads and the streams they have reported.
struct CaptureState {
    receiver: Receiver<ReaderMessage>,
    stdout: Option<Vec<u8>>,
    stderr: Option<Vec<u8>>,
    reports: usize,
}

impl CaptureState {
    const fn new(receiver: Receiver<ReaderMessage>) -> Self {
        Self {
            receiver,
            stdout: None,
            stderr: None,
            reports: 0,
        }
    }

    fn insert(&mut self, stream: Stream, bytes: Vec<u8>) {
        match stream {
            Stream::Stdout => self.stdout = Some(bytes),
            Stream::Stderr => self.stderr = Some(bytes),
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
            self.insert(stream, result.map_err(|error| error.into_capture(stream))?);
            self.reports += 1;
        }
        Ok(())
    }

    fn decode(self, status: ExitStatus) -> Result<Capture, CaptureError> {
        let stdout = decode_stream(Stream::Stdout, self.stdout)?;
        let stderr = decode_stream(Stream::Stderr, self.stderr)?;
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
    let mut child = OwnedChild::spawn(exe, args)?;
    let (sender, receiver) = mpsc::channel();
    spawn_reader(Stream::Stdout, child.child.stdout.take(), sender.clone());
    spawn_reader(Stream::Stderr, child.child.stderr.take(), sender);
    let mut state = CaptureState::new(receiver);
    match wait_for_child(&mut child, &mut state, started, deadline)? {
        ChildOutcome::Exited(status) => {
            state.complete(started)?;
            state.decode(status)
        }
        ChildOutcome::ReaderFailed(failure) => {
            finish_with_error(&mut child, &mut state, started, |_reaped| failure)
        }
        ChildOutcome::TimedOut => finish_with_error(&mut child, &mut state, started, |reaped| {
            CaptureError::Timeout { deadline, reaped }
        }),
    }
}

/// Terminates and reaps the child, then surfaces the chosen failure.
fn finish_with_error(
    child: &mut OwnedChild,
    state: &mut CaptureState,
    started: Instant,
    make_error: impl FnOnce(ExitStatus) -> CaptureError,
) -> Result<Capture, CaptureError> {
    let reaped = child.kill_and_reap().map_err(CaptureError::Terminate)?;
    state.complete(started)?;
    Err(make_error(reaped))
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
) {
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
    });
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
