# Add the Skyjoust smoke profile once runtime resources exist (0.1.4)

Status: DRAFT — DESIGN REVIEW APPLIED; BLOCKED ON PREREQUISITE `1.3.1`;
AWAITING MAINTAINER APPROVAL

Approval gate: not satisfied. Implementation must not begin until the
maintainer approves this plan, the prerequisite gate `EP-M0` passes, and the
maintainer confirms the plan revision that `EP-M0` produces. Approval of this
draft does not waive either later step.

Branch: `0-1-4-skyjoust-smoke-profile`.

Roadmap item: `0.1.4` in `docs/roadmap.md`.

This execution plan (ExecPlan) is a living document. Keep `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan`
current throughout execution.

## Purpose / big picture

Skyjoust is a game whose runtime will be built on the Bevy entity-component
system (ECS). The repository already contains a reusable test harness crate,
`crates/rstest-bdd-harness-bevy`, that lets behaviour-driven development (BDD)
scenarios written with `rstest-bdd` drive a headless Bevy `App`. Roadmap tasks
`0.1.1` to `0.1.3` proved that harness with toy resources only. Nothing yet
proves that the harness can drive *Skyjoust's own* runtime state.

Roadmap task `0.1.4` closes that gap with the smallest possible downstream
consumer. After this work a maintainer can run one command and observe that a
headless scenario:

1. builds a Bevy `App` through a Skyjoust-owned profile type,
   `SkyjoustBevyProfile`, that lives outside the harness crate;
2. finds every state graph region's runtime resource present and in its
   documented initial state;
3. advances the app only through explicit `scenario.update()` calls; and
4. exports a trace of high-level actions that the existing validator crate,
   `crates/skyjoust_stateright_validator`, accepts through `validate_trace`,
   ending in the same app state the runtime reports.

A "profile" is a type implementing the harness trait `BevyProfile`; it is the
single place where game-specific plugins and resources are added to the test
app. A "trace" is an ordered list of `SkyAction` values, serialized as a JSON
array, that the validator replays against its model of legal game flow.

The observable outcome is that this command passes:

```plaintext
cargo --config tools/dev-fast/config.toml nextest run -p skyjoust --test skyjoust_smoke
```

The scenario `Boot reaches Title and exports a validator trace` fails before
the profile and capture exist and passes afterwards, while the harness crate's
dependency tree still names no Skyjoust crate and the diff under `crates/` is
empty.

Existing behaviour is preserved: no harness API changes, no validator changes,
and no runtime behaviour changes. This work closes the deferred decision in
`docs/rstest-bdd-harness-bevy-design.md` §8 about where the Skyjoust profile
lives and what it installs.

**This plan cannot be executed today.** The prerequisite roadmap task `1.3.1`
is unchecked and nothing in the tree implements it; see `GAP-prereq`. The plan
is written now so that the profile's needs can inform how `1.3.1` exposes its
resources, and so that implementation can start soon after `EP-M0` passes.

## Constraints

- `C1`. Do not modify any path under `crates/rstest-bdd-harness-bevy/`,
  including its `README.md`. The harness crate must not gain a dependency on
  `skyjoust`, `skyjoust-stateright-validator`, or `lille`, directly or
  transitively (ADR 009; harness design §§11 and 12).
- `C2`. Do not modify `crates/skyjoust_stateright_validator/` source, traces,
  snapshots, or `spec/validator_contract.yaml`. The validator is consumed
  through its existing public API only.
- `C3`. Do not implement, replace, or pre-empt roadmap tasks `1.1.2`, `1.1.3`,
  `1.2.1`, `1.2.2`, `1.3.1`, `1.3.2`, `1.3.3`, or `1.3.4`. This plan adds no
  production state resource, transition rule, event bus, graph action queue, or
  production trace exporter. A checked or superseded task is not permission to
  repeat it.
- `C4`. The runtime's normal dependency graph must not gain the harness or the
  validator because of this work. `cargo tree -p skyjoust -e normal` must list
  neither unless a prerequisite task already put it there (recorded at `EP-M0`).
- `C5`. All profile, capture, and step code is test-only and lives in the root
  package's `tests/` tree (decision `D2`). No new workspace member and no new
  public runtime API are authorized.
- `C6`. Authorized additions to the root package's `[dev-dependencies]` only:
  `rstest-bdd-harness-bevy` and `skyjoust-stateright-validator` by path, and
  `rstest-bdd-harness`, `rstest-bdd`, `rstest-bdd-macros`, `serde_json`,
  `googletest`, `pretty_assertions`, `insta`, and `proptest`. Each uses the
  same caret requirement string that
  `crates/rstest-bdd-harness-bevy/Cargo.toml` or the validator manifest uses at
  the time `EP-M0` runs (today `0.6.0`, `0.6.0`, `0.6.0`, `1`, `0.14.3`, `1`,
  `1`, and `1`). `rstest` is already present. Drop any of these that the final
  tests do not use. No `bevy` entry is added by this plan
  (`ASSUME-131-bevy-dep`).
- `C7`. The lockfile must continue to resolve exactly one `bevy` version. A
  second Bevy in `Cargo.lock` is a stop condition.
- `C8`. Repository rules in `AGENTS.md` apply. No file over 400 lines. Every
  module starts with a `//!` comment. Every `assert!` family macro carries a
  message. No `expect` or `unwrap` outside `#[test]` or `#[cfg(test)]` code;
  step functions are not tests, so they return errors and never assert or
  panic. No lint suppression except item-scoped
  `#[expect(..., reason = "...")]`. No environment access. Comments and prose
  use en-GB-oxendict spelling. `clippy.toml` thresholds are 4 arguments, 70
  lines, and nesting 4; Whitaker complexity is 9. The workspace deny table in
  the root `Cargo.toml` also applies to test code, notably `shadow_reuse`,
  `shadow_same`, `shadow_unrelated`, `indexing_slicing`, `integer_division`,
  `float_arithmetic`, `cast_possible_truncation`, `panic_in_result_fn`, and
  `missing_docs`.
- `C9`. Scenario code must not read wall-clock time or sleep. Simulation
  advancement per `scenario.update()` is fixed and known (`INV-tick`).
- `C10`. Completed ExecPlans under `docs/execplans/` are historical and must
  not be edited, including by `make fmt`. `docs/roadmap.md` item `0.1.4` stays
  unchecked until every acceptance item in this plan has passing evidence.
- `C11`. No formal-proof scaffolding: do not add `assume`, `admit`, trusted or
  external proof bodies, a `verus/` tree, `tools/verus`, `tools/kani`, or
  Makefile proof targets under this plan (decision `D5`).
- `C12`. Implementation begins only after the three steps named in the
  approval gate above.

## Tolerances (exception triggers)

Comparison base: the merge base of the implementation branch with `origin/main`
at the time `EP-M0` passes (record the commit in `Progress`). All limits
measure net lines (additions minus deletions) and are enforced independently.
ExecPlan files and `Cargo.lock` (generated) are excluded from every count.
Snapshot files count whole, as code.

Classification is by path: everything under `tests/` is code; the root
`Cargo.toml` and `.config/` are configuration; `docs/` (outside
`docs/execplans/`) and the root `README.md` are documentation. Any changed path
outside those three sets is unclassified and is itself a trigger.

Counting commands, run in `bash` from the repository root:

```sh
BASE="$(git merge-base HEAD origin/main)"
git add -N .
sum() { awk '{ a += $1; d += $2 } END { print a - d }'; }
git diff --numstat "$BASE" -- tests | sum
git diff --numstat "$BASE" -- Cargo.toml .config | sum
git diff --numstat "$BASE" -- docs README.md ':!docs/execplans/**' | sum
git diff --name-only "$BASE" -- . ':!docs/execplans/**' ':!Cargo.lock' | wc -l
git diff --name-only "$BASE" -- . ':!tests/**' ':!Cargo.toml' ':!Cargo.lock' \
  ':!.config/**' ':!docs/**' ':!README.md'
```

The last command must print nothing.

Historical evidence. The three comparable harness plans all overran their first
budgets. `0.1.1` raised its path limit from 22 to 33 and then 34. `0.1.2` was
raised from 32 paths and 2,000 lines to 80 paths and 10,000 lines (final 57
paths, 8,730 lines). `0.1.3` budgeted 1,000 code lines across 18 paths and
finished at 3,675 lines of churn across 23 paths, approved after the fact. The
causes were test fixtures, lint repairs, and review-mandated hardening, not
scope growth. Those figures are not like-for-like with this plan: they measured
a reusable public API with process-level and compile-time tests, and `0.1.3`
counted churn. This plan adds one test-only consumer with no public API. The
bottom-up estimate is about 850 code lines (profile 100, capture 150, steps
180, test root 60, capture and profile unit tests 220, property test 100,
feature and snapshot 40). The limit is roughly double the estimate so that
review hardening fits without a mid-flight increase.

- Files: more than 16 changed non-ExecPlan paths (excluding `Cargo.lock`).
- Code: more than 1,700 net lines.
- Configuration: more than 40 net lines or more than 2 paths.
- Documentation: more than 250 net lines or more than 6 paths.
- Interface: any change to a `pub` item of the harness crate, the validator
  crate, or the runtime modules delivered by `1.2.x` and `1.3.1`.
- Dependencies: any dependency outside `C6`, any non-dev dependency, or a
  requirement string that differs from the sibling manifests.
- Architecture: any need to place Skyjoust code in the harness crate, add a
  workspace member, add a runtime `testing` module or feature, or add
  production trace capture.
- Prerequisite: any `ASSUME-*` item in `Conformance basis` found false at
  `EP-M0`.
- Iterations: a focused test still failing after 3 fix attempts for the same
  cause.
- Time: any milestone exceeding 4 working hours excluding queued compile time.
- Ambiguity: more than one valid reading of what `1.3.1` delivered that
  changes which resources or transitions the scenario asserts, including a
  region that turns out to be component-backed and not a resource.

On any trigger: stop, record the situation and options in `Decision log`, set
the status to `BLOCKED`, and wait for direction.

## Risks

- `R1`. The prerequisite never lands in the assumed shape. Severity: high.
  Likelihood: high. Five unplanned tasks precede this one. Mitigation: `EP-M0`
  re-verifies every assumption and every fact in `Context and orientation`, and
  its output is a plan revision that needs maintainer confirmation.
- `R2`. `1.3.1` defines resources but no runtime-owned way to drive a
  transition. Severity: high. Likelihood: high. The roadmap gives transitions to
  `1.3.2`. A test that overwrites the resource and then maps its own write to
  an action proves nothing. Mitigation: `ASSUME-131-drive` forbids a raw
  overwrite; if it fails, `EP-M0` stops and returns owner decision 2.
- `R3`. Fixed ticks misbehave under the harness. Severity: high. Likelihood:
  medium. Bevy 0.20.1 runs the fixed loop zero to many times per update, and
  its first update always contributes a zero time delta. Mitigation: the
  profile inserts `TimeUpdateStrategy::FixedTimesteps(1)`, the precedent in
  `crates/rstest-bdd-harness-bevy/src/harness_tests/profiles.rs` and
  `docs/users-guide.md` §4; `INV-tick` states the first-update offset
  explicitly.
- `R4`. Overlap with `1.3.3`. Severity: medium. Likelihood: high. A test-side
  capture could be mistaken for, or grow into, the production exporter.
  Mitigation: `C3`, decision `D4`, a one-entry mapping with an explicit
  unmapped-change failure, and a documented hand-over to `1.3.3`.
- `R5`. Validator and state graph drift. Severity: medium. Likelihood: medium.
  The validator's `app` dimension omits `Options`, `VersusSetup`, and
  `FatalError`, which the state graph declares. Mitigation: the smoke path uses
  only `Boot`, `Title`, and `AssetsLoaded`, on which both agree.
- `R6`. The runtime's Bevy feature set breaks headless use. Severity: high.
  Likelihood: medium. `1.2.1` must open a window and render, so the root `bevy`
  dependency will enable far more than `std`, and feature unification links
  that set into the smoke binary. Mitigation: `ASSUME-131-headless` and the
  feature record at `EP-M0`.
- `R7`. Compile and coverage cost. Severity: medium. Likelihood: high. The
  root package gains Bevy in its test graph, which lengthens `make test` and
  the hosted coverage job whose watchdog budgets `tests/nextest_policy.rs`
  contract-tests. Mitigation: record warm `make test` wall time before and
  after at `EP-M3`; report an increase over five minutes; do not edit the
  budgets under this plan.
- `R8`. A vacuous pass. Severity: high. Likelihood: medium. An empty trace
  validates trivially, and `[AssetsLoaded]` validates regardless of the app.
  Mitigation: `INV-nonempty`, `INV-refine`, exact-content oracles, and the
  seeded faults in `Verification plan`.
- `R9`. Lint repairs inflate the change. Severity: low. Likelihood: high. The
  deny table in `C8` caused repairs in every earlier harness plan. Mitigation:
  the budget contingency, error-returning steps, `pub(crate)` items, and one
  test binary so no item is dead in another binary.

## Progress

- [x] (2026-12-11 13:51Z) Reconnaissance on `origin/main` at `36bc0df` with a
  three-agent Wyvern team, and initial draft.
- [x] (2026-12-11 15:10Z) Design review by a three-reviewer expert panel
  (architecture, verification, delivery) applied; see `Revision note`.
- [ ] Plan approved by the maintainer.
- [ ] `EP-M0` prerequisite gate passed; plan revised; revision confirmed.
- [ ] `EP-M1` profile installs and exposes the state graph resources.
- [ ] `EP-M2` explicit advance exports a validator-accepted trace.
- [ ] `EP-M3` documentation, boundary evidence, and delivery closure.

## Surprises & discoveries

- Observation: `0.1.4` sits in Phase 0 but depends on Phase 1 task `1.3.1`,
  which transitively needs `1.2.2`, `1.2.1`, `1.1.3`, and `1.1.2`; all are
  unchecked and no open pull request delivers any of them. Evidence:
  `docs/roadmap.md` at `36bc0df`; `gh pr list` on 2026-12-11. Impact: the plan
  is blocked; see `GAP-prereq`.
- Observation: the root package is a binary-only stub. `src/main.rs` prints a
  greeting, there is no library target, and no crate outside the harness
  depends on Bevy. Evidence: `Cargo.toml` and `src/main.rs` at `36bc0df`.
  Impact: integration tests cannot import runtime types until `1.2.x` adds a
  library target (`ASSUME-131-lib`).
- Observation: Bevy's first `App::update()` contributes a zero time delta, so
  fixed ticks start on the second update even with a pinned time strategy.
  Evidence: the comment and test at
  `crates/rstest-bdd-harness-bevy/src/harness_tests.rs` lines 176 to 196;
  `bevy_time` 0.20.1 `src/real.rs`. Impact: `INV-tick` and the scenarios count
  from the second update.
- Observation: Bevy's derive macros resolve the `bevy` path from the consuming
  crate's manifest, so `#[derive(Resource)]` does not work through the harness
  re-export alone. Evidence: `bevy_macro_utils` 0.20.1 `src/bevy_manifest.rs`.
  Impact: the capture resource needs a root `bevy` dependency, which `1.2.2`
  must already provide (`ASSUME-131-bevy-dep`); the users' guide example
  compiles only because it is tested inside the harness crate. Reported for
  roadmap `0.1.5`.
- Observation: the harness never calls `App::finish` or `App::cleanup`.
  Evidence: `crates/rstest-bdd-harness-bevy/src/profile.rs`;
  `docs/users-guide.md` §4. Impact: resources created in `Plugin::finish` or a
  `Startup` system are absent straight after `configure` (`ASSUME-131-build`).
- Observation: the harness design sketch names
  `skyjoust::testing::SkyjoustRuntimeTestPlugin`, which does not exist and is
  not promised by any roadmap task. Evidence:
  `docs/rstest-bdd-harness-bevy-design.md` §8. Impact: treated as illustrative;
  `EP-M3` replaces the sketch.
- Observation: no document maps state graph events to `SkyAction` names, and
  none says where runtime trace capture lives. Evidence: searches of `docs/`
  and the validator crate at `36bc0df`. Impact: decision `D4` keeps the mapping
  to one transition and test-only.
- Observation: two documents the commissioning brief named do not exist:
  `docs/rstest-bdd-users-guide.md` and `docs/ortho-config-users-guide.md`. The
  tree has `docs/rstest-bdd-v0.6.0-users-guide.md` and a misnamed
  `docs/rtest-bdd-users-guide.md`; it has no OrthoConfig guide. Evidence:
  `ls docs/` at `36bc0df`. Impact: this plan cites the real paths; OrthoConfig
  guidance has no in-tree source and is not needed, because the profile loads
  no configuration.
- Observation: `docs/roadmap.md` carries stale text unrelated to this task
  (the ADR count in its introduction and Bevy `0.19.1` wording under `0.1.1`),
  and `docs/contents.md` omits ADR 008. Evidence: Wyvern reconnaissance at
  `36bc0df`. Impact: out of scope; reported to the maintainer for roadmap
  grooming.

## Decision log

- `D1`. Decision: write the plan now, in a blocked state, with a prerequisite
  gate `EP-M0` whose output is a confirmed plan revision. Rationale: the
  maintainer asked for a plan; the `ASSUME-*` items are useful input to
  `1.3.1`; implementing the prerequisite here would repeat another task and
  break `C3`. Rejected: bundling a minimal `1.3.1` into this plan. Date/Author:
  2026-12-11, planning agent. Maintainer confirmation required.
- `D2`. Decision: `SkyjoustBevyProfile`, the alias `SkyjoustBddHarness`, and
  the capture code live under `tests/skyjoust_smoke/` in the root package, as
  one integration test binary. Rationale: this keeps the harness and validator
  in `[dev-dependencies]` (`C4`), needs no new crate (ADR 002 allows extraction
  only on proven reuse), and adds no public runtime API. Rejected: a
  `skyjoust::testing` module behind a feature (adds a public surface and puts
  the harness in the normal graph); a new profile crate (premature; needs an
  ADR). Migration path: when a second scenario binary needs the profile,
  promote the module through a new decision, and an ADR if a crate or public
  API results. Date/Author: 2026-12-11, planning agent. Maintainer confirmation
  required.
- `D3`. Decision: the smoke path is the single transition `Boot` to `Title`,
  exported as the one-element trace `["AssetsLoaded"]`, driven through a
  runtime-owned entry point and never by overwriting the resource. Rationale:
  it is the shortest non-empty trace the validator accepts from its default
  state; the state graph (`Boot` moves to `Title` on `ASSETS_LOADED`) is the
  independent source for the mapping; it needs no gameplay or match setup.
  Rejected: the full `AssetsLoaded` to `CommitRewards` path, which is roadmap
  `1.3.3`; a test-side overwrite, which is a handwritten trace with one
  indirection. Date/Author: 2026-12-11, planning agent; tightened after design
  review.
- `D4`. Decision: trace capture in this task is a test-only observer installed
  by the profile. It samples the app runtime region once per update, in Bevy's
  `Last` schedule, compares it with the previous sample by value, and records
  either a mapped `SkyAction` or an explicit unmapped-change record. Rationale:
  the roadmap asks the profile to assert "validator trace capture" before the
  production exporter (`1.3.3`) exists. Value comparison avoids depending on
  Bevy change-detection semantics. An explicit unmapped record preserves the
  failure. Known limit: one sample per update sees sampled changes, not
  transitions. A change and its reversal inside one update are invisible, and
  two transitions inside one update appear as one pair. The capture is
  therefore valid only under `AXIOM-one-transition`, and is not a design for
  `1.3.3`. Hand-over: when `1.3.3` lands, its plan should switch this scenario
  to the production exporter and delete the observer. Date/Author: 2026-12-11,
  planning agent. Maintainer confirmation required.
- `D5`. Decision: no Verus proof and no Kani harness in this task.
  Rationale: see `Formal verification decision`. Tool availability
  (`prover-tools` and `cargo-kani` are on the host; the repository pins
  neither) is not a justification either way. Date/Author: 2026-12-11, planning
  agent.
- `D6`. Decision: no ADR is planned. The profile location and capture scope
  are recorded in `docs/rstest-bdd-harness-bevy-design.md` §8 and
  `docs/developers-guide.md`. Rationale: `D2` adds no crate, public API, or
  dependency direction that ADR 002 or ADR 009 do not already cover. If the
  maintainer selects a rejected option in `D2`, ADR `0012` becomes mandatory
  before code. Date/Author: 2026-12-11, planning agent.
- `D7`. Decision: `docs/users-guide.md` is not changed.
  Rationale: the work changes no application behaviour and no harness API.
  Revisit if the `EP-M3` sweep finds a stale statement. Date/Author:
  2026-12-11, planning agent.
- `D8`. Decision: no snapshot of the exported trace; one `insta` snapshot of
  the rendered unmapped-change diagnostic instead. Rationale: the trace is
  sixteen bytes already asserted exactly by the scenario, so a snapshot of it
  is ceremony. The diagnostic is the only structured, human-read output this
  work produces. Date/Author: 2026-12-11, planning agent, from design review.
- `D9`. Decision: no new tick property test; a small `rstest` table and a
  structural check cover the profile's tick behaviour. Rationale: batching
  additivity is already proven by the harness crate's
  `tests/tick_properties.rs`; the profile adds only the choice of strategy.
  Date/Author: 2026-12-11, planning agent, from design review.

## Outcomes & retrospective

Not started. Complete this section at each milestone and at closure, comparing
the result against `Purpose / big picture`, and reconcile every discovery with
the artefacts in `Conformance basis` before marking the plan complete.

## Context and orientation

Inspected base: `origin/main` at `36bc0df2ea0d723033894e9aa84c97cfde626571`.
Relocate symbols with the CodeGraph `codegraph_symbol_search` tool. CodeGraph
is the required tool for code exploration in this work; if it is unavailable,
record that limitation in `Surprises & discoveries` before falling back to
exact-text search.

Workspace. The root `Cargo.toml` declares the package `skyjoust` (binary only,
`src/main.rs`, no `[dependencies]`) and the members
`crates/rstest-bdd-harness-bevy`, its nested `test-macros` crate,
`crates/skyjoust_stateright_validator`, and `crates/skyjoust_test_macros`. Root
`tests/` holds build and CI contract tests only. `tests/nextest_policy.rs` and
`tests/makefile_contract.rs` parse `.config/nextest.toml`, the Makefile, and CI
workflows; a new test binary and new dev-dependencies do not trip them,
provided the binary name does not end in `_ui` and contains no
`trybuild::TestCases` literal.

Harness crate (`crates/rstest-bdd-harness-bevy`; Bevy requirement `0.20.0`,
locked `0.20.1`, `default-features = false`, `features = ["std"]`). The public
items this plan consumes are:

```rust
pub struct BevyScenario { /* Rc<RefCell<App>>, not Send */ }
impl BevyScenario {
    pub fn metadata(&self) -> &ScenarioMetadata;
    pub fn with_app<R>(&self, operation: impl FnOnce(&mut App) -> R) -> R;
    pub fn with_world<R>(&self, operation: impl FnOnce(&mut World) -> R) -> R;
    pub fn update(&self);
    pub fn update_times(&self, count: u32);
}
pub trait BevyProfile: 'static {
    fn configure(app: &mut App, metadata: &ScenarioMetadata) -> HarnessResult<()>;
    fn cleanup(scenario: &BevyScenario, metadata: &ScenarioMetadata) -> HarnessResult<()> { Ok(()) }
}
pub struct BevyHarness<P = MinimalBevyProfile> { /* PhantomData<fn() -> P> */ }
pub struct BevyAttributePolicy;
pub enum BareBevyProfile {}
pub fn add_minimal_plugins(app: &mut App);
```

The crate re-exports `bevy`, `tracing`, `HarnessResult`, `HarnessError`, and
`ScenarioMetadata`. The harness calls `configure` and then hands the app to the
steps; it never calls `App::finish` or `App::cleanup`. The pattern to copy is
`crates/rstest-bdd-harness-bevy/tests/headless_scenario.rs` with
`tests/headless_scenario/steps.rs`: a `#[scenario]` binding with `path`,
`index`, `harness = <alias>`, and `attributes = BevyAttributePolicy`; steps in
a sibling module reached through `#[path = "..."]`; steps that take
`#[from(rstest_bdd_harness_context)] scenario: &BevyScenario` and return
`StepResult<(), String>`; and the paired patterns "advances once" and "advances
{count:u32} times", because step matching is anchored and one pattern cannot
serve singular and plural. A scenario crate using a third-party harness must
keep a direct development dependency on `rstest-bdd-harness` (harness design
§7). Feature paths are relative to the package root.
`src/harness_tests/profiles.rs` shows the time precedent:
`app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1))`. Snapshot tests
called from a `#[path]` module need an explicit name and
`Settings::set_snapshot_path`, as in `tests/process_output/tests.rs`.

Validator crate (`crates/skyjoust_stateright_validator`, no Bevy dependency).
`src/trace.rs` defines:

```rust
pub fn validate_trace<I>(model: &SkyjoustInteractionModel, trace: I) -> TraceValidation
where I: IntoIterator<Item = SkyAction>;
pub struct TraceValidation { pub ok: bool, pub final_state: SkyState, pub failure: Option<TraceFailure> }
pub struct TraceFailure { pub step_index: usize, pub action: SkyAction, pub reason: String }
```

Replay starts from `SkyState::default()`, whose `app` field is `AppState::Boot`;
`AssetsLoaded` is legal only from `Boot` and yields `AppState::Title`. An
empty trace is accepted. Unit variants of `SkyAction` serialize as JSON
strings, so the smoke trace is the text `["AssetsLoaded"]`. An illegal action
yields the reason `action was not legal from the current state`. The
command-line form is
`cargo run -p skyjoust-stateright-validator --bin validate_trace < trace.json`,
which exits 2 on failure. The validator exports a type named `AppState`; the
runtime's app state type is a different type and this plan calls it
`AppRuntimeState` (the technical design's name) until `EP-M0` records the real
one.

State graph. `docs/skyjoust-state-graphs.yaml` `root_parallel` lists eight
regions with these initial states: `app_runtime` `Boot`, `warfront` `Inactive`,
`match_lifecycle` `Inactive`, `ceremony_events` `Dormant`, `objectives`
(parallel: `keeps` `Intact`, `outposts` `Neutral`, `shrines` `Dormant`,
`supply_routes` `Secure`, `hostages` `Caged`), `player_actor` (one per rider),
`scoring` `Closed`, and `rewards` `Dormant`. Several regions have activation
guards that are false at `Boot`. In `app_runtime`, `Boot` moves to `Title` on
`ASSETS_LOADED`, with actions `init_asset_store`, `init_audio_buses`, and
`load_saved_settings`. `execution_model` fixes the tick at 120 Hz and forbids
wall-clock reads in actions. `docs/skyjoust-technical-design.md` §6, Table 3,
proposes one resource per region, each with a current node path, activation
state, and last processed tick, and notes that `objectives` is partly
component-backed. Roadmap `1.3.1` names seven owners: app runtime, match
lifecycle, ceremony, objectives, scoring, rewards, and Warfront; `player_actor`
is not in its list. ADR 002 places these in the runtime crate's `stategraphs`
module. None of this exists in code today.

Bevy facts (docs.rs and registry source, `bevy` 0.20.1). Each update runs
`First`, `PreUpdate`, `StateTransition`, `RunFixedMainLoop`, `Update`,
`SpawnScene`, `PostUpdate`, `Last`. The fixed loop runs zero to many times
according to elapsed virtual time. `TimeUpdateStrategy::FixedTimesteps(n)`
advances time by `n` fixed timesteps per update, but the first update only
records its instant and contributes zero delta. Virtual time caps one update's
delta at 250 ms, which is irrelevant at one timestep per update.

Gates (Makefile, verified at `36bc0df`):

- `make check-fmt`: `cargo fmt --all -- --check`, then `mdtablefix --check`.
- `make lint`: `yamllint` and `actionlint` first (both must be on the `PATH`),
  then the `interrogate` docstring gate, `cargo doc` with warnings denied,
  Clippy with `-D warnings`, and Whitaker when installed.
- `make typecheck`: `cargo check` over all targets and features.
- `make test`: nextest over the workspace, then workspace doctests.
- `make markdownlint`: runs `make spelling` first, which needs network access
  and may regenerate `typos.toml`; a regeneration unrelated to this work goes
  in a separate base pull request (`AGENTS.md`, "Spelling").
- `make nixie`: validates Mermaid diagrams.
- `make check-state-graphs`: depends on `check-diagrams`, which itself runs
  `nixie` when documentation diagrams changed against `origin/main`.
- `make fmt`: rewrites Rust and every Markdown file in place.

There is no `kani`, `verus`, `coverage`, or `mutants` target, and no
`tools/kani` or `tools/verus`. Nextest's default profile terminates a test
after 180 seconds. `docs/developers-guide.md` §6 also lists
`cargo doc --no-deps --workspace`; `make lint` already builds the same
documentation with warnings denied, so this plan does not repeat it.

Documentation and skills to consult while executing:

- `docs/rstest-bdd-harness-bevy-design.md` §§4, 5, 7, 8, 10, 11, and 12, and
  `docs/rstest-bdd-harness-bevy-adoption.md`.
- `docs/skyjoust-technical-design.md` §§4, 5, 6, 13, and 14.
- `docs/skyjoust-state-graphs-README.md` and `docs/skyjoust-state-graphs.yaml`.
- `docs/adrs/adr-0002-crate-layout-and-public-api.md` and
  `docs/adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md`.
- `docs/developers-guide.md` §§2, 2.1, 2.2, 6, and 7;
  `docs/repository-layout.md`; `docs/documentation-style-guide.md`;
  `docs/users-guide.md` §4.
- `docs/rstest-bdd-v0.6.0-users-guide.md` (the brief's
  `docs/rstest-bdd-users-guide.md` does not exist),
  `docs/rust-testing-with-rstest-fixtures.md`,
  `docs/reliable-testing-in-rust-via-dependency-injection.md`,
  `docs/rust-doctest-dry-guide.md`, and
  `docs/complexity-antipatterns-and-refactoring-strategies.md`.
- `docs/ortho-config-users-guide.md` does not exist in this tree. No
  configuration loading is in scope; the profile uses runtime defaults.
- Skills: `execplans`, `codegraph-mcp`, `rust-router`, then
  `rust-unit-testing`, `proptest`, and `nextest` as needed; `rust-verification`,
  `kani`, and `verus` only if `D5` is reopened; `en-gb-oxendict`;
  `commit-message`; `pr-creation`.

## Conformance basis

Upstream artefacts, all inspected at `36bc0df`:

- `docs/roadmap.md` item `0.1.4` (and `1.3.1`, `1.3.2`, `1.3.3` for scope
  boundaries).
- `docs/rstest-bdd-harness-bevy-design.md` §§8, 10, 11, and 12.
- `docs/skyjoust-technical-design.md` §§5, 6, 13, and 14.
- ADR 002 (runtime crate split) and ADR 009 (harness incubation and the
  profile extension seam).
- `AGENTS.md` and `docs/developers-guide.md` §7 (lint baseline).

No Terms of Reference document exists for this work.

Requirements:

- `REQ-profile-outside`: `SkyjoustBevyProfile` is defined outside the harness
  crate, and the harness crate gains no Skyjoust dependency or code.
- `REQ-resources`: a scenario asserts, through
  `#[from(rstest_bdd_harness_context)] scenario: &BevyScenario`, that the state
  graph resources delivered by `1.3.1` are present in their initial states.
- `REQ-explicit-advance`: the scenario advances the app only by explicit
  `scenario.update()` or `scenario.update_times(n)` calls, deterministically.
- `REQ-trace`: the scenario exports a non-empty trace that `validate_trace`
  accepts and that ends in the state the runtime reports, and the capture
  cannot silently lose a sampled change.
- `REQ-separation`: gameplay, harness, and rendering stay separate; the
  scenario is headless.

Gaps:

- `GAP-prereq`: `1.3.1` (and its chain `1.2.2`, `1.2.1`, `1.1.3`, `1.1.2`) is
  not delivered. Closed only by those tasks, verified by `EP-M0`.
- `GAP-profile`: no downstream profile exists. Closed by `EP-M1`.
- `GAP-capture`: nothing connects runtime state to the validator. Narrowed,
  for one transition and in tests only, by `EP-M2`; closed by `1.3.3`.
- `GAP-docs`: design §8 names a non-existent plugin path. Closed by `EP-M3`.

Assumptions about the prerequisites, each verified at `EP-M0`:

- `ASSUME-131-lib`: the root package has a library target from which
  integration tests can import runtime types.
- `ASSUME-131-bevy-dep`: the root manifest names `bevy` as a dependency, at
  the version the harness uses, so derive macros resolve.
- `ASSUME-131-resources`: each of the seven owners named by `1.3.1` is a Bevy
  `Resource` type with a public way to read its current node and its activation
  state. The documented meaning of "initial" for a region whose activation
  guard is false is recorded, and so is the representation of the five
  `objectives` sub-regions.
- `ASSUME-131-build`: one public plugin or function inserts those resources
  during `Plugin::build` (or directly), with no dependence on `Plugin::finish`
  or a `Startup` system.
- `ASSUME-131-headless`: that plugin can be added to an app holding only
  `MinimalPlugins`, with no window, renderer, asset server, or audio device,
  whatever Bevy features the root dependency enables.
- `ASSUME-131-drive`: a public, runtime-owned, guarded entry point moves the
  app runtime region from `Boot` to `Title` (a transition method that refuses
  outside `Boot`, or a system reacting to an input the test can supply), and it
  is safe to run headless. A raw field write, a public constructor used to
  replace the resource, or any path where the test decides the new state does
  not satisfy this assumption.
- `ASSUME-122-tick`: a fixed tick counter is readable, and the runtime sets
  the fixed timestep to 120 Hz itself.
- `ASSUME-bevy-one`: adding the root dev-dependencies keeps one Bevy version
  in `Cargo.lock`.

Trace links:

```plaintext
roadmap 0.1.4 -> REQ-profile-outside -> GAP-profile -> EP-M1, EP-M3 -> EV-boundary
roadmap 0.1.4 -> REQ-resources -> INV-initial -> EP-M1 -> EV-resources
roadmap 0.1.4 -> REQ-explicit-advance -> INV-tick, INV-replay -> EP-M1, EP-M2 -> EV-tick, EV-replay
roadmap 0.1.4 -> REQ-trace -> INV-nonempty, INV-refine, INV-capture-exact, INV-capture-quiet, L-accept
              -> EP-M2 -> EV-trace, EV-capture
design §12 -> REQ-separation -> C1, C4 -> EP-M3 -> EV-boundary
roadmap 1.3.1 -> GAP-prereq -> ASSUME-* -> EP-M0 -> EV-prereq
```

## Verification plan

### Abstract model

The model is defined before any code and independently of Bevy.

Let `S` be the finite set of app runtime states that `1.3.1` delivers, with
`Boot` and `Title` in `S`. A run is a finite sequence of samples
`s0, s1, ..., sn` in `S`, where `s0` is the state after profile configuration
and `si` is the state observed at the end of update `i`. A window is an
adjacent pair `(s(i-1), si)`; it is a change window when its two states differ.

The mapping `m : S x S -> Option<SkyAction>` is partial and, in this task,
defined for exactly one pair: `m(Boot, Title) = AssetsLoaded`. Its source is
the state graph's `app_runtime` statechart, not the implementation.

The capture is a pair of sequences built by folding over the run. `actions`
holds `m(w)` for each change window `w` where `m` is defined, in increasing
update order. `unmapped` holds `(i, s(i-1), si)` for each change window where
`m` is undefined. The export is `Ok(actions)` when `unmapped` is empty and
`Err(unmapped)` otherwise. Preconditions: the profile configured the app and
the observer recorded `s0`. A missing resource is not a state in `S`; it is a
configuration error reported by the profile, never an empty capture.

The tick model: with one fixed timestep per update and a zero-delta first
update, the tick counter after `n` updates of a fresh app is `max(n - 1, 0)`.

### Invariants and lemmas

- `INV-initial` (`REQ-resources`): immediately after `configure`, with no
  update, every resource named by `ASSUME-131-resources` is present and reports
  the state graph's initial node and activation state for its region.
- `INV-tick` (`REQ-explicit-advance`): for a fresh app built by the profile,
  after `update_times(n)` the fixed tick counter reads `max(n - 1, 0)`, and the
  time strategy resource holds `FixedTimesteps(1)`.
- `INV-capture-quiet` (`REQ-trace`): an update whose window is not a change
  window appends nothing to `actions` or `unmapped`.
- `INV-capture-exact` (`REQ-trace`): `actions` contains exactly one
  `AssetsLoaded` per `(Boot, Title)` window, and `unmapped` equals the list of
  all other change windows with their update indices, both in update order.
  This implies that no sampled change is lost, invented, or put in the wrong
  bucket.
- `INV-nonempty` (`REQ-trace`): the smoke scenario's export is `Ok` with
  exactly one action, and the scenario's acceptance check rejects an empty
  export.
- `INV-refine` (`REQ-trace`): after the scenario, the validator's replayed
  `final_state.app` is `Title` and the runtime's sampled state is `Title`; in
  general the acceptance check fails when the two disagree.
- `INV-replay` (`REQ-explicit-advance`): two fresh apps built by the profile
  and driven by the same steps produce the same per-update sequence of (state,
  tick counter) observations.
- `L-accept` (`REQ-trace`): parsing the exported JSON text as a list of
  `SkyAction` and replaying it with the default model gives `ok == true` and no
  failure. The check goes through the exported text, matching the validator's
  command-line contract.

### Axioms (trusted, not verified here)

- `AXIOM-bevy-last`: Bevy 0.20.1 runs the `Last` schedule after `Update` and
  the fixed loop in every `App::update()`. The observer's placement depends on
  it. Exercised by `EV-trace`.
- `AXIOM-bevy-time`: `FixedTimesteps(1)` advances one fixed timestep per
  update after a zero-delta first update. Exercised by `EV-tick`.
- `AXIOM-harness`: `BevyHarness<P>` calls `P::configure` before the first step
  and passes one shared app to every step (proven by roadmap `0.1.2` and
  `0.1.3`).
- `AXIOM-validator`: `validate_trace` implements the model in
  `spec/validator_contract.yaml`. Its internal correctness is the validator
  crate's obligation.
- `AXIOM-runtime`: the resources from `1.3.1` hold the states they report, and
  their transition rules are verified by `1.3.x`.
- `AXIOM-one-transition`: the app runtime region changes state at most once
  per update on the smoke path. It holds trivially at one tick per update with
  one driven transition; it is a stated limit of the capture (`D4`), not a
  property of the runtime.

### Methods per obligation

Assertion conventions. Step functions return `StepResult<(), String>` and build
their errors from `googletest`'s `verify_that!` or plain `Result` values; they
contain no `assert!`, no `expect`, and no snapshot macro. Unit and property
tests are `#[rstest]` or `#[gtest]` functions and may use `expect_that!`,
`pretty_assertions::assert_eq!` with a message, and `insta`.

- Obligation: `INV-initial`.
  Method: BDD scenario 0 plus an `rstest` table with one case per region.
  Rationale: a finite list of named regions with known initial states. Artefact:
  `tests/features/skyjoust_smoke.feature`;
  `tests/skyjoust_smoke/profile_tests.rs`. Evidence (`EV-resources`): red —
  with a stub profile that only calls `add_minimal_plugins`, the `Then` step
  fails at run time with a message naming the missing `app_runtime` resource;
  green — it passes. Non-vacuity: a control test runs the same check against
  `BareBevyProfile` and requires an error naming each missing region.
- Obligation: `INV-tick`.
  Method: an `rstest` table for `n` in 0, 1, 2, and 120, and a structural
  assertion on the `TimeUpdateStrategy` resource after `configure` (`D9`).
  Rationale: the profile's only new fact is its choice of time strategy.
  Artefact: `tests/skyjoust_smoke/profile_tests.rs`. Evidence (`EV-tick`):
  expected counters 0, 0, 1, and 119. Non-vacuity: seeded fault — change the
  strategy to `FixedTimesteps(2)`; the `n = 120` case must fail reporting 238,
  and the structural assertion must fail; revert.
- Obligation: `INV-capture-quiet` and `INV-capture-exact`.
  Method: a `proptest` property over generated runs against the pure fold; an
  exhaustive `rstest` table over every pair in `S x S` for the mapping,
  requiring exactly one `Some`; and named `rstest` cases (no change, one mapped
  change, one unmapped change, mapped then unmapped). Rationale: an invariant
  over arbitrary state sequences. The fold must therefore be a pure function
  over samples, separate from the Bevy system that feeds it; that is the design
  constraint the invariant imposes. Domain: runs of length `0..=32`, generated
  by construction with `prop_oneof!` from three shapes so each class is reached
  without filtering: a constant run; a run of `Boot` followed by a run of
  `Title`; and arbitrary run-length segments over all of `S`. Artefact:
  `tests/skyjoust_smoke/capture_tests.rs`. Evidence (`EV-capture`): the oracle
  walks the generated sequence's windows directly, testing each against the
  literal pair `(Boot, Title)`, and builds the expected `actions` and
  `unmapped` without calling the mapping or fold. Non-vacuity: two seeded
  faults, each observed failing and then reverted — the fold drops unmapped
  changes; the mapping returns `AssetsLoaded` for every change.
- Obligation: `INV-nonempty`, `INV-refine`, and `L-accept`.
  Method: BDD scenario 1, backed by one acceptance helper that takes the
  exported JSON text and the runtime's sampled state and returns
  `Result<(), String>`; `rstest` cases on that helper. Rationale: one concrete,
  externally observable outcome, with the failure modes of its check tested
  directly. Artefact: `tests/features/skyjoust_smoke.feature`;
  `tests/skyjoust_smoke/acceptance_tests.rs`. Evidence (`EV-trace`): red —
  scenario 1 fails at run time because the export holds no action; green — the
  helper returns `Ok`. Non-vacuity: helper cases that must return `Err` — an
  empty trace; the trace `["CommitRewards"]`, whose error must carry the
  validator's `step_index` 0 and reason text; and `["AssetsLoaded"]` paired
  with a runtime state of `Boot`. These test the scenario's own check, not the
  validator's rules.
- Obligation: unhappy paths of the profile and capture.
  Method: `rstest` tests. Installing the capture on an app without the runtime
  resources returns `Err` naming the resource. Running a closure through
  `BevyHarness::<P>::run` with a deliberately broken local profile returns the
  configure error. An in-binary harness run that drives the app to an unmapped
  state (only if `EP-M0` finds a second runtime-owned transition) shows the
  export step failing with the unmapped record. The rendered unmapped-change
  diagnostic is snapshotted (`D8`). Artefact:
  `tests/skyjoust_smoke/capture_tests.rs` and `profile_tests.rs`; one snapshot
  under `tests/snapshots/`, with an explicit name and `set_snapshot_path`.
  Non-vacuity: each test asserts the specific error text, not merely `is_err`.
- Obligation: `INV-replay`.
  Method: one `rstest` test building two apps, driving both identically for
  five updates, and comparing the observation sequences with
  `pretty_assertions`. Artefact: `tests/skyjoust_smoke/profile_tests.rs`.
  Evidence (`EV-replay`): equal sequences that include the `Boot` to `Title`
  change and a non-zero tick. Non-vacuity: the test first asserts the sequence
  contains both states.
- Obligation: `REQ-profile-outside` and `REQ-separation`.
  Method: command evidence, not a new test (`EV-boundary`, in
  `Concrete steps`), plus the harness crate's existing `extraction_boundary`
  test.

Proptest handling: use the default seed source, commit any
`proptest-regressions` file a genuine failure produces, and delete regression
files produced by seeded faults before committing.

Residual gaps, stated plainly: sampled runs up to length 32 stand in for all
runs; the correspondence between the pure fold and the `Last` system rests on
the scenarios, not on a proof; the mapping's correctness rests on one line of
the state graph; and the capture sees samples, not transitions.

### Formal verification decision

Neither Verus nor Kani is warranted.

The only repository-owned logic with an invariant is the capture fold: a single
pass over a sequence with a one-entry lookup. `INV-capture-exact` can be
checked by inspection, and the fold is test-only code that `1.3.3` is expected
to delete. A Verus proof would need a separate model of a function that already
is its own model, would establish nothing about the Bevy system that feeds it,
and would bring a prover pin, Makefile target, and CI job into a repository
that has none, for code with a planned short life. Kani's bounded exploration
adds nothing over the property test for a loop with no arithmetic, no `unsafe`,
and no dispatch.

The contractual business logic near this task — legal ordering of lifecycle,
score, and reward actions — belongs to the validator, which already explores it
exhaustively within bounds through Stateright, and to `1.3.2` to `1.3.4`. Those
tasks are where an unbounded ordering proof could earn its cost. If `1.3.2`
introduces a deterministic command-ordering kernel, its plan should take the
proof-sketch-first approach; this plan records that recommendation and nothing
more.

Everything else here is integration plumbing and is covered by executable
tests. The relationship between proof and testing is therefore simple: there is
no proof, tests carry the whole obligation, and the residual gaps are listed
above. No proof command is an acceptance criterion.

### Suggested BDD features

Adopted for this plan. Feature file: `tests/features/skyjoust_smoke.feature`.
The runner is the focused command in `Concrete steps`. Update counts follow the
tick model and are re-derived at `EP-M0` from the schedule in which the runtime
evaluates the `Boot` to `Title` transition.

```gherkin
Feature: Skyjoust headless smoke profile
  The Skyjoust profile installs the state graph resources into a headless
  Bevy application and captures a validator trace.

  Scenario: State graph resources start in their initial states
    Given a Skyjoust headless application
    Then every state graph region has a runtime resource in its initial state
    And the captured validator trace is empty

  Scenario: Boot reaches Title and exports a validator trace
    Given a Skyjoust headless application
    When the assets finish loading
    And the application advances 2 times
    Then the app runtime state is "Title"
    And the fixed tick counter reads 1
    And the exported trace is accepted by the validator
    And the exported trace contains only the action "AssetsLoaded"

  Scenario: Advancing without a transition captures nothing
    Given a Skyjoust headless application
    When the application advances 3 times
    Then the app runtime state is "Boot"
    And the fixed tick counter reads 2
    And the captured validator trace is empty

  Scenario: A repeated load signal adds no second action
    Given a Skyjoust headless application
    When the assets finish loading
    And the application advances 2 times
    And the assets finish loading again
    And the application advances once
    Then the exported trace contains only the action "AssetsLoaded"
```

Scenario 0 discharges `INV-initial` (`EP-M1`). Scenario 1 is the roadmap's "one
headless scenario" and discharges `INV-nonempty`, `INV-refine`, and `L-accept`
(`EP-M2`). Scenario 2 is the boundary case for `INV-capture-quiet`. Scenario 3
exercises the guard required by `ASSUME-131-drive`; if the runtime reports a
refused transition as an error, its `When` step records that error and a `Then`
step asserts it.

## Plan of work

### `EP-M0` prerequisite gate (no code)

Question: does the tree now satisfy every `ASSUME-*` item, and is every fact in
`Context and orientation` still true? This milestone changes nothing except
this plan.

Confirm from `origin/main` that roadmap `1.3.1` and `1.2.2` are checked and
merged. Recreate or rebase the implementation branch on that commit. Using
CodeGraph, find the delivered resource types, their installing plugin or
function and where it inserts them, the app runtime state type and its
variants, the runtime-owned entry point for `Boot` to `Title` and the schedule
in which it takes effect, and the fixed tick counter. Record the Bevy feature
set and the baseline normal dependency tree. Re-check the harness API, the `C6`
requirement strings, the Makefile gate names, and the nextest policy.

Output: a revision of this plan in which every `ASSUME-*` reference, the
placeholder `AppRuntimeState`, and the scenario update counts are replaced with
recorded facts, with a `Revision note`. Go: every assumption holds and the
maintainer confirms the revision. No-go: any assumption is false; stop under the
`Prerequisite` tolerance and present options. In particular, if the only way
to reach `Title` is for the test to overwrite the resource, stop and return
owner decision 2.

### `EP-M1` profile installs and exposes the state graph resources

Assigned: `REQ-profile-outside`, `REQ-resources`, `GAP-profile`, `INV-initial`,
`INV-tick`.

Add the needed development dependencies from `C6` to the root `Cargo.toml`.
Create `tests/features/skyjoust_smoke.feature` with scenario 0 (without its
last line, which belongs to `EP-M2`), `tests/skyjoust_smoke.rs` as the test
root with the `#[scenario]` binding and `#[path]` module declarations, a stub
`tests/skyjoust_smoke/profile.rs` whose `configure` only calls
`add_minimal_plugins`, and `tests/skyjoust_smoke/steps.rs` with the `Given`
step and the initial-state `Then` step, reading resources through
`scenario.with_world` and returning an error that names any missing region.
Red: run the focused command and observe the missing-resource failure.

Complete `SkyjoustBevyProfile::configure`: insert
`TimeUpdateStrategy::FixedTimesteps(1)` and install the runtime's state graph
plugin, returning a `HarnessError` if installation fails. Add
`profile_tests.rs` with the per-region table, the `BareBevyProfile` control,
the tick table, and the structural time-strategy assertion. Green: the focused
command passes. Run the seeded tick fault, record it, and revert. Refactor,
then run the code gates.

### `EP-M2` explicit advance exports a validator-accepted trace

Assigned: `REQ-explicit-advance`, `REQ-trace`, `GAP-capture`,
`INV-capture-quiet`, `INV-capture-exact`, `INV-nonempty`, `INV-refine`,
`INV-replay`, `L-accept`.

Create `tests/skyjoust_smoke/capture.rs` with the types and function signatures
from `Interfaces and dependencies`, where the fold records nothing and the
mapping returns `None`. Write `capture_tests.rs` and `acceptance_tests.rs`, add
scenarios 1 to 3 and their steps, and restore the last line of scenario 0. Red:
the mapping table and the mapped-change cases fail, and scenario 1 fails
because the export holds no action.

Implement the mapping, the fold, the `Resource` wrapper, the `Last` observer,
the installation function called by the profile, the export, and the acceptance
helper. Add the unhappy-path tests and the diagnostic snapshot. Green: the
focused command passes. Run both capture seeded faults, record their failing
output in `Artefacts and notes`, and revert them. Refactor, then run the code
gates.

### `EP-M3` documentation, boundary evidence, and delivery closure

Assigned: `REQ-separation`, `GAP-docs`, `EV-boundary`.

Update `docs/rstest-bdd-harness-bevy-design.md` §8 to show the delivered
profile and its location, replacing the `skyjoust::testing` sketch, and §10 to
record what the Skyjoust smoke coverage does and does not cover. Add a
subsection to `docs/developers-guide.md` §2 describing the Skyjoust profile:
where it lives, what it installs, the reuse policy from `D2` (ownership,
permitted call sites, when to promote it), the capture's test-only scope and
sampling limit, and the hand-over to `1.3.3`. Update
`docs/repository-layout.md` for the new `tests/` paths. Sweep
`docs/rstest-bdd-harness-bevy-adoption.md`, `docs/users-guide.md` §4, and the
harness crate's `README.md` for statements this work makes stale; fix the first
two if needed (`D7`) and report, without editing, anything stale in the harness
`README.md` (`C1`).

Collect `EV-boundary`. Run every gate. Only then tick `0.1.4` in
`docs/roadmap.md` with a short pointer to this plan, update this plan's entry in
`docs/contents.md`, set this plan's status, and complete
`Outcomes & retrospective`.

## Milestones and plateaus

- `EP-M0`. Outcome: assumptions verified, plan revised and confirmed, no code
  changed. Evidence: `EV-prereq` (recorded symbols, feature set, roadmap
  state). Conformance: `C3` and `C12` hold; no interface, dependency, or
  trust-boundary change. Recovery: none needed. Remaining gaps: all
  implementation. Compatibility: none.
- `EP-M1`. Outcome: the profile exists and one scenario proves the resources
  and tick behaviour. Evidence: `EV-resources`, `EV-tick`, and the tick fault
  transcript. Conformance: `REQ-profile-outside` and `REQ-resources` met;
  design §8 followed; assumptions still true; only `C6` dependencies added; no
  trust or persisted-format change; trace links current. Recovery: revert the
  milestone's commits; only `tests/`, `Cargo.toml`, and `Cargo.lock` changed.
  Remaining gaps: trace capture, documentation. Compatibility: none.
- `EP-M2`. Outcome: the roadmap's success scenario passes. Evidence:
  `EV-trace`, `EV-capture`, `EV-replay`, and the seeded-fault transcripts.
  Conformance: `REQ-explicit-advance` and `REQ-trace` met; `C3` holds (no
  production capture); no new dependency. Recovery: revert the milestone's
  commits to return to the `EP-M1` plateau. Remaining gaps: documentation.
  Compatibility: none.
- `EP-M3`. Outcome: documents match the tree and the roadmap item is ticked.
  Evidence: `EV-boundary` and the full gate logs. Conformance: all requirements
  met; `GAP-docs` closed; upstream artefacts reconciled. Recovery:
  documentation commits revert independently. Remaining gaps: production capture
  (`1.3.3`). Compatibility: none.

No compatibility layer is planned or permitted: every surface here is test-only
and pre-1.0.

## Concrete steps

Run everything in `bash` from the repository root. Gates run sequentially,
never in parallel, and never with an isolated Cargo cache. Prefer delegating
full gate runs to the `scrutineer` agent. A queued build is not a hung build;
check `build-limits-status` instead of restarting.

`EP-M0`:

```sh
git fetch origin
git show origin/main:docs/roadmap.md | grep -n -E '^- \[.\] (1\.2\.2|1\.3\.1)\.'
cargo --config tools/dev-fast/config.toml tree -p skyjoust -e normal
cargo --config tools/dev-fast/config.toml tree -p skyjoust -e features -i bevy
```

Expected: exactly two roadmap lines, both starting `- [x]`. Save both tree
outputs in `Artefacts and notes` as the baseline.

Focused loop for `EP-M1` and `EP-M2`:

```sh
set -o pipefail
cargo --config tools/dev-fast/config.toml nextest run -p skyjoust --test skyjoust_smoke \
  2>&1 | tee "/tmp/smoke-$(get-project)-$(git branch --show-current).out"
echo "exit=$?"
```

Red for `EP-M1`: `exit=100` with scenario 0 failing on the message that names
the missing `app_runtime` resource. Green: `exit=0`. Red for `EP-M2`:
`exit=100` with the mapping table, the mapped-change cases, and scenario 1
failing on an empty export. Green: `exit=0` with four scenarios and every unit
and property test passing. Record the actual failure text at first red; do not
adjust it to fit this plan.

Snapshot creation, following `docs/developers-guide.md` §2.2 (do not use the
interactive `cargo insta review`):

```sh
INSTA_UPDATE=always cargo --config tools/dev-fast/config.toml test -p skyjoust --test skyjoust_smoke
git diff -- tests/snapshots
```

Read the new snapshot in the diff before committing it.

Gate sequence for every code commit:

```sh
set -o pipefail
for gate in check-fmt lint typecheck test; do
  make "$gate" 2>&1 | tee "/tmp/${gate}-$(get-project)-$(git branch --show-current).out" \
    || { echo "FAILED: ${gate}"; exit 1; }
done
echo "ALL CODE GATES PASSED"
```

Expected final line: `ALL CODE GATES PASSED`. On `FAILED`, read the named log;
re-run a gate only after a fix.

Additional gates for `EP-M3` and any documentation commit:

```sh
set -o pipefail
make fmt
git status --short
for gate in check-fmt markdownlint nixie check-state-graphs; do
  make "$gate" 2>&1 | tee "/tmp/${gate}-$(get-project)-$(git branch --show-current).out" \
    || { echo "FAILED: ${gate}"; exit 1; }
done
git diff --check && echo "ALL DOCUMENTATION GATES PASSED"
```

After `make fmt`, `git status --short` must list only files this work intends
to change; revert any other file it touched, especially completed ExecPlans
(`C10`). If `make markdownlint` regenerates `typos.toml` for reasons unrelated
to this work, stop and raise it as a separate base pull request.

Boundary evidence for `EP-M3`:

```sh
BASE="$(git merge-base HEAD origin/main)"
git diff --stat "$BASE" -- crates/ | wc -l
cargo --config tools/dev-fast/config.toml tree -p rstest-bdd-harness-bevy -e normal,dev \
  | grep -ci skyjoust
cargo --config tools/dev-fast/config.toml tree -p skyjoust -e normal \
  | grep -cE 'rstest-bdd-harness-bevy|skyjoust-stateright-validator'
```

Expected: each command prints `0`. A `grep -c` count of zero exits 1; that exit
status is the expected result here, so record the printed counts.

## Validation and acceptance

The work is done when all of the following hold on one commit:

- Tests: `make test` passes; the four scenarios in
  `tests/features/skyjoust_smoke.feature` and the tests in
  `tests/skyjoust_smoke/` pass; each was observed failing first for the stated
  reason, with red and green transcripts in `Artefacts and notes`.
- Verification: `INV-initial`, `INV-tick`, `INV-capture-quiet`,
  `INV-capture-exact`, `INV-nonempty`, `INV-refine`, `INV-replay`, and
  `L-accept` are discharged by the artefacts named in `Verification plan`, with
  all three seeded faults observed failing and reverted. No proof is required
  (`D5`).
- Lint and types: `make check-fmt`, `make lint`, and `make typecheck` pass
  with no new suppression.
- Documentation: `make markdownlint`, `make nixie`, and
  `make check-state-graphs` pass.
- Boundary: the `EV-boundary` commands print `0`.
- Performance: warm `make test` wall time is recorded before and after; an
  increase of more than five minutes is reported to the maintainer.
- Security: no new trust boundary, network access, environment read, or
  filesystem write outside the snapshot directory.

Checks are separated as follows. Ordinary repository gates: the two gate
sequences above. Proof checks: none. Host-only checks: none. Hosted checks: the
pull request's CI, including the coverage job, which the maintainer or the
`scrutineer` agent monitors after push. Human-only, optional check, not a gate:

```sh
printf '["AssetsLoaded"]\n' \
  | cargo run -p skyjoust-stateright-validator --bin validate_trace; echo "exit=$?"
```

Expected: pretty-printed JSON containing `"ok": true`, then `exit=0`. This
confirms by hand that the exported text is what the command-line validator
accepts.

No interactive or rendered runtime check is warranted: the work adds no window,
renderer, input, or audio behaviour, and the headless scenario is itself the
runtime smoke case.

## Idempotence and recovery

Every step is repeatable. Test runs write under `target/` and, for a new or
changed snapshot, beside the snapshot; delete stray `.snap.new` files before
committing. `make markdownlint` may rewrite `typos.toml`; see `Concrete steps`.
Seeded faults are applied to one file and reverted with
`git checkout -- <file>`, and `git status --short` must be clean before the
next step. Each milestone is a small series of commits that reverts cleanly with
`git revert`; no milestone changes persisted data, CI configuration, or a
public interface. If the prerequisite changes shape mid-flight, return to
`EP-M0`; do not adapt silently.

## Artefacts and notes

Reconnaissance, 2026-12-11, `origin/main` at `36bc0df`:

```plaintext
docs/roadmap.md: [x] 0.1.3   [ ] 0.1.4   [ ] 1.2.2   [ ] 1.3.1
src/: main.rs only (greeting stub, no library target)
bevy: crates/rstest-bdd-harness-bevy only; Cargo.lock resolves 0.20.1
validator: validate_trace(&SkyjoustInteractionModel, impl IntoIterator<Item = SkyAction>) -> TraceValidation
tools/: dev-fast only; no Kani harness, Verus proof, or prover pin in the tree
```

Tooling during planning: the `codegraph-mcp`, `kani`, `rust-router`, `verus`,
`execplans`, and `firecrawl-mcp` skills all loaded, so no fallback was needed.
Firecrawl resolved one gap, the Bevy 0.20.1 schedule order, from docs.rs.

Design review, 2026-12-11: three reviewers (architecture and boundaries,
verification rigour, delivery and plan hygiene) each returned "revise before
approval". All three found the same blocker, that the first draft's tick
invariant ignored Bevy's zero-delta first update. The findings and their
disposition are summarized in `Revision note`.

`EP-M0` symbols, red and green transcripts, seeded-fault transcripts, and
boundary evidence are to be added here as they are obtained.

## Interfaces and dependencies

No public interface is added. At the end of `EP-M2` these test-only items
exist, all `pub(crate)` or private. `AppRuntimeState` is a placeholder for the
runtime's app state type until `EP-M0`. Every field must be read by at least
one test or diagnostic, because unread fields fail the build under
`-D warnings`.

In `tests/skyjoust_smoke/profile.rs`:

```rust
/// Profile that installs Skyjoust's state graph resources and trace capture.
pub(crate) enum SkyjoustBevyProfile {}

impl BevyProfile for SkyjoustBevyProfile {
    fn configure(app: &mut App, metadata: &ScenarioMetadata) -> HarnessResult<()>;
}

/// Harness alias selected by `#[scenario(harness = SkyjoustBddHarness)]`.
pub(crate) type SkyjoustBddHarness = BevyHarness<SkyjoustBevyProfile>;
```

In `tests/skyjoust_smoke/capture.rs`:

```rust
/// A sampled change the capture has no validator action for.
pub(crate) struct UnmappedChange { update: u32, from: AppRuntimeState, to: AppRuntimeState }

/// Pure mapping; defined for (Boot, Title) only in this task.
pub(crate) fn action_for(from: AppRuntimeState, to: AppRuntimeState) -> Option<SkyAction>;

/// Pure fold state: previous sample plus the two output sequences.
pub(crate) struct TraceCapture { /* previous, actions, unmapped, updates */ }
impl TraceCapture {
    pub(crate) fn starting_at(initial: AppRuntimeState) -> Self;
    pub(crate) fn observe(&mut self, sample: AppRuntimeState);
    pub(crate) fn export(&self) -> Result<Vec<SkyAction>, Vec<UnmappedChange>>;
}

/// Installs the capture resource and the `Last`-schedule observer.
pub(crate) fn install_trace_capture(app: &mut App) -> HarnessResult<()>;

/// Checks exported JSON text against the validator and the runtime's state.
pub(crate) fn accept_exported_trace(json: &str, runtime: AppRuntimeState) -> Result<(), String>;
```

`TraceCapture` is plain data with no Bevy types in its methods, so the property
tests exercise it without an `App`; a thin `Resource` wrapper and a short
system feed it. `observe` is a command and `export` a query.
`install_trace_capture` returns an error, and does not panic, when the app
runtime resource is absent.

Reuse policy: this module is owned by the `skyjoust_smoke` test binary and has
no other permitted caller. The harness crate must never import it. Production
code must never import it. A second scenario binary that needs the profile
triggers the promotion decision in `D2`; a need for more mapped transitions
means `1.3.3` is due and the capture should be replaced, not extended.

Dependencies: exactly those in `C6`, all development-only.

## Out of scope

- Delivering or altering `1.1.2`, `1.1.3`, `1.2.1`, `1.2.2`, `1.3.1`, `1.3.2`,
  `1.3.3`, or `1.3.4`, including any production trace exporter or event bus.
- Any change to the harness crate, the validator crate, or
  `spec/validator_contract.yaml`, including the recorded state-list drift.
- Rendering, windowing, input, audio, or an interactive smoke run.
- `player_actor` resources, which `1.3.1` does not list.
- Roadmap `0.1.5` (adoption, validation, and extraction documentation) and
  harness extraction to its own repository.
- Roadmap grooming, renaming `docs/rtest-bdd-users-guide.md`, and indexing
  ADR 008.
- Editing nextest or CI watchdog budgets.
- Adding Kani, Verus, coverage, or mutation-testing infrastructure.

## Owner-only decisions and actions

The maintainer alone must:

1. Approve or amend this plan. Exact action: reply on the planning pull
   request or in the session with "approved" or with requested revisions.
   Expected result: the status line changes to `APPROVED`, still blocked on
   `EP-M0`.
2. Confirm `D1` (plan now, implement after `1.3.1`), or instead re-order the
   roadmap so `0.1.4` follows `1.3.2` or `1.3.3` and uses the runtime's own
   transitions and exporter. This decision returns automatically if `EP-M0`
   finds no runtime-owned way to drive `Boot` to `Title`.
3. Confirm `D2` (profile under `tests/`) and `D4` (test-only sampled capture).
   Choosing a rejected alternative requires ADR `0012` before code.
4. Arrange delivery of the prerequisite chain (`1.1.2`, `1.1.3`, `1.2.1`,
   `1.2.2`, `1.3.1`), and when planning `1.3.1`, decide whether to adopt the
   `ASSUME-*` items as its acceptance criteria.
5. Confirm the plan revision that `EP-M0` produces before `EP-M1` starts.
6. Say whether the two absent references in the commissioning brief
   (`docs/rstest-bdd-users-guide.md` and `docs/ortho-config-users-guide.md`)
   should be supplied or dropped from future briefs.
7. Merge pull requests and authorize any force-push; agents do neither
   without instruction.

## Revision note

- 2026-12-11: initial draft from reconnaissance at `36bc0df`. Established the
  blocked status, the prerequisite gate, and the test-only design.
- 2026-12-11: design review applied. The tick invariant now accounts for
  Bevy's zero-delta first update and names `FixedTimesteps(1)`; the scenarios'
  update counts changed accordingly. The drive assumption now forbids a
  test-side overwrite, and `INV-refine` ties the validator's final state to the
  runtime's. `INV-capture-total` became the exact-content `INV-capture-exact`
  with a by-construction generator and a second seeded fault. Unhappy-path
  tests, error-returning steps, and `pub(crate)` items were specified. The
  trace snapshot, the determinism equality, the round-trip lemma, and the tick
  property test were removed or replaced (`D8`, `D9`). Assumptions were added
  for the root `bevy` dependency, plugin build-time insertion, and headless
  installation. `EP-M0` now ends in a confirmed plan revision. Gate loops no
  longer hide failures, counting commands sum net lines, and absent reference
  documents are recorded. Remaining scope is unchanged: nothing is executable
  until the maintainer approves and `EP-M0` passes.
