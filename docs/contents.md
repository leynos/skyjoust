# Documentation contents

- [Documentation contents](contents.md) - this index for the Skyjoust
  documentation set.

## User-facing documentation

- [Skyjoust user's guide](users-guide.md) - operator and integrator workflows
  for running validator checks, opening the Stateright Explorer, and replaying
  traces, with a headless Bevy test-helper example.
- [Adopt the Bevy BDD helpers in Skyjoust](rstest-bdd-harness-bevy-adoption.md)
  - workspace-only test dependency and migration guidance for the current
  headless Bevy helpers.
- [Skyjoust Product Requirements Document (PRD)](skyjoust-product-requirements.md)
  - product vision, game modes, platform constraints, and player-facing scope.

## Design and architecture

- [Project Skyjoust technical design](skyjoust-technical-design.md) - system
  architecture, runtime constraints, asset-pipeline expectations, and design
  rationale.
- [Project Skyjoust development plan](development-plan.md) - phased delivery
  plan and implementation sequencing for the current design.
- [Project Skyjoust roadmap](roadmap.md) - milestone-oriented work breakdown
  and outstanding implementation tasks.
- [`rstest-bdd-harness-bevy` design](rstest-bdd-harness-bevy-design.md) -
  proposed Bevy behavioural-test harness API, Skyjoust adoption path, and
  extraction plan.

## Maintainer guides and standards

- [Skyjoust developer's guide](developers-guide.md) - maintainer workflow,
  validator extension sequence, and local validation expectations.
- [Repository layout](repository-layout.md) - orientation to the repository
  tree, ownership boundaries, generated artefacts, and validation paths.
- [Documentation style guide](documentation-style-guide.md) - documentation
  spelling, structure, formatting, and standard document-type rules.
- [Scripting standards](scripting-standards.md) - conventions for repository
  scripts and command-line helper tooling.
- [Navigating code complexity](complexity-antipatterns-and-refactoring-strategies.md)
  - maintainability reference for recognizing complexity and planning
  refactors.

## Testing and Rust practice references

- [Mastering test fixtures in Rust with `rstest`](rust-testing-with-rstest-fixtures.md)
  - fixture, parameterization, and test-organization patterns for Rust tests.
- [Reliable testing in Rust via dependency injection](reliable-testing-in-rust-via-dependency-injection.md)
  - dependency-injection guidance for deterministic and isolated tests.
- [Effective, ergonomic, and dry doctests in Rust](rust-doctest-dry-guide.md)
  - doctest structure, reuse patterns, and anti-pattern avoidance.
- [`rstest-bdd` v0.6.0 user's guide](rstest-bdd-v0.6.0-users-guide.md) -
  imported upstream usage guide for the published stable release.
- [`rstest-bdd` v0.6.0 migration guide](rstest-bdd-v0.6.0-migration-guide.md)
  - imported upstream migration guidance from v0.5.0 to v0.6.0.

## Architecture decision records

The current Architecture Decision Records (ADRs) live under `docs/adrs/`.

- [ADR 001: Use Stateright as the interaction validator](adrs/adr-0001-stateright-as-interaction-validator.md)
  - accepted decision to use Stateright for bounded interaction validation.
- [ADR 002: Document crate layout and defer future API splits](adrs/adr-0002-crate-layout-and-public-api.md)
  - proposed crate boundary and public API timing decision.
- [ADR 003: Defer fixed-point type and scale](adrs/adr-0003-fixed-point-type-and-scale.md)
  - deferred numeric representation decision pending prototype evidence.
- [ADR 004: Defer atlas packing format and manifest schema](adrs/adr-0004-atlas-packing-format-and-manifest-schema.md)
  - deferred asset atlas and manifest schema decision.
- [ADR 005: Defer Warfront renderer map-art strategy](adrs/adr-0005-warfront-renderer-map-art-strategy.md)
  - deferred rendering art strategy decision for Warfront maps.
- [ADR 006: Suppress macro-expansion lints through a test-macro crate](adrs/adr-0006-test-macro-crate-for-fixture-expansion-lints.md)
  - accepted decision to hold fixture expansion lint suppression in a
  test-only procedural-macro crate.
- [ADR 007: Adopt the Rust build standard in `.cargo/config.toml`](adrs/adr-0007-adopt-the-rust-build-standard.md)
  - accepted decision to carry the estate build standard in the Cargo
  configuration, holding release and coverage off it.
- [ADR 009: In-tree incubation of the Bevy BDD harness crate](adrs/adr-0009-in-tree-incubation-of-the-bevy-bdd-harness-crate.md)
  - accepted decision to incubate `rstest-bdd-harness-bevy` in-tree and adopt
  the published `rstest-bdd` 0.6.0 family with implicit caret requirements.
- [ADR 010: Bevy harness scenario failure contract](adrs/adr-0010-bevy-harness-failure-contract.md)
  - accepted decision fixing the configure, steps, and cleanup lifecycle, the
  phase-tagged panic message, and the error-wrapping scheme. Amended by ADR 011.
- [ADR 011: Correct the Bevy harness never-finish guidance](adrs/adr-0011-correct-bevy-harness-never-finish-guidance.md)
  - accepted amendment clarifying that a finalized profile cannot add plugins
  inside steps, while the harness itself never finalizes.

## Execution plans

- [Record the initial runtime crate split as an ADR](execplans/1-1-1-record-runtime-crate-split-as-adr.md)
  - approval-gated plan for roadmap task `1.1.1`.
- [Add `rstest-bdd-harness-bevy` as a workspace member](execplans/0-1-1-add-rstest-bdd-harness-bevy-workspace-member.md)
  - execution plan for roadmap task `0.1.1`.
- [Implement the reusable Bevy harness public API](execplans/0-1-2-bevy-harness-public-api.md)
  - approval-gated plan for roadmap task `0.1.2`.
- [Complete the remaining harness validation coverage](execplans/0-1-3-complete-remaining-harness-validation-coverage.md)
  - approved plan for roadmap task `0.1.3`.
- [Add the Skyjoust smoke profile once runtime resources exist](execplans/0-1-4-skyjoust-smoke-profile.md)
  - draft plan for roadmap task `0.1.4`, blocked on roadmap task `1.3.1`.

## State graph references and artefacts

- [Project Skyjoust state graph bundle](skyjoust-state-graphs-README.md) -
  overview and maintenance rules for the checked-in state graph files.
- [Canonical state graph YAML](skyjoust-state-graphs.yaml) - editable source
  of truth for high-level Skyjoust statecharts.
- [Generated state graph JSON](skyjoust-state-graphs.json) - generated JSON
  equivalent of the canonical YAML bundle.
- [System overview graph source](skyjoust-overview.dot) - Graphviz source for
  the high-level state graph overview.
- [System overview graph](skyjoust-overview.svg) - rendered overview diagram.
- [Match lifecycle graph source](skyjoust-match-lifecycle.dot) - Graphviz
  source for match lifecycle states.
- [Match lifecycle graph](skyjoust-match-lifecycle.svg) - rendered match
  lifecycle diagram.
- [Player action graph source](skyjoust-player-action.dot) - Graphviz source
  for per-player action states.
- [Player action graph](skyjoust-player-action.svg) - rendered player action
  diagram.
- [Event reward scoring graph source](skyjoust-event-reward-scoring.dot) -
  Graphviz source for ceremony, scoring, and reward flow.
- [Event reward scoring graph](skyjoust-event-reward-scoring.svg) - rendered
  ceremony, scoring, and reward-flow diagram.
