//! Bounded child termination, reaping, and reader joining.
//!
//! Every failure path must leave the runner within its total budget even when
//! the operating system refuses a kill or a pipe reader stalls. This module
//! owns the operations that could block indefinitely and reports what could not
//! be completed instead of waiting silently. Normal runs clean up explicitly;
//! the `Drop` guard is only a last resort for an early return or panic.

use std::{
    fmt,
    io,
    path::Path,
    process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use super::{capture::CapturedStreams, runner::Stream};

const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// What cleanup could not complete.
#[derive(Debug, Default)]
pub(crate) struct CleanupFailure {
    pub(crate) kill: Option<io::Error>,
    pub(crate) wait: Option<io::Error>,
    pub(crate) not_exited: Option<Duration>,
    pub(crate) unjoined: Vec<Stream>,
    pub(crate) panicked: Vec<Stream>,
}

impl CleanupFailure {
    /// Whether every cleanup step completed.
    pub(crate) const fn is_empty(&self) -> bool {
        self.kill.is_none()
            && self.wait.is_none()
            && self.not_exited.is_none()
            && self.unjoined.is_empty()
            && self.panicked.is_empty()
    }
}

impl fmt::Display for CleanupFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if let Some(error) = &self.kill {
            parts.push(format!("kill failed: {error}"));
        }
        if let Some(error) = &self.wait {
            parts.push(format!("wait failed: {error}"));
        }
        if let Some(remaining) = self.not_exited {
            parts.push(format!("child did not exit within {remaining:?}"));
        }
        if !self.unjoined.is_empty() {
            parts.push(format!("unjoined readers: {}", stream_list(&self.unjoined)));
        }
        if !self.panicked.is_empty() {
            parts.push(format!("panicked readers: {}", stream_list(&self.panicked)));
        }
        formatter.write_str(&parts.join("; "))
    }
}

fn stream_list(streams: &[Stream]) -> String {
    streams
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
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
        reaped: Option<ExitStatus>,
        captured: Box<CapturedStreams>,
    },
    StartupTimeout {
        budget: Duration,
    },
    ReaderSpawn {
        stream: Stream,
        source: io::Error,
    },
    ReaderCompletion {
        remaining: Duration,
    },
    ReaderPanicked {
        stream: Stream,
    },
    Terminate(io::Error),
    Cleanup {
        original: Box<Self>,
        cleanup: CleanupFailure,
        reader: Option<Box<Self>>,
    },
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
            Self::Timeout {
                deadline, reaped, ..
            } => {
                write!(formatter, "the child exceeded its {deadline:?} deadline")?;
                match reaped {
                    Some(status) => write!(formatter, " and was reaped with {status}"),
                    None => formatter.write_str(" and could not be reaped"),
                }
            }
            Self::StartupTimeout { budget } => {
                write!(
                    formatter,
                    "the child did not signal readiness within {budget:?}"
                )
            }
            Self::ReaderSpawn { stream, source } => {
                write!(
                    formatter,
                    "the {stream} reader could not be spawned: {source}"
                )
            }
            Self::ReaderCompletion { remaining } => write!(
                formatter,
                "a reader did not complete within the remaining {remaining:?}"
            ),
            Self::ReaderPanicked { stream } => {
                write!(formatter, "the {stream} reader panicked while joining")
            }
            Self::Terminate(error) => {
                write!(
                    formatter,
                    "terminating or reaping the child failed: {error}"
                )
            }
            Self::Cleanup {
                original,
                cleanup,
                reader,
            } => {
                write!(formatter, "the child run failed: {original}")?;
                if !cleanup.is_empty() {
                    write!(formatter, "; cleanup also failed: {cleanup}")?;
                }
                if let Some(failure) = reader {
                    write!(formatter, "; reader completion failed: {failure}")?;
                }
                Ok(())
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
            Self::ReaderSpawn { source, .. } => Some(source),
            Self::Terminate(error) => Some(error),
            Self::Cleanup { original, .. } => Some(original.as_ref()),
            _ => None,
        }
    }
}

/// The outcome of one bounded termination and reaping attempt.
pub(crate) struct Reaped {
    pub(crate) status: Option<ExitStatus>,
    pub(crate) failure: CleanupFailure,
}

/// An owned child that is bounded-killed and reaped if dropped unreaped.
pub(crate) struct OwnedChild {
    child: Child,
    status: Option<ExitStatus>,
}

impl OwnedChild {
    /// Spawns the child with quiet, deterministic output settings.
    pub(crate) fn spawn(exe: &Path, args: &[&str]) -> io::Result<Self> {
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
        let child = command.spawn()?;
        Ok(Self {
            child,
            status: None,
        })
    }

    /// Takes the captured standard output pipe.
    pub(crate) const fn take_stdout(&mut self) -> Option<ChildStdout> { self.child.stdout.take() }

    /// Takes the captured standard error pipe.
    pub(crate) const fn take_stderr(&mut self) -> Option<ChildStderr> { self.child.stderr.take() }

    /// Polls without blocking and records a terminal status.
    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if let Some(exited) = status {
            self.status = Some(exited);
        }
        Ok(status)
    }

    /// Terminates the child and reaps it within `budget`.
    ///
    /// A kill error of `NotFound` means the child exited between the status
    /// poll and the signal; the bounded wait is authoritative in that case.
    /// Other kill errors are recorded even when the child is later reaped.
    pub(crate) fn kill_and_reap(&mut self, budget: Duration) -> Reaped {
        if let Some(status) = self.status {
            return Reaped {
                status: Some(status),
                failure: CleanupFailure::default(),
            };
        }
        let kill = self
            .child
            .kill()
            .err()
            .filter(|error| error.kind() != io::ErrorKind::NotFound);
        let mut failure = CleanupFailure {
            kill,
            ..CleanupFailure::default()
        };
        match poll_until(budget, || self.child.try_wait()) {
            Ok(Some(status)) => {
                self.status = Some(status);
                Reaped {
                    status: Some(status),
                    failure,
                }
            }
            Ok(None) => {
                failure.not_exited = Some(budget);
                Reaped {
                    status: None,
                    failure,
                }
            }
            Err(error) => {
                failure.wait = Some(error);
                Reaped {
                    status: None,
                    failure,
                }
            }
        }
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if self.status.is_none() {
            // Drop cannot report, and it must neither hang the test process nor
            // extend a spent budget. One signal and one status poll only.
            drop(self.kill_and_reap(Duration::ZERO));
        }
    }
}

/// Polls `attempt` until it yields a value or the budget expires.
///
/// This is the bounded replacement for a blocking `wait()`: a closure that
/// never yields returns `Ok(None)` once the budget is spent.
pub(crate) fn poll_until<T>(
    budget: Duration,
    mut attempt: impl FnMut() -> io::Result<Option<T>>,
) -> io::Result<Option<T>> {
    let started = Instant::now();
    loop {
        match attempt() {
            Ok(Some(value)) => return Ok(Some(value)),
            Ok(None) => {
                let remaining = budget.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    return Ok(None);
                }
                thread::sleep(POLL_INTERVAL.min(remaining));
            }
            Err(error) => return Err(error),
        }
    }
}

/// Reader handles paired with the stream each one drains.
pub(crate) struct Readers {
    handles: Vec<(Stream, JoinHandle<()>)>,
}

/// Readers that could not be joined or that panicked.
#[derive(Debug, Default)]
pub(crate) struct JoinOutcome {
    pub(crate) unjoined: Vec<Stream>,
    pub(crate) panicked: Vec<Stream>,
}

impl Readers {
    /// Groups the two pipe-reader handles.
    pub(crate) fn new(stdout: JoinHandle<()>, stderr: JoinHandle<()>) -> Self {
        Self::from_handles(vec![(Stream::Stdout, stdout), (Stream::Stderr, stderr)])
    }

    /// Groups whichever reader handles were spawned successfully.
    pub(crate) const fn from_handles(handles: Vec<(Stream, JoinHandle<()>)>) -> Self {
        Self { handles }
    }

    /// Joins readers within `budget`, without trusting a pre-exit report.
    ///
    /// A reader sends its report before returning, so a reported thread may
    /// still be running. Reported threads are polled until they finish or the
    /// budget expires; unreported threads are joined only if already finished.
    /// Anything else is left detached and recorded.
    pub(crate) fn join(&mut self, reported: [bool; 2], budget: Duration) -> JoinOutcome {
        let started = Instant::now();
        let mut outcome = JoinOutcome::default();
        for (stream, handle) in self.handles.drain(..) {
            let is_reported = reported.get(stream.index()).copied().unwrap_or(false);
            let remaining = budget.saturating_sub(started.elapsed());
            let is_ready =
                handle.is_finished() || (is_reported && wait_finished(&handle, remaining));
            if !is_ready {
                outcome.unjoined.push(stream);
                continue;
            }
            if handle.join().is_err() {
                outcome.panicked.push(stream);
            }
        }
        outcome
    }
}

impl Drop for Readers {
    fn drop(&mut self) {
        if !self.handles.is_empty() {
            // Unwind guard: join only threads that already finished.
            drop(self.join([false, false], Duration::ZERO));
        }
    }
}

/// Polls a reader thread until it finishes or the budget expires.
fn wait_finished(handle: &JoinHandle<()>, budget: Duration) -> bool {
    if handle.is_finished() {
        return true;
    }
    let started = Instant::now();
    loop {
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return handle.is_finished();
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
        if handle.is_finished() {
            return true;
        }
    }
}
