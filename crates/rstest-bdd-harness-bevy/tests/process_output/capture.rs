//! Reader threads and bounded stream capture for the process-output runner.
//!
//! Both pipes are drained concurrently into bounded buffers. The standard
//! output reader can signal a readiness marker as soon as it appears, so a
//! test can apply its short execution deadline only after the child reached
//! the intended point. Completion waits for both readers even when one fails,
//! so a second report cannot be lost behind the first error.

use std::{
    io::{self, Read},
    sync::mpsc::{Receiver, Sender},
    thread,
    time::Instant,
};

use super::{
    cleanup::CaptureError,
    runner::{Stream, TOTAL_BUDGET},
};

pub(crate) const STREAM_LIMIT: usize = 1024 * 1024;

pub(crate) type ReaderMessage = (Stream, Result<Vec<u8>, StreamError>);

/// Why a stream reader stopped before reporting a complete stream.
#[derive(Debug)]
pub(crate) enum StreamError {
    Io(io::Error),
    Overflow { limit: usize },
}

impl StreamError {
    pub(crate) fn into_capture(self, stream: Stream) -> CaptureError {
        match self {
            Self::Io(source) => CaptureError::Read { stream, source },
            Self::Overflow { limit } => CaptureError::Overflow { stream, limit },
        }
    }
}

/// Reports received from the two reader threads.
pub(crate) struct CaptureState {
    receiver: Receiver<ReaderMessage>,
    stdout: Option<Vec<u8>>,
    stderr: Option<Vec<u8>>,
    reports: usize,
    reported: [bool; 2],
}

impl CaptureState {
    pub(crate) const fn new(receiver: Receiver<ReaderMessage>) -> Self {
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

    /// Records every queued report, returning the first reader failure.
    ///
    /// Every queued report is consumed even after a failure, so a later
    /// successful stream is still captured for cleanup and diagnostics.
    pub(crate) fn drain(&mut self) -> Option<CaptureError> {
        let mut first_error = None;
        while let Ok((stream, result)) = self.receiver.try_recv() {
            self.reports += 1;
            self.mark_reported(stream);
            match result {
                Ok(bytes) => self.insert(stream, bytes),
                Err(error) if first_error.is_none() => {
                    first_error = Some(error.into_capture(stream));
                }
                Err(_) => {}
            }
        }
        first_error
    }

    /// Waits for both readers, returning the first reader failure afterwards.
    ///
    /// Already-queued reports are drained before each budget check, so an
    /// overflow or a completed stream is never lost to a generic
    /// `ReaderCompletion` once the budget has run out.
    pub(crate) fn complete(&mut self, started: Instant) -> Result<(), CaptureError> {
        let mut first_error = None;
        while self.reports < 2 {
            if let Some(error) = self.drain()
                && first_error.is_none()
            {
                first_error = Some(error);
            }
            if self.reports >= 2 {
                break;
            }
            let remaining = TOTAL_BUDGET.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(first_error.unwrap_or(CaptureError::ReaderCompletion { remaining }));
            }
            let Ok((stream, result)) = self.receiver.recv_timeout(remaining) else {
                return Err(first_error.unwrap_or(CaptureError::ReaderCompletion { remaining }));
            };
            self.reports += 1;
            self.mark_reported(stream);
            match result {
                Ok(bytes) => self.insert(stream, bytes),
                Err(error) if first_error.is_none() => {
                    first_error = Some(error.into_capture(stream));
                }
                Err(_) => {}
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    pub(crate) const fn reported(&self) -> [bool; 2] { self.reported }

    pub(crate) const fn take_streams(&mut self) -> CapturedStreams {
        CapturedStreams {
            stdout: self.stdout.take(),
            stderr: self.stderr.take(),
        }
    }

    pub(crate) fn decode(
        &mut self,
        status: std::process::ExitStatus,
    ) -> Result<Capture, CaptureError> {
        let stdout = decode_stream(Stream::Stdout, self.stdout.take())?;
        let stderr = decode_stream(Stream::Stderr, self.stderr.take())?;
        Ok(Capture {
            status,
            stdout,
            stderr,
        })
    }
}

/// Raw streams retained when a child fails and must be terminated.
#[derive(Debug)]
pub(crate) struct CapturedStreams {
    /// Standard output, when its reader reported.
    pub(crate) stdout: Option<Vec<u8>>,
    /// Standard error, when its reader reported.
    pub(crate) stderr: Option<Vec<u8>>,
}

/// A child run that completed within its budget.
#[derive(Debug)]
pub(crate) struct Capture {
    pub(crate) status: std::process::ExitStatus,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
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

/// The reader to start and its optional readiness signal.
pub(crate) struct ReaderSpec {
    pub(crate) stream: Stream,
    pub(crate) ready: Option<(String, Sender<()>)>,
    /// Test-only override used to force a deterministic spawn failure.
    pub(crate) stack: Option<usize>,
}

/// Starts one reader thread that reports its stream exactly once.
///
/// Uses the fallible builder so a failed spawn is an error, never a panic
/// that would strand the already-owned child or the other reader.
pub(crate) fn spawn_reader<P: Read + Send + 'static>(
    spec: ReaderSpec,
    pipe: Option<P>,
    sender: Sender<ReaderMessage>,
) -> io::Result<thread::JoinHandle<()>> {
    let ReaderSpec {
        stream,
        ready,
        stack,
    } = spec;
    let mut builder = thread::Builder::new().name(format!("capture-{stream}"));
    if let Some(size) = stack {
        builder = builder.stack_size(size);
    }
    builder.spawn(move || {
        let result = pipe.map_or_else(
            || {
                Err(StreamError::Io(io::Error::other(format!(
                    "the {stream} pipe was not captured"
                ))))
            },
            |stream_pipe| read_bounded(stream_pipe, ready.as_ref()),
        );
        let _sent = sender.send((stream, result));
    })
}

/// Reads `pipe` until EOF, rejecting output beyond the retained byte bound.
///
/// When a readiness marker is supplied, the first occurrence signals the
/// parent as soon as the bytes arrive, without waiting for EOF.
fn read_bounded(
    mut pipe: impl Read,
    ready: Option<&(String, Sender<()>)>,
) -> Result<Vec<u8>, StreamError> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    let mut signaled = ready.is_none();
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
        signal_ready(&buffer, ready, &mut signaled);
    }
}

/// Signals the readiness channel once the marker appears in the buffer.
fn signal_ready(buffer: &[u8], ready: Option<&(String, Sender<()>)>, signaled: &mut bool) {
    if *signaled {
        return;
    }
    let Some((marker, sender)) = ready else {
        return;
    };
    if !contains(buffer, marker.as_bytes()) {
        return;
    }
    *signaled = true;
    let _sent = sender.send(());
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}
