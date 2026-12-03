//! Child-side fixtures for the process-output tests.
//!
//! These items compile into the same binary as the parent tests but run only
//! in an ignored child process selected by exact test name. The recording
//! harness wraps the public `BevyHarness`, installs a thread-scoped subscriber
//! for the whole scenario lifecycle, and writes framed events and cleanup
//! witnesses straight to standard output. It adds no lifecycle policy and
//! forwards the original request and result unchanged.

use std::{
    fmt,
    io::{self, Write},
    marker::PhantomData,
};

use bevy::{
    app::App,
    ecs::{resource::Resource, system::ResMut, world::World},
    prelude::Update,
};
use rstest_bdd::StepResult;
use rstest_bdd_harness::{
    HarnessAdapter,
    HarnessError,
    HarnessResult,
    ScenarioMetadata,
    ScenarioRunRequest,
};
use rstest_bdd_harness_bevy::{BevyHarness, BevyProfile, BevyScenario, add_minimal_plugins};
use rstest_bdd_macros::{given, then, when};
use tracing::{
    Event,
    Level,
    Metadata,
    Subscriber,
    field::{Field, Visit},
    level_filters::LevelFilter,
    span::{Attributes, Id, Record},
    subscriber::Interest,
};

use super::diagnostics::{CAPTURE_FAILURE_PREFIX, FRAME_PREFIX, escape_field};

const HARNESS_TARGET_PREFIX: &str = "rstest_bdd_harness_bevy";

/// Toy resource recording the configure, step, and cleanup witnesses.
#[derive(Debug, Default, Resource)]
struct ProbeState {
    row: Option<String>,
    marker: Option<String>,
    cleanup_calls: u32,
    fresh: bool,
}

/// Toy counter advanced once per `Update` tick.
#[derive(Debug, Default, Resource)]
struct ToyCounter(u32);

fn increment_toy_counter(mut counter: ResMut<ToyCounter>) { counter.0 += 1; }

fn configure_probe(app: &mut App) {
    add_minimal_plugins(app);
    app.insert_resource(ProbeState {
        fresh: true,
        ..ProbeState::default()
    });
    app.init_resource::<ToyCounter>();
    app.add_systems(Update, increment_toy_counter);
}

fn emit_cleanup_witness(scenario: &BevyScenario) {
    write_frame("cleanup", scenario.with_world(read_cleanup_witness));
}

fn read_cleanup_witness(world: &mut World) -> Vec<(String, String)> {
    let Some(mut state) = world.get_resource_mut::<ProbeState>() else {
        return vec![("state".to_owned(), "missing".to_owned())];
    };
    state.cleanup_calls += 1;
    vec![
        ("state".to_owned(), "present".to_owned()),
        ("row".to_owned(), state.row.clone().unwrap_or_default()),
        (
            "marker".to_owned(),
            state.marker.clone().unwrap_or_default(),
        ),
        ("cleanup_calls".to_owned(), state.cleanup_calls.to_string()),
        ("fresh".to_owned(), state.fresh.to_string()),
    ]
}

/// Probe profile whose cleanup error is controlled by `FAIL_CLEANUP`.
pub(crate) enum ProbeProfile<const FAIL_CLEANUP: bool> {}

/// Probe profile whose cleanup succeeds.
pub(crate) type CleanProbe = ProbeProfile<false>;

/// Probe profile whose cleanup reports an error after a step failure.
pub(crate) type FailingCleanupProbe = ProbeProfile<true>;

impl<const FAIL_CLEANUP: bool> BevyProfile for ProbeProfile<FAIL_CLEANUP> {
    fn configure(app: &mut App, _metadata: &ScenarioMetadata) -> HarnessResult<()> {
        configure_probe(app);
        Ok(())
    }

    fn cleanup(scenario: &BevyScenario, _metadata: &ScenarioMetadata) -> HarnessResult<()> {
        emit_cleanup_witness(scenario);
        if FAIL_CLEANUP {
            return Err(HarnessError::RuntimeBuildFailed(io::Error::other(
                "cleanup sentinel",
            )));
        }
        Ok(())
    }
}

/// Writes one frame immediately, reporting a failed write on standard error.
fn write_frame(kind: &str, fields: impl IntoIterator<Item = (String, String)>) {
    let escaped_kind = escape_field(kind);
    // A leading newline keeps the frame on its own line even when libtest has
    // written a partial `test <name> ...` line without ending it.
    let mut line = format!("\n{FRAME_PREFIX}|kind={escaped_kind}");
    for (key, value) in fields {
        line.push('|');
        line.push_str(&key);
        line.push('=');
        line.push_str(&escape_field(&value));
    }
    line.push('\n');
    let mut stdout = io::stdout().lock();
    if stdout
        .write_all(line.as_bytes())
        .and_then(|()| stdout.flush())
        .is_err()
    {
        let mut stderr = io::stderr().lock();
        drop(writeln!(
            stderr,
            "{CAPTURE_FAILURE_PREFIX}|a frame write failed"
        ));
    }
}

/// Returns whether an event belongs to the harness stream at a captured level.
///
/// `tracing::Level` orders more verbose levels as greater, so a level is
/// captured when it is less than or equal to `DEBUG` in that ordering.
fn records_event(level: Level, target: &str) -> bool {
    target.starts_with(HARNESS_TARGET_PREFIX) && level <= Level::DEBUG
}

/// Thread-scoped subscriber writing harness events as frames immediately.
struct FrameRecorder;

impl Subscriber for FrameRecorder {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        records_event(*metadata.level(), metadata.target())
    }

    fn max_level_hint(&self) -> Option<LevelFilter> { Some(LevelFilter::TRACE) }

    fn register_callsite(&self, _metadata: &Metadata<'_>) -> Interest { Interest::sometimes() }

    fn new_span(&self, _span: &Attributes<'_>) -> Id { Id::from_u64(1) }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let metadata = event.metadata();
        if !metadata.target().starts_with(HARNESS_TARGET_PREFIX) {
            return;
        }
        let mut collector = FieldCollector::default();
        event.record(&mut collector);
        collector.fields.sort_by(|left, right| left.0.cmp(&right.0));
        let mut fields = vec![
            ("level".to_owned(), metadata.level().to_string()),
            ("target".to_owned(), metadata.target().to_owned()),
        ];
        fields.extend(collector.fields);
        write_frame("event", fields);
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// Collects every named event field, including the message.
#[derive(Default)]
struct FieldCollector {
    fields: Vec<(String, String)>,
}

impl Visit for FieldCollector {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields
            .push((field.name().to_owned(), value.to_owned()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields
            .push((field.name().to_owned(), format!("{value:?}")));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.fields
            .push((field.name().to_owned(), value.to_string()));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.fields
            .push((field.name().to_owned(), value.to_string()));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.fields
            .push((field.name().to_owned(), value.to_string()));
    }
}

/// Harness decorator keeping the frame recorder active for a whole run.
pub(crate) struct RecordingHarness<P> {
    profile: PhantomData<fn() -> P>,
}

impl<P> Default for RecordingHarness<P> {
    fn default() -> Self {
        Self {
            profile: PhantomData,
        }
    }
}

impl<P: BevyProfile> HarnessAdapter for RecordingHarness<P> {
    type Context = BevyScenario;

    fn run<T>(&self, request: ScenarioRunRequest<'_, BevyScenario, T>) -> HarnessResult<T> {
        tracing::subscriber::with_default(FrameRecorder, || {
            // The callsite interest cache is global; rebuild it while the
            // recorder is the active subscriber, as the unit-test recorder does.
            tracing::callsite::rebuild_interest_cache();
            BevyHarness::<P>::new().run(request)
        })
    }
}

/// Returns whether the probe still has its post-configure state.
const fn is_pristine(state: &ProbeState) -> bool {
    state.fresh && state.cleanup_calls == 0 && state.row.is_none() && state.marker.is_none()
}

fn require_fresh_probe(scenario: &BevyScenario) -> StepResult<(), String> {
    scenario.with_world(|world| match world.get_resource::<ProbeState>() {
        Some(state) if state.fresh && state.cleanup_calls == 0 => Ok(()),
        Some(state) => Err(format!(
            "the scenario must start fresh, but its probe read {state:?}"
        )),
        None => Err("the probe profile must configure the scenario".to_owned()),
    })
}

fn record_marker(scenario: &BevyScenario, marker: &str) -> StepResult<(), String> {
    scenario.with_world(|world| {
        let Some(mut state) = world.get_resource_mut::<ProbeState>() else {
            return Err("the probe profile must configure the scenario".to_owned());
        };
        state.marker = Some(marker.to_owned());
        Ok(())
    })
}

fn require_counter(scenario: &BevyScenario, expected: u32, label: &str) -> StepResult<(), String> {
    let observed =
        scenario.with_world(|world| world.get_resource::<ToyCounter>().map(|counter| counter.0));
    match observed {
        Some(count) if count == expected => Ok(()),
        Some(count) => Err(format!(
            "the {label} must read {expected}, but it read {count}"
        )),
        None => Err(format!("the application has no {label}")),
    }
}

#[given("a scenario driven by the minimal Bevy harness")]
fn given_minimal_harness(
    #[from(rstest_bdd_harness_context)] scenario: &BevyScenario,
) -> StepResult<(), String> {
    require_fresh_probe(scenario)
}

#[when("a step fails with {message:string}")]
fn when_step_fails(
    #[from(rstest_bdd_harness_context)] scenario: &BevyScenario,
    message: String,
) -> StepResult<(), String> {
    record_marker(scenario, &message)?;
    Err(message)
}

#[given("a fresh headless app for row {row}")]
fn given_fresh_row(
    #[from(rstest_bdd_harness_context)] scenario: &BevyScenario,
    row: String,
) -> StepResult<(), String> {
    scenario.with_world(|world| {
        let Some(mut state) = world.get_resource_mut::<ProbeState>() else {
            return Err("the probe profile must configure the scenario".to_owned());
        };
        if !is_pristine(&state) {
            return Err(format!(
                "the scenario must start fresh, but its probe read {state:?}"
            ));
        }
        state.row = Some(row);
        Ok(())
    })
}

#[when("row {row} fails with marker {marker}")]
fn when_row_fails(
    #[from(rstest_bdd_harness_context)] scenario: &BevyScenario,
    row: String,
    marker: String,
) -> StepResult<(), String> {
    let recorded = scenario.with_world(|world| {
        let Some(mut state) = world.get_resource_mut::<ProbeState>() else {
            return Err("the probe profile must configure the scenario".to_owned());
        };
        if state.row.as_deref() != Some(row.as_str()) {
            let recorded = state.row.as_deref();
            return Err(format!(
                "the failing step is bound to row {row:?}, but the given step recorded \
                 {recorded:?}"
            ));
        }
        // Re-store the verified row so the capture is consumed and the
        // witness keeps the value it checked.
        state.row = Some(row);
        state.marker = Some(marker.clone());
        Ok(())
    });
    recorded?;
    Err(marker)
}

#[when("the app advances once")]
fn when_app_advances_once(#[from(rstest_bdd_harness_context)] scenario: &BevyScenario) {
    scenario.update();
}

#[then("the toy counter is 1")]
fn then_toy_counter_is_one(
    #[from(rstest_bdd_harness_context)] scenario: &BevyScenario,
) -> StepResult<(), String> {
    require_counter(scenario, 1, "toy counter")
}

#[then("the row has not reached the final step")]
fn then_row_stops_before_the_final_step() -> StepResult<(), String> {
    Err("a failing row must not reach the final step".to_owned())
}

#[cfg(test)]
mod tests {
    //! Level and target filtering for the recording subscriber.

    use rstest::rstest;
    use tracing::Level;

    use super::records_event;

    #[rstest]
    #[case::error(Level::ERROR, true)]
    #[case::warn(Level::WARN, true)]
    #[case::info(Level::INFO, true)]
    #[case::debug(Level::DEBUG, true)]
    #[case::trace(Level::TRACE, false)]
    fn harness_levels_are_recorded(#[case] level: Level, #[case] expected: bool) {
        assert_eq!(
            records_event(level, "rstest_bdd_harness_bevy::harness"),
            expected,
            "the recorder must capture {level} exactly when it is at least as severe as DEBUG",
        );
    }

    #[test]
    fn foreign_targets_are_ignored() {
        assert!(
            !records_event(Level::ERROR, "bevy_ecs::system"),
            "an event outside the harness crate must not be captured",
        );
    }
}
