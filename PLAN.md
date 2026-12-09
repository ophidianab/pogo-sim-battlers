# Implementation Plan

This file is the execution checklist for the Rust implementation. The design documents remain the source of truth:

- [SPEC.md](SPEC.md): specification and battle rules
- [BLUEPRINT.md](BLUEPRINT.md): approved implementation-ready design
- [gaps.md](gaps.md): closed design checklist

## Goal

Implement the first milestone: a deterministic 1v1 battle engine that uses immutable snapshots, player-facing observations and actions, and a replayable battle result payload.

## Phase 1: Core state model

**Status: Complete** (public callers cannot mutate populated snapshots; transitions create the next snapshot from an owned engine copy)

### Tasks
- [x] Define the canonical battle snapshot.
- [x] Define participant and team state structs.
- [x] Define Pokémon runtime state structs.
- [x] Define action request/response types.
- [x] Define observation payload types.
- [x] Define battle result payload types.

### Acceptance criteria
- All state is represented in Rust with clear ownership boundaries.
- Public callers cannot mutate a populated snapshot; state changes are exposed as new snapshots from transitions.
- The schema matches the accepted JSON-style contract from the blueprint.

## Phase 2: Minimal battle loop

**Status: Complete**

### Tasks
- [x] Create the battle engine runner.
- [x] Initialize a simple 1v1 battle state.
- [x] Collect participant actions per turn.
- [x] Validate actions before resolution.
- [x] Produce a next-state snapshot.

### Acceptance criteria
- The engine advances turn-by-turn from one snapshot to the next.
- No in-place mutation of shared engine state occurs during action selection.
- A fixed input set yields deterministic output.

## Phase 3: Rule resolution

**Status: Complete**

### Tasks
- [x] Implement action ordering: swaps, charged moves, fast moves.
- [x] Implement fast-move duration tracking, completion timing, and action locks.
- [x] Implement charged-move stat effects and deterministic chance rolls.
- [x] Implement end-of-turn damage resolution.
- [x] Implement energy gain timing and same-turn spending rules.
- [x] Implement shield resolution and fallback behavior.
- [x] Implement forced replacement choices after fainting; auto-select only when exactly one living bench Pokémon remains.
- [x] Implement tie-breaking and priority ordering.
- [x] Replace the temporary left-first equal-attack CMP tie-break with a seeded 50/50 RNG coin flip; test both outcomes and deterministic replay.

### Acceptance criteria
- The engine preserves accepted timing semantics.
- Energy is spendable only in the following turn.
- Swaps resolve before damage.
- Charged moves begin on the next turn and are resolved in CMP order.
- Multi-turn fast moves lock their user and grant damage/energy only on completion; a pending charged move resolves first and completes the surviving opponent's fast move.
- Shield decisions default to no-shield when invalid or missing.

## Phase 4: Replay and output contract

**Status: Complete; optional checkpoints deferred**

### Tasks
- [x] Emit structured timeline events for each turn.
- [x] Emit immutable transition notifications to optional observers after every successful transition, including no-turn forced-switch continuations; include action requests, shield decisions, emitted events, and read-only before/after snapshots.
- [x] Implement an external replay recorder that stores the initial snapshot and each transition's inputs and events once; do not retain a full timeline-bearing snapshot for every step.
- [x] Serialize a versioned replay artifact with the initial RNG state and the rules/data-catalog revision required to reproduce the battle.
- [x] Replay the recorded inputs and verify the resulting event sequence.
- [ ] (Optional, deferred beyond Milestone 1) Add replay checkpoints without duplicating prior history.
- [x] Build the battle result payload.
- [x] Include winner/loser, total turns, duration, and per-side result metadata.

### Acceptance criteria
- The battle result includes the required timeline and summary fields.
- Event ordering is deterministic and reconstructs the battle state.
- Replay recording is optional and does not make the battle runner retain history.
- A replay can be verified with a compatible rules/data-catalog revision without depending on engine internals.

## Phase 5: Validation and regression tests

**Status: Complete** (unit, replay, and multi-Pokémon compatibility tests pass; per-fixture test reporting and optional replay checkpoints are deferred beyond Milestone 1)

### Tasks
- [x] Add unit tests for move timing and shield logic.
- [x] Add tests for guaranteed, shielded, chance-based, and distinct both-target charged-move effects.
- [x] Add tests for multi-turn fast-move duration, action locks, charged completion, and faint cancellation.
- [x] Add tests for swap-before-damage semantics.
- [x] Add tests for sole-candidate auto-switch and trainer-selected replacement when multiple bench Pokémon remain.
- [x] Add tests for energy timing and same-turn spending rules.
- [x] Add tests for equal-CMP coin-flip outcomes and replay, simultaneous fast-move knockouts, both participants locked in fast moves, and switch cooldown expiry.
- [x] Test that transition observers receive successful turn and no-turn transitions once, including selector-generated action requests, and are not notified for failed transitions.
- [x] Test compact replay serialization round-trips, reproduces the recorded event stream from the initial RNG state, and rejects incompatible rules/data-catalog revisions or mismatched events.
- [x] Add observation contract validation tests.
- [x] Compare representative battle results against accepted PvPoke compatibility fixtures (single-active fast-move and charged/shield coverage passes; multi-Pokémon coverage passes; coverage matrix recorded in BLUEPRINT.md §12.7):
  - [x] **Manual prerequisite resolved:** Use the local `/home/aaron/code/pvpoke` checkout, upstream `git@github.com:pvpoke/pvpoke.git`, commit `3ca651c7c83f3d39704f33b28ac4ca01ae10bf16` (2026-07-30), with `src/data/gamemaster.json` blob `f18467bc4ef139e47f357e05335ca0578c4c3857`. The tracked checkout is clean; its untracked `SPEC.md` is not part of the reference.
  - [x] Document the invocation and runtime: `PVPOKE_DIR=~/code/pvpoke CONTAINER_ENGINE=podman sh engine/tools/pvpoke/generate-fixture.sh <fixture.json>`; Node 26 runs in the container, so host Node/PHP are not required.
  - [x] Define the versioned fixture schema in [BLUEPRINT.md](BLUEPRINT.md#127-pvpoke-compatibility-fixture-contract): provenance, battle setup/RNG seed, ordered action and shield inputs, and expected `BattleResult`.
  - [x] Build the Node VM harness for fixtures with one active Pokémon per side; it loads the pinned PvPoke scripts and Game Master data and emits normalized expected JSON.
  - [x] Add an explicit container-based fixture-regeneration command; committed golden JSON keeps ordinary Rust tests offline and deterministic.
  - [x] Capture and commit a deterministic neutral fast-move fixture for Pidgey versus Rattata using Tackle.
  - [x] Add a Rust integration test that loads committed fixtures, runs their action inputs, and compares the complete normalized result.
  - [x] Report fixture ID and first differing JSON path on comparison failure.
  - [x] Aggregate PvPoke fixture failures: run every committed fixture, report each fixture's pass/fail status and the first differing JSON path for every failing fixture, and fail once at the end instead of aborting on the first mismatch.
  - [ ] (Deferred beyond Milestone 1) Report each committed PvPoke fixture as an individual test case (for example with `libtest-mimic` or `datatest-stable`) so fixture names appear in normal test output and can be filtered directly.
  - [x] Add matched single-active Surf fixtures for charged moves with and without shields; verify both against Rust results.
  - [x] Add a single-active PvPoke fixture for the 100-energy cap (`energy-cap-overflow-discarded`): starts at 100, overflows with a fast move, spends Surf, then attempts Thunder one turn before it is affordable when overflow is discarded; the charged-move resolves a turn later than it would if overflow were banked, making the cap behaviorally observable.
  - [x] Fix the PvPoke fixture harness so `startingHp` is honored: apply `startingHp`/`startingEnergy` after `battle.setNewPokemon` initialization, bump the generator revision to `pvpoke-node-harness-v2`, regenerate all committed fixtures, and add the `starting-hp-override` regression fixture.
  - [x] Add a single-active fixture for type effectiveness (`fast-type-effectiveness-water-gun-charmander`): Water Gun into Charmander is super effective while Scratch into Lanturn is neutral.
  - [x] Add a single-active fixture for deterministic charged effects (`charged-icy-wind-guaranteed-debuff`): Seel's guaranteed Icy Wind debuff reduces Sharpedo's Bite damage from 7 to 5 and records `buffApplied`.
  - [x] Make fixture regeneration independent of previously trimmed `repeatCount` values: stop rewriting `input.steps` after simulation, and fail generation when the action stream does not cover the battle or leaves both sides alive. Regenerating the same fixture twice is now byte-identical. Bumped the generator revision to `pvpoke-node-harness-v3`.
  - [x] Reject overlapping or gapped fixture steps during generation: expanded steps must occupy consecutive turns, so an oversized `repeatCount` can no longer duplicate later explicit steps.
  - [x] Validate shield decisions during generation: reject unknown participants, duplicate or invalid decisions, and decisions that do not correspond to an incoming charged move. Actions are now scheduled from expanded steps, so repeated charged moves and their shield decisions are no longer dropped. Bumped the generator revision to `pvpoke-node-harness-v4`.
  - [x] Automate pinned-reference updates with `engine/tools/pvpoke/update-reference.py` (`just update-pvpoke`): move the checkout, update fixture and documentation pins, refresh embedded Game Master data, regenerate fixtures, and verify compatibility plus byte-identical regeneration.
  - [x] Document the charged-lock `tap interaction wait` normalization delta in [BLUEPRINT.md](BLUEPRINT.md#127-pvpoke-compatibility-fixture-contract).
  - [x] **Epic: Multi-Pokémon reference compatibility.** Extend fixtures from one active Pokémon per side to full teams, including voluntary swaps, faints, and forced replacements. Component tasks:
    - [x] 1. Document the extended fixture contract in [BLUEPRINT.md](BLUEPRINT.md#127-pvpoke-compatibility-fixture-contract): normal versus no-turn forced-switch continuation steps, synthesized swap normalization, multi-team totals/ratings, shield-carryover handling, and the PvPoke `simulate` limitations/deltas that fixtures must avoid or record.
    - [x] 2. Harness foundation: build every team member, initialize bench state and per-Pokémon overrides, track the active Pokémon dynamically, validate moves against the current active, pad the sandbox charged-move list so PvPoke can look up switches to any team slot, and remove the one-active guard.
    - [x] 3. Harness voluntary swaps: schedule `switch` actions, detect switches PvPoke silently rejects, synchronize participant-level shields across team members, synthesize `swap` timeline events with species and correct turn ordering, and avoid the documented same-turn switch/damage ordering divergence.
    - [x] 4. Harness faint/replacement: replace `battle.simulate()` with a stepped loop that continues after a faint, auto-selects a sole living replacement, applies scripted multi-bench choices without consuming a turn, synthesizes forced-swap events on the faint turn, reports the actual fainted species, and stops when either team is wiped. Charged-move KOs consume the following normal step as the engine's resolution turn.
    - [x] 5. Harness team results: compute final HP, maximum HP, opponent damage, ratings, winner, and outcome from full teams rather than the two active Pokémon; derive multi-team ratings from the shared team-total formula and document that PvPoke's own rating helper is active-only.
    - [x] 6. Fixture runner: validate forced-switch continuation steps that share a turn, preserve continuation ordering, require a continuation whenever a replacement choice is pending, and report actionable errors for missing or invalid choices. No separate expansion logic was needed because the engine already resolves no-turn continuation steps.
    - [x] 7. Add a voluntary-swap fixture (`multi-voluntary-swap`: both sides switch on turn 0, then attack the new actives; automatic replacements continue the battle) and verify it against Rust.
    - [x] 8. Add a sole-replacement faint fixture (`multi-faint-sole-replacement`: two-Pokémon team; automatic replacement; battle continues).
    - [x] 9. Add a multi-bench replacement fixture (`multi-forced-switch-choice`: three-Pokémon team; scripted no-turn continuation selecting slot 2; faint and swap events share the faint turn).
    - [x] 10. Verify team-wipe outcome, team totals, and ratings: `multi-voluntary-swap` leaves the right team with zero HP and checks the computed participant results.
    - [x] 11. Bump the generator revision to `pvpoke-node-harness-v5`, regenerate every fixture, confirm a second regeneration is byte-identical, and run `just compat` and `just check`. Existing one-active fixtures regenerate byte-for-byte apart from the revision.
    - [x] 12. Update the compatibility-delta documentation and `PLAN.md` status. Same-turn switch/damage ordering and simultaneous-faint ordering remain documented and are kept out of cross-engine fixtures; the engine retains targeted tests for those behaviors.
  - [x] Resolved by decision: chance-based and equal-CMP outcomes are documented as non-parity in BLUEPRINT.md and remain covered by targeted seeded engine tests; no cross-engine fixture is claimed.
  - [x] Document each intentional compatibility delta and require an explanation and provenance update when golden outputs change.
  - [x] Write a short compatibility coverage matrix (cross-engine fixtures vs. engine-only deltas) and close this parent comparison item.

### Acceptance criteria
- The 1v1 baseline passes the accepted compatibility tests.
- The engine remains deterministic under fixed inputs.
- All accepted behavior is captured in regression tests.

## Phase 6: Milestone 1 closeout

**Status: Complete**

### Tasks
- [x] Emit `switchAvailable` when the voluntary-switch cooldown expires. Reconciled PvPoke's single global 45-second marker with the engine's per-participant cooldown and documented the chosen semantics in BLUEPRINT.md §13.8 and §12.7.
- [x] Add cross-engine coverage for `switchAvailable`, or record precisely why it remains engine-only. It remains engine-only because the reference marker has a different meaning and timing; the delta and the Rust unit coverage are documented.
- [x] Add a configurable turn budget (`BattleSetup.maxTurns`) to the engine. Budget expiry resolves by unfainted Pokémon count, then total remaining team HP, then a draw; `BattleResult.termination` records `turn_budget_exceeded`.
- [x] Test safe termination, result/replay consistency, and the default no-budget behavior.
- [x] Run `just check`, confirm fixture regeneration is byte-identical, and update the Milestone 1 status.

### Resolved decision points
- `switchAvailable`: one event per participant when that participant's voluntary-switch cooldown expires. PvPoke's global 45-second marker is documented as a display-only compatibility delta.
- Budget expiry: unfainted Pokémon count, then total remaining team HP, then a draw. A turn budget is used; time is turns at the fixed 500 ms duration.

## Phase 7: Milestone 1 contract refinements

**Status: Complete** — specification confirmed, tests and implementation agree, and verification passed.

This phase refines the Phase 6 closeout without reverting it. It records the decisions that were previously made during implementation so they can be reviewed before tests or code change.

### Specification (this change)
- [x] Always serialize `BattleResult.termination` as `knockout` or `turn_budget_exceeded`; update the result contract and fixtures.
- [x] Document `maxTurns` as canonical snapshot state and replay input; reject zero budgets.
- [x] Require `switchAvailable` to have a living bench target and emit it after faint/replacement events.
- [x] Resolve pending forced swaps before applying the budget; document that queued charged moves are not executed at budget expiry.
- [x] Move the budget resolution rule to SPEC §4.3 and keep §9.1 as the runtime property.
- [x] Keep the corrected `BattleResult` timeline example.

### Tests (after confirmation)
- [x] `switchAvailable` is not emitted when no living bench target exists.
- [x] `switchAvailable` is emitted after faint/replacement events on the expiry turn.
- [x] `switchAvailable` is emitted even when a forced-swap choice is pending, but a voluntary swap still requires resolving it.
- [x] `max_turns = 0` is rejected at setup.
- [x] A budget expiry with a pending forced swap resolves the replacement before terminating.
- [x] A queued charged move at budget expiry is not executed and remains in the final snapshot.
- [x] `termination` serializes as `knockout` for normal results and `turn_budget_exceeded` for budget stops.
- [x] Fixtures include `termination: "knockout"` and still match.

### Implementation (after tests)
- [x] Add `BattleSetupError::InvalidTurnBudget` for `Some(0)`.
- [x] Make `termination` non-optional and default `knockout`.
- [x] Gate `is_finished` on pending forced swaps before the budget.
- [x] Tighten the `switchAvailable` guard and ordering.
- [x] Update the fixture generator to emit `termination: "knockout"`.
- [x] Regenerate fixtures and verify byte-identical regeneration.

### Verification
- [x] `just check`, `just compat`, and a second byte-identical regeneration.

## Implementation order

1. State structs and snapshot types
2. Action and observation contracts
3. Minimal turn loop and transition runner
4. Damage, energy, and shield processing
5. Swap and faint cascade handling
6. Timeline generation and result payload
7. Deterministic regression tests

## Definition of done for milestone 1

The first milestone is complete when the engine can:

- initialize a 1v1 battle from a known snapshot
- accept move and swap decisions through the external action API
- resolve a full turn without mutating shared state in place
- produce a deterministic next snapshot and timeline
- generate a final result payload that matches the accepted contract, including the documented `switchAvailable` event
- terminate safely when a configured turn budget is exceeded, resolving by unfainted Pokémon count, then total remaining team HP, then a draw

## Milestone 2: 3v3 team size

**Status: Complete**

Milestone 1 keeps the 1v1 compatibility baseline. Milestone 2 validates the standard 3v3 shape: exactly two participants, each with three Pokémon (one active plus two bench). It does not add participants. Multi-Pokémon team support, team totals, and bench observations are already implemented; this milestone closes the standard 3v3 shape with contracts, fixtures, and validation. The engine remains generic N.

### Decisions
- Keep the engine team size generic N. 3v3 is a validation target, not a maximum; asymmetric compositions remain valid.
- Team order is fixed at setup and slot 0 is the initial active. No team preview or lead-selection step.
- Validate symmetric 3v3 only. Asymmetric shapes stay covered by the existing multi-Pokémon fixtures.
- Use two focused goldens: `team-3v3-voluntary-swap` (voluntary swaps through slots 1 and 2, team totals/ratings, team-wipe outcome) and `team-3v3-forced-replacements` (a faint with two living bench creates a forced choice, followed by a sole replacement).
- No observation-version bump. The schema already exposes both bench entries and `benchCount` 2.

### Specification (this change)
- [x] Document the 3v3 scope, fixed team order, and generic-N rule in SPEC.md §3.4.
- [x] Document 3v3 observation expectations in BLUEPRINT.md §6.1.
- [x] Document 3v3 harness padding and cross-engine limits in BLUEPRINT.md §12.7.
- [x] Extend the Phase 2 execution plan in BLUEPRINT.md §10.

### Tests (after confirmation)
- [x] A 3v3 observation lists both bench entries in slot order and reports opponent `benchCount` 2.
- [x] A 3v3 faint with two living bench produces forced-switch options `[1, 2]` (or the surviving pair) in team slot order.
- [x] A sole living replacement is selected automatically after the second faint.
- [x] Team totals and ratings aggregate all three Pokémon on each side.
- [x] A 3v3 team wipe produces the correct outcome and `termination: knockout`.
- [x] A 3v3 battle replays deterministically from the initial snapshot and recorded inputs.
- [x] Each committed `team-3v3-*` fixture matches the engine `BattleResult`.
- [ ] Optional: a 3v3 turn-budget stop uses unfainted count, then total team HP.

### Implementation (after tests)
- [x] Add the 3v3 fixture inputs and generate goldens with the pinned PvPoke reference.
- [x] Extend the harness only if 3v3 reveals a gap; bump `generatorRevision` if the harness changes.
- [x] Add targeted observation, result, and replay tests.
- [x] Add the committed fixtures to the BLUEPRINT.md compatibility coverage matrix.

### Verification
- [x] `just check`, `just compat`, and a byte-identical second regeneration.

### Acceptance criteria
- A 3v3 battle runs end-to-end with exactly two participants and three Pokémon each.
- Team totals and ratings aggregate all three Pokémon per participant.
- Voluntary swaps, faints, forced choices, and sole replacements work across all three slots.
- Committed fixtures plus observation and replay tests cover the 3v3 shape.

## Milestone 3: TUI (planned)

**Status: Not started**

A presentation-only terminal interface for manual verification. It consumes the existing observation and action contracts and drives `BattleRunner`; it must not own battle logic. It is independent of Milestone 2 and can be scheduled when manual verification is needed.

### Tasks
- [ ] Add a separate TUI binary or module that renders the observation: active and bench Pokémon, HP, energy, shields, stat stages, switch cooldown, turn, and recent events.
- [ ] Accept fast move, charged move, swap, wait, and shield decisions through the public action API.
- [ ] Support a complete battle without mutating engine state (1v1 first; 3v3 once Milestone 2 lands).
- [ ] Add a scripted-input smoke test so the TUI path is exercised in CI.

### Acceptance criteria
- A human can play a complete battle from the terminal.
- The TUI uses only the public observation/action API.
- The engine remains presentation-agnostic and `just check` passes.
