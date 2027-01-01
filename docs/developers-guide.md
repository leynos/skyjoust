# Skyjoust developer's guide

This guide is for maintainers changing the Skyjoust runtime contract,
Stateright validator, trace tools, and accompanying specifications.

## 1. Normative references

The validator must stay synchronized with these source documents:

- [Product requirements](skyjoust-product-requirements.md)
- [Technical design](skyjoust-technical-design.md)
- [State graph specification](skyjoust-state-graphs.yaml)
- [Validator contract](../crates/skyjoust_stateright_validator/spec/validator_contract.yaml)
- [Architecture decision records](adrs/)

## 2. Runtime crate and module boundary

[ADR 002](adrs/adr-0002-crate-layout-and-public-api.md) is the source of truth
for the workspace shape. The accepted decision is one runtime crate with strict
internal modules, beside the separate `skyjoust_stateright_validator` crate;
[ADR 009](adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md)
adds a third member crate, `rstest-bdd-harness-bevy`, as tooling in the same
category as the validator exception. Maintainers should add new runtime
functionality as a module inside the runtime crate, not as a new crate.

The runtime modules and their responsibilities follow the technical design's
runtime ownership table: `game_app`, `core`, `sim`, `terrain`, `stategraphs`,
`render`, `audio`, `ui`, and `assets`. The dependency direction is one-way:

```plaintext
game_app -> subsystem modules -> core
```

Lower-level modules must not call higher-level orchestration or adapters.
Domain code must not depend on adapters, renderer code, audio backends, process
setup, or window lifecycle glue.

A module may be promoted to its own crate only when at least one of these
conditions holds:

- an API is reused across the runtime, developer tooling, or the validator
  crate;
- a boundary is stable enough to test and release independently of the
  runtime crate.

Record any such extraction in a follow-up ADR before changing `Cargo.toml`
workspace members.

### 2.1. The `rstest-bdd-harness-bevy` crate

The harness crate plugs a headless Bevy application into the `rstest-bdd`
harness contract. Its boundary rule is stated in
[ADR 009](adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md) as
an extension seam: *the profile type is the single extension seam. Every
game-specific plugin, resource, and cleanup hook lives in a downstream
implementation of it, never in this crate.* Skyjoust and Lille each define a
profile type outside the crate once the first deterministic runtime resources
exist (roadmap `0.1.4`); the crate itself never acquires game modules.

The crate incubates here but keeps its extraction contract: no Skyjoust or
Lille dependency, directly or transitively. `tests/extraction_boundary.rs`
trips on a directly declared game crate, and
`cargo tree -p rstest-bdd-harness-bevy -e normal,dev` remains the authority for
the transitive half.

Its modules separate the harness contract from the guide checks: `context.rs`
owns `BevyScenario`, `harness.rs` with `harness/failure.rs` owns `BevyHarness`
and the phase-tagged failure contract, `panic.rs` owns the panic payload
handling, `policy.rs` owns `BevyAttributePolicy`, and `profile.rs` owns the
profile trait and the minimal and bare profiles. `guide_tests/` holds the
checkers described in §6.3.

Writing behavioural scenarios taught this task two estate-specific traps and
one Bevy trap.

- The `allow-expect-in-tests` setting covers `#[test]` functions only.
  `rstest-bdd` step functions are macro-registered free functions, so
  `.expect()` inside a step fails `make lint`. Fallible steps return
  `StepResult` and propagate `RefCell` borrow failures with `try_borrow` and
  `try_borrow_mut`, mapping errors instead of panicking. See
  `tests/headless_scenario.rs` for the pattern.
- The integration test retains an explicit `include_str!` binding for its
  feature file. Stable `rstest-bdd` 0.6.0 also tracks bound feature files as
  Cargo rebuild dependencies. The stable freshness A/B confirmed that a
  feature-only edit triggers recompilation and the expected `Step not found`
  failure both with and without the declaration. Automatic macro tracking
  provides the rebuild dependency; the explicit declaration remains because the
  task contract requires it, as a documentary, belt-and-braces dependency. The
  earlier beta3 A/B result is historical.
- `googletest`'s `expect_that!` panics without a `#[gtest]` test context, so
  unit tests annotate `#[gtest]` above `#[rstest]`. `rstest-bdd` step functions
  have no such context and use `assert_that!`, which panics directly.
- Bevy's `MinimalPlugins` includes `ScheduleRunnerPlugin`, whose own `run`
  method loops forever. Scenarios must call `App::update` explicitly (via the
  fixture or a step) and must never let the schedule runner drive the loop.

The fixture-expansion lint trap is documented in §7.3; it applies to the
behavioural fixture exactly as the search-based tests in that section describe.

Compile-based UI test binaries run `trybuild`, which starts nested Cargo
compilations. For Nextest-based coverage, binaries named with the `_ui` suffix
use the dedicated `compile-ui` test group: that group runs one test at a time
and gives each test a finite 90-minute slow-time budget. Other tests retain the
default 180-second slow-time budget. The workspace-wide timeout is 190 minutes,
which contains both serialized UI runners, their five-second termination grace
periods, and an ordinary-test tail. The policy applies to development and
coverage runs that use Nextest; `cargo test` does not apply Nextest groups or
timeouts. The root `nextest_policy` suite guards the runner inventory, scoped
limits, and containment by the CI watchdogs.

`macro_ui` also mirrors the alias fixture's feature into the generated
`trybuild` crate before `trybuild` prepares it. The fixture's proc macro
resolves the relative feature path against the generated crate root, so the
committed `tests/ui/features/bevy_alias.feature` is copied to
`tests/trybuild/<crate>/tests/ui/features/`. The target directory comes from
`CARGO_TARGET_DIR` or Cargo's reported `target_directory` (the same
`cargo metadata --no-deps` query `trybuild` uses), which keeps the mirror
aligned for coverage's `--target-dir`, an external `build.target-dir`, and
`--target` layouts. A missing target directory is created through its parent
capability. The copy is capability-scoped and fails the test loudly rather than
silently skipping the UI cases.

The alias fixture also declares `#[test_attr(allow(dead_code))]`. `trybuild`
builds pass fixtures as binaries, and rstest's default `#[test]` attribute
would discard the generated function there. Replacing it with an inert
attribute keeps the generated scenario body and its complete harness invocation
compiled and type-checked in the binary; the macro's sibling trait assertion
remains as a second check.

`make test-prepare` runs `cargo fetch --locked` against the shared default
Cargo cache before timed tests start. `make test` depends on that preparation
and runs the test binaries and doctests offline, including nested trybuild
processes. All trybuild dependencies come from workspace dependencies. Both the
pull-request coverage job and main-branch coverage workflow prepare
dependencies before invoking coverage. Offline execution avoids network delays;
it does not eliminate Cargo's cache locks or compiler-admission waits. Cargo
parallelism remains under caller control.

`make test` also pays for the nested trybuild builds before the timed run. It
builds the test binaries with the selected runner and `WARM_FLAGS`
(`--no-run`), then runs the two `_ui` binaries (`macro_ui` and
`fixture_expansion_lints_ui`) once with the same flags. `WARM_FLAGS` is
`CARGO_FLAGS` without `--all-targets`, so build options (features, profile,
target) belong in `CARGO_FLAGS` and follow into the warm-up, while runner-only
options, test filters and `--package` selections in `TEST_FLAGS` never reach
it. The UI line always names `--workspace`, because the two binaries live in
member crates that a package selection (`--package=skyjoust`, `-p skyjoust`)
would leave out, and Cargo rejects a test name no selected package owns. An
exclusion (`--exclude`) is a selection too: give it to `TEST_FLAGS`, not to
`CARGO_FLAGS`, which every gate shares. A `TEST_FLAGS` override replaces the
timed run's flags wholesale, so one that changes the build shape needs the same
options in `CARGO_FLAGS` or `WARM_FLAGS`. `--no-run` alone leaves trybuild's
own build tree (`target/tests/trybuild`) empty. Under Nextest the warm-up keeps
the `compile-ui` group and its per-test limit. On a cold target the warm-up
takes about 48 s for the build and 94 s for the two UI binaries; the timed run
then takes about 4 s for them. The warm-up always runs the two UI binaries, so
a narrowed `TEST_FLAGS` still pays for it; call the runner directly to skip it.
`tests/makefile_contract.rs` checks that the build and the UI binaries come
before the timed run.

Both CI coverage callers set a finite 13,200-second Cargo watchdog, allowing 30
minutes for cold compilation beyond the 190-minute Nextest run. Their
240-minute step watchdogs leave time for cleanup and reporting. The ordinary
test step has the same outer bound. On pull requests, the `coverage-ratchet`
job depends on `build-test`, so coverage runs after the full suite in a
separate job with its own explicit 360-minute timeout. This keeps the two
240-minute step budgets within separate six-hour job limits; setup, lint, and
reporting still use time within their respective job budgets. GitHub terminates
a hosted job at six hours
([Actions limits](https://docs.github.com/en/enterprise-cloud@latest/actions/reference/limits)).
These are conservative containment budgets following Cuprum's timeout
treatment,[^cargo-queue-budgets] not measured execution-time guarantees.
Earlier local runs reached the 600-second and 20-minute limits while nested
Cargo waited for package-cache access and compiled dependencies. A later run
passed under the 60-minute UI budget, but a cold run still timed out after 60
minutes: trybuild spent 49m21s compiling its first pass fixture while Cargo
reported cache-lock waits and compiler queues of up to 464. The 90-minute
per-test budget retains a finite bound while covering that measured cold
compile and additional admission waits.

The repository relies on the installed compiler wrappers for shared admission.
A healthy pool can have every slot occupied and hundreds of requests queued.
Start each gate once and let its compiler requests wait their turn; a busy pool
does not require a quiet-window preflight or a duplicate build. Keep the shared
default Cargo cache and leave Cargo parallelism under caller control. The
compile-test budget includes nested compiler-admission and cache-lock waits.
Separating allocation, preparation, and execution timing further would require
a supported upstream workload-admission contract, as proposed in Cuprum's
resource-coordination follow-up.[^build-resource-coordination]

Cargo can cache a failed compiler-version probe in the effective target
directory's `.rustc_info.json`. After admission recovers, an immediate retry
can replay the cached `rustc -vV` failure, including old admission-wait
messages. Inspect that generated file's `outputs` for an entry with
`success: false` before treating those messages as a fresh failure. Preserve
the failed metadata for diagnosis, remove only that generated file, and retry
the gate through the normal compiler wrapper. Keep the shared Cargo cache and
admission settings.

The harness keeps its lifecycle tests free of globals and thread-locals.
Profile hooks are associated functions, so "cleanup ran exactly once" is
otherwise unobservable: `src/harness_tests/` uses tripwire profiles and runners
whose forbidden methods panic with a sentinel, and a stashed scenario clone to
read state after `run` returns. Error records are observed with the handwritten
`tracing::Subscriber` in `src/harness_tests/recorder.rs`, installed with
`tracing::subscriber::with_default`. The recorder returns
`Interest::sometimes()` and rebuilds the callsite interest cache after
installation, because `tracing` otherwise remembers that a callsite was
disabled under the no-op subscriber.

The harness re-raises a caught panic with `std::panic::panic_any(message)`.
`resume_unwind` is silent in libtest, and a `panic!` in a `Result`-returning
function hides the scenario payload behind an ordinary formatting panic.
`panic_any` runs the panic hook, so `cargo test` and `cargo nextest` show the
augmented message and `#[should_panic(expected = ...)]` matches it. Do not
write to standard error directly; the workspace denies `print_stderr`.

Two context panics are contractual diagnostics rather than incidental failures.
A step that holds one `BevyScenario` borrow across another `with_app`,
`with_world`, or `update` call panics with the fixed nested-borrow advice, so
step functions should borrow briefly and never retain a `RefMut`. A Bevy system
panic removes the `Main` schedule; `update` and `update_times(0)` still check
for that schedule and panic with a message naming the earlier system panic.

The advisory mutation audit is scoped so it reuses the warm `target/` and skips
the slow UI and manifest binaries:

```sh
cargo mutants --in-place -p rstest-bdd-harness-bevy \
  -f crates/rstest-bdd-harness-bevy/src/harness.rs \
  -f crates/rstest-bdd-harness-bevy/src/panic.rs \
  --test-tool nextest --cargo-arg=--config=tools/dev-fast/config.toml \
  -- -E 'not binary(macro_ui) & not binary(extraction_boundary)'
```

Run `cargo mutants --list` with the same file filters first, and treat the
audit as advisory: a survivor is either killed by a new test or recorded with a
reason in the ExecPlan's decision log. Start the audit from a clean worktree
and save copies of both audited files before it runs: `--in-place` rewrites
them, and an interrupted run can leave mutated sources in the tree. The
ExecPlan's recovery procedure describes how to restore them if that happens.

### 2.2. Process-output tests

`tests/process_output.rs` captures what a real scenario process emits, rather
than what the formatter would produce in-process. The scenario bindings are
`#[ignore]`d, so ordinary gates skip them; a parent test spawns the current
test binary with `--ignored --exact --nocapture --test-threads=1 <case>` and
captures both pipes. Submodules under `tests/process_output/` need
`#[path = "process_output/<module>.rs"]`, because a crate root at
`tests/process_output.rs` resolves `mod child;` to `tests/child.rs`.

The child writes fixture-owned frames prefixed `RSTEST_BDD_CAPTURE` to standard
output, interleaved with libtest chatter. Every frame begins with a newline,
because libtest writes `test <name> ...` without ending the line. Frames are
strictly parsed: a missing prefix, field separator, kind, or a repeated field
is a failure, and a child that cannot write a frame reports
`RSTEST_BDD_CAPTURE_FAILURE` on standard error. Values encode `|` as `\p` so
the parser can split fields before unescaping.

`tests/process_output/runner.rs` bounds each capture: one megabyte per stream,
a 25-second child deadline inside a 30-second total budget, concurrent
draining, and termination, reaping, and reader completion on every failure
path. Cleanup is bounded too: `cleanup.rs` polls `try_wait` with a deadline
instead of calling a blocking `wait`, records kill, wait, and exit failures,
joins readers within the remaining budget only after their threads finish, and
records rather than waits on a reader that is still blocked. Its `Drop` guard
joins only finished threads, so unwinding cannot hang the test process.
`capture.rs` drains both pipes, waits for both readers even after one fails,
and signals a readiness marker as soon as its bytes arrive.
`run_child_after_ready` starts the short execution deadline only after that
signal, with its own bounded startup wait. Both the startup wait and the
execution deadline are capped by the 25-second pre-cleanup budget, preserving
the five-second cleanup reserve, and a reader failure observed during startup
is reported instead of being masked by a startup timeout. `completion.rs` owns
every completion path: it terminates and reaps the child, completes and joins
readers within the budget, and composes the original error or panic with any
cleanup failure. Reader spawns use the fallible thread builder, so a failed
spawn is reported rather than panicking, and a top-level unwind guard cleans up
before resuming the original panic. The timeout fixture writes a
`kind=ready|value=hang` frame before sleeping, and the parent asserts that
frame and both completed streams in the `Timeout` error, so the test proves the
child reached the intended hang. `RUST_BACKTRACE=0` and colour suppression are
set only on the child command. `diagnostics.rs` retains the thread header with
its source location replaced by `<source-location>` and the crate-prefixed
message, so libtest summaries, elapsed times, untrusted thread identifiers, and
backtrace hints cannot enter a snapshot. Event frames keep the tracing level,
target, and all named fields. `expectations.rs` asserts scenario identity,
phase, level, and step index semantically before any snapshot is compared.

Regenerate approved snapshots deliberately:

```sh
INSTA_UPDATE=always cargo --config tools/dev-fast/config.toml test \
  -p rstest-bdd-harness-bevy --test process_output
```

Review each `.snap` under `tests/snapshots/` before committing. The tests
assert the semantic fields before snapshotting, and the zero-match selector,
unrelated panic, non-UTF-8, overflow, and timeout cases are negative controls
that must stay rejected. The seeding procedure in the ExecPlan removes the
harness cleanup-error record or a recorded field and requires the affected
assertion to fail before restoring the file byte-for-byte.

## 3. Validator module structure

The `skyjoust-stateright-validator` crate keeps domain logic in small modules:

| File                    | Responsibility                                                           |
| ----------------------- | ------------------------------------------------------------------------ |
| `actions.rs`            | Domain action and small enum definitions used by traces and transitions. |
| `action_generation.rs`  | Legal action enumeration for each state during model exploration.        |
| `ceremonies.rs`         | Tournament, duel, wedding, banquet, and consequence transitions.         |
| `ledgers.rs`            | Score and reward ledger state.                                           |
| `model.rs`              | Core bounded model configuration.                                        |
| `properties.rs`         | `always` invariants and `sometimes` reachability checks.                 |
| `scoring.rs`            | Score atoms, morale changes, winner selection, and reward tallying.      |
| `serde_impls/`          | Serialization adapters for domain types, one module per adapter group.   |
| `state.rs`              | Core state snapshot, state enums, and guard helpers.                     |
| `stateright_adapter.rs` | Stateright `Model` implementation for the core model.                    |
| `trace.rs`              | Concrete JSON trace replay and validation output types.                  |
| `transitions.rs`        | Top-level transition dispatcher and gameplay/reward transitions.         |

The binary `src/bin/validate_trace.rs` is process glue. The Explorer example in
`examples/serve_explorer.rs` is diagnostic glue.

### 3.1. `serde_impls/action_names.rs` boundary

`serde_impls/action_names.rs` owns the canonical JSON name tables and lookups
for unit `SkyAction` variants: `UNIT_ACTION_NAMES`, `TAGGED_ACTION_NAMES`,
`unit_action_name`, and `unit_action_from_name`. `unit_action_name` returns
`Option<&'static str>`, `None` for a tagged variant, so the one call site in
`serde_impls/actions.rs` can turn that into a `serde::ser::Error` rather than
panicking; `unit_action_from_name` returns `Option<SkyAction>`, `None` for an
unrecognized name. These exist to back the `SkyAction` serde adapter in
`serde_impls/actions.rs`, the module's only permitted consumer — its
`pub(super)` visibility enforces that at compile time. Domain modules and
external callers must not depend on this private serialization detail; go
through `Serialize`/`Deserialize` for `SkyAction` instead.

Composition rule: when a `SkyAction` variant changes, update the
serializer/deserializer dispatch in `serde_impls/actions.rs` and the name
tables or lookup functions in `action_names.rs` together — whether that is a
name-table entry for a unit variant or a `serialize_tagged`/
`serialize_team_action` call for a payload-carrying one. Reuse policy: this
module is scoped to `SkyAction` serde name conversion only; give another wire
format or domain type its own adapter-owned mapping rather than extending this
one.

## 4. Public application programming interface

The crate root re-exports the public surface used by tests, tools, and future
runtime integration:

| Symbol                                         | Purpose                                                              |
| ---------------------------------------------- | -------------------------------------------------------------------- |
| `SkyjoustInteractionModel`                     | Configures the bounded interaction model.                            |
| `SkyState`                                     | Carries the complete model snapshot.                                 |
| `SkyAction`                                    | Represents one replayable high-level action.                         |
| `TraceValidation`                              | Reports trace replay success or failure.                             |
| `TraceFailure`                                 | Describes the first failed replay step.                              |
| `validate_trace`                               | Replays concrete actions against transition guards and invariants.   |
| State enums                                    | Expose app, match, ceremony, Warfront, objective, and reward phases. |
| `ALWAYS_PROPERTIES` and `SOMETIMES_PROPERTIES` | Expose property tables for diagnostics.                              |

Serde support is intentionally isolated in the `serde_impls` module; domain
modules do not derive serialization traits directly.

## 5. Extending the model

Model changes should be made in this order:

1. Add the `SkyAction` variant in `actions.rs`.
2. Add action generation in `action_generation.rs` so Stateright can explore
   the new transition only from legal states.
3. Add transition handling in `transitions.rs` or the appropriate feature
   module, such as `ceremonies.rs`.
4. Add or update invariants and reachability checks in `properties.rs`.
5. Update the canonical graph bundle in `docs/skyjoust-state-graphs.yaml`,
   then run `make generate-state-graphs` to regenerate
   `docs/skyjoust-state-graphs.json`.
6. Update
   `crates/skyjoust_stateright_validator/spec/validator_contract.yaml`.
7. Add a focused unit test and, when structured output, user-interface output,
   diagnostics, or JSON contracts change, an `insta` snapshot test with
   meaningful, stable assertions.
8. Add `trybuild` coverage when the change introduces compile-time behaviour,
   such as macro expansion, trait bounds, feature-gated APIs, or compile-pass
   and compile-fail contracts.

Guard helpers should stay pure and side-effect free. Transition helpers may
mutate only the cloned destination state supplied by the caller.

## 6. Local validation

Run the full Rust gates before committing code:

```sh
make check-fmt
make check-state-graphs
make lint
make typecheck
make test
cargo doc --no-deps --workspace
```

`make typecheck` runs `cargo check --workspace --all-targets --all-features`
with `RUSTFLAGS` composed from the caller's value, `-D warnings` and the
standard flags (`-Zthreads=8`, plus `mold` on Linux), so warnings fail the gate.

Run Markdown checks after documentation changes:

```sh
make fmt
make markdownlint
make nixie
git diff --check
```

### 6.1. Markdown lint configuration

`.markdownlint-cli2.jsonc` is the single Markdown lint configuration. The
`markdownlint-cli2 --fix` step in `make fmt`, the `make markdownlint` target,
and the `markdownlint-cli2` action in CI all read it, so one policy governs
formatting and checking alike.

It enforces the estate Markdown formatting baseline:

- `MD004` requires dash bullets, matching the documentation style guide.
- `MD010` permits hard tabs inside code blocks while still checking prose.
- `MD013` wraps prose at 80 columns, allows code blocks up to 120 columns, and
  ignores table and heading widths.
- `MD029` requires ordered lists to use increasing numeric markers.

`make fmt` runs `mdtablefix` over the Markdown that Git tracks before the lint
fix, and `make check-fmt` runs the matching `mdtablefix --check`, so
unformatted Markdown fails CI.

### 6.2. Spelling policy

Run `make spelling` to enforce en-GB-oxendict spelling in tracked Markdown
prose. The gate regenerates `typos.toml` on every run from the live shared
dictionary and the repository-specific `typos.local.toml` overlay, then checks
the tracked Markdown. Because the dictionary is live, `typos.toml` must never
be drift checked in continuous integration.

`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the
`typos-config-builder` release the gate runs (currently `v0.1.3`). Raise it
together with the regenerated `typos.toml`, never on its own.

The shared `typos-config-builder` CLI refreshes the estate dictionary into an
untracked local cache only when the authoritative copy is newer, so a valid
cache remains usable in a network-restricted checkout.

Keep repository-specific identifiers and deliberate quotations in
`typos.local.toml`. Never edit generated entries by hand.

The Stateright Explorer can help diagnose counterexamples:

```sh
cargo run -p skyjoust-stateright-validator --example serve_explorer
```

The trace validator can replay a fixture:

```sh
cargo run -p skyjoust-stateright-validator --bin validate_trace \
  < crates/skyjoust_stateright_validator/traces/tournament_reward_commit.json
```

Set `SKYJOUST_VALIDATOR_DEBUG=1` during debug builds to emit a
`tracing::debug!` event for each transition attempt during depth-first search.
`validate_trace` and the Explorer example both install a stderr-writing
`tracing_subscriber`, so the events are visible when running either; a caller
embedding the library elsewhere must install its own subscriber to observe them.

### 6.3. Users' guide example checks

`docs/users-guide.md` is both published documentation and a checked contract.
Three mechanisms enforce it, all run by `make test`:

- **Markers.** Every fence in the guide needs a preceding
  `<!-- tested-example: <id> -->` marker with a non-empty identifier, and
  identifiers must be unique. A marker may sit in the fence's own container or
  an enclosing one; only blank lines may separate it from the fence, so prose
  detaches it. `crates/rstest-bdd-harness-bevy/src/guide_tests/parser.rs` is the
  `CommonMark` scanner that decides this, including block-quote and list-item
  containment.
- **Compilation.** `crates/rstest-bdd-harness-bevy/src/lib.rs` includes the
  guide under `cfg(doctest)`, so rustdoc compiles the Rust fences from the
  published text. The scenario fence also carries a hidden `fn main` that runs
  the published step functions with the scenario index read from the fence and
  the expected counts read from
  `crates/rstest-bdd-harness-bevy/tests/features/bevy_scenario.feature`, so a
  published step that stops producing the outcome the feature states fails the
  doctest. The driver calls the step functions directly, so it cannot detect a
  step pattern that no longer binds the scenario; the binding check below owns
  that half.
- **Binding.** `crates/rstest-bdd-harness-bevy/src/guide_tests/binding.rs` reads
  the same guide text and requires every step of the fence's selected scenario
  to match a published `#[given]`/`#[when]`/`#[then]` pattern of the same
  keyword, which catches pattern drift that the doctest cannot see.

Rustdoc removes `#[test]` items, so the `#[scenario]`-generated test itself
cannot run in a doctest; that limitation is tracked as
[`rstest-bdd` issue 978](https://github.com/leynos/rstest-bdd/issues/978). The
non-Rust fences are marker-checked but not executed, which is the accepted
deviation tracked in issue #206.

After changing the guide, run `make fmt` (it rewraps and renumbers) and then
`make test`; the doctests and the binding check both run there.

## 7. Lint baseline

Skyjoust follows the df12 estate's phase 2 Rust baseline for lint configuration.
`Cargo.toml` is the source of truth for the exact lint set; this section
explains where the tables live and how to work with them, not what every entry
does.

### 7.1. Table placement and inheritance

The canonical clippy, rust, and rustdoc lint tables live under
`[workspace.lints.clippy]`, `[workspace.lints.rust]`, and
`[workspace.lints.rustdoc]` in the root `Cargo.toml`. Every workspace member,
including the root `skyjoust` package, inherits them with:

```toml
[lints]
workspace = true
```

Any new crate added to the workspace must carry that stanza. A crate without it
silently opts out of the estate baseline instead of failing loudly, so review
new `Cargo.toml` files for it during code review.

### 7.2. What the tables enforce

The tables summarize the estate's phase 2 baseline; read `Cargo.toml` for the
authoritative, current list rather than relying on this summary. In brief:

- Clippy denies panic-prone operations (`unwrap_used`, `expect_used`,
  `indexing_slicing`, `unreachable`, and similar), debugging leftovers
  (`dbg_macro`, `print_stdout`, `print_stderr`), numerical foot-guns such as
  lossy casts, and direct environment access (`disallowed_methods`, see §7.4).
  `clippy::pedantic` runs at `warn`.
- The rust lint set forbids `unsafe_code` outright and denies `missing_docs`,
  so every public item needs a doc comment.
- The rustdoc set denies broken and private intra-doc links, bare URLs, and
  malformed code blocks, alongside `missing_crate_level_docs`.

### 7.3. Silencing a lint

Fix the violation. When a fix is not worthwhile — the site is deliberately
outside the mandate, or a rewrite would cost more clarity than it buys —
annotate it with:

```rust
#[expect(clippy::some_lint, reason = "why this site is a sanctioned exception")]
```

Never use `#[allow(...)]` for this. `expect` only suppresses the lint while the
violation still exists; once the site is fixed or refactored away, the
unfulfilled expectation itself becomes a warning, so a stale annotation
surfaces instead of rotting silently.

That rule governs handwritten code. Lints raised by *macro expansion* are a
separate case, because the expansion — not the visible source — decides whether
the lint fires, and often varies from one annotated item to the next. There the
argument for `expect` inverts: an expectation that goes unfulfilled on some
items warns on exactly the sites that were already clean. Such suppressions
belong in an attribute macro in `crates/skyjoust_test_macros`, not at the call
site. [ADR 006](adrs/adr-0006-test-macro-crate-for-fixture-expansion-lints.md)
records the decision and the reasoning.

The case that prompted it is `rstest`'s `#[fixture]`, which re-wraps the
annotated body in a further block and so trips `unused_braces` on a
single-expression fixture. Splitting the body over several lines silences the
lint, but `.rustfmt.toml` sets `fn_single_line = true`, so `cargo fmt`
collapses it back: `make lint` and `make check-fmt` then demand mutually
exclusive spellings of the same fixture. From nightly-2026-12-31 (recorded
31 December 2026) rustc no longer reports the lint in `rstest` fixtures; the
attribute stays while Whitaker compiles with an older nightly. Annotate the
fixture instead:

```rust
use rstest::fixture;
use skyjoust_test_macros::allow_fixture_expansion_lints;

#[allow_fixture_expansion_lints]
#[fixture]
fn seed() -> u32 { 7 }
```

Add `skyjoust-test-macros` as a path development dependency of any crate whose
tests need it. Reach for a new attribute in that crate only when a lint comes
from macro expansion and no reformulation of the source satisfies every gate at
once; everything else takes `#[expect(...)]` at the site.

### 7.4. `clippy.toml` thresholds and the environment-access mandate

`clippy.toml` sets the code-health thresholds (argument count, function length,
nesting depth) and lists the `std::env` functions clippy disallows: `var`,
`var_os`, `vars`, `vars_os`, `set_var`, `remove_var`, and `set_current_dir`.
Cognitive complexity is not gated by Clippy, because Clippy's
`cognitive_complexity` scores code after macro expansion and counts branching a
macro generated. Whitaker's experimental `macro_aware_cognitive_complexity`
gates it at `max_complexity = 9`, CodeScene's ceiling; `dylint.toml` opts in
with `[whitaker] experimental = ["macro_aware_cognitive_complexity"]`. Fix a
finding by extracting named helpers, never by raising the threshold. Inject an
environment reader (or, in tests, a stub environment) instead of reading or
mutating the process environment directly, and pass a directory in (or use
`Command::current_dir` for a child process) instead of changing the process's
working directory. `allow-expect-in-tests` permits `.expect(...)` inside
`#[test]` functions, but not in shared, non-test helpers.

### 7.5. Toolchain

`rust-toolchain.toml` pins the dated nightly channel `nightly-2026-10-30` and
requires it to supply the `rustfmt`, `clippy`, and `rust-analyzer` components
(a repository may carry additional components beyond these three, such as an
opt-in Cranelift codegen backend for `tools/dev-fast/config.toml`). `cargo fmt`
and `cargo clippy` both run under the pinned nightly automatically; rustup
resolves the toolchain from `rust-toolchain.toml` without an explicit
`+nightly-...` argument.

The development profile follows the dev-build footprint standard: it sets
`incremental = false` and `debug = 0`, and `.cargo/config.toml` sets the native
Cargo key `[unstable] embed-metadata = false`, which `nightly-2026-07-31` and
later pins use to avoid duplicated metadata in `.rlib` files; Cargo still
produces the corresponding `.rmeta` metadata. Do not replace it with a raw
`rustc` metadata flag; those broke build scripts.
`tests/dev_build_footprint.rs` holds the three settings.

## 8. Fast development builds

`make dev-build` and `make dev-test` offer an opt-in, faster iteration loop for
local debug work: `dev-build` compiles debug binaries and `dev-test` runs the
test suite, both using the `mold` linker configured in
`tools/dev-fast/config.toml`. The estate standard is LLVM, so the fragment's
Cranelift selection is commented out (disabled 14 November 2026, review due
14 May 2027). Uncommenting it, here or in `.cargo/config.toml`, is a persistent
opt-in that `tests/build_standard_contract.rs` rejects until it is updated; the
`CARGO_PROFILE_DEV_CODEGEN_BACKEND` environment variable or a one-off
`--config` flag opts in without that. Cranelift does not unwind, so no test may
rely on a caught panic under it.

The `DEV_FAST_CONFIG` variable names that fragment, defaulting to
`tools/dev-fast/config.toml`; both targets pass it to Cargo explicitly with
`--config "$(DEV_FAST_CONFIG)"`. Cargo never auto-discovers this fragment — it
takes effect only when a target invokes it directly.

Using the fragment requires a nightly toolchain, since the `codegen-backend`
key it enables is unstable. On Linux it also requires the `mold` linker on
`PATH`; the fragment gates the `-fuse-ld=mold` flag behind a
`target_os = "linux"` `cfg` table, so other platforms fall back to their
default linker.

CI provisions the linker through the pinned `leynos/shared-actions`
`setup-rust` action rather than an `apt-get` step. The `Setup Rust` step in
`.github/workflows/ci.yml` passes `install-mold: 'true'`, which `make dev-test`
and the build standard need on Linux, and `install-clang-lld: 'true'`, which
installs `clang` and `lld`. The `lld` install is new for this repository and
unused by its configuration. The action fails the job unless each installed
tool resolves on `PATH`, skips with a notice on other platforms, and sets no
linker flag.

The repository also follows the estate's Rust build standard, which
`.cargo/config.toml` sets and Cargo auto-discovers, so a bare `cargo build`
gets it: LLVM as the default backend (the Cranelift selection is commented out;
the estate standard is LLVM, review due 14 May 2027, and an inherited
`CARGO_PROFILE_DEV_CODEGEN_BACKEND` can still select Cranelift), the parallel
`rustc` frontend with `-Zthreads=8` in both `rustflags` sources, and `mold` in
the `cfg(target_os = "linux")` source. The fragment therefore repeats what the
configuration already sets, and the Make targets keep passing it so the
dev-fast convention below still holds. `make release` uses the release profile,
which names no backend, and assigns the inherited `RUSTFLAGS`, which is empty
when the caller exports none. The assignment displaces every `rustflags`
source, so release adds neither the frontend flag nor `mold` (a caller's own
value can still contain either). A bare `cargo build --release` still takes
both, because Cargo does not select `rustflags` by profile. The decision is
recorded in [ADR 007](adrs/adr-0007-adopt-the-rust-build-standard.md). CI's
coverage action holds coverage on LLVM. Cargo applies one `rustflags` source
and an assigned `RUSTFLAGS` replaces them all, so the Makefile restates both
flags as `STANDARD_RUSTFLAGS` for the targets that assign `RUSTFLAGS`, adding
them to any `RUSTFLAGS` the recipe inherits (setup-rust exports one in CI)
rather than replacing it; every `lint` command assigns it too. The Makefile adds
`mold` only when both the host and the compilation target
(`CARGO_BUILD_TARGET`, when set) are Linux; an Android triple contains
`-linux-` but is not Linux to Cargo's `target_os`, so it does not get `mold`.
`tests/build_standard_contract.rs` (readers in
`tests/build_standard/support.rs`) holds the configuration, those recipes and
the backend and Whitaker settings to this.

CI's coverage step is narrower than `make test`. The pinned coverage action
defaults `all-features`, `all-targets` and `doctests` to `false`, and the
workflow sets none of them, so coverage measures the default-feature library
and test targets only. Its optional doctests, when enabled, run uninstrumented
and contribute no coverage. Coverage therefore is not evidence that the whole
suite passes; the `make test` step that precedes it is. The coverage step's
effective `RUSTFLAGS` (setup-rust exports one) displace the configured `mold`
flag, so coverage does not depend on `mold` being installed; `make lint` and
`make test` do. `tests/build_standard_ci.rs` holds that order (`mold`, then
`make lint`, then `make test`, then coverage) with one validator over the real
`ci.yml` and over fixtures that echo, merely name, or conditionally skip a
gate, using the reader in `tests/build_standard/workflow.rs`, which recognizes
only the forms this workflow uses and rejects any other (a folded `run: >`
block, a comment after an `install-mold` value) with a named error.

Skyjoust's own extra fact, beyond the general dev-fast contract above: per §7,
the standard `build`, `test`, `lint`, and `typecheck` targets already pass
`--config "$(DEV_FAST_CONFIG)"` to every `cargo` invocation they make. Dev-fast
is therefore skyjoust's standard development path, not only an opt-in one;
`make dev-build`/`make dev-test` remain useful for a build/test cycle that
skips the other standard targets' formatting and lint checks. The one exception
is `lint`'s Whitaker Dylint invocation: Whitaker runs its own dylint driver
under a separately pinned toolchain, outside rustup's toolchain-file
auto-install mechanism, so nothing guarantees that toolchain has the Cranelift
component an opted-in fragment would select — the fragment is deliberately not
passed there. Because an opt-in Cranelift selection in `.cargo/config.toml`
would apply to every development build, the Whitaker invocation also sets
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm` (`WHITAKER_CODEGEN_BACKEND`), together
with `CARGO_UNSTABLE_CODEGEN_BACKEND=true`, because Dylint builds its driver in
a crate outside the repository that the `[unstable]` table does not reach. A
failing Whitaker run fails `make lint`; a missing `whitaker` binary skips the
check with a message. A Linux host needs `mold` installed before any `cargo` or
`make` build, build scripts included.

## 9. CodeScene coverage and the CV-005 contract

Main owns coverage publication (estate rule CV-005). A pull request measures
coverage for its own ratchet check only, in the `build-test` job of `ci.yml`
(`with-ratchet: 'true'`, `publish-artefact: 'false'`); it never contacts
CodeScene. `.github/workflows/coverage-main.yml` runs on every push to `main`
in the `codescene` environment, generates coverage again and uploads it with
`mode: upload`, guarded on `github.ref == 'refs/heads/main'` alone. The token
reaches the uploader only through its `access-token` input, never an `env`.
When the repository has no `CS_ACCESS_TOKEN` (no CodeScene project yet) the
uploader records a `CodeScene upload skipped` notice and a step-summary line
and the run still succeeds.

Both coverage callers (`ci.yml` and `coverage-main.yml`) set
`baseline-rust-file: .coverage-baseline-v2.rust`. The ratchet restores its
baseline from a cache keyed by that path, so a new path starts from the
committed figure instead of the cached one. The file was introduced when the
bump to `nightly-2026-10-30` lowered measured coverage from 87.36% to 86.17%
with every test unchanged, and holds the new measurement rounded down to one
decimal place (86.1). To reset the baseline after a similar toolchain change,
commit the new figure under a new suffix (`.coverage-baseline-v3.rust`) and
point both callers at it.

`make test-workflow-contracts` checks that shape. It runs the shared
`cv005-contracts check --repository .` from the commit named by
`CV005_CONTRACTS_REF` in the `Makefile` (a bump of that pin is a reviewed
change, never a silent upgrade), then the local wiring tests in
`tests/workflow_contracts`. It needs `uv`, Python 3.13 for the checker, and
`pytest` and `pyyaml`, pinned in the `Makefile`. Both runs go through the
vendored `scripts/uv_gate.py` helper (`UV_GATE`), which needs `python3` 3.9 or
newer, finds `uv` on `PATH` (outside `~/.lody`) and runs offline first with at
most one online attempt; there is no `UV` override. `make all` and CI run the
target; `.github/cv005.toml` holds the repository name and nothing else. A
Dependabot pull request merged by the automerge workflow fires no push event,
so that merge publishes nothing until the next push to `main` (shared-actions
issue 518 tracks the fix).

A `uv` that reports only `Git operation failed` for a Git source missing from
the cache is not retried online by the helper: warm the cache once by running
`uv tool run` on that source, or use a `uv` that names the offline reason.

`make lint` runs `make interrogate` first, which requires a docstring on every
definition under `INTERROGATE_TARGETS` (`scripts` and `tests` by default)
through the vendored helper. Add any new Python directory to the variable, and
run `make interrogate INTERROGATE_TARGETS="-vv scripts tests"` to list each
undocumented definition.

[^cargo-queue-budgets]: [Cuprum PR #631: Raise test budgets for Cargo cache waits](https://github.com/leynos/cuprum/pull/631).

[^build-resource-coordination]: [Cuprum issue #633: Control shared build resources before timed test workloads start](https://github.com/leynos/cuprum/issues/633).

## YAML lint

`make lint` runs `make yamllint` and `make actionlint` as prerequisites.
`make yamllint` runs `yamllint --strict` over every tracked `.yml` and `.yaml`
file, reading `.yamllint.yml`, which extends the estate base
`.yamllint-estate.yml` (a verbatim copy of the estate canon; do not edit it).
The base ignores Helm chart templates (`**/charts/**/templates/`), so a tracked
file there is passed to yamllint but not checked, and a local `ignore` in
`.yamllint.yml` replaces that entry rather than adding to it. Run it from the
repository root, because yamllint resolves `extends` against the current
directory. `make actionlint` checks the GitHub Actions workflows, accepting the
runner labels in `.github/actionlint.yaml`, and runs ShellCheck over their Bash
and `sh` `run:` scripts when it is on `PATH` (it skips PowerShell steps).

Install the tools locally at the versions CI uses:
`uv tool install yamllint==1.38.0`, and the `actionlint` 1.7.12 and
`shellcheck` 0.11.0 release binaries (a package manager's builds can differ and
change what the lint reports). CI installs the same pinned versions with the
`install-yaml-lint` action of `leynos/shared-actions` before it runs
`make lint`. The `YAMLLINT` and `ACTIONLINT` variables name the commands when
they are not on `PATH`.

## Mutation testing

`.github/workflows/mutation-testing.yml` runs cargo-mutants daily over what
changed, and over everything when started by hand, through the shared
`shared-actions` workflow. It is informational: a surviving mutant points at a
test gap and blocks nothing.
