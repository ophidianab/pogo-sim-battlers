use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BattleSnapshot {
    pub(crate) battle_id: String,
    pub(crate) turn: u32,
    #[serde(default)]
    pub(crate) rng_state: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) max_turns: Option<u32>,
    pub(crate) participants: Vec<ParticipantState>,
    #[serde(default)]
    pub(crate) pending_charged_moves: Vec<PendingChargedMove>,
    #[serde(default)]
    pub(crate) pending_forced_swaps: Vec<PendingForcedSwap>,
    #[serde(default)]
    pub(crate) timeline: Vec<TurnRecord>,
    #[serde(default)]
    pub(crate) metadata: BTreeMap<String, String>,
}

impl BattleSnapshot {
    pub fn new(
        battle_id: impl Into<String>,
        rng_state: u64,
        participants: Vec<ParticipantState>,
    ) -> Self {
        Self {
            battle_id: battle_id.into(),
            turn: 0,
            rng_state,
            max_turns: None,
            participants,
            pending_charged_moves: Vec::new(),
            pending_forced_swaps: Vec::new(),
            timeline: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    pub fn with_turn(mut self, turn: u32) -> Self {
        self.turn = turn;
        self
    }

    pub fn with_max_turns(mut self, max_turns: Option<u32>) -> Self {
        self.max_turns = max_turns;
        self
    }

    pub fn with_pending_charged_moves(mut self, moves: Vec<PendingChargedMove>) -> Self {
        self.pending_charged_moves = moves;
        self
    }

    pub fn with_pending_forced_swaps(mut self, swaps: Vec<PendingForcedSwap>) -> Self {
        self.pending_forced_swaps = swaps;
        self
    }

    pub fn with_timeline(mut self, timeline: Vec<TurnRecord>) -> Self {
        self.timeline = timeline;
        self
    }

    pub fn with_metadata(mut self, metadata: BTreeMap<String, String>) -> Self {
        self.metadata = metadata;
        self
    }

    pub fn battle_id(&self) -> &str {
        &self.battle_id
    }

    pub fn turn(&self) -> u32 {
        self.turn
    }

    pub fn rng_state(&self) -> u64 {
        self.rng_state
    }

    pub fn max_turns(&self) -> Option<u32> {
        self.max_turns
    }

    pub fn budget_exhausted(&self) -> bool {
        self.max_turns
            .is_some_and(|max_turns| self.turn >= max_turns)
    }

    pub fn participants(&self) -> &[ParticipantState] {
        &self.participants
    }

    pub fn pending_charged_moves(&self) -> &[PendingChargedMove] {
        &self.pending_charged_moves
    }

    pub fn pending_forced_swaps(&self) -> &[PendingForcedSwap] {
        &self.pending_forced_swaps
    }

    pub fn timeline(&self) -> &[TurnRecord] {
        &self.timeline
    }

    pub fn metadata(&self) -> &BTreeMap<String, String> {
        &self.metadata
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantState {
    pub participant_id: String,
    pub controller_type: ControllerType,
    pub side: Side,
    pub active_pokemon_index: usize,
    pub team: Vec<PokemonState>,
    pub shields_remaining: u8,
    pub switch_cooldown_turns: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingForcedSwap {
    pub participant_id: String,
    pub options: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingChargedMove {
    pub participant_id: String,
    pub move_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerType {
    Human,
    Ai,
    Scripted,
    Rl,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PokemonBuildInput {
    pub species_id: String,
    pub level: f32,
    pub ivs: IndividualValues,
    pub shadow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndividualValues {
    pub attack: u8,
    pub defense: u8,
    pub hp: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PokemonState {
    pub slot: usize,
    pub pokemon_id: String,
    pub species: String,
    pub is_active: bool,
    pub current_hp: u32,
    pub max_hp: u32,
    pub combat_stats: CombatStats,
    #[serde(default)]
    pub stat_stages: StatStages,
    pub energy: u32,
    #[serde(default)]
    pub pending_energy_gain: u32,
    pub cooldowns: Cooldowns,
    pub move_state: MoveState,
    pub flags: PokemonFlags,
}

impl PokemonState {
    pub fn reset_stat_stages_on_switch_out(&mut self) {
        self.stat_stages = StatStages::default();
    }

    pub fn cancel_fast_move(&mut self) {
        self.move_state.fast_move_turns_remaining = 0;
        self.pending_energy_gain = 0;
        self.cooldowns.fast_move_ms = 0;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CombatStats {
    pub attack: f64,
    pub defense: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "StatStagesInput")]
pub struct StatStages {
    attack: i8,
    defense: i8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatStagesInput {
    attack: i8,
    defense: i8,
}

impl StatStages {
    pub const MIN: i8 = -4;
    pub const MAX: i8 = 4;
    pub const BUFF_DIVISOR: f64 = 4.0;

    pub fn new(attack: i8, defense: i8) -> Self {
        Self {
            attack: attack.clamp(Self::MIN, Self::MAX),
            defense: defense.clamp(Self::MIN, Self::MAX),
        }
    }

    pub fn attack_stage(&self) -> i8 {
        self.attack
    }

    pub fn defense_stage(&self) -> i8 {
        self.defense
    }

    pub fn apply_attack_delta(&mut self, delta: i8) {
        self.attack = self
            .attack
            .saturating_add(delta)
            .clamp(Self::MIN, Self::MAX);
    }

    pub fn apply_defense_delta(&mut self, delta: i8) {
        self.defense = self
            .defense
            .saturating_add(delta)
            .clamp(Self::MIN, Self::MAX);
    }

    pub fn attack_multiplier(&self) -> f64 {
        Self::multiplier(self.attack)
    }

    pub fn defense_multiplier(&self) -> f64 {
        Self::multiplier(self.defense)
    }

    fn multiplier(stage: i8) -> f64 {
        let stage = f64::from(stage.clamp(Self::MIN, Self::MAX));
        if stage > 0.0 {
            (Self::BUFF_DIVISOR + stage) / Self::BUFF_DIVISOR
        } else {
            Self::BUFF_DIVISOR / (Self::BUFF_DIVISOR - stage)
        }
    }
}

impl From<StatStagesInput> for StatStages {
    fn from(input: StatStagesInput) -> Self {
        Self::new(input.attack, input.defense)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cooldowns {
    pub fast_move_ms: u32,
    pub charged_move_ms: u32,
    pub swap_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveState {
    pub fast_move: String,
    #[serde(default)]
    pub fast_move_turns_remaining: u32,
    pub charged_moves: Vec<String>,
    pub charged_ready: bool,
    pub pending_charge: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PokemonFlags {
    pub fainted: bool,
    pub shielded: bool,
    pub shadow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionRequest {
    pub participant_id: String,
    pub turn: u32,
    #[serde(flatten)]
    pub action: PlayerAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "actionType",
    content = "payload",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlayerAction {
    FastMove { move_id: String },
    ChargedMove { move_id: String },
    Swap { target_slot: usize },
    Wait,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShieldDecision {
    Shield,
    NoShield,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShieldDecisionRequest {
    pub participant_id: String,
    pub turn: u32,
    pub decision: ShieldDecision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub observation_version: String,
    pub schema_revision: u64,
    pub turn: u32,
    #[serde(rename = "self")]
    pub self_view: SelfObservation,
    pub opponent: OpponentObservation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfObservation {
    pub participant_id: String,
    pub side: Side,
    pub active: ObservedPokemon,
    pub bench: Vec<ObservedPokemon>,
    pub forced_switch_options: Vec<ObservedPokemon>,
    pub shields: u8,
    pub switch_cooldown_turns: u32,
    pub move_usage_history: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentObservation {
    pub participant_id: String,
    pub side: Side,
    pub active: OpponentActiveObservation,
    pub bench_count: usize,
    pub shields: u8,
    pub last_used_move: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedPokemon {
    pub slot: usize,
    pub species: String,
    pub current_hp: u32,
    pub max_hp: u32,
    pub hp_percentage: f32,
    pub energy: u32,
    pub stat_stages: StatStages,
    pub fast_move: String,
    pub fast_move_turns_remaining: u32,
    pub charged_moves: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentActiveObservation {
    pub species: String,
    pub hp_percentage: f32,
    pub fast_move_in_progress: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnRecord {
    pub turn: u32,
    pub timestamp: u64,
    pub events: Vec<TimelineEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    pub kind: TimelineEventKind,
    pub participant_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_participant_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shielded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buff_applied: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub species: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineEventKind {
    TapInteraction,
    Charged,
    Swap,
    SwitchAvailable,
    Faint,
    TapInteractionWait,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BattleResult {
    pub battle_id: String,
    pub outcome: BattleOutcome,
    pub winner: Option<String>,
    pub loser: Option<String>,
    pub participants: Vec<ParticipantResult>,
    pub timeline: Vec<TurnRecord>,
    pub total_turns: u32,
    #[serde(rename = "battleDuration")]
    pub battle_duration_ms: u64,
    #[serde(default)]
    pub termination: BattleTermination,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleTermination {
    /// The battle was decided by faints, including a simultaneous-KO draw.
    #[default]
    Knockout,
    /// The battle reached the configured turn budget while both teams still had
    /// living Pokémon. The winner is chosen by unfainted count, then remaining HP.
    TurnBudgetExceeded,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleOutcome {
    #[serde(rename = "participant_0_win")]
    Participant0Win,
    #[serde(rename = "participant_1_win")]
    Participant1Win,
    Draw,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantResult {
    pub participant_id: String,
    pub side: Side,
    pub rating: u16,
    pub final_hp: u32,
    pub max_hp: u32,
    pub opponent_damage: u32,
    pub opponent_max_hp: u32,
}

#[cfg(test)]
mod tests {
    use super::{ActionRequest, IndividualValues, PlayerAction, PokemonBuildInput, StatStages};

    #[test]
    fn action_request_uses_contract_field_names_and_keeps_shields_separate() {
        let request = ActionRequest {
            participant_id: "left-player".to_owned(),
            turn: 3,
            action: PlayerAction::ChargedMove {
                move_id: "move-1".to_owned(),
            },
        };

        let json = serde_json::to_value(&request).unwrap();

        assert_eq!(json["participantId"], "left-player");
        assert_eq!(json["turn"], 3);
        assert_eq!(json["actionType"], "chargedMove");
        assert_eq!(json["payload"]["moveId"], "move-1");
        assert!(json["payload"].get("shield").is_none());
    }

    #[test]
    fn pokemon_build_input_serializes_level_ivs_and_shadow_status() {
        let build = PokemonBuildInput {
            species_id: "bulbasaur".to_owned(),
            level: 20.5,
            ivs: IndividualValues {
                attack: 10,
                defense: 11,
                hp: 12,
            },
            shadow: false,
        };

        let json = serde_json::to_value(build).unwrap();

        assert_eq!(json["speciesId"], "bulbasaur");
        assert_eq!(json["level"], 20.5);
        assert_eq!(json["ivs"]["attack"], 10);
        assert_eq!(json["shadow"], false);
    }

    #[test]
    fn stat_stages_apply_documented_multipliers_and_clamp_to_four_stages() {
        let mut stages = StatStages::default();
        assert_eq!(stages.attack_multiplier(), 1.0);
        assert_eq!(stages.defense_multiplier(), 1.0);

        stages.apply_attack_delta(6);
        stages.apply_defense_delta(2);
        assert_eq!(stages.attack_stage(), 4);
        assert_eq!(stages.attack_multiplier(), 2.0);
        assert_eq!(stages.defense_stage(), 2);
        assert_eq!(stages.defense_multiplier(), 1.5);

        stages.apply_attack_delta(-9);
        assert_eq!(stages.attack_stage(), -4);
        assert_eq!(stages.attack_multiplier(), 0.5);
    }

    #[test]
    fn deserialized_stat_stages_are_clamped() {
        let stages: StatStages =
            serde_json::from_value(serde_json::json!({ "attack": 8, "defense": -10 })).unwrap();

        assert_eq!(stages.attack_stage(), StatStages::MAX);
        assert_eq!(stages.defense_stage(), StatStages::MIN);
    }
}
