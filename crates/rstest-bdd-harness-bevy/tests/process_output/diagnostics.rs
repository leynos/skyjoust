//! Parsing and normalization for captured process-output tests.
//!
//! Child standard output carries fixture-owned frame lines among libtest
//! chatter; child standard error carries the default panic hook's report
//! between libtest's failure summary. Frames are delimited by an explicit
//! prefix and validated strictly, and snapshots retain only a bounded panic
//! region with unstable source locations normalized away.

use std::{collections::BTreeMap, fmt};

/// Prefix that marks a fixture-owned capture frame.
pub(crate) const FRAME_PREFIX: &str = "RSTEST_BDD_CAPTURE";
/// Prefix a child writes when it cannot emit a frame.
pub(crate) const CAPTURE_FAILURE_PREFIX: &str = "RSTEST_BDD_CAPTURE_FAILURE";
/// Prefix of the harness's augmented panic message.
pub(crate) const PANIC_PREFIX: &str = "rstest-bdd-harness-bevy scenario panicked:";

const SOURCE_LOCATION: &str = "<source-location>";

/// One parsed fixture frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Frame {
    /// The frame kind, such as `event` or `cleanup`.
    pub(crate) kind: String,
    /// The frame's named fields, ordered deterministically.
    pub(crate) fields: BTreeMap<String, String>,
}

impl Frame {
    /// Returns the named field's value when it is present.
    pub(crate) fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    /// Renders the frame in capture form.
    pub(crate) fn render(&self) -> String {
        let escaped_kind = escape_field(&self.kind);
        let mut line = format!("{FRAME_PREFIX}|kind={escaped_kind}");
        for (key, value) in &self.fields {
            line.push('|');
            line.push_str(key);
            line.push('=');
            line.push_str(&escape_field(value));
        }
        line
    }
}

/// A captured output that failed its diagnostic contract.
#[derive(Debug)]
pub(crate) enum DiagnosticError {
    /// The child reported that it could not emit a frame.
    CaptureFailure(String),
    /// A failing child did not exit with the libtest failure status.
    NotFailed(Option<i32>),
    /// A child did not run exactly one selected test.
    UnexpectedTestCount(Option<u32>),
    /// A failing child emitted no crate-prefixed panic message.
    MissingPanic(String),
    /// A frame was absent, repeated, or could not be parsed.
    Frame(String),
    /// A prefixed frame could not be parsed.
    MalformedFrame { line: String, reason: String },
}

impl fmt::Display for DiagnosticError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CaptureFailure(marker) => write!(formatter, "a capture failed: {marker}"),
            Self::NotFailed(status) => {
                write!(
                    formatter,
                    "the child exited {status:?}, not the failure status"
                )
            }
            Self::UnexpectedTestCount(found) => {
                write!(formatter, "the child ran {found:?} tests, not exactly one")
            }
            Self::MissingPanic(excerpt) => {
                write!(formatter, "the child emitted no harness panic: {excerpt}")
            }
            Self::Frame(reason) => formatter.write_str(reason),
            Self::MalformedFrame { line, reason } => {
                write!(formatter, "the frame {line:?} is malformed: {reason}")
            }
        }
    }
}

impl std::error::Error for DiagnosticError {}

/// Escapes a field value so it cannot cross a frame delimiter.
pub(crate) fn escape_field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            // A pipe becomes `\p`, not `\|`: the parser splits fields on raw
            // pipes before unescaping, so an escaped pipe must not contain one.
            '|' => escaped.push_str("\\p"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// Reverses [`escape_field`], rejecting an unknown or truncated escape.
fn unescape_field(value: &str) -> Result<String, String> {
    let mut unescaped = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        let Some(escaped) = characters.next() else {
            return Err("a trailing escape".to_owned());
        };
        match escaped {
            '\\' => unescaped.push('\\'),
            'p' => unescaped.push('|'),
            'n' => unescaped.push('\n'),
            'r' => unescaped.push('\r'),
            other => return Err(format!("unknown escape \\{other}")),
        }
    }
    Ok(unescaped)
}

fn malformed(line: &str, reason: &str) -> DiagnosticError {
    DiagnosticError::MalformedFrame {
        line: line.to_owned(),
        reason: reason.to_owned(),
    }
}

/// Parses one prefixed frame line strictly.
pub(crate) fn parse_frame_line(line: &str) -> Result<Frame, DiagnosticError> {
    let Some(rest) = line.strip_prefix(FRAME_PREFIX) else {
        return Err(malformed(line, "the line has no capture prefix"));
    };
    let Some(fields_text) = rest.strip_prefix('|') else {
        return Err(malformed(line, "the frame carries no fields"));
    };
    let mut kind = None;
    let mut fields = BTreeMap::new();
    for part in fields_text.split('|') {
        let Some((key, value)) = part.split_once('=') else {
            return Err(malformed(line, "a field has no value separator"));
        };
        if key.is_empty() {
            return Err(malformed(line, "a field has an empty name"));
        }
        let unescaped = unescape_field(value).map_err(|reason| malformed(line, &reason))?;
        if key == "kind" {
            if kind.replace(unescaped).is_some() {
                return Err(malformed(line, "the kind field repeats"));
            }
        } else if fields.insert(key.to_owned(), unescaped).is_some() {
            return Err(malformed(line, "a field name repeats"));
        }
    }
    let Some(parsed_kind) = kind else {
        return Err(malformed(line, "the frame has no kind"));
    };
    Ok(Frame {
        kind: parsed_kind,
        fields,
    })
}

/// Parses every prefixed frame line, rejecting any malformed frame.
pub(crate) fn parse_frames(stdout: &str) -> Result<Vec<Frame>, DiagnosticError> {
    stdout
        .lines()
        .filter(|line| line.starts_with(FRAME_PREFIX))
        .map(parse_frame_line)
        .collect()
}

/// Returns the number of tests libtest reported running, when present.
pub(crate) fn tests_run(stdout: &str) -> Option<u32> {
    stdout.lines().find_map(|line| {
        let rest = line.strip_prefix("running ")?;
        let count = rest
            .strip_suffix(" tests")
            .or_else(|| rest.strip_suffix(" test"))?;
        count.parse().ok()
    })
}

/// Requires that the captured child ran exactly one selected test.
pub(crate) fn require_single_test(stdout: &str) -> Result<(), DiagnosticError> {
    match tests_run(stdout) {
        Some(1) => Ok(()),
        found => Err(DiagnosticError::UnexpectedTestCount(found)),
    }
}

/// Rejects a child that reported a capture failure on either stream.
pub(crate) fn require_no_capture_failure(
    stdout: &str,
    stderr: &str,
) -> Result<(), DiagnosticError> {
    for stream in [stdout, stderr] {
        if let Some(marker) = stream
            .lines()
            .find(|line| line.starts_with(CAPTURE_FAILURE_PREFIX))
        {
            return Err(DiagnosticError::CaptureFailure(marker.to_owned()));
        }
    }
    Ok(())
}

/// Returns the ignored test names libtest listed.
pub(crate) fn list_cases(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| line.strip_suffix(": test").map(str::to_owned))
        .collect()
}

/// Returns the ignored test names registered by one child module.
pub(crate) fn module_cases<'a>(cases: &'a [String], module: &str) -> Vec<&'a str> {
    let prefix = format!("{module}::");
    cases
        .iter()
        .filter(|case| case.starts_with(&prefix))
        .map(String::as_str)
        .collect()
}

/// Returns every frame of `kind` in capture order.
pub(crate) fn frames_of_kind<'a>(frames: &'a [Frame], kind: &str) -> Vec<&'a Frame> {
    frames.iter().filter(|frame| frame.kind == kind).collect()
}

/// Requires exactly one frame of `kind` and returns it.
pub(crate) fn single_frame<'a>(
    frames: &'a [Frame],
    kind: &str,
) -> Result<&'a Frame, DiagnosticError> {
    match frames_of_kind(frames, kind).as_slice() {
        [] => Err(DiagnosticError::Frame(format!("no {kind} frame"))),
        [frame] => Ok(*frame),
        _ => Err(DiagnosticError::Frame(format!("several {kind} frames"))),
    }
}

/// Returns the harness error events, excluding start-up debug records.
pub(crate) fn error_events(frames: &[Frame]) -> Vec<&Frame> {
    frames_of_kind(frames, "event")
        .into_iter()
        .filter(|frame| frame.field("level") == Some("ERROR"))
        .collect()
}

/// Renders frames in capture form, one line each.
pub(crate) fn render_frames(frames: &[Frame]) -> String {
    frames
        .iter()
        .map(Frame::render)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extracts the bounded panic region and normalizes its source location.
///
/// Only the thread header and the crate-prefixed message are retained, so
/// libtest summaries, elapsed times, and backtrace hints cannot enter a
/// snapshot.
pub(crate) fn normalized_panic(stderr: &str) -> Result<String, DiagnosticError> {
    let mut lines = stderr.lines();
    let header = lines.find(|line| line.starts_with("thread '") && line.contains(" panicked at "));
    let message = lines.find(|line| line.starts_with(PANIC_PREFIX));
    let (Some(header_line), Some(message_line)) = (header, message) else {
        return Err(DiagnosticError::MissingPanic(excerpt(stderr)));
    };
    let Some(normalized) = normalized_header(header_line) else {
        return Err(DiagnosticError::MissingPanic(excerpt(stderr)));
    };
    Ok(format!("{normalized}\n{message_line}"))
}

/// Replaces the source location in a panic thread header and drops any
/// libtest thread identifier.
fn normalized_header(line: &str) -> Option<String> {
    let thread = line.strip_prefix("thread '")?;
    let (name, rest) = thread.split_once('\'')?;
    if !rest.contains(" panicked at ") {
        return None;
    }
    Some(format!("thread '{name}' panicked at {SOURCE_LOCATION}:"))
}

/// Returns a small standard-error excerpt for a rejection diagnostic.
fn excerpt(stderr: &str) -> String {
    let mut excerpt = String::new();
    for line in stderr.lines().take(4) {
        excerpt.push_str(line);
        excerpt.push('\n');
    }
    excerpt
}
#[cfg(test)]
mod tests {
    //! Unit coverage for frame parsing and panic normalization.

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        DiagnosticError,
        FRAME_PREFIX,
        escape_field,
        normalized_panic,
        parse_frame_line,
        tests_run,
    };

    #[rstest]
    #[case::plain("outline-one")]
    #[case::special("a|b\\c\nd")]
    fn frames_round_trip_each_escaped_value(#[case] value: &str) {
        let line = format!("{FRAME_PREFIX}|kind=event|error={}", escape_field(value));
        let frame = parse_frame_line(&line).expect("a rendered frame parses");
        assert_eq!(
            frame.field("error"),
            Some(value),
            "escape and unescape must round-trip exactly",
        );
        assert_eq!(frame.kind, "event", "the kind is parsed from the frame");
    }

    #[rstest]
    #[case::bare_prefix(FRAME_PREFIX.to_owned())]
    #[case::no_kind(format!("{FRAME_PREFIX}|error=x"))]
    #[case::missing_separator(format!("{FRAME_PREFIX}|kind=event|error"))]
    #[case::repeated_field(format!("{FRAME_PREFIX}|kind=event|error=a|error=b"))]
    #[case::trailing_escape(format!("{FRAME_PREFIX}|kind=event|error=a\\"))]
    fn malformed_frames_are_rejected(#[case] line: String) {
        let outcome = parse_frame_line(&line);
        assert!(
            matches!(outcome, Err(DiagnosticError::MalformedFrame { .. })),
            "a malformed frame must be rejected, got {outcome:?}",
        );
    }

    #[rstest]
    #[case::one("running 1 test\n", Some(1))]
    #[case::zero("running 0 tests\n", Some(0))]
    #[case::absent("test result: ok. 0 passed\n", None)]
    fn libtest_test_counts_are_read(#[case] stdout: &str, #[case] expected: Option<u32>) {
        assert_eq!(
            tests_run(stdout),
            expected,
            "libtest's running line must supply the test count",
        );
    }

    const STDERR_WITH_FAILURE: &str = concat!(
        "thread 'child::case_1' (12345) panicked at crates/demo/src/failure.rs:224:5:\n",
        "rstest-bdd-harness-bevy scenario panicked: phase=steps, ",
        "feature=tests/features/demo.feature:3, scenario=\"Demo\": boom\n",
        "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n",
        "test result: FAILED. 0 passed; 1 failed; finished in 0.00s\n",
    );

    #[test]
    fn the_panic_region_drops_libtest_chatter() {
        let normalized = normalized_panic(STDERR_WITH_FAILURE).expect("the stderr carries a panic");
        let expected = concat!(
            "thread 'child::case_1' panicked at <source-location>:\n",
            "rstest-bdd-harness-bevy scenario panicked: phase=steps, ",
            "feature=tests/features/demo.feature:3, scenario=\"Demo\": boom",
        );
        assert_eq!(
            normalized, expected,
            "only the bounded panic region is retained",
        );
        assert!(
            !normalized.contains("finished in"),
            "elapsed libtest timing must not be snapshotted",
        );
    }

    #[test]
    fn an_unrelated_panic_is_rejected() {
        let stderr = "thread 'child' panicked at demo.rs:1:1:\nunrelated boom\n";
        let outcome = normalized_panic(stderr);
        assert!(
            matches!(outcome, Err(DiagnosticError::MissingPanic(_))),
            "a panic without the crate prefix must be rejected, got {outcome:?}",
        );
    }
}
