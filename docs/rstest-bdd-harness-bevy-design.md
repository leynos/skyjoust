# `rstest-bdd-harness-bevy` design

Status: Accepted companion design. Sections 4–7 are implemented by roadmap task
`0.1.2`, and their failure contract is recorded in
[ADR 010](adrs/adr-0010-bevy-harness-failure-contract.md).

Audience: developers implementing Skyjoust behavioural tests, reviewers of the
`rstest-bdd` harness contract, and downstream maintainers evaluating extraction
into a standalone crate.

Scope: design a reusable Bevy harness adapter for `rstest-bdd` behavioural
tests. This document does not change Skyjoust runtime behaviour.

Companion documents:

- [Project Skyjoust technical design](skyjoust-technical-design.md)
- [Project Skyjoust roadmap](roadmap.md)
- [Skyjoust developer's guide](developers-guide.md)
- [Project Skyjoust development plan](development-plan.md)

## 1. Problem and context

Skyjoust needs behavioural tests that can exercise deterministic Bevy
entity-component system (ECS) schedules, resources, events, and repeated update
ticks without coupling the test crate to Bevy's renderer. The main technical
design already assigns ECS schedules and state resources to Bevy, while `winit`
and `pixels` own windowing and presentation for the Minimum Viable Product
(MVP).

`rstest-bdd` provides the harness extension points needed for this shape:
`HarnessAdapter`, associated `Context`, `ScenarioRunRequest`, `ScenarioRunner`,
`HarnessResult`, `ScenarioMetadata`, `AttributePolicy`, and `TestAttribute`.
The initial implementation used the published `0.6.0-beta3` releases. The
published `0.6.0` final is now the selected family and uses implicit-caret
requirements. Its imported [user's guide](rstest-bdd-v0.6.0-users-guide.md)
documents framework usage, while the
[migration guide](rstest-bdd-v0.6.0-migration-guide.md) records the changes
relevant to compatibility review. The focused `macro_ui` target and stable
feature-freshness A/B passed, as did the full workspace test suite and six
local gates on candidate `f9a72c93b026e796ff025e71803e1a47a45ac31a`. The
Post-documentation `make markdownlint` and `make nixie` passed; the acceptance
rerun also passed for the isolated/workspace dependency graphs, headless
graphs, standalone and focused crate tests, and feature-freshness A/B. The
standalone test required pinned nightly after stable Cargo rejected the
development profile, and the A/B ran from a disposable archive without tracked
edits. Exact logs and correction history are in the ExecPlan's current
Progress. These are local results only. PR #51 is published at
`adfcb5c5e1bc435f6a58e8a0cdc5fa800fb23800` and is ready, but its merge state is
`BLOCKED` and review decision is `CHANGES_REQUESTED`. Build-test run
`38309867260` was in progress at the latest status check; existing review
findings refer to superseded head `6b185eee6ee3d330585b08b2fa3d5a529754a536`.
Hosted outcomes, current review reconciliation, and final acceptance remain
pending. See
[ADR 009](adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md)
and the
[ExecPlan](execplans/0-1-1-add-rstest-bdd-harness-bevy-workspace-member.md) for
the current decision and local evidence; it distinguishes that evidence from
the remaining PR lifecycle work.

The design also needs to remain extractable. Skyjoust should incubate the crate
in-tree because that keeps review and validation local while the first runtime
resources are still forming. The harness crate itself must not depend on
Skyjoust or Lille. Downstream game-specific setup belongs in profile types
defined by each consumer.

## 2. Goals and non-goals

### Goals

- Add an in-tree workspace crate named `rstest-bdd-harness-bevy`.
- Expose a Bevy scenario context that owns a headless `bevy::prelude::App`.
- Let downstream profiles configure plugins, resources, schedules, events, and
  cleanup hooks before each scenario.
- Keep the default profile headless by using `App::new()` and
  `MinimalPlugins`, not Bevy's renderer or window stack.
- Support `#[scenario(harness = SkyjoustBddHarness)]` through a
  `Default`-constructible harness type.
- Document the reserved fixture key
  `#[from(rstest_bdd_harness_context)]` for step access to the scenario wrapper.
- Preserve extraction into a standalone `leynos/rstest-bdd-harness-bevy`
  repository as a directory move plus dependency rewiring.

### Non-goals

- Do not implement the harness in this design-only change.
- Do not add Skyjoust runtime resources before the runtime crate exists.
- Do not depend on Bevy rendering, windows, assets, or GPU setup in the default
  harness profile.
- Do not make arbitrary third-party `AttributePolicy::test_attributes()`
  execution a requirement; current `rstest-bdd` macros trait-check unknown
  policies but emit `#[rstest::rstest]` for them.
- Do not copy unsafe `Send` or `Sync` forwarding patterns into the reusable
  harness.

## 3. Prior art and constraints

`rstest-bdd` keeps scenario tests under the normal `cargo test` and `rstest`
execution model. Its third-party harness cookbook describes Bevy as a natural
adapter candidate and states that non-unit context harnesses pass their context
through the reserved fixture key `rstest_bdd_harness_context`.

The first-party Graphical Processing User Interface (GPUI) harness is the
closest implementation model. It implements `HarnessAdapter`, owns framework
setup and cleanup, logs `feature_path`, `scenario_name`, and `scenario_line`
when a step panics, and resumes unwinding with an augmented panic message. The
Bevy harness should mirror the diagnostic pattern without inheriting GPUI's
single-threaded runtime constraints.

Bevy 0.19.1 documents `App` as the primary application API for plugin setup and
the standard lifecycle, and `MinimalPlugins` as the minimal plugin group for a
Bevy application, including task pools, time, frame count, and the schedule
runner. That matches the headless behavioural test need better than a raw
`World`. The harness declares Bevy with `default-features = false` plus
`features = ["std"]`: under the earlier `0.17.3` probe, omitting `std` silently
degraded the time plugin to a fallback clock running at the timestamp counter
frequency, so `std` is load-bearing for real time without enabling the renderer
or window. The same check is repeated against `0.19.1` in the ExecPlan's
Milestone 0 follow-up.

## 4. Architecture

The public API centres on these items:

```rust
pub struct BevyScenario {
    // One shared application and the scenario identity, behind a RefCell.
    app: Rc<RefCell<App>>,
    metadata: ScenarioMetadata,
}

pub trait BevyProfile: 'static {
    fn configure(app: &mut App, metadata: &ScenarioMetadata) -> HarnessResult<()>;

    fn cleanup(
        scenario: &BevyScenario,
        metadata: &ScenarioMetadata,
    ) -> HarnessResult<()> {
        Ok(())
    }
}

pub struct BevyHarness<P = MinimalBevyProfile> {
    // Covariant in P without requiring P: Default or P: Send.
    profile: PhantomData<fn() -> P>,
}

pub enum BareBevyProfile {}
pub enum MinimalBevyProfile {}
pub struct BevyAttributePolicy;
```

`BevyScenario` is the harness context. It wraps `Rc<RefCell<App>>` and
`ScenarioMetadata`. This gives every step a cloneable handle to the same
scenario app, lets the harness inspect or clean up after the runner returns,
and keeps borrow conflicts explicit at the dynamic boundary.

`BevyHarness<P>` implements `HarnessAdapter` with
`type Context = BevyScenario`. The generic profile type supplies setup and
cleanup through `BevyProfile`. A type alias, such as `SkyjoustBddHarness`, lets
scenario macros use a short `syn::Path` instead of a generic type expression.

`BareBevyProfile` creates `App::new()` and adds no plugins. It exists for tests
that need to prove the harness does not assume `MinimalPlugins`.
`MinimalBevyProfile` adds `MinimalPlugins` and is the default compatibility
line.

## 5. Public API contract

`BevyScenario` exposes closure-based accessors rather than returning raw
borrows from the underlying `RefCell`:

```rust
impl BevyScenario {
    pub fn metadata(&self) -> &ScenarioMetadata;
    pub fn with_app<R>(&self, operation: impl FnOnce(&mut App) -> R) -> R;
    pub fn with_world<R>(&self, operation: impl FnOnce(&mut World) -> R) -> R;
    pub fn update(&self);
    pub fn update_times(&self, count: u32);
}
```

The closure API has two effects. It avoids leaking `RefMut<App>` into step
functions, and it lets the wrapper produce a precise panic message when a step
attempts a nested mutable borrow. Step functions should request
`&BevyScenario`, not `&mut BevyScenario`.

`BevyScenario` derives `Clone` and `Debug`; every clone shares the same
application, and a clone must not outlive the scenario that produced it.
`update` advances exactly one frame, and `update_times(0)` still checks that
the application can advance, so a scenario that lost its `Main` schedule fails
even when a step requests no ticks. Both methods are `#[track_caller]` and
panic with a crate-prefixed diagnostic that explains a nested borrow or an
earlier system panic.

`BevyProfile` owns framework configuration:

```rust
pub trait BevyProfile: 'static {
    fn configure(app: &mut App, metadata: &ScenarioMetadata) -> HarnessResult<()>;

    fn cleanup(
        _scenario: &BevyScenario,
        _metadata: &ScenarioMetadata,
    ) -> HarnessResult<()> {
        Ok(())
    }
}
```

`configure` runs before the scenario runner receives the context. `cleanup`
runs after the runner succeeds and while unwinding after a step panic. Cleanup
errors on the panic path must be logged without suppressing the original panic.

## 6. Panic and cleanup behaviour

The lifecycle table, phase tags, `panic_any` re-raise, phase-tagged error
wrapping, never-`finish` rule, and SemVer coupling are recorded in
[ADR 010](adrs/adr-0010-bevy-harness-failure-contract.md).

The harness must catch step panics around `runner.run(scenario.clone())`, run
profile cleanup, and resume unwinding with a message that includes:

- harness type,
- feature path,
- scenario name,
- one-based feature-file line number,
- original panic payload text when available.

On the normal path, cleanup errors return `Err(HarnessError)`. On the panic
path, cleanup errors become `tracing::error!` records with the same scenario
metadata, and the original augmented panic resumes. This preserves scenario
failure identity for `cargo test`, `cargo nextest`, and log subscribers.

A profile's error is caller-supplied code, so its `Display` and its `Drop` are
treated as hostile. Formatting the wrapped error and disposing of it are
separate caught steps: an error that panics in both is recorded, with the
disposal text, rather than aborting the process while the formatting panic
unwinds.

The delivered formatter (`src/panic.rs`) produces this form, wrapped here for
width:

```plaintext
rstest-bdd-harness-bevy scenario panicked: phase=steps, harness=<type name>,
feature=<path>:<one-based line>, scenario="<name>": <payload text>
```

The harness type is informative rather than stable: consumers match the phase,
feature path, line, and quoted scenario name. A pure formatter owns the text,
and `src/harness.rs` owns only lifecycle tags and the `panic_any` re-raise, so
`run` contains no `panic!` or `assert!` and never inspects a payload, error, or
metadata value.

Roadmap `0.1.3` adds process-level evidence for this contract.
`tests/process_output.rs` runs `#[ignore]`d child scenarios in the compiled
test binary with libtest's `--ignored --exact --nocapture --test-threads=1`
selection, captures standard error and a thread-scoped tracing recording, and
snapshots a bounded, normalized panic region and the harness event stream
separately. The snapshots retain the phase, feature path, one-based declaration
line, quoted scenario name, failing step index, and payload. They drop libtest
timing and summaries, backtrace hints, and the unstable panic source location.
A child that selects no test, panics without the crate prefix, or reports a
capture failure is rejected before any snapshot applies. The evidence proves
this crate's integration with the pinned formatting; it does not prove the
internals of Rust unwinding, libtest, or Bevy.

```mermaid
sequenceDiagram
    participant Test as ScenarioTest
    participant Harness as BevyHarness
    participant Profile as BevyProfile
    participant Runner as ScenarioRunner
    participant Scenario as BevyScenario

    Test->>Harness: run(request)
    activate Harness
    Harness->>Profile: configure(app, metadata)
    Profile-->>Harness: HarnessResult
    Harness->>Runner: run(Scenario)
    activate Runner

    alt [step runs normally]
        Runner-->>Harness: HarnessResult::Ok
        Harness->>Profile: cleanup(Scenario, metadata)
        Profile-->>Harness: HarnessResult
        Harness-->>Test: HarnessResult::Ok
    else [step panics]
        Runner--xHarness: panic
        Harness->>Profile: cleanup(Scenario, metadata)
        Profile-->>Harness: HarnessResult
        Harness--xTest: panic (augmented with metadata)
    end

    deactivate Runner
    deactivate Harness
```

_Figure 1: Bevy harness scenario lifecycle. The test calls `BevyHarness` with a
scenario request, the harness configures the Bevy app through `BevyProfile`,
runs the `ScenarioRunner` with a `BevyScenario`, and then calls profile cleanup
before returning success or resuming a metadata-augmented panic._

## 7. Macro and attribute policy constraints

Generated scenario tests instantiate the harness with
`<Harness as Default>::default()` and then call
`HarnessAdapter::run(&harness, request)`. A Bevy-specific setup that needs game
plugins must therefore live in the harness type selected by the scenario macro,
usually through a type alias:

```rust
pub enum SkyjoustBevyProfile {}

pub type SkyjoustBddHarness = BevyHarness<SkyjoustBevyProfile>;
```

The `#[scenario]` parser accepts `harness = ...` and `attributes = ...` as
paths. It cannot evaluate arbitrary third-party
`AttributePolicy::test_attributes()` implementations today.
`BevyAttributePolicy` should therefore emit only `rstest::rstest` and be
documented as a forward-compatible marker. Scenario crates using this
third-party harness must keep a direct development dependency on
`rstest-bdd-harness` while the macro uses the base harness API path for
non-first-party harnesses.

Roadmap `0.1.3` adds `tests/ui/harness_alias.rs`, a `trybuild` pass fixture
that selects `TestBevyHarness = BevyHarness<AliasProfile>` through the real
`#[scenario(harness = ...)]` argument. `trybuild` builds a binary rather than a
test target, so rstest's default `#[test]` attribute would discard the
generated body. The fixture declares `#[test_attr(allow(dead_code))]`, which
replaces that attribute with an inert one, so the generated function and its
complete harness invocation are compiled and type-checked in the binary. The
macro's sibling trait assertion remains as a second check, and it rejects an
alias that does not implement `HarnessAdapter + Default`. Expansion evidence
and the deliberate `u32` control are recorded in the ExecPlan (D5). The full
invocation also compiles and runs for an alias at runtime in
`tests/headless_scenario.rs`.

## 8. Downstream usage

Skyjoust should define its profile outside the reusable harness crate once the
first deterministic runtime resources exist:

```rust
pub enum SkyjoustBevyProfile {}

impl BevyProfile for SkyjoustBevyProfile {
    fn configure(app: &mut App, _metadata: &ScenarioMetadata) -> HarnessResult<()> {
        app.add_plugins(MinimalPlugins);
        app.add_plugins(skyjoust::testing::SkyjoustRuntimeTestPlugin);
        Ok(())
    }
}

pub type SkyjoustBddHarness = BevyHarness<SkyjoustBevyProfile>;
```

Step functions then request the scenario wrapper through the reserved fixture
key:

```rust
#[when("the fixed schedule advances once")]
fn fixed_schedule_advances_once(
    #[from(rstest_bdd_harness_context)] scenario: &BevyScenario,
) {
    scenario.update();
}
```

Lille can define an equivalent profile that adds `MinimalPlugins` and its
`DbspPlugin`. The shared harness crate remains independent because downstream
profiles, not the crate, reference game-specific plugins.

## 9. Crate layout and dependency strategy

The Skyjoust incubation crate uses this layout:

```plaintext
crates/rstest-bdd-harness-bevy/
|-- Cargo.toml
|-- README.md
|-- test-macros/
|   `-- Cargo.toml
|-- src/
|   |-- context.rs
|   |-- context_tests.rs
|   |-- harness.rs
|   |-- harness_tests/
|   |   |-- panics.rs
|   |   |-- profiles.rs
|   |   `-- recorder.rs
|   |-- harness_tests.rs
|   |-- lib.rs
|   |-- panic.rs
|   |-- panic_tests.rs
|   |-- policy.rs
|   |-- policy_tests.rs
|   |-- profile.rs
|   |-- profile_tests.rs
|   `-- snapshots/
`-- tests/
    |-- extraction_boundary.rs
    |-- features/
    |   |-- bevy_panic.feature
    |   |-- bevy_scenario.feature
    |   `-- headless_scenario.feature
    |-- headless_scenario/
    |   `-- steps.rs
    |-- headless_scenario.rs
    |-- macro_ui.rs
    |-- tick_properties.rs
    `-- ui/
```

Roadmap task `0.1.1` established the crate and its profile helpers. Task
`0.1.2` added the harness modules and their sibling tests, the three feature
files, the step module, and the `trybuild` macro fixtures; the original
`headless_scenario.feature` is re-bound through the harness-selecting
`#[scenario]` rather than copied. The `tests/headless_scenario.rs` root reaches
its step module through `#[path = "headless_scenario/steps.rs"]`, because a
`tests/foo.rs` root would otherwise resolve `mod steps;` to `tests/steps.rs`.

The compatibility line targets Bevy `0.20.1` with `default-features = false` and
`features = ["std"]`: `bevy::prelude::*` is the natural import surface for
downstream steps, the default harness must stay headless, and the `std` feature
keeps the time plugin on wall-clock without enabling the renderer or window.
The workspace upgraded from Bevy `0.19.1` to `0.20.0` (lockfile `0.20.1`) while
`0.1.2` was in progress; the APIs this design depends on are unchanged. The
`rstest-bdd` family uses published stable `0.6.0` requirements with
implicit-caret syntax. The historical exact `=0.6.0-beta3` pins avoided
drifting across breaking beta releases; they are superseded by the stable
release decision. The `0.1.2` implementation passes the seven local commit
gates; hosted CI, review reconciliation, and PR acceptance remain pending. The
migration guide notes that bound feature files are Cargo rebuild dependencies,
a custom `HarnessAdapter::run` returns `HarnessResult<T>`, and Rust 1.88 is the
minimum supported version. Do not use git dependencies against upstream `main`.

Two test-only development dependencies support the `trybuild` runner. `cap-std`
4.0.3 provides capability-scoped access to the reviewed fixture source and the
build target, because Whitaker's `no_std_fs_operations` and the estate policy
require filesystem operations not to use `std::fs` (ExecPlan decision D6).
`serde_json` 1 parses `cargo metadata` output, so the runner resolves the
target directory Cargo reports to `trybuild` (ExecPlan decision D10). Neither
dependency appears in the library's normal dependency surface; both are
confined to `[dev-dependencies]`.

## 10. Verification strategy

The first implementation slice should prove the harness before it proves
Skyjoust gameplay:

- unit coverage for `with_app`, `with_world`, `update`, `update_times`,
  metadata retention, profile configuration, profile cleanup, and
  cleanup-after-panic behaviour;
- behavioural coverage using a tiny Bevy resource and an `Update` system that
  increments it after `scenario.update()`;
- macro-shape coverage with `trybuild` proving that a type alias implementing
  `HarnessAdapter + Default` works under
  `#[scenario(harness = TestBevyHarness)]` — delivered by roadmap `0.1.3` in
  `tests/ui/harness_alias.rs`. The pass fixture checks macro expansion and the
  generated trait assertion; the runtime invocation for an alias is exercised by
  `tests/headless_scenario.rs`;
- compile-pass and compile-fail `trybuild` fixtures for the `rstest-bdd`
  attribute-macro contract exercised by this crate's scenario tests, including
  checked diagnostics for representative invalid declarations;
- keep the missing-file behaviour of Rust's built-in `include_str!` out of
  `trybuild`; stable `rstest-bdd` 0.6.0 automatically tracks bound feature
  files as Cargo rebuild dependencies. The stable A/B confirmed that a
  feature-only edit rebuilds and fails with `Step not found`, both with and
  without explicit `include_str!`. Retain the explicit declaration because the
  task contract requires it, not because it is load-bearing; the earlier beta3
  result is historical;
- panic diagnostic coverage proving feature path, scenario name, and scenario
  line survive the unwind path — delivered by roadmap `0.1.3` at process level
  through `tests/process_output.rs`, with separate standard-error and tracing
  snapshots and outline-row cases.

The macro UI runner mirrors the alias fixture's feature into the generated
`trybuild` crate before preparation, because the proc macro resolves a relative
feature path against that generated crate root. The target directory is
`CARGO_TARGET_DIR` when Cargo exports it, otherwise the `target_directory` that
`cargo metadata --no-deps` reports; a missing directory is created through its
parent capability. That query is what `trybuild` itself uses, so the mirror
stays aligned for coverage's `--target-dir`, an external `build.target-dir`, and
`--target` layouts. An earlier `CACHEDIR.TAG` ancestor inference assumed the
running binary and `trybuild` shared a target root; hosted coverage disproved
it when the binary ran under `target/llvm-cov-target` and `trybuild` prepared
under `target`, so the metadata query superseded it (ExecPlan decision D10).

Skyjoust-specific smoke coverage should wait until the first runtime state
resources exist. That smoke profile should assert the presence of state graph
resources and validator trace capture, then advance the app with explicit
`scenario.update()` calls.

## 11. Extraction plan

The harness crate should be fork-ready from its first commit:

- no dependency on `skyjoust` or `lille`;
- no dependency on sibling `skyjoust-test-macros`, including in the test graph;
- fixture lint handling stays crate-owned by the nested workspace member
  `rstest-bdd-harness-bevy-test-macros` and limited to this crate's test
  fixtures; it moves with the harness source, adds no public runtime API, and
  is not a general-purpose macro utility;
- retain the synthetic `skyjoust-test-macros` near-match canary in the direct
  manifest boundary test; it protects exact-name matching but is not an actual
  dependency of this crate;
- no checked-in Skyjoust profile inside the harness crate;
- public API names and module boundaries stable enough for a directory move;
- examples and tests using toy Bevy resources rather than game modules;
- compile-pass and compile-fail `trybuild` fixtures for the macro contracts the
  crate uses, without a redundant `include_str!` compile-fail fixture;
- dependency versions kept in one `Cargo.toml`.

Extraction into `leynos/rstest-bdd-harness-bevy` should happen after Skyjoust
and Lille each carry one headless behavioural scenario through their normal
gates. The extracted repository should use published `rstest-bdd` 0.6.0
requirements, add continuous integration for format, Clippy, tests, and
documentation, and keep Skyjoust consuming the crate by git dependency during
the proving period.

## 12. Risks

Attribute-policy integration can be over-promised. The implementation must
state that third-party policy methods are not macro-evaluated today and that
`BevyAttributePolicy` is a marker until the policy resolver grows that support.

Bevy rendering can enter accidentally through convenient defaults. The default
profile must use only `MinimalPlugins`; rendering, windows, assets, and GPU
state belong to downstream profiles only when a scenario intentionally tests
those surfaces.

Borrow contention can make step failures hard to diagnose. `BevyScenario`
should keep all mutable access behind closure APIs and panic with a
crate-prefixed message when a nested borrow occurs.

Extraction can stall if Skyjoust-specific helpers land in the reusable crate.
The crate boundary must reject game modules, validator traces, and runtime
state resources unless they are represented as downstream profile code.

## 13. References

- Historical `rstest-bdd` 0.6.0-beta3 crate releases, published 2026-07-07:
  <https://crates.io/crates/rstest-bdd-harness/0.6.0-beta3>.
- `rstest-bdd` third-party harness cookbook and GPUI harness documentation:
  <https://github.com/leynos/rstest-bdd/blob/main/docs/users-guide.md>.
- Imported `rstest-bdd` v0.6.0 user's guide:
  <https://github.com/leynos/rstest-bdd/blob/v0.6.0/docs/users-guide.md>.
- `rstest-bdd` v0.6.0 migration guide:
  <https://github.com/leynos/rstest-bdd/blob/v0.6.0/docs/v0-6-0-migration-guide.md>.
- Bevy 0.19.1 `App` documentation:
  <https://docs.rs/bevy/0.19.1/bevy/app/struct.App.html>.
- Bevy 0.19.1 `MinimalPlugins` documentation:
  <https://docs.rs/bevy/0.19.1/bevy/prelude/struct.MinimalPlugins.html>.
- Skyjoust runtime ownership and testing constraints:
  [Project Skyjoust technical design](skyjoust-technical-design.md).
- In-tree incubation and dependency decisions:
  [ADR 009](adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md).
