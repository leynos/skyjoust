# Add the Skyjoust smoke profile once runtime resources exist (0.1.4)

Status: DRAFT — BLOCKED ON PREREQUISITE `1.3.1`; AWAITING MAINTAINER APPROVAL

Approval gate: not satisfied. Implementation must not begin until the
maintainer approves this plan explicitly and the prerequisite gate `EP-M0`
passes. Approval of the plan does not waive `EP-M0`.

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
   `crates/skyjoust_stateright_validator`, accepts through `validate_trace`.

A "profile" is a type implementing the harness trait `BevyProfile`; it is the
single place where game-specific plugins and resources are added to the test
app. A "trace" is an ordered list of `SkyAction` values, serialized as a JSON
array, that the validator replays against its model of legal game flow.

The observable outcome is:

```plaintext
cargo --config tools/dev-fast/config.toml nextest run -p skyjoust --test skyjoust_smoke
```

passing, with the scenario `Boot reaches Title and exports a validator trace`
failing before the profile exists and passing afterwards, while
`cargo tree -p rstest-bdd-harness-bevy -e normal,dev` still names no Skyjoust
crate and `git diff origin/main -- crates/rstest-bdd-harness-bevy` is empty.

Existing behaviour is preserved: no harness API changes, no validator changes,
and no runtime behaviour changes. This work closes the deferred decision in
`docs/rstest-bdd-harness-bevy-design.md` §8 about where the Skyjoust profile
lives and what it installs.

**This plan cannot be executed today.** The prerequisite roadmap task `1.3.1`
is unchecked and nothing in the tree implements it; see `GAP-prereq`. The plan
is written now so that the profile's obligations constrain how `1.3.1` exposes
its resources, and so that implementation can start as soon as `EP-M0` passes.

## Constraints

- `C1`. Do not modify any path under `crates/rstest-bdd-harness-bevy/`. The
  harness crate must not gain a dependency on `skyjoust`,
  `skyjoust-stateright-validator`, or `lille`, directly or transitively (ADR
  009; harness design §§11 and 12).
- `C2`. Do not modify `crates/skyjoust_stateright_validator/` source, traces,
  snapshots, or `spec/validator_contract.yaml`. The validator is consumed
  through its existing public API only: `SkyAction`, `SkyjoustInteractionModel`,
  `TraceValidation`, `TraceFailure`, and `validate_trace`.
- `C3`. Do not implement, replace, or pre-empt roadmap tasks `1.2.1`, `1.2.2`,
  `1.3.1`, `1.3.2`, `1.3.3`, or `1.3.4`. In particular this plan adds no
  production state resource, no event bus, no graph action queue, and no
  production trace exporter. A checked or superseded task is not permission to
  repeat it.
- `C4`. The runtime's normal dependency graph must not gain the harness or the
  validator because of this work: `cargo tree -p skyjoust -e normal` must list
  neither `rstest-bdd-harness-bevy` nor `skyjoust-stateright-validator` unless
  a prerequisite task already put it there (record that at `EP-M0`).
- `C5`. All profile, capture, and step code is test-only and lives in the root
  package's `tests/` tree (decision `D2`). No new workspace member and no new
  public runtime API are authorized.
- `C6`. Authorized development dependencies for the root package `skyjoust`,
  all in `[dev-dependencies]` with caret requirements matching the versions the
  workspace already resolves: `rstest-bdd-harness-bevy` (path),
  `rstest-bdd-harness = "0.6.0"`, `rstest-bdd = "0.6.0"`,
  `rstest-bdd-macros = "0.6.0"`, `skyjoust-stateright-validator` (path),
  `serde_json = "1"`, `googletest = "0.14.3"`, `pretty_assertions = "1"`,
  `insta = "1"`, and `proptest = "1"`. `rstest = "0.29"` is already present.
  `bevy` is reached through the harness re-export
  `rstest_bdd_harness_bevy::bevy` unless `1.2.2` already made it a root
  dependency. Any other dependency triggers the `Dependencies` tolerance.
- `C7`. The lockfile must continue to resolve exactly one `bevy` version. A
  second Bevy in `Cargo.lock` is a stop condition, not something to patch
  around.
- `C8`. Repository rules in `AGENTS.md` apply: no file over 400 lines; every
  module starts with a `//!` comment; every `assert!` family macro carries a
  message; no `expect`/`unwrap` outside `#[test]` or `#[cfg(test)]` code; no
  lint suppression except item-scoped `#[expect(..., reason = "...")]`; no
  environment access; comments and prose in en-GB-oxendict spelling; Clippy
  thresholds in `clippy.toml` (4 arguments, 70 lines, nesting 4) and Whitaker
  complexity 9 in `dylint.toml`.
- `C9`. Scenario code must not read wall-clock time or depend on it. One
  `scenario.update()` must advance the simulation by a fixed, known amount
  (`INV-tick`).
- `C10`. Completed ExecPlans under `docs/execplans/` are historical and must
  not be edited. `docs/roadmap.md` item `0.1.4` stays unchecked until every
  acceptance item in this plan has passing evidence.
- `C11`. No formal-proof scaffolding: do not add `assume`, `admit`, trusted or
  external proof bodies, a `verus/` tree, `tools/verus`, `tools/kani`, or
  Makefile proof targets under this plan (decision `D5`).
- `C12`. Implementation begins only after explicit maintainer approval and a
  passing `EP-M0`.

## Tolerances (exception triggers)

Comparison base: the merge base of the implementation branch with `origin/main`
at the time `EP-M0` passes (record the commit in `Progress`). All limits
measure net lines (additions minus deletions) and are enforced independently.
This ExecPlan file is excluded from every count, as is `Cargo.lock` (generated)
and any `*.snap` file's `insta` header lines.

Counting commands, run from the repository root:

```sh
BASE="$(git merge-base HEAD origin/main)"
git diff --numstat "$BASE" -- 'tests/skyjoust_smoke*' 'tests/features' 'tests/snapshots' \
  ':(exclude)*.snap'
git diff --numstat "$BASE" -- Cargo.toml .config/nextest.toml
git diff --numstat "$BASE" -- docs ':(exclude)docs/execplans' README.md
git diff --name-only "$BASE" -- ':(exclude)docs/execplans' ':(exclude)Cargo.lock'
```

Classification: Rust sources, Gherkin feature files, and snapshot bodies under
`tests/` are code; `Cargo.toml` and `.config/nextest.toml` are configuration;
Markdown under `docs/` and `README.md` is documentation.

Historical evidence. The three comparable harness plans all overran their first
budgets. `0.1.1` raised its path limit from 22 to 24, 33, then 34. `0.1.2` was
raised from 32 paths and 2,000 lines to 80 paths and 10,000 lines (final 57
paths, 8,730 lines). `0.1.3` budgeted 1,000 code lines across 18 paths and
finished at 3,675 lines across 23 paths, approved after the fact. The causes
were test fixtures and review-mandated hardening, not scope growth. Those plans
built a reusable public API with process-level and compile-time tests; this
plan adds one test-only consumer with no public API, so it is materially
smaller, but the same review pressure applies. The bottom-up estimate is about
800 code lines (profile 100, capture 150, steps 150, test root 50, capture unit
tests 200, property test 100, feature and snapshot 50). The limit below is
roughly double that estimate so that review hardening fits without a mid-flight
increase.

- Files: more than 16 changed non-ExecPlan paths (excluding `Cargo.lock`).
- Code: more than 1,600 net lines.
- Configuration: more than 40 net lines or more than 2 paths.
- Documentation: more than 250 net lines or more than 6 paths.
- Interface: any change to a `pub` item of the harness crate, the validator
  crate, or the runtime modules delivered by `1.2.x`/`1.3.1`.
- Dependencies: any dependency outside `C6`, any non-dev dependency, or a
  version that does not match what the workspace already resolves.
- Architecture: any need to place Skyjoust code in the harness crate, add a
  workspace member, add a runtime `testing` module or feature, or add
  production trace capture.
- Prerequisite: any `ASSUME-131-*` assumption in `Conformance basis` found
  false at `EP-M0`.
- Iterations: a focused test still failing after 3 fix attempts for the same
  cause.
- Time: any milestone exceeding 4 working hours excluding queued compile time.
- Ambiguity: more than one valid reading of what `1.3.1` delivered that
  changes which resources or transitions the scenario asserts.

On any trigger: stop, record the situation and options in `Decision log`, set
the status to `BLOCKED`, and wait for direction.

## Risks

- `R1`. The prerequisite never lands in the assumed shape. Severity: high.
  Likelihood: high. `1.3.1` may deliver differently named resources, no plugin,
  or no library target. Mitigation: `EP-M0` records the real interface and
  stops on any falsified assumption; this plan names resources only through
  `ASSUME-131-*` identifiers.
- `R2`. `1.3.1` defines resources but no way to drive a transition. Severity:
  high. Likelihood: medium. The roadmap gives transitions to `1.3.2`.
  Mitigation: decision `D3` has the scenario step perform the one `Boot` to
  `Title` transition through whatever public mutation `1.3.1` exposes; if no
  public mutation exists, stop and ask whether to wait for `1.3.2`.
- `R3`. Fixed ticks are wall-clock driven under the harness. Severity: high.
  Likelihood: medium. Bevy 0.20.1 runs `RunFixedMainLoop` zero to many times
  per update depending on elapsed time, and the harness's `MinimalPlugins` line
  uses the `std` time source. Mitigation: `INV-tick` and its test; the profile
  must pin time advancement using the mechanism `1.2.2` provides.
- `R4`. Overlap with `1.3.3`. Severity: medium. Likelihood: high. A test-side
  capture could be mistaken for, or grow into, the production exporter.
  Mitigation: `C3`, decision `D4`, a single-region mapping with an explicit
  unmapped-change failure, and a documented hand-over note for `1.3.3`.
- `R5`. Validator and state graph drift. Severity: medium. Likelihood: medium.
  The validator's `app` dimension omits `Options`, `VersusSetup`, and
  `FatalError`, which the state graph declares. Mitigation: the smoke path uses
  only `Boot`, `Title`, and `AssetsLoaded`, which both agree on; the drift is
  recorded, not fixed here.
- `R6`. Shared test support triggers `dead_code` across test binaries.
  Severity: low. Likelihood: medium. Mitigation: one test binary only
  (`tests/skyjoust_smoke.rs`); promotion to shared support is deferred (`D2`).
- `R7`. Compile cost. Severity: low. Likelihood: medium. The root package
  gains Bevy in its test graph. Mitigation: no new Bevy features; record warm
  `make test` wall time at `EP-M3` and compare with the pre-change baseline.
- `R8`. A vacuous pass. Severity: high. Likelihood: medium. An empty trace
  validates trivially. Mitigation: `INV-nonempty`, the negative controls in
  `Verification plan`, and the seeded faults in `EP-M2`.

## Progress

- [x] (2026-12-11 13:51Z) Reconnaissance on `origin/main` at `36bc0df`, with
  a three-agent Wyvern team, and initial draft.
- [ ] Design review by the community-of-experts team applied.
- [ ] Plan approved by the maintainer.
- [ ] `EP-M0` prerequisite gate passed and assumptions recorded.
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
- Observation: the harness design sketch names
  `skyjoust::testing::SkyjoustRuntimeTestPlugin`, which does not exist and is
  not promised by any roadmap task. Evidence:
  `docs/rstest-bdd-harness-bevy-design.md` §8. Impact: treated as illustrative;
  `EP-M3` replaces the sketch with the delivered shape.
- Observation: no document maps state graph events to `SkyAction` names, and
  no document says where runtime trace capture lives. Evidence: searches of
  `docs/` and the validator crate at `36bc0df`. Impact: decision `D4` keeps the
  mapping to one transition and test-only.
- Observation: `docs/roadmap.md` carries stale text unrelated to this task
  (for example the ADR count in its introduction and Bevy `0.19.1` wording under
  `0.1.1`), and `docs/contents.md` omits ADR 008. Evidence: Wyvern
  reconnaissance at `36bc0df`. Impact: out of scope; reported to the maintainer
  for roadmap grooming.

## Decision log

- `D1`. Decision: write the plan now, in a blocked state, with an explicit
  prerequisite gate `EP-M0`, instead of declining to plan or planning to
  implement `1.3.1` here. Rationale: the maintainer asked for a plan; the
  profile's needs (`ASSUME-131-*`) are useful input to `1.3.1`; implementing
  the prerequisite here would repeat another task and break `C3`. Rejected:
  bundling a minimal `1.3.1` into this plan. Date/Author: 2026-12-11, planning
  agent. Maintainer confirmation required.
- `D2`. Decision: `SkyjoustBevyProfile`, the alias `SkyjoustBddHarness`, and
  the capture code live under `tests/skyjoust_smoke/` in the root package, as
  one integration test binary. Rationale: this keeps the harness and validator
  in `[dev-dependencies]` (`C4`), needs no new crate (ADR 002 allows extraction
  only on proven reuse), and adds no public runtime API. Rejected: a
  `skyjoust::testing` module behind a feature (adds a public surface and puts
  the harness in the normal graph); a new `skyjoust-bevy-profile` crate
  (premature; needs an ADR). Migration path: when a second scenario binary
  needs the profile, promote the module to shared test support or a
  feature-gated module through a new decision, and an ADR if a crate or public
  API results. Date/Author: 2026-12-11, planning agent. Maintainer confirmation
  required.
- `D3`. Decision: the smoke path is the single transition `Boot` to `Title`,
  exported as the one-element trace `["AssetsLoaded"]`. Rationale: it is the
  shortest non-empty trace the validator accepts from its default state, both
  the state graph and the validator contract define it, and it needs no
  gameplay, event bus, or match setup. Rejected: the full `AssetsLoaded` to
  `CommitRewards` path, which is roadmap task `1.3.3`. Date/Author: 2026-12-11,
  planning agent.
- `D4`. Decision: trace capture in this task is a test-only observer installed
  by the profile. It samples the app runtime region once per update, in Bevy's
  `Last` schedule, compares it with the previous sample by value, and records
  either a mapped `SkyAction` or an explicit unmapped-change record. Rationale:
  the roadmap asks the profile to assert "validator trace capture" before the
  production exporter (`1.3.3`) exists. Value comparison avoids depending on
  Bevy change-detection semantics. An explicit unmapped record preserves the
  failure instead of silently dropping it. Rejected: adding capture to the
  runtime (pre-empts `1.3.3`); asserting a hand-written trace (proves nothing
  about the app). Hand-over: when `1.3.3` lands, its plan should switch this
  scenario to the production exporter and delete the observer. Date/Author:
  2026-12-11, planning agent. Maintainer confirmation required.
- `D5`. Decision: no Verus proof and no Kani harness in this task.
  Rationale: see `Formal verification decision`. Recorded here because tool
  availability (`prover-tools` and `cargo-kani` are installed on the host; the
  repository pins neither) is not a justification either way. Date/Author:
  2026-12-11, planning agent.
- `D6`. Decision: no ADR is planned. The profile location and capture scope
  are recorded in `docs/rstest-bdd-harness-bevy-design.md` §8 and
  `docs/developers-guide.md`. Rationale: `D2` adds no crate, public API, or
  dependency direction that ADR 002 or ADR 009 do not already cover. If the
  maintainer selects a rejected option in `D2`, ADR `0012` becomes mandatory
  before code. Date/Author: 2026-12-11, planning agent.
- `D7`. Decision: `docs/users-guide.md` is not changed.
  Rationale: the work changes no application behaviour and no harness API; the
  guide's §4 documents the harness for downstream users and stays accurate.
  Revisit if `EP-M3` finds a stale statement. Date/Author: 2026-12-11, planning
  agent.

## Outcomes & retrospective

Not started. Complete this section at each milestone and at closure, comparing
the result against `Purpose / big picture`, and reconcile every discovery with
the artefacts in `Conformance basis` before marking the plan complete.

## Context and orientation

Inspected base: `origin/main` at `36bc0df2ea0d723033894e9aa84c97cfde626571`.
Line numbers below are indicative; relocate symbols with the CodeGraph
`codegraph_symbol_search` tool or `git grep -n '<symbol>'`.

Workspace. The root `Cargo.toml` declares the package `skyjoust` (binary only,
`src/main.rs`, no `[dependencies]`) and the members
`crates/rstest-bdd-harness-bevy`, `crates/rstest-bdd-harness-bevy/test-macros`,
`crates/skyjoust_stateright_validator`, and `crates/skyjoust_test_macros`. Root
`tests/` holds build and CI contract tests only (for example
`tests/nextest_policy.rs` and `tests/makefile_contract.rs`, which parse
`.config/nextest.toml`, the Makefile, and CI workflows and fail if those files
change shape).

Harness crate (`crates/rstest-bdd-harness-bevy`, Bevy `0.20.0` requirement,
`0.20.1` locked, `default-features = false`, `features = ["std"]`). The public
items this plan consumes are, in `src/context.rs`, `src/profile.rs`,
`src/harness.rs`, and `src/policy.rs`:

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
pub fn add_minimal_plugins(app: &mut App);
```

The crate re-exports `bevy`, `tracing`, `HarnessResult`, `HarnessError`, and
`ScenarioMetadata`. The pattern to copy is
`crates/rstest-bdd-harness-bevy/tests/headless_scenario.rs`: a
`#[scenario(path = "...", index = N, harness = Alias, attributes = BevyAttributePolicy)]`
binding over a type alias, with steps in a sibling module reached through
`#[path = "..."]`, and steps taking
`#[from(rstest_bdd_harness_context)] scenario: &BevyScenario`. A scenario crate
using a third-party harness must keep a direct development dependency on
`rstest-bdd-harness` (harness design §7). Feature paths in `#[scenario]` are
relative to the package root. `tests/extraction_boundary.rs` in the harness
crate fails if its manifest names `skyjoust`, `skyjoust-stateright-validator`,
or `lille`.

Validator crate (`crates/skyjoust_stateright_validator`, no Bevy dependency).
`src/trace.rs` defines:

```rust
pub fn validate_trace<I>(model: &SkyjoustInteractionModel, trace: I) -> TraceValidation
where I: IntoIterator<Item = SkyAction>;
pub struct TraceValidation { pub ok: bool, pub final_state: SkyState, pub failure: Option<TraceFailure> }
pub struct TraceFailure { pub step_index: usize, pub action: SkyAction, pub reason: String }
```

Replay starts from `SkyState::default()`. `SkyAction` has 46 variants; unit
variants serialize as JSON strings, so the smoke trace is the text
`["AssetsLoaded"]`. An illegal action yields the reason
`action was not legal from the current state`. The command-line form is
`cargo run -p skyjoust-stateright-validator --bin validate_trace < trace.json`,
which exits 2 on failure.

State graph. `docs/skyjoust-state-graphs.yaml` `root_parallel` lists eight
regions with these initial states: `app_runtime` `Boot`, `warfront` `Inactive`,
`match_lifecycle` `Inactive`, `ceremony_events` `Dormant`, `objectives`
(parallel: `keeps` `Intact`, `outposts` `Neutral`, `shrines` `Dormant`,
`supply_routes` `Secure`, `hostages` `Caged`), `player_actor` (one per rider),
`scoring` `Closed`, and `rewards` `Dormant`. In `app_runtime`, `Boot` moves to
`Title` on `ASSETS_LOADED`. `execution_model` fixes the tick at 120 Hz and
forbids wall-clock reads in actions. `docs/skyjoust-technical-design.md` §6,
Table 3, proposes one resource per region (`AppRuntimeState`,
`WarfrontGraphState`, `MatchLifecycleState`, `CeremonyState`, `ObjectiveState`,
`ScoreLedger`, `RewardLedger`), each with a current node path, activation
state, and last processed tick. Roadmap `1.3.1` names seven owners: app
runtime, match lifecycle, ceremony, objectives, scoring, rewards, and Warfront;
`player_actor` is not in its list. ADR 002 places these in the runtime crate's
`stategraphs` module. None of this exists in code today.

Bevy scheduling fact (docs.rs, `bevy` 0.20.1, `bevy::app::Main`): each update
runs `First`, `PreUpdate`, `StateTransition`, `RunFixedMainLoop`, `Update`,
`SpawnScene`, `PostUpdate`, `Last`; the fixed loop runs zero to many times
according to elapsed time. A system in `Last` therefore observes the result of
everything else in the same update.

Gates (Makefile targets, verified at `36bc0df`): `make check-fmt`, `make lint`
(interrogate, `cargo doc`, Clippy, Whitaker when installed), `make typecheck`,
`make test` (nextest plus workspace doctests), `make markdownlint` (runs
`make spelling` first), `make nixie`, `make check-state-graphs`, and
`make all`. There is no `kani`, `verus`, `coverage`, or `mutants` target, and no
`tools/kani` or `tools/verus`. Nextest's default profile terminates a test
after 180 seconds; binaries whose name ends `_ui` run serially in the
`compile-ui` group, so the new test binary must not end in `_ui`.

Documentation and skills to consult while executing:

- `docs/rstest-bdd-harness-bevy-design.md` §§4, 5, 7, 8, 10, 11, and 12.
- `docs/skyjoust-technical-design.md` §§4, 5, 6, 13, and 14.
- `docs/skyjoust-state-graphs-README.md` and `docs/skyjoust-state-graphs.yaml`.
- `docs/adrs/adr-0002-crate-layout-and-public-api.md` and
  `docs/adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md`.
- `docs/developers-guide.md` §§2, 2.1, 6, and 7;
  `docs/repository-layout.md`; `docs/documentation-style-guide.md`.
- `docs/rstest-bdd-users-guide.md`, `docs/rust-testing-with-rstest-fixtures.md`,
  `docs/reliable-testing-in-rust-via-dependency-injection.md`,
  `docs/rust-doctest-dry-guide.md`, and
  `docs/complexity-antipatterns-and-refactoring-strategies.md`.
- `docs/ortho-config-users-guide.md` applies only if the profile needs runtime
  configuration; the smoke profile must use defaults and add no configuration
  loading.
- Skills: `execplans`, `codegraph-mcp` (the only permitted code exploration
  tool for this work), `rust-router`, then `rust-unit-testing`, `proptest`, and
  `nextest` as needed; `rust-verification`, `kani`, and `verus` only if `D5` is
  reopened; `en-gb-oxendict`; `commit-message`; `pr-creation`.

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
  accepts, and the capture cannot silently lose an observed change.
- `REQ-separation`: gameplay, harness, and rendering stay separate; the
  scenario is headless.

Gaps:

- `GAP-prereq`: `1.3.1` (and its chain `1.2.2`, `1.2.1`, `1.1.3`, `1.1.2`) is
  not delivered. Closed only by those tasks, verified by `EP-M0`.
- `GAP-profile`: no downstream profile exists. Closed by `EP-M1`.
- `GAP-capture`: nothing connects runtime state to the validator. Narrowed,
  for one transition and in tests only, by `EP-M2`; closed by `1.3.3`.
- `GAP-docs`: design §8 names a non-existent plugin path. Closed by `EP-M3`.

Assumptions about `1.3.1` and `1.2.2`, each verified at `EP-M0`:

- `ASSUME-131-lib`: the root package has a library target from which
  integration tests can import runtime types.
- `ASSUME-131-resources`: each of the seven owners named by `1.3.1` is a Bevy
  `Resource` type with a public way to read its current state.
- `ASSUME-131-install`: one public plugin or function installs those resources
  in their state graph initial states without a window, renderer, or audio
  device.
- `ASSUME-131-drive`: a public, deterministic way exists to move the app
  runtime region from `Boot` to `Title` (a public transition method, a system
  reacting to an input the test can supply, or a public constructor).
- `ASSUME-122-tick`: a fixed tick counter is readable, and a headless app can
  be configured so one `App::update()` advances it by a fixed, known count
  without reading wall-clock time.
- `ASSUME-bevy-one`: adding the root dev-dependencies keeps one Bevy version
  in `Cargo.lock`.

Trace links:

```plaintext
roadmap 0.1.4 -> REQ-profile-outside -> GAP-profile -> EP-M1, EP-M3 -> EV-boundary
roadmap 0.1.4 -> REQ-resources -> INV-initial -> EP-M1 -> EV-resources
roadmap 0.1.4 -> REQ-explicit-advance -> INV-tick, INV-determinism -> EP-M1, EP-M2 -> EV-tick, EV-determinism
roadmap 0.1.4 -> REQ-trace -> INV-nonempty, INV-capture-total, INV-capture-quiet, L-accept -> EP-M2 -> EV-trace
design §12 -> REQ-separation -> C1, C4 -> EP-M3 -> EV-boundary
roadmap 1.3.1 -> GAP-prereq -> ASSUME-131-*, ASSUME-122-tick -> EP-M0 -> EV-prereq
```

## Verification plan

### Abstract model

The model is defined before any code and independently of Bevy.

Let `S` be the finite set of app runtime states that `1.3.1` delivers, with
`Boot` and `Title` in `S`. A run is a finite sequence of samples
`s0, s1, ..., sn` in `S`, where `s0` is the state after profile configuration
and `si` is the state observed at the end of update `i`. Define the change
positions `C = { i in 1..=n : s(i-1) != si }`.

The mapping `m : S x S -> Option<SkyAction>` is partial and, in this task,
defined for exactly one pair: `m(Boot, Title) = AssetsLoaded`.

The capture is a pair of sequences built by folding over the run: `actions`,
holding `m(s(i-1), si)` for each `i` in `C` where `m` is defined, in increasing
`i`; and `unmapped`, holding `(i, s(i-1), si)` for each `i` in `C` where `m` is
undefined. The export is `Ok(actions)` when `unmapped` is empty and
`Err(unmapped)` otherwise. Preconditions: the profile configured the app and
the observer sampled `s0`. A missing resource is not a state in `S`; it is a
configuration error reported by the profile, never an empty capture.

### Invariants and lemmas

- `INV-initial` (`REQ-resources`): after `configure`, every resource named by
  `ASSUME-131-resources` is present and its state equals the state graph's
  initial state for that region.
- `INV-tick` (`REQ-explicit-advance`): for all `n >= 0`, after
  `update_times(n)` the fixed tick counter has advanced by exactly `n * k`,
  where `k` is the constant recorded at `EP-M0`; with no update call the
  counter does not move.
- `INV-capture-quiet` (`REQ-trace`): if `si == s(i-1)` for an update, that
  update appends nothing to `actions` or `unmapped`.
- `INV-capture-total` (`REQ-trace`): `len(actions) + len(unmapped) == |C|`,
  and entries appear in increasing update order. No observed change is lost and
  none is invented.
- `INV-nonempty` (`REQ-trace`): the smoke scenario's export is `Ok` with
  exactly one action. An empty export fails the scenario.
- `INV-determinism` (`REQ-explicit-advance`): two fresh apps built by the
  profile and driven by the same steps export byte-identical JSON.
- `L-accept` (`REQ-trace`): `validate_trace(default model, [AssetsLoaded])`
  has `ok == true` and `failure == None`. This is a fact about the validator
  that the scenario relies on; it is checked, not assumed.
- `L-roundtrip` (`REQ-trace`): the exported JSON deserializes to the same
  `Vec<SkyAction>` that was captured.

### Axioms (trusted, not verified here)

- `AXIOM-bevy-last`: Bevy 0.20.1 runs the `Last` schedule after `Update` and
  the fixed loop in every `App::update()` (docs.rs, `bevy::app::Main`). The
  observer's placement depends on it. Exercised by `EV-trace`.
- `AXIOM-harness`: `BevyHarness<P>` calls `P::configure` before the first
  step and passes one shared app to every step (harness design §§4 to 6; proven
  by roadmap `0.1.2` and `0.1.3`).
- `AXIOM-validator`: `validate_trace` implements the model in
  `spec/validator_contract.yaml`. Its internal correctness is the validator
  crate's obligation; this task checks only `L-accept` and one rejection.
- `AXIOM-runtime`: the resources from `1.3.1` hold the states they report.
  Their internal transition rules are verified by `1.3.x`, not here.

### Methods per obligation

- Obligation: `INV-initial`.
  Method: one BDD scenario plus an `rstest` table with one case per region.
  Rationale: a finite list of named regions with known initial states. Domain:
  the seven owners from `1.3.1`. Artefact:
  `tests/features/skyjoust_smoke.feature` scenario index 0;
  `tests/skyjoust_smoke/profile_tests.rs`. Evidence (`EV-resources`): red — the
  scenario fails to compile or fails with a missing-resource message before the
  profile installs the runtime plugin; green — it passes. Non-vacuity: a
  control case configures `BareBevyProfile` and asserts the same check reports
  each resource as missing by name.
- Obligation: `INV-tick`.
  Method: `rstest` cases for `n` in 0, 1, 2, and 120, plus one `proptest`
  property over `n` in `0..=240` split into arbitrary batches. Rationale: a
  linear relation over a numeric range; cheap to sample; the harness already
  proves batching additivity for a toy counter, so this checks only that the
  Skyjoust tick source obeys it. Artefact:
  `tests/skyjoust_smoke/tick_tests.rs`. Evidence (`EV-tick`): the property
  passes with at least 64 cases. Non-vacuity: the oracle is the arithmetic
  `n * k`, independent of the code; the generator must produce `n = 0` and
  `n > 1`; a seeded fault that leaves the time source on wall-clock must make
  the `n = 120` case fail or flake, and is reverted.
- Obligation: `INV-capture-quiet` and `INV-capture-total`.
  Method: `proptest` over generated runs, against the pure fold, plus `rstest`
  named cases (no change, one mapped change, one unmapped change, mapped then
  unmapped). Rationale: an invariant over arbitrary state sequences. The
  capture's fold must therefore be a pure function over samples, separate from
  the Bevy system that feeds it; this is the design constraint the invariant
  imposes. Domain: sequences of length `0..=32` over all of `S`. Artefact:
  `tests/skyjoust_smoke/capture_tests.rs`. Evidence: the oracle counts adjacent
  unequal pairs directly from the generated sequence and never calls `m`.
  Non-vacuity: classify generated runs and require that runs with zero changes,
  with only mapped changes, and with an unmapped change all occur; seeded
  fault: make the fold drop unmapped changes and observe the property fail,
  then revert.
- Obligation: `INV-nonempty`, `L-accept`, and `L-roundtrip`.
  Method: the main BDD scenario with `googletest` matchers, one `insta`
  snapshot of the exported JSON, and `pretty_assertions` for the round trip.
  Rationale: one concrete, externally observable outcome. Artefact:
  `tests/features/skyjoust_smoke.feature` scenario index 1;
  `tests/snapshots/skyjoust_smoke__boot_to_title_trace.snap`. Evidence
  (`EV-trace`): red — `Step not found` or an empty-trace assertion failure
  before capture exists; green — `ok == true`, `failure == None`, and the
  snapshot body equals `["AssetsLoaded"]`. Non-vacuity: a second scenario
  advances without driving the transition and must observe an empty export that
  the "exports a validator trace" step rejects; an `rstest` case feeds
  `[CommitRewards]` to `validate_trace` and requires `ok == false` at
  `step_index == 0`, proving the acceptance check can fail.
- Obligation: `INV-determinism`.
  Method: one `rstest` test building two apps and comparing exported JSON.
  Rationale: a single equality over two runs; scheduling nondeterminism is not
  in play because the app is single-threaded under the harness. Artefact:
  `tests/skyjoust_smoke/capture_tests.rs`. Evidence (`EV-determinism`): equal
  strings. Non-vacuity: both exports are asserted non-empty before comparison.
- Obligation: `REQ-profile-outside` and `REQ-separation`.
  Method: command evidence, not a new test. Evidence (`EV-boundary`):
  `git diff --stat "$BASE" -- crates/` prints nothing;
  `cargo tree -p rstest-bdd-harness-bevy -e normal,dev` contains no line
  matching `skyjoust`; `cargo tree -p skyjoust -e normal` contains neither the
  harness nor the validator; the existing `extraction_boundary` test passes.

Proptest handling: use the default seed source, commit any
`proptest-regressions` file a genuine failure produces, and delete regression
files produced by seeded faults before committing.

### Formal verification decision

Neither Verus nor Kani is warranted.

The only repository-owned logic with an invariant is the capture fold: a single
pass over a sequence with a one-entry lookup. `INV-capture-total` is a counting
property that a reader can check by inspection, and the fold is test-only code
that `1.3.3` is expected to delete. A Verus proof would need a separate model
of a function that already is its own model, would establish nothing about the
Bevy system that feeds it, and would bring a prover pin, Makefile target, and
CI job into a repository that has none, for code with a planned short life.
Kani's bounded exploration adds nothing over the property test for a loop with
no arithmetic, no `unsafe`, and no dispatch.

The contractual business logic near this task — legal ordering of lifecycle,
score, and reward actions — belongs to the validator, which already explores it
exhaustively within bounds through Stateright, and to `1.3.2` to `1.3.4`. Those
tasks, not this one, are where an unbounded ordering proof could earn its cost.
If `1.3.2` introduces a deterministic command-ordering kernel, its plan should
take the proof-sketch-first approach; this plan records that recommendation and
nothing more.

Everything else here is integration plumbing and is covered by executable
tests. The relationship is therefore simple: there is no proof, tests carry the
whole obligation, and the residual gap is that sampled sequences up to length
32 stand in for all sequences.

### Suggested BDD features

Adopted for this plan. Feature file: `tests/features/skyjoust_smoke.feature`.
The runner is the focused command in `Concrete steps`.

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
    And the application advances 1 time
    Then the app runtime state is "Title"
    And the fixed tick counter has advanced by 1 update
    And the exported trace is accepted by the validator
    And the exported trace is ["AssetsLoaded"]

  Scenario: Advancing without a transition captures nothing
    Given a Skyjoust headless application
    When the application advances 3 times
    Then the app runtime state is "Boot"
    And the captured validator trace is empty
```

Scenario 0 discharges `INV-initial` (`EP-M1`). Scenario 1 discharges
`INV-nonempty`, `L-accept`, and `L-roundtrip` (`EP-M2`) and is the roadmap's
"one headless scenario". Scenario 2 is the boundary case for
`INV-capture-quiet`. The unmapped-change failure is covered at unit level
because driving an unmapped transition through the app depends on what `1.3.1`
exposes; add a fourth scenario only if `EP-M0` shows a second public transition.

## Plan of work

### `EP-M0` prerequisite gate (no code)

Question: does the tree now satisfy every `ASSUME-*` item? This milestone
writes nothing except this plan's `Progress`, `Surprises & discoveries`, and
`Artefacts and notes`.

Confirm that `docs/roadmap.md` shows `1.3.1` (and `1.2.2`) checked and merged to
`origin/main`. Rebase or recreate the implementation branch on that
`origin/main`. Using CodeGraph only, find the delivered resource types, their
installing plugin or function, the app runtime state type and its variants, the
public way to drive `Boot` to `Title`, and the fixed tick counter. Record the
exact paths and signatures in `Artefacts and notes`, record `k` for `INV-tick`,
and record the baseline `cargo tree -p skyjoust -e normal`.

Go: every assumption holds; replace each `ASSUME-*` reference in this plan with
the concrete symbol and continue. No-go: any assumption is false; stop under the
`Prerequisite` tolerance and present options (wait for a later task, narrow
the scenario, or revise `D2` to `D4`).

### `EP-M1` profile installs and exposes the state graph resources

Assigned: `REQ-profile-outside`, `REQ-resources`, `GAP-profile`, `INV-initial`,
`INV-tick`.

Add the development dependencies from `C6` to the root `Cargo.toml`. Create
`tests/features/skyjoust_smoke.feature` with scenario 0 only, and
`tests/skyjoust_smoke.rs` as the test root with the `#[scenario]` binding and
`#[path]` module declarations. Red: run the focused command and observe the
missing step or missing profile failure.

Create `tests/skyjoust_smoke/profile.rs` with `SkyjoustBevyProfile`, whose
`configure` calls `add_minimal_plugins`, pins time advancement as recorded at
`EP-M0`, and installs the runtime's state graph plugin; and the alias
`SkyjoustBddHarness`. `configure` returns a `HarnessError` rather than
panicking if installation fails. Create `tests/skyjoust_smoke/steps.rs` with the
`Given` step and the initial-state `Then` step, reading resources through
`scenario.with_world`. A missing resource must produce an assertion message
naming the region. Add `profile_tests.rs` (per-region table and the
`BareBevyProfile` control) and `tick_tests.rs`. The "trace is empty" step in
scenario 0 is added in `EP-M2`; until then scenario 0 omits that line.

Green: the focused command passes. Refactor, then run the full gates.

### `EP-M2` explicit advance exports a validator-accepted trace

Assigned: `REQ-explicit-advance`, `REQ-trace`, `GAP-capture`,
`INV-capture-quiet`, `INV-capture-total`, `INV-nonempty`, `INV-determinism`,
`L-accept`, `L-roundtrip`.

Write `capture_tests.rs` first, against the pure fold's intended signature, and
observe it fail to compile (red). Create `tests/skyjoust_smoke/capture.rs`
with: the pure mapping and fold; a `Resource` holding the previous sample,
`actions`, and `unmapped`; the observer system; a function that the profile
calls to install the observer in `Last` and take the first sample; and an
export function returning the JSON text or the unmapped records. Extend the
profile to install it. Add scenarios 1 and 2 and their steps, the snapshot, and
the validator acceptance and rejection checks.

Run the two seeded faults from `Verification plan`, record their failing output
in `Artefacts and notes`, and revert them. Green, refactor, full gates.

### `EP-M3` documentation, boundary evidence, and delivery closure

Assigned: `REQ-separation`, `GAP-docs`, `EV-boundary`.

Update `docs/rstest-bdd-harness-bevy-design.md` §8 to show the delivered
profile and its location, replacing the `skyjoust::testing` sketch, and §10 to
record that the Skyjoust smoke coverage exists and what it does not cover. Add
a subsection to `docs/developers-guide.md` §2 describing the Skyjoust profile:
where it lives, what it installs, the reuse policy from `D2` (ownership,
permitted call sites, when to promote it), the capture's test-only scope, and
the hand-over to `1.3.3`. Update `docs/repository-layout.md` for the new
`tests/` paths and `docs/contents.md` if any document is added. Do not change
`docs/users-guide.md` (`D7`) unless a stale statement is found.

Collect `EV-boundary`. Run every gate. Only then tick `0.1.4` in
`docs/roadmap.md` with a short pointer to this plan, set this plan's status,
and complete `Outcomes & retrospective`.

## Milestones and plateaus

- `EP-M0`. Outcome: assumptions verified, nothing changed. Evidence:
  `EV-prereq` (recorded symbols and roadmap state). Conformance: `C3` and `C12`
  hold; no interface, dependency, or trust-boundary change. Recovery: none
  needed. Remaining gaps: all implementation. Compatibility: none.
- `EP-M1`. Outcome: the profile exists and one scenario proves the resources
  and tick behaviour. Evidence: `EV-resources`, `EV-tick`. Conformance:
  requirements `REQ-profile-outside` and `REQ-resources` met; design §8
  followed; `ASSUME-*` still true; only `C6` dependencies added; no trust or
  persisted-format change; trace links current. Recovery: revert the
  milestone's commits; nothing outside `tests/`, `Cargo.toml`, and `Cargo.lock`
  changed. Remaining gaps: trace capture, documentation. Compatibility: none.
- `EP-M2`. Outcome: the roadmap's success scenario passes. Evidence:
  `EV-trace`, `EV-determinism`, and the seeded-fault transcripts. Conformance:
  `REQ-explicit-advance` and `REQ-trace` met; `C3` holds (no production
  capture); no new dependency. Recovery: revert the milestone's commits to
  return to the `EP-M1` plateau. Remaining gaps: documentation. Compatibility:
  none.
- `EP-M3`. Outcome: documents match the tree and the roadmap item is ticked.
  Evidence: `EV-boundary` and the full gate logs. Conformance: all requirements
  met; `GAP-docs` closed; upstream artefacts reconciled. Recovery:
  documentation commits revert independently. Remaining gaps: production capture
  (`1.3.3`). Compatibility: none.

No compatibility layer is planned or permitted: every surface here is test-only
and pre-1.0.

## Concrete steps

Run everything from the repository root. Gates run sequentially, never in
parallel, and never with an isolated Cargo cache. Prefer delegating full gate
runs to the `scrutineer` agent. A queued build is not a hung build; check
`build-limits-status` instead of restarting.

`EP-M0`:

```sh
git fetch origin
grep -n -A3 '1\.3\.1\.\|1\.2\.2\.' docs/roadmap.md
cargo --config tools/dev-fast/config.toml tree -p skyjoust -e normal
```

Expected: both items show `[x]`; the tree output is saved as the baseline.

Focused loop for `EP-M1` and `EP-M2`:

```sh
set -o pipefail
cargo --config tools/dev-fast/config.toml nextest run -p skyjoust --test skyjoust_smoke \
  2>&1 | tee "/tmp/smoke-$(get-project)-$(git branch --show-current).out"
```

Red for `EP-M1`: a compile error naming `SkyjoustBddHarness`, or a
`Step not found` failure. Green: scenario 0 and the unit tests pass. Red for
`EP-M2`: `capture_tests` fails to compile, then scenario 1 fails on the empty
trace. Green: all three scenarios and all unit and property tests pass.

Snapshot review (never accept blindly):

```sh
cargo --config tools/dev-fast/config.toml insta test -p skyjoust --test skyjoust_smoke --review
```

If `cargo-insta` is not installed, run the focused command with
`INSTA_UPDATE=new`, inspect the `.snap.new` file by eye, and rename it.

Gate sequence for every code commit:

```sh
set -o pipefail
for gate in check-fmt lint typecheck test; do
  make "$gate" 2>&1 | tee "/tmp/${gate}-$(get-project)-$(git branch --show-current).out" || break
done
```

Additional gates for `EP-M3` and any documentation commit:

```sh
set -o pipefail
make fmt
for gate in markdownlint nixie check-state-graphs; do
  make "$gate" 2>&1 | tee "/tmp/${gate}-$(get-project)-$(git branch --show-current).out" || break
done
git diff --check
```

Boundary evidence for `EP-M3`:

```sh
BASE="$(git merge-base HEAD origin/main)"
git diff --stat "$BASE" -- crates/
cargo --config tools/dev-fast/config.toml tree -p rstest-bdd-harness-bevy -e normal,dev | grep -i skyjoust
cargo --config tools/dev-fast/config.toml tree -p skyjoust -e normal | grep -E 'rstest-bdd-harness-bevy|skyjoust-stateright-validator'
```

Expected: the first command prints nothing; both `grep` commands exit 1 with no
output. Record the exit codes, not just the absence of text.

## Validation and acceptance

The work is done when all of the following hold on one commit:

- Tests: `make test` passes; the three scenarios in
  `tests/features/skyjoust_smoke.feature` and the tests in
  `tests/skyjoust_smoke/` pass; each was observed failing first for the stated
  reason, with the red and green transcripts recorded in `Artefacts and notes`.
- Verification: `INV-initial`, `INV-tick`, `INV-capture-quiet`,
  `INV-capture-total`, `INV-nonempty`, `INV-determinism`, `L-accept`, and
  `L-roundtrip` are discharged by the artefacts named in `Verification plan`,
  with both seeded faults observed failing and reverted. No proof is required
  (`D5`).
- Lint and types: `make check-fmt`, `make lint`, and `make typecheck` pass
  with no new suppression.
- Documentation: `make markdownlint`, `make nixie`, and
  `make check-state-graphs` pass.
- Boundary: `EV-boundary` commands give the expected results.
- Performance: warm `make test` wall time is recorded before and after; an
  increase of more than five minutes is reported to the maintainer, not
  silently accepted.
- Security: no new trust boundary, network access, filesystem write outside
  `insta`'s snapshot directory, or environment read.

Human-only, optional check (not a repository gate): from the repository root,

```sh
printf '["AssetsLoaded"]\n' | cargo run -p skyjoust-stateright-validator --bin validate_trace; echo "exit=$?"
```

Expected: pretty-printed JSON with `"ok": true` and `exit=0`. This confirms by
hand that the snapshot text is what the command-line validator accepts.

No interactive or rendered runtime check is warranted: the work adds no window,
renderer, input, or audio behaviour, and the headless scenario is itself the
runtime smoke case. No proof command applies.

## Idempotence and recovery

Every step is repeatable. Test runs write only under `target/` and, for a new
or changed snapshot, a `.snap.new` file beside the snapshot; delete stray
`.snap.new` files before committing. Seeded faults are applied and reverted with
`git diff` and `git checkout -- <file>` on the single file touched, and
`git status --short` must be clean before the next step. Each milestone is a
small series of commits that reverts cleanly with `git revert`; no milestone
changes persisted data, CI configuration, or a public interface. If the
prerequisite lands in a different shape mid-flight, return to `EP-M0`; do not
adapt silently.

## Artefacts and notes

Reconnaissance, 2026-12-11, `origin/main` at `36bc0df`:

```plaintext
docs/roadmap.md: [x] 0.1.3   [ ] 0.1.4   [ ] 1.2.2   [ ] 1.3.1
src/: main.rs only (greeting stub, no library target)
bevy: crates/rstest-bdd-harness-bevy only; Cargo.lock resolves 0.20.1
validator: validate_trace(&SkyjoustInteractionModel, impl IntoIterator<Item = SkyAction>) -> TraceValidation
tools/: dev-fast only; no Kani harness, Verus proof, or prover pin in the tree
```

Tooling fallbacks recorded during planning: the `codegraph-mcp`, `kani`,
`rust-router`, `verus`, `execplans`, and `firecrawl-mcp` skills all loaded; no
fallback was needed. Firecrawl resolved one gap (Bevy 0.20.1 schedule order,
from docs.rs).

`EP-M0` symbols, red and green transcripts, seeded-fault transcripts, and
boundary evidence are to be added here as they are obtained.

## Interfaces and dependencies

No public interface is added. At the end of `EP-M2` these test-only items
exist; names of runtime types are placeholders until `EP-M0`.

In `tests/skyjoust_smoke/profile.rs`:

```rust
/// Profile that installs Skyjoust's state graph resources and trace capture.
pub enum SkyjoustBevyProfile {}

impl BevyProfile for SkyjoustBevyProfile {
    fn configure(app: &mut App, metadata: &ScenarioMetadata) -> HarnessResult<()>;
}

/// Harness alias selected by `#[scenario(harness = SkyjoustBddHarness)]`.
pub type SkyjoustBddHarness = BevyHarness<SkyjoustBevyProfile>;
```

In `tests/skyjoust_smoke/capture.rs` (`AppState` stands for the delivered app
runtime state type):

```rust
/// A change the capture has no validator action for.
pub struct UnmappedChange { pub update: u32, pub from: AppState, pub to: AppState }

/// Pure mapping; defined for (Boot, Title) only in this task.
pub fn action_for(from: AppState, to: AppState) -> Option<SkyAction>;

/// Pure fold state: previous sample plus the two output sequences.
pub struct TraceCapture { /* previous, actions, unmapped, updates */ }
impl TraceCapture {
    pub fn starting_at(initial: AppState) -> Self;
    pub fn observe(&mut self, sample: AppState);
    pub fn export(&self) -> Result<Vec<SkyAction>, Vec<UnmappedChange>>;
}

/// Installs the capture resource and the `Last`-schedule observer.
pub fn install_trace_capture(app: &mut App) -> HarnessResult<()>;
```

`TraceCapture` is plain data with no Bevy types in its methods, so the property
tests exercise it without an `App`; a thin `Resource` wrapper and a one-line
system feed it. `observe` is a command and `export` a query, keeping
command/query separation.

Reuse policy: this module is owned by the `skyjoust_smoke` test binary and has
no other permitted caller. The harness crate must never import it. Production
code must never import it. A second scenario binary that needs the profile
triggers the promotion decision in `D2`; a need for more mapped transitions
means `1.3.3` is due and the capture should be replaced, not extended.

Dependencies: exactly those in `C6`, all development-only, at versions the
workspace already resolves.

## Out of scope

- Delivering or altering `1.1.2`, `1.1.3`, `1.2.1`, `1.2.2`, `1.3.1`, `1.3.2`,
  `1.3.3`, or `1.3.4`, including any production trace exporter or event bus.
- Any change to the harness crate, the validator crate, or
  `spec/validator_contract.yaml`, including the recorded state-list drift.
- Rendering, windowing, input, audio, or an interactive smoke run.
- `player_actor` resources, which `1.3.1` does not list.
- Roadmap `0.1.5` (adoption, validation, and extraction documentation) and
  harness extraction to its own repository.
- Roadmap grooming for the stale text noted in `Surprises & discoveries`.
- Adding Kani, Verus, coverage, or mutation-testing infrastructure.

## Owner-only decisions and actions

The maintainer alone must:

1. Approve or amend this plan. Exact action: reply on the planning pull
   request or in the session with "approved" or with requested revisions.
   Expected result: the status line changes to `APPROVED`, still blocked on
   `EP-M0`.
2. Confirm `D1` (plan now, implement after `1.3.1`), or instead re-order the
   roadmap so `0.1.4` follows `1.3.3` and uses the production exporter.
3. Confirm `D2` (profile under `tests/`) and `D4` (test-only capture). Choosing
   a rejected alternative requires ADR `0012` before code.
4. Arrange delivery of the prerequisite chain (`1.1.2`, `1.1.3`, `1.2.1`,
   `1.2.2`, `1.3.1`), and when planning `1.3.1`, decide whether to adopt the
   `ASSUME-131-*` items as its acceptance criteria.
5. Merge pull requests and authorize any force-push; agents do neither
   without instruction.

## Revision note

- 2026-12-11: initial draft from reconnaissance at `36bc0df`. Establishes the
  blocked status, the prerequisite gate, and the test-only design.
