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

use super::runner::Stream;

const POLL_INTERVAL: Duration = Duration::from_millis(5);
/// Bound used by the last-resort `Drop` guard; normal paths pass a budget.
const DROP_GRACE: Duration = Duration::from_millis(100);

/// What cleanup could not complete.
#[derive(Debug, Default)]
pub(crate) struct CleanupFailure {
    /// The child could not be signalled.
    pub(crate) kill: Option<io::Error>,
    /// Polling the child's status failed.
    pub(crate) wait: Option<io::Error>,
    /// The child had not exited when the cleanup budget expired.
    pub(crate) not_exited: Option<Duration>,
    /// Readers that had not reported and were left detached.
    pub(crate) unjoined: Vec<Stream>,
    /// Readers that panicked while joining.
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

/// Raw streams retained when a child fails and must be terminated.
#[derive(Debug)]
pub(crate) struct CapturedStreams {
    /// Standard output, when its reader reported.
    pub(crate) stdout: Option<Vec<u8>>,
    /// Standard error, when its reader reported.
    pub(crate) stderr: Option<Vec<u8>>,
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
            Self::Terminate(error) => Some(error),
            Self::Cleanup { original, .. } => Some(original.as_ref()),
            _ => None,
        }
    }
}

/// The outcome of one bounded termination and reaping attempt.
pub(crate) struct Reaped {
    /// The exit status when the child was reaped.
    pub(crate) status: Option<ExitStatus>,
    /// Cleanup steps that failed; a reaped child may still carry a kill error.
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
            // Drop cannot report, but it must not hang the test process.
            drop(self.kill_and_reap(DROP_GRACE));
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
    /// Readers still running when the join was attempted.
    pub(crate) unjoined: Vec<Stream>,
    /// Readers whose join reported a panic.
    pub(crate) panicked: Vec<Stream>,
}

impl Readers {
    /// Groups the two pipe-reader handles.
    pub(crate) fn new(stdout: JoinHandle<()>, stderr: JoinHandle<()>) -> Self {
        Self {
            handles: vec![(Stream::Stdout, stdout), (Stream::Stderr, stderr)],
        }
    }

    /// Joins every reader that has reported or finished.
    ///
    /// A reader sends its report before returning, so joining a reported
    /// reader cannot block on the pipe. A reader that neither reported nor
    /// finished is left detached and recorded rather than waited on.
    pub(crate) fn join(&mut self, reported: [bool; 2]) -> JoinOutcome {
        let mut outcome = JoinOutcome::default();
        for (stream, handle) in self.handles.drain(..) {
            let is_reported = reported.get(stream.index()).copied().unwrap_or(false);
            if !is_reported && !handle.is_finished() {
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
