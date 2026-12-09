# Engineering Blueprint Draft

Status: Draft derived from the project specification and supporting design notes.

## 1. Objective

Create a deterministic, turn-based Pokémon GO battle engine that preserves a 1v1 compatibility baseline while remaining extensible toward generic NvN team sizes. Every battle has exactly two participants (trainers/sides); NvN describes the number of Pokémon per participant.

The implementation should be structured around:

- one central immutable game-state snapshot per turn
- external participant registration with limited observation/action contracts
- a pure state transition model
- replayable battle history and timeline export
- a lightweight TUI for manual verification

## 2. Product Constraints

### Core engine constraints

- The engine must be deterministic under a fixed input set and random seed.
- Battle logic must operate from immutable snapshot transitions.
- Player logic must remain external to the engine runtime state.
- The engine must support a 1v1 milestone while remaining scalable to larger team sizes.

### Compatibility constraints

- The initial result contract should preserve pvpoke-style result semantics.
- The battle result payload must include a timeline, outcome summary, and per-side rating.
- The timeline should include event types such as `tap interaction`, `charged <type>`, `switchAvailable`, `faint`, and `tap interaction wait`.

## 3. Architectural Overview

### 3.1 Runtime shape

The runtime should be organized as a layered system:

1. Data layer
   - battle data lookup
   - move and Pokémon definitions
   - game metadata and encounter fixtures

2. Engine layer
   - battle initialization
   - immutable state management
   - action collection
   - action ordering and resolution
   - next-state transition generation
   - history/timeline export

3. Participant layer
   - registered external decision makers
   - observation generation
   - normalized action return

4. Presentation layer
   - lightweight TUI for debugging and manual validation
   - separate from engine correctness logic

## 4. State Model

### 4.1 Central state object

All battle-relevant state should be stored in a single central snapshot object that is treated as the source of truth for the current turn.

Contract style decision:

- The immutable snapshot contract will be defined first as a stable JSON-style schema.
- The Rust implementation will map that schema into concrete structs during implementation.
- The schema is the external contract; the Rust model is the internal representation.

Required categories of data:

- participants
- team composition and active slots
- current HP and energy
- cooldown information
- move-defined effects and current stat stages
- queued actions and pending effects
- turn index and metadata

Initial JSON-style shape for the snapshot root:

```json
{
  "battleId": "string",
  "turn": 0,
  "rngState": 0,
  "maxTurns": null,
  "participants": [],
  "pendingChargedMoves": [],
  "pendingForcedSwaps": [],
  "timeline": [],
  "metadata": {}
}
```

The `participants` array will contain ordered participant entries with per-side team and active-slot information, and the implementation will later map this contract into Rust structs.

`maxTurns` is the optional turn budget. When present it must be at least one; `null` means the battle has no budget. It is part of the canonical snapshot so replay and result construction can reproduce a budget termination. Serialized snapshots may omit the field when it is `null`.

The budget is part of the public snapshot read API: `BattleSnapshot::max_turns()` returns the configured budget and `budget_exhausted()` reports whether the turn count has reached it. The runner sets it once from `BattleSetup.maxTurns` through `with_max_turns`; no other component may change it mid-battle.

`rngState` is the persisted 64-bit SplitMix64 state used for probabilistic battle effects. A new battle may set it to its chosen seed; omitted values default to zero. It advances once for each effect roll whose probability is strictly between zero and one; guaranteed and impossible effects consume no draw.

Each `pendingForcedSwaps` entry contains the participant ID and the eligible bench slot IDs in team slot order. It is empty unless a faint leaves that participant with multiple living replacements to choose from; a sole replacement is selected automatically.

Each `pendingChargedMoves` entry contains the participant ID and selected move ID. A charged action spends its energy when queued, resolves at the start of the following turn before fast-move damage, and occupies that participant's action slot for that turn. The pending entry is cleared after resolution or if its user faints first.

While a charged move is pending, `cooldowns.chargedMoveMs` mirrors the 500 ms queued-turn lock and clears on resolution or cancellation; there is no additional post-resolution charged cooldown.

Battle initialization accepts a build input for each Pokémon. The caller supplies species, level, IVs, and shadow status; the initializer derives HP and effective combat stats once and stores the resulting values in the battle snapshot.

```json
{
  "speciesId": "bulbasaur",
  "level": 20,
  "ivs": {
    "attack": 10,
    "defense": 10,
    "hp": 10
  },
  "shadow": false
}
```

Proposed JSON schema for the participants and team composition contract:

```json
{
  "participants": [
    {
      "participantId": "string",
      "controllerType": "human | ai | scripted | rl",
      "side": "left | right",
      "activePokemonIndex": 0,
      "team": [
        {
          "slot": 0,
          "pokemonId": "string",
          "species": "string",
          "isActive": true,
          "currentHp": 100,
          "maxHp": 100,
          "energy": 0,
          "statStages": {
            "attack": 0,
            "defense": 0
          },
          "cooldowns": {
            "fastMoveMs": 0,
            "chargedMoveMs": 0
          },
          "availableMoves": {
            "fast": "string",
            "charged": ["string"]
          }
        }
      ]
    }
  ]
}
```

This schema is the approved contract for the first gap category and will be mapped into Rust structs during implementation.

Proposed JSON schema for the per-Pokémon runtime state contract:

```json
{
  "slot": 0,
  "pokemonId": "string",
  "species": "string",
  "isActive": true,
  "currentHp": 100,
  "maxHp": 100,
  "combatStats": {
    "attack": 123.45,
    "defense": 145.67
  },
  "statStages": {
    "attack": 0,
    "defense": 0
  },
  "energy": 0,
  "energyGain": 0,
  "cooldowns": {
    "fastMoveMs": 0,
    "chargedMoveMs": 0,
    "swapMs": 0
  },
  "moveState": {
    "fastMove": "string",
    "fastMoveTurnsRemaining": 0,
    "chargedMoves": ["string"],
    "chargedReady": false,
    "pendingCharge": false
  },
  "flags": {
    "fainted": false,
    "shielded": false,
    "shadow": false
  }
}
```

This runtime-state schema is the accepted contract for the first gap category and is mapped to Rust structs.

`combatStats.attack` and `combatStats.defense` are the initialized battle values derived from species base stats, IVs, and the selected level/CP multiplier. They are stored in the snapshot so damage and CMP use the same deterministic values on every turn. These values are before in-battle stat-stage changes and shadow modifiers; those are applied separately during resolution.

`statStages` stores the current attack and defense stages. Each stage is an integer clamped to `-4..=4`, starts at zero, and uses a buff divisor of `4`: positive stages multiply by `(4 + stage) / 4`, while negative stages multiply by `4 / (4 - stage)`. Shadow modifiers apply separately for damage; neither stage nor shadow modifiers affect CMP, which compares initialized attack values.

Move definitions carry optional `buffs` as `[attackDelta, defenseDelta]`, `buffTarget` (`self`, `opponent`, or `both`), and `buffApplyChance` (a probability serialized as a string in the source data). These fields are present together or not at all. Moves targeting both Pokémon may provide `buffsSelf` and `buffsOpponent` to specify distinct deltas; otherwise `buffs` applies to both. Icy Wind uses `[-1, 0]` against the opponent at chance `"1"`; Obstruct raises the user's defense and lowers the opponent's defense. Successful effects update `statStages`, clamped to `-4..=4`. Stage state resets to zero on switch-out; no separate status-effect list is modeled.

The CPM values are stored in `engine/data/cpm.json` in their original order, beginning at level 1.0 with a 0.5-level step. Lookup uses the exact table entry at index `(level - 1.0) / 0.5`; valid levels must fall on a listed half-level. The engine uses direct lookup only and does not interpolate or apply the legacy neighboring-entry derivation.

Initialization uses the CPM and the catalog's base stats with the supplied IVs:

- `attack = CPM * (baseAttack + attackIV)`
- `defense = CPM * (baseDefense + defenseIV)`
- `maxHP = max(floor(CPM * (baseHP + hpIV)), 10)`, except Shedinja has 10 HP
- `CP = max(floor((baseAttack + attackIV) * sqrt(baseDefense + defenseIV) * sqrt(baseHP + hpIV) * CPM^2 / 10), 10)`

The stored attack and defense are unmodified initialization values. Shadow modifiers and in-battle stat stages are applied by the battle resolver, not during this calculation. Invalid IVs and levels without an exact CPM entry are rejected.

### Type effectiveness compatibility contract

- `engine/data/type_chart.json` mirrors the defensive-type trait lists from PvPoke `DamageCalculator.js`: weaknesses, resistances, and immunities for all 18 types.
- Type names are parsed into the `PokemonType` enum; incomplete charts and unknown type names are rejected during catalog loading.
- The Pokémon data's `none` secondary-type sentinel is represented explicitly and contributes neutral effectiveness; it is not a nineteenth chart entry.
- Effectiveness starts at `1.0` and multiplies one applicable factor for each defending type, checking weakness, resistance, then immunity in that order.
- PvPoke's `immunities` use `DOUBLE_RESISTED = 0.390625`; they do not make effectiveness zero.
- The chart's list ordering is preserved in the asset. Trait-list order does not alter the result because each list is membership-tested.
- Damage constants are defined once in `DamageConstants` using the exact PvPoke values.

Proposed JSON schema for the normalized action contract:

```json
{
  "participantId": "string",
  "turn": 0,
  "actionType": "fastMove | chargedMove | swap | wait",
  "payload": {
    "fastMove": {
      "moveId": "string"
    },
    "chargedMove": {
      "moveId": "string"
    },
    "swap": {
      "targetSlot": 1
    },
    "wait": {}
  }
}
```

This action schema is the accepted contract for the next clarification item and normalizes all player decisions into a single canonical form.

Proposed JSON schema for the observation payload contract:

```json
{
  "observationVersion": "2.3",
  "turn": 0,
  "self": {
    "participantId": "string",
    "side": "left | right",
    "active": {
      "species": "string",
      "currentHp": 100,
      "maxHp": 100,
      "energy": 0,
      "fastMoveTurnsRemaining": 0,
      "statStages": {
        "attack": 0,
        "defense": 0
      }
    },
    "forcedSwitchOptions": [],
    "bench": [
      {
        "slot": 1,
        "species": "string",
        "currentHp": 50,
        "maxHp": 100,
        "fastMoveTurnsRemaining": 0,
        "statStages": {
          "attack": 0,
          "defense": 0
        }
      }
    ],
    "shields": 2
  },
  "opponent": {
    "participantId": "string",
    "side": "right | left",
    "active": {
      "species": "string",
      "currentHp": 80,
      "maxHp": 100,
      "energy": 0,
      "fastMoveInProgress": null
    },
    "benchCount": 2,
    "shields": 1
  }
}
```

This observation schema is the accepted contract and provides a restricted view suitable for human TUI rendering, scripted agents, and RL harnesses without exposing full engine state.

**Observation versioning contract:**

- `observationVersion`: semantic version (e.g., "1.0", "1.1", "2.0")
  - Major version bump: breaking schema changes (field removed or type changed)
  - Minor version bump: additive changes only (new optional fields)
  - Agents and TUI should validate and reject incompatible versions

- `schemaRevision`: monotonic integer for internal tracking and compatibility debugging

All 1.x versions maintain backward compatibility (additive only). Breaking changes move to 2.0 or later.

**Player interface compatibility policy:**
- `observationVersion`: semantic version (e.g., "1.0", "1.1", "2.0")
  - Major bump: breaking changes
  - Minor bump: additive changes only
  - Patch bump: documentation or internal-only changes
- `schemaRevision`: monotonic integer for compatibility logging and debugging
- Agents and TUI must reject incompatible major versions
- Minor versions remain compatible if the required fields remain present
- Battle result metadata should include the observation schema version for replay and debugging

**Shared player-facing contract:**
- The observation payload is the shared contract for both human and automated players.
- The TUI may enrich the same observation with presentation-only fields, but it must not mutate engine state.
- The RL harness uses the same deterministic observation payload directly for action selection.
- The action contract is shared across all player types: move actions at turn start, shield decisions only when a charged move is incoming.
- The engine is responsible for validation and fallback behavior; players never receive internal engine state.

**Visibility model for observations:**

SELF SIDE (fully visible):
- active Pokémon: species, currentHp (raw), maxHp (raw), hpPercentage, energy, statStages, fastMoveTurnsRemaining
- bench: slot, species, currentHp (raw), maxHp (raw), hpPercentage
- shields remaining count
- all move identities (fast and charged)
- move usage history
- switchCooldown: turns remaining before voluntary swap is available (0 = can swap now)

OPPONENT SIDE (limited visibility):
- active Pokémon: species, hpPercentage only (no raw HP values), plus the fast-move identity while its animation is in progress
- bench count only (not individual Pokémon species)
- shields remaining count
- lastUsedMove: the most recent move that resolved (fast or charged); in-progress fast moves are not reported here
- Hidden: opponent energy, charged-move identities, other unused move choices, cooldowns (including switchCooldown), exact fast-move turns remaining, and stat stages

This visibility model mirrors in-game information: players see opponent species and shield count, learn opponent moves after they resolve, track their own cooldowns for informed decisions, and use move history to predict future actions.

**3v3 visibility.** The observation schema is already team-size agnostic and does not change for three-Pokémon teams, so no observation-version bump is required. For a 3v3 observation, `self.bench` lists both non-active team members in team slot order with raw HP, max HP, and HP percentage (including fainted members); `self.forcedSwitchOptions` lists up to two candidate slots in team slot order while a forced choice is pending; and `opponent.benchCount` reports `2`.

Proposed JSON schema for the battle result payload contract:

```json
{
  "battleId": "string",
  "outcome": "participant_0_win | participant_1_win | draw",
  "winner": "string | null",
  "loser": "string | null",
  "participants": [
    {
      "participantId": "string",
      "side": "left | right",
      "rating": 750,
      "finalHp": 42,
      "maxHp": 100,
      "opponentDamage": 58,
      "opponentMaxHp": 100
    }
  ],
  "timeline": [
    {
      "turn": 0,
      "timestamp": 0,
      "events": [
        {
          "kind": "tap_interaction",
          "participantId": "string",
          "moveId": "string",
          "damage": 5
        },
        {
          "kind": "charged",
          "participantId": "string",
          "moveId": "string",
          "damage": 35,
          "shielded": false,
          "buffApplied": true
        },
        {
          "kind": "switch_available",
          "participantId": "string"
        },
        {
          "kind": "faint",
          "participantId": "string",
          "species": "string"
        },
        {
          "kind": "tap_interaction_wait",
          "participantId": "string",
          "durationMs": 500
        }
      ]
    }
  ],
  "totalTurns": 15,
  "battleDuration": 7500,
  "termination": "knockout"
}
```

This result payload schema is the accepted contract and is the final output of the engine, providing the complete state and timeline necessary for replay, ranking, and analysis. It directly supports 1v1 parity with the pvpoke-style result contract.

**First gap category complete:** All canonical runtime data contracts have been defined and approved.

### 4.2 Immutability rule

The engine must never mutate shared battle state during decision-making.

Instead:

- current turn input is an immutable snapshot
- participant decisions are collected from that snapshot
- the engine resolves actions against the snapshot
- the result is a new immutable snapshot for the next turn

## 5. Participant and Player Model

### 5.1 Participant

A participant represents one of the two trainers (sides) in the simulation. A player is the controller or decision backend attached to a participant; trainer and side are synonyms for participant.

It should support:

- registration during initialization
- action selection through a limited observation interface
- deterministic, reproducible action requests
- optional human or automated backends

### 5.2 Player-side restriction

The participant must not receive direct mutable access to the engine state.

It should only receive:

- limited visible team information
- visible HP/energy information
- own stat stages and visible cooldown windows
- known move availability and charging state
- turn number or phase
- explicitly permitted opponent information

## 6. Observation and Action Contracts

### 6.1 Observation contract

The observation contract should expose a stable, versioned view of the battle that is suitable for:

- human TUI rendering
- scripted or deterministic agents
- reinforcement-learning harnesses

### 6.2 Action contract

The action contract should return a normalized action decision object rather than a reference into the engine state.

Expected action families:

- fast move
- charged move
- swap
- wait
- future normalized battle actions

When `forcedSwitchOptions` is non-empty, the participant must submit a `swap` action selecting one of those slots. This is a no-turn continuation, not a quick swap. The pending choice remains in the snapshot if the request is missing, stale, duplicated, or selects an unavailable slot.

**Note**: Shield decisions are **not** part of the action contract. Shield decisions are requested asynchronously during turn resolution when a charged move is about to hit the target. They do not advance the turn counter and are a separate decision interface.

### 6.3 Shield decision contract

When a charged move targets a defender during turn resolution, the engine requests a binary shield decision from the defender:

- **No prior knowledge**: the defender does not see which move is incoming or its base damage
- **Based on observation**: the defender decides using their visible state (own HP, energy, opponent's visible state, remaining shields)
- **Asynchronous within turn**: the decision occurs during turn resolution and does not consume a turn or action slot
- **Deterministic fallback**: if the defender cannot or does not respond, the default is no-shield

The shield response is a separate request, not a player action:

```json
{
  "participantId": "string",
  "turn": 0,
  "decision": "shield | no_shield"
}
```

Only one matching decision for the defending participant and current turn is accepted. Missing, duplicate, stale, or unavailable shield decisions resolve as no-shield. A shield request contains no incoming move identity or damage information.

### 6.4 Robustness requirement

Invalid or unsupported actions should degrade predictably via fallback behavior rather than causing engine corruption.

**Fallback strategy**:
- Missing or invalid move action: default to `wait`
- Invalid charged move with insufficient energy: degrade to `fast move` if legal, otherwise `wait`
- Invalid swap with no available bench: default to `wait`
- Missing or invalid shield decision: default to `no-shield`
- Timeout handling: move actions and shield decisions should have explicit timeouts and log the timeout for debugging

Shield decisions that timeout or are unavailable default to no-shield.

## 7. Turn Resolution Model

### 7.1 State transition function

The engine transition should be modeled as:

- Input: current immutable snapshot + participant action requests
- Output: next immutable snapshot

### 7.2 Action collection phase

At the start of each turn:

1. the engine asks each registered participant for an action using the observation view
2. the actions are normalized into engine action types
3. the engine validates them against current rule constraints

### 7.3 Resolution phase

The engine resolves actions according to the battle rules already documented in the spec and supporting pvpoke battle notes.

This includes:

- action priority and ordering
- swap timing relative to incoming damage
- charged attack start and completion timing
- end-of-turn damage and energy gain timing
- forced swaps after fainting

### 7.4 History generation

Every transition should emit or retain enough data to support:

- battle replay
- debugging
- turn-by-turn analysis
- export to external tools

### 7.5 Replay recording and serialization

The battle runner owns the current snapshot and transition orchestration; it does not retain replay history. After each successful transition, including no-turn forced-switch continuations, it may notify optional observers with an immutable transition record containing:

- the transition sequence index and turn before and after resolution
- the participant action requests submitted for the transition
- the shield decisions submitted for the transition
- the timeline events emitted by the transition
- read-only access to the before and after snapshots for observers that need them

The observer notification occurs only after the transition succeeds and must not mutate either snapshot. When actions are collected through an internal selector, the notification includes the actual requests produced by that selector, not only requests supplied directly by a caller.

A replay recorder is an external observer and owns retention and serialization. A versioned replay artifact contains the initial snapshot, including its `rngState` and optional `maxTurns`, and an ordered record of each transition's action requests, shield decisions, and emitted events. Each event is stored once in the replay history; the artifact does not store a full resulting snapshot for every transition. Replaying starts from the initial snapshot, supplies the recorded requests and decisions to the resolver in order, and verifies the generated events against the recorded events. The budget is a live-play termination condition and a result-construction input; it does not add a replay transition.

Replay artifacts identify the rules and battle-data catalog revision used to produce them. Replay requires a compatible revision. Optional checkpoints may be added for seeking or faster verification, but must not duplicate the prior event history; a checkpoint stores state plus a position in the single event stream.

## 8. Battle Result Contract

For the 1v1 milestone, the engine must return a battle result payload with:

- ordered timeline of events
- per-side rating
- winner/loser summary
- a `termination` reason, always present: `knockout` for a battle decided by faints (including a simultaneous-KO draw), or `turn_budget_exceeded` for a budget stop
- enough state to compare against the documented pvpoke output behavior

The rating calculation should follow the documented formula:

$$
\text{rating} = \left\lfloor 500 \cdot \frac{\text{opponent HP damage}}{\text{opponent max HP}} + 500 \cdot \frac{\text{self remaining HP}}{\text{self max HP}} \right\rfloor
$$

When `BattleSetup.maxTurns` is `Some`, it must be at least one and the battle stops after that many resolved turns. Any pending forced-swap choice is resolved before the budget is applied. If both teams still have living Pokémon at that point, the outcome is resolved by unfainted Pokémon count, then total remaining team HP, then a draw; a queued charged move that has not resolved is not executed. `termination` is `turn_budget_exceeded` for that case and `knockout` otherwise, including a simultaneous-KO draw. With `maxTurns: None` the engine has no budget and relies on team state to finish, matching the existing compatibility baseline.

## 9. TUI Component

The TUI is a separate presentation layer intended for manual debugging.

Its responsibilities:

- render current game state in terminal form
- allow human input for actions during a battle
- interpret turn progression and important events
- display HP, energy, and timeline progress

The TUI must remain a thin presentation concern and must not own battle logic.

## 10. Engineering Execution Plan

### Phase 1: 1v1 compatibility baseline

- establish immutable state snapshot model
- implement minimal battle loop
- wire player action interface
- produce timeline and rating output
- validate parity against known baseline behavior

### Phase 2: generic structural expansion and 3v3 validation

- widen team-size support beyond the current baseline
- generalize action ordering for larger teams while preserving the two-participant model
- expand the observation model for multi-Pokémon team visibility
- preserve replayability and deterministic transition semantics

Milestone 2 validates the standard symmetric 3v3 shape without changing the generic-N engine:

- run a three-Pokémon-per-participant battle end-to-end, including the third team slot
- verify self bench ordering and opponent bench count in observations
- verify two-option forced-switch ordering and sole auto-replacement
- verify team totals and ratings aggregate all three Pokémon
- confirm replay and determinism at 3v3
- add cross-engine 3v3 fixtures and document any remaining normalization deltas

## 11. Verification Strategy

Validation should confirm:

- deterministic turn ordering under fixed input
- reproducible histories
- engine / player separation
- correct fallback for incomplete or invalid actions
- battle result shape and rating consistency
- stable TUI behavior as a display-only surface

## 13. Turn-Resolution Semantics

The engine resolves each turn deterministically using the following model:

### 13.1 Pre-turn state check

Before action collection, check for in-progress fast moves from the previous turn:
- If both participants have fast moves in-progress, only the turn clock advances (decrement durations)
- No further actions are processed; the turn is a clock-only progression

### 13.2 Action and decision collection

For each participant, collect one input at the start of the turn:

1. **Action request**: move choice (fast move, charged move, swap, or wait)

Shield decisions are **not** collected at turn start. Instead, they are requested **during turn resolution** when a charged move is about to be applied to a target. The shield decision is asynchronous and does not advance the turn counter—it occurs within the turn resolution phase.

### 13.3 Action execution order

Execute actions in this priority order:
1. **Swaps** (all swaps execute first, no damage yet)
2. **Charged moves** (ordered by CMP: higher attack stat goes first; equal attack uses a seeded 50/50 coin flip)
3. **Fast moves** (all queued for damage application at end-of-turn)

### 13.4 Charged move resolution with CMP cascade and shield decision

For each charged move in CMP order:
- If opponent has an in-progress fast move, complete it immediately (damage still applies if attacker survives)
- **Request shield decision from defender** (asynchronous, within the turn, does not advance turn counter)
- Calculate base damage
- Apply shield if defender chose to shield (reduces damage to 1, consumes one shield)
- Apply damage to defender
- Roll `buffApplyChance` from the snapshot RNG state and apply `buffs` to the configured target; shield mitigation does not suppress effects
- Record `buffApplied` on the charged timeline event when the move has an effect
- **Cascade check**: if defender faints:
  - Cancel defender's in-progress fast move (damage never applies)
  - Cancel defender's queued charged move (does not fire)
  - Trigger forced swap logic (see section 13.6)

### 13.5 Fast move resolution

For fast moves in queue:
- Only queue damage if source is NOT fainted (killed by opponent's charged move)
- Track remaining duration in `fastMoveTurnsRemaining` (one turn is 500 ms)
- While turns remain, lock that participant's action and record `tap interaction wait`
- On completion, apply damage and energy gain at end-of-turn
- If a charged move resolves while the opponent's fast move is in progress, force it to complete after charged damage; cancel it if its user faints

### 13.6 End-of-turn resolution

1. Apply all queued fast move damage
2. Apply all energy gains (cannot be used until next turn)
3. Reset fast move cooldowns for completed moves
4. Detect any faints from queued damage
5. Process forced swaps: auto-select the sole living bench Pokémon; when multiple living bench Pokémon remain, persist their slots as a pending choice for that trainer
6. Advance each participant's voluntary-switch cooldown by one turn; after the faint and replacement events, emit one `switchAvailable` event for a participant whose cooldown reaches zero and that still has a living bench Pokémon
7. Record timeline events for all actions and damage
8. Finalize snapshot for next turn

The runner applies the turn budget after the transition and after any pending forced-swap continuation, so a budget-terminated snapshot has no pending replacement choice.

### 13.7 Key determinism rules

- **Simultaneous KOs are possible**: both participants can faint on the same turn if both survive charged moves and their fast moves both apply damage
- **Energy cannot be spent in the turn it is gained**: end-of-turn energy gain becomes available starting next turn
- **CMP controls charged move ordering**: higher attack stat charged move resolves first; equal attack uses one deterministic RNG draw for a 50/50 winner; if the first move faints its target, the target's queued charged move does not fire
- **Forced completion of in-progress fast moves**: when opponent uses charged move, any in-progress fast move completes immediately (but only applies damage if attacker survives the charged move)
- **Temporary implementation deviation**: the current MVP resolves equal-attack charged CMP left-first; replace this with the specified seeded coin flip. Other equal-priority action ordering remains left-to-right.
- **Forced replacement choice**: candidate slots are emitted in team slot order; the trainer chooses among multiple living candidates without consuming a turn, and the sole living candidate is selected automatically
- **Switch cooldown expiry is observable**: a voluntary swap starts a 90-turn cooldown, and the turn that decrements it to zero emits exactly one `switchAvailable` event for that participant after the faint and replacement events, provided a living bench Pokémon exists. Forced replacements neither start nor reset the cooldown.
- **Turn-budget termination is deterministic**: `maxTurns` must be at least one. When the budget is reached, any pending forced-swap choice is resolved first; if both teams still have living Pokémon, the winner is chosen by unfainted Pokémon count, then total remaining team HP, then a draw. An unresolved queued charged move is not executed. The result records `turn_budget_exceeded`.

### 13.8 Timeline events

The following event types are recorded during turn resolution:
- `tap interaction`: fast move starts or completes
- `charged <type>`: charged move is used (includes damage and shield status)
- `switchAvailable`: a participant's voluntary-switch cooldown has expired and the participant has a living bench target
- `faint`: Pokémon faints
- `tap interaction wait`: fast move is still in-progress, waiting for completion

`switchAvailable` is per participant and is emitted after that turn's faint and replacement events when the cooldown reaches zero and a living bench target exists. A pending forced-swap choice still must be resolved before a voluntary swap can be submitted. It is not a battle-wide 45-second display marker; PvPoke's single global marker is documented as a compatibility delta in §12.7. In the serialized result, the event `kind` values are `tap_interaction`, `charged`, `switch_available`, `faint`, and `tap_interaction_wait`; swaps use `swap`.

## 12. Accepted Design Resolutions

The following design decisions have been accepted and are now part of the implementation baseline:

### 12.1 Canonical runtime mappings

- The engine’s canonical state remains the source of truth for HP, energy, cooldowns, shields, and team state.
- pvpoke runtime semantics are treated as compatibility targets for validation, not as a direct object mapping.
- The battle runtime must preserve the exact timing semantics for energy gain, damage application, charged attacks, and swap ordering.

### 12.2 Move timing and energy semantics

- A charged move is queued at turn start and begins at the start of the next turn.
- Damage resolves at the end of the turn.
- Energy gained during a turn is not spendable until the following turn.
- Energy is capped at 100. A fast move's gain is clamped at the cap and the overflow is discarded, matching PvPoke; `startingEnergy` is clamped the same way during setup.
- A charged move that would otherwise kill the target still resolves if it is valid and queued under the turn-order rules.

### 12.3 Shield and mitigation rules

- Shield decisions are requested during turn resolution and do not advance the turn counter.
- Shielding reduces incoming damage according to the battle rules and consumes one shield.
- The defender receives no prior knowledge of the incoming move identity or exact base damage before deciding.

### 12.4 Swap and forced-swap semantics

- Swaps resolve before damage.
- Quick swaps consume a turn.
- A voluntary swap starts a 45-second switch cooldown (90 turns at 500 ms per turn); the swap's own turn counts toward the cooldown.
- The turn that decrements the voluntary-switch cooldown to zero emits one `switchAvailable` event for that participant after that turn's faint and replacement events, provided the participant has at least one living bench Pokémon. A pending forced-swap choice must be resolved before a voluntary swap can be submitted.
- Forced swaps after a faint do not consume a turn.
- Forced swaps do not start or reset the voluntary switch cooldown.
- If multiple living bench Pokémon remain after a faint, the trainer chooses the replacement; if exactly one remains, select it automatically.
- Pending forced-switch choices are snapshot state and are exposed to that participant as `forcedSwitchOptions` until a valid slot is selected.
- Swap timing remains deterministic and does not depend on network variance.
- When a Pokémon leaves the active slot and enters the bench, reset `statStages` to zero. Preserve persistent state such as HP and energy.

### 12.5 Module ownership and API boundaries

- The battle engine owns the canonical immutable turn snapshot.
- The player interface owns observation generation and action normalization.
- The resolver owns action ordering and all battle-state transitions.
- The battle runner owns current-state orchestration, not accumulated replay history.
- Replay observers receive immutable successful-transition notifications; external replay recorders own history retention and serialization and must not mutate live engine state.
- Replay history stores initial state and transition inputs/events once; it does not retain a full timeline-bearing snapshot for every step.
- The TUI is a presentation concern and must not mutate live engine state.

### 12.6 Validation strategy

- Rule-level unit tests cover move ordering, shield behavior, swap timing, and energy timing.
- Snapshot-transition tests assert exact next-state output for a fixed input set.
- Replay tests validate that generated timelines reconstruct the same battle state.
- Property tests cover invariants that must hold for every legal battle: determinism, replay equivalence, snapshot JSON fidelity, turn progression, and HP/energy/shield bounds. They assert invariants over generated inputs and do not replace the exact-value unit tests, which pin specific rule outputs.
- Observation contract tests validate version compatibility and explicit visibility rules.

### 12.7 PvPoke compatibility fixture contract

Compatibility fixtures are versioned JSON files generated against a pinned PvPoke source revision and its matching Game Master data. The committed fixtures are the offline golden inputs for Rust tests; the reference runtime is invoked only by an explicit fixture-generation command.

Each fixture contains:

- `fixtureVersion`: fixture format version, initially `1`
- `caseId`: stable, unique scenario name
- `reference`: upstream repository, exact source commit, Game Master data blob/revision, and generator/normalizer revision
- `input.battleSetup`: battle ID, RNG seed, and the two ordered participants, including controller type, starting shields, and each Pokémon's ID, build input, fast move, charged moves, and optional `startingHp`/`startingEnergy` overrides. Each participant's `team` is ordered by team slot; the first entry is the initial active Pokémon.
- `input.steps`: ordered resolver calls; each step contains the participant action requests and shield decisions supplied for that call. A normal turn step uses the default `stepKind` of `"turn"`, must contain requests for both participants, and advances the fixture turn by one. A no-turn forced-switch continuation uses `stepKind: "forcedSwitch"`; it shares the turn number of the next normal step, contains only `swap` requests for participants with a pending forced replacement, and does not advance the turn. It must immediately follow the step whose resolution created the pending choice. `repeatCount` is only valid on normal turn steps; expansion increments each request/decision turn once per repetition.
- `expectedResult`: the complete normalized `BattleResult` contract, including outcome, `termination` (`knockout` for the current fixtures), participants and ratings, duration, and ordered timeline. Team results aggregate every team member's HP rather than only the active Pokémon. The generator emits `termination: "knockout"` for every cross-engine fixture because none of them uses a turn budget.

Action requests and shield decisions use the engine's existing JSON contracts. The fixture normalizer maps PvPoke output into the `BattleResult` contract without discarding provenance. A fixture comparison is exact for all normalized fields and timeline ordering; any field that cannot be mapped faithfully must be documented as an intentional compatibility delta rather than silently omitted. Failure output identifies the fixture ID and first differing JSON path.

One known timeline normalization delta is the `tap interaction wait` marker PvPoke emits for the participant whose queued charged move resolves on that turn. Rust represents the charged action lock in snapshot state and emits the charged event, but does not emit a separate wait event for that lock. The normalizer omits only this marker when it coincides with the queued charged-move resolution for that participant's active Pokémon; wait events for incomplete multi-turn fast moves remain in comparisons.

Multi-Pokémon fixtures add the following normalization rules and reference limitations:

- PvPoke's `simulate()` loop stops when either active Pokémon faints and never selects a replacement itself. The harness instead starts the reference battle and calls its per-turn step function directly, continuing after a faint and installing the replacement before the next step. This makes the reference behave like the engine's no-turn forced-switch continuation; it does not change the reference's move or damage rules.
- PvPoke's simulated timeline has no `switch` event. The harness synthesizes a `swap` event from each accepted voluntary switch, from each automatic sole replacement, and from each scripted forced replacement. The event records the incoming `species`. Voluntary swaps are emitted before that turn's damage events; faint and forced-replacement swaps are emitted after the faint event on the faint turn, matching engine ordering.
- PvPoke shields are stored on the active Pokémon in simulation, while the engine tracks shields per participant. Before a team member is installed, the harness synchronizes every bench member's starting shields to the participant's current remaining shields so shields do not reset on a switch.
- PvPoke's sandbox switch lookup only recognizes a team-index action when the outgoing Pokémon's charged-move array is longer than that index. The harness pads the charged-move array with a harmless unused move when a fixture uses a team larger than the natural two-move array; the padding never appears in a scripted action or expected result.
- A 3v3 fixture exercises the third team slot. The harness pads every team member's charged-move array to length three so PvPoke's sandbox switch lookup can address slot 2; the padded move is never scripted or compared. The existing cross-engine limits still apply: no same-turn voluntary swap against incoming damage, no charged-move knockout that leaves a living bench replacement, and no simultaneous knockout.
- PvPoke resolves a switch and the opponent's fast move in the same turn using references captured before the switch, so incoming damage can target the outgoing Pokémon. The engine intentionally resolves swaps before damage. Fixtures therefore use same-turn voluntary swaps only when both participants switch or the opponent waits; the engine's swap-before-damage rule remains covered by targeted Rust tests.
- PvPoke emits a single battle-wide `switchAvailable` display marker at 45 seconds of matchup time, independent of its switch timer. The engine instead emits one `switchAvailable` per participant when that participant's voluntary-switch cooldown (90 turns, started by a voluntary swap) reaches zero. Because the events differ in both meaning and timing, cross-engine fixtures do not cross PvPoke's 45-second marker; the engine event is covered by Rust unit tests.
- Expected ratings for a multi-Pokémon team are derived from summed team HP with the same formula the engine uses. PvPoke's own battle-rating helper only considers the two active Pokémon, so it is not used as the oracle for team totals.
- PvPoke applies charged-move damage during the request step, while the engine resolves the queued move at the start of the following turn. The harness accounts for that offset when a charged move finishes the battle: the fixture must include the following normal step, and the charged event and faint are normalized onto that resolution turn.
- Simultaneous knockouts are not used in cross-engine fixtures. PvPoke emits the faint events in participant order, while the engine emits them in damage-resolution order, so the final event ordering can differ even when the outcome and HP totals agree. Simultaneous KO behavior remains covered by engine tests.
- Multi-team faint/replacement fixtures currently use fast-move knockouts. A charged-move knockout that leaves a living bench replacement is not yet used cross-engine because the reference applies the charged damage one step earlier than the engine; that path remains covered by engine tests until the replacement timing is reconciled.

Each committed fixture is self-contained with respect to battle inputs and expected output. It does not embed the PvPoke source or Game Master file; the provenance identifies the pinned external oracle. Normal Rust tests consume committed goldens offline. Regeneration requires the pinned PvPoke checkout and matching Game Master revision, and must be an explicit command so expected output changes can be reviewed.

The initial fixture set starts with a deterministic neutral fast-move battle, then adds shielded and unshielded charged moves, 100-energy cap overflow, type effectiveness, deterministic charged effects, multi-turn fast moves, swaps, and faint/replacement behavior. Chance-based or equal-CMP fixtures are included only if the reference RNG algorithm and draw ordering reproduce the same outcomes; otherwise those behaviors remain covered by seeded engine tests without asserting cross-engine RNG parity.

#### Compatibility coverage matrix

| Behavior | Cross-engine coverage | Engine-only coverage or documented delta |
| --- | --- | --- |
| Neutral fast moves | `neutral-tackle-pidgey-rattata` | — |
| Unshielded charged move | `charged-surf-unshielded` | — |
| Shielded charged move | `charged-surf-shielded` | — |
| 100-energy cap and discarded overflow | `energy-cap-overflow-discarded` | — |
| Starting HP override | `starting-hp-override` | — |
| Type effectiveness | `fast-type-effectiveness-water-gun-charmander` | — |
| Guaranteed charged effect | `charged-icy-wind-guaranteed-debuff` | — |
| Voluntary swap | `multi-voluntary-swap` | — |
| Sole forced replacement | `multi-faint-sole-replacement` | — |
| Multi-bench forced choice | `multi-forced-switch-choice` | — |
| Team totals, ratings, and team-wipe outcome | `multi-voluntary-swap`, `team-3v3-voluntary-swap` | — |
| 3v3 voluntary swaps through slots 1 and 2 | `team-3v3-voluntary-swap` | — |
| 3v3 forced choice with two living bench | `team-3v3-forced-replacements` | — |
| 3v3 sole replacement and team wipe | `team-3v3-forced-replacements` | — |
| Same-turn voluntary swap plus incoming damage | Not used (swap-before-damage ordering differs) | Targeted Rust tests |
| Simultaneous-KO event ordering | Not used (faint ordering differs) | Targeted Rust tests |
| Charged-move KO with a living bench replacement | Not used (reference damage offset) | Targeted Rust tests |
| Chance-based effects and equal-CMP ordering | Not used (unseeded reference RNG) | Seeded Rust tests; non-parity documented above |
| `switchAvailable` timing | Not used (PvPoke global 45 s marker vs. per-participant cooldown) | Rust unit tests |
| Turn-budget termination | No reference equivalent | Rust unit and replay tests |
| Random player decisions | No reference equivalent (scripted actions only) | Not applicable |

Milestone 2 adds full 3v3 coverage through `team-3v3-voluntary-swap` and `team-3v3-forced-replacements`. Any 3v3-specific delta discovered during fixture generation is documented above before a fixture is accepted.

### RNG, chance-based effects, and equal-CMP ordering

PvPoke calls the browser's unseeded `Math.random()` directly, while this engine consumes draws from a seeded `rng_state` carried in the snapshot. Because the harness cannot intercept or seed PvPoke's `Math.random()` without patching the reference runtime, cross-engine RNG parity cannot be asserted, and chance-based or equal-CMP outcomes are intentionally excluded from committed fixtures.

The following behaviors differ between the two runtimes and are therefore not used as cross-engine oracles:

- **Buff/chance application.** PvPoke rolls `Math.random()` against `buffApplyChance` (Battle.js), with a deterministic `buffApplyMeter` fallback in default sim mode. The engine rolls once from `rng_state` per charged-move resolution (transition.rs `roll_chance`). Draw counts and ordering differ, so a fixture that depends on a sub-1.0 effect chance would not reproduce identically. Guaranteed effects (`buffApplyChance == 1`) are covered by existing fixtures such as `charged-icy-wind-guaranteed-debuff`.
- **Equal-CMP charged-move ordering.** When both participants have equal attack stats, PvPoke disables priority and relies on stable insertion-order tie-breaks in its action queue. The engine consumes one `rng_state` draw for a seeded 50/50 coin flip (transition.rs `equal_attack_priority`). Outcomes can diverge even when both sides act identically. Matchups with unequal attack stats avoid this entirely and remain the cross-engine baseline.
- **Random player decisions.** PvPoke's `decisionMethod == "random"` uses weighted `Math.random()` choices for shields and actions; the engine's sandbox only accepts scripted decisions, so there is no equivalent reference behavior to compare against.

These behaviors remain covered by seeded engine unit tests (`chance_based_charged_effects_are_reproducible_from_snapshot_rng_state`, `equal_attack_charged_moves_use_seeded_coin_flip_and_replay_deterministically`) rather than by PvPoke compatibility fixtures. If a future change seeds PvPoke's `Math.random()` inside the harness, this delta can be revisited and compatible fixtures added.

## 13. Remaining Open Design Questions

The blueprint still leaves the following as explicit follow-up items for implementation detail work:

- the final, exhaustive event schema for the replay timeline
- any additional compatibility deltas to document when matching edge-case pvpoke behaviors
