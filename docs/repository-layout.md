# Repository layout

This document orients new contributors to the Skyjoust repository tree. It
describes the current structure and the responsibilities of the major paths; it
is not an exhaustive listing of every file.

## Top-level tree

The tree below is a simplified orientation sketch. See the path responsibility
notes for the conventions that govern each path.

Update this sketch when new top-level directories or major crates are added, so
the contributor orientation stays synchronized with the repository layout.

```plaintext
.
|-- .github/
|-- crates/
|   |-- rstest-bdd-harness-bevy/
|   |   `-- test-macros/
|   |-- skyjoust_stateright_validator/
|   `-- skyjoust_test_macros/
|-- docs/
|   `-- adr/
|-- ref/
|-- scripts/
|-- src/
|-- AGENTS.md
|-- Cargo.toml
|-- Makefile
|-- typos.local.toml
|-- typos.toml
`-- README.md
```

_Figure 1: Simplified repository tree for contributor orientation._

## Path responsibilities

- `AGENTS.md`: repository-wide engineering, documentation, Rust, and
  validation rules for automated contributors. Read it before making changes
  and keep edited guidance tied to the relevant `make` target or project
  document.
- `Cargo.toml`: workspace root and root package configuration. The workspace
  currently includes `.`, `crates/rstest-bdd-harness-bevy`,
  `crates/skyjoust_stateright_validator`, and `crates/skyjoust_test_macros`.
  Run the Rust gates after workspace changes.
- `Makefile`: canonical contributor command surface for build, formatting,
  linting, tests, Markdown checks, diagram validation, and state graph
  regeneration. Prefer these targets over direct tool invocations.
- `README.md`: minimal top-level project entry point. Keep it short and put
  deeper operational or design material under `docs/`.
- `src/`: root `skyjoust` package source. This is currently a small binary
  surface, while the validator crate carries most implementation detail.
- `crates/skyjoust_stateright_validator/`: high-level Stateright validator
  crate for the Skyjoust interaction contract. Treat it as the executable
  specification for match lifecycle, ceremonies, scoring, rewards, Warfront
  handoff, and trace replay.
- `crates/skyjoust_stateright_validator/src/`: validator domain modules,
  including actions, state, transitions, properties, trace replay, and
  serialization adapters. Update actions, generation, transitions, invariants,
  and trace handling together when behaviour changes.
- `crates/skyjoust_stateright_validator/src/bin/`: command-line binaries for
  the validator crate. `validate_trace.rs` is process glue around the trace
  replay application programming interface (API).
- `crates/skyjoust_stateright_validator/examples/`: diagnostic examples.
  `serve_explorer.rs` starts the Stateright Explorer for manual model
  inspection.
- `crates/skyjoust_stateright_validator/spec/`: machine-readable validator
  contract files. Keep `validator_contract.yaml` synchronized with the Rust
  model and design documents.
- `crates/skyjoust_stateright_validator/tests/`: integration tests, trace
  replay tests, and snapshot coverage. Update snapshots only when the changed
  output is the intended contract.
- `crates/skyjoust_stateright_validator/traces/`: JSON trace fixtures used by
  CLI replay and regression tests. Keep them small, representative, and tied to
  concrete validator behaviour.
- `crates/skyjoust_test_macros/`: test-only procedural macros that suppress
  lints raised by macro expansion. It carries no runtime behaviour and is never
  published. Add an attribute here only when a lint comes from an expansion
  rather than from handwritten code; see
  [ADR 006](adrs/adr-0006-test-macro-crate-for-fixture-expansion-lints.md).
- `crates/rstest-bdd-harness-bevy/`: reusable Bevy harness for `rstest-bdd`
  behavioural tests. It incubates in-tree but depends on no Skyjoust or Lille
  game code, so it can move to its own repository as a directory move plus a
  dependency rewire. See
  [ADR 009](adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md)
  and [the harness design](rstest-bdd-harness-bevy-design.md).
- `crates/rstest-bdd-harness-bevy/test-macros/`: nested, test-only procedural
  macro package for fixture-expansion lint handling. It belongs to the
  extractable harness boundary and is not a sibling workspace dependency.
- `crates/rstest-bdd-harness-bevy/src/`: the harness implementation.
  `context.rs` owns `BevyScenario`, `harness.rs` owns `BevyHarness` and the
  lifecycle, `panic.rs` owns the pure panic-message formatter, `policy.rs` owns
  `BevyAttributePolicy`, and `profile.rs` owns `BevyProfile`, `BareBevyProfile`,
  `MinimalBevyProfile`, `add_minimal_plugins`, and `minimal_app`. Sibling
  `*_tests.rs` modules and `harness_tests/` hold the unit, tripwire,
  recording-subscriber, and snapshot coverage.
- `crates/rstest-bdd-harness-bevy/tests/`: integration coverage through the
  real `#[scenario]` surface. `headless_scenario.rs` binds the Gherkin
  scenarios and reaches `headless_scenario/steps.rs` through `#[path]`;
  `features/` holds the four feature files; `tick_properties.rs` holds the
  frame-count and sequence-additivity properties; `extraction_boundary.rs` is
  the manifest tripwire; `process_output.rs` with `process_output/` runs
  ignored child scenarios and captures their standard error and tracing frames;
  `snapshots/` holds the accepted process-output snapshots; and `macro_ui.rs`
  with `ui/` holds the `trybuild` macro cases, including the harness-alias pass
  fixture and its mirrored feature. Stable `rstest-bdd` 0.6.0 also tracks bound
  feature files as Cargo rebuild dependencies; the completed stable A/B
  confirms feature-only edits rebuild with or without the explicit
  `include_str!` binding. The declaration remains because the task contract
  requires it, not because it is load-bearing.
- `docs/`: source of truth for product requirements, technical design, guides,
  standards, state graph references, and generated diagrams. Update the
  relevant document when requirements, architecture, workflows, or generated
  artefacts change.
- `docs/adrs/`: current home for Architecture Decision Records (ADRs). This
  layout predates the style guide's canonical ADR filename convention.
- `ref/`: reference design book images that define the visual contract cited
  by the technical design. Treat these as product and art-direction inputs, not
  generated runtime assets.
- `scripts/`: repository helper scripts. Keep them small, documented, and
  aligned with `docs/scripting-standards.md`.
- `.typos-oxendict-base.toml`: untracked cache of the shared Oxford dictionary
  consumed by the spelling gate.
- `typos.local.toml`: narrow repository-specific spelling policy.
- `typos.toml`: generated en-GB-oxendict policy consumed by the pinned gate.
- `.github/`: continuous integration and dependency automation configuration.
  Keep workflow jobs aligned with local `make` targets.

## Generated artefacts and fixtures

The canonical state graph source is `docs/skyjoust-state-graphs.yaml`.
`docs/skyjoust-state-graphs.json` is generated from that YAML file and checked
in so downstream tools can consume a JSON bundle without running the generator.
After editing the YAML source, run:

```sh
make generate-state-graphs
make check-state-graphs
```

Graphviz `.dot` files under `docs/` are source files for the checked-in `.svg`
diagrams. Keep each source file next to its rendered output, and regenerate the
SVG with the Graphviz command-line interface (CLI) when the source changes:

```sh
dot -Tsvg docs/input.dot -o docs/output.svg
```

`make nixie` validates Mermaid diagrams embedded in Markdown. It does not
validate or regenerate Graphviz `.dot` files.

Snapshot files under `crates/skyjoust_stateright_validator/tests/snapshots/`
are regression fixtures. Update them only when the new output is the intended
contract.

Trace files under `crates/skyjoust_stateright_validator/traces/` are replay
fixtures. They should remain small, representative, and tied to concrete
validator behaviour.

## Change-to-validation map

- Rust source, workspace metadata, or validator contract behaviour:
  `make check-fmt`, `make lint`, and `make test`.
- Markdown documentation: `make fmt` and `make markdownlint`.
- Mermaid diagrams in Markdown documentation: `make nixie`.
- Graphviz `.dot` and `.svg` pairs: regenerate the SVG from the `.dot` source
  with `dot -Tsvg docs/input.dot -o docs/output.svg`.
- State graph YAML: `make generate-state-graphs`,
  `make check-state-graphs`, and `make test`.
- Makefile targets: `mbake validate Makefile` and the affected `make` target.
