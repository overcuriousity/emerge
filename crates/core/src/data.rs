//! The three data files: settings, catalogue and scenario.
//!
//! Each is parsed into raw structs with string keys, then resolved to IDs and validated.

use serde::{Deserialize, Serialize};

use crate::object::{ObjectTypeDef, ProcessDef};
use crate::station::{Pos, Station};
use crate::units::{GoodId, NeedId, ObjectTypeId, Qty, RecipeId};

#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum DataError {
    #[error("{file}: {message}")]
    Syntax { file: &'static str, message: String },
    #[error("{file}: {entry} refers to unknown key \"{key}\"")]
    UnknownKey { file: &'static str, entry: String, key: String },
    #[error("{file}: {entry}: {message}")]
    Invalid { file: &'static str, entry: String, message: String },
}

fn invalid(file: &'static str, entry: impl Into<String>, message: impl Into<String>) -> DataError {
    DataError::Invalid { file, entry: entry.into(), message: message.into() }
}

fn syntax(file: &'static str, e: toml::de::Error) -> DataError {
    DataError::Syntax { file, message: e.to_string() }
}

// ---------------------------------------------------------------- settings

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub level_weights: Vec<f64>,
    pub urgency_exponent: f64,
    pub urgent_fill: f64,
    pub carry_capacity: f64,
    pub gather_minutes: u32,
    pub gather_base_yield: f64,
    pub consume_minutes: u32,
    pub rest_options_minutes: Vec<u32>,
    pub wait_minutes: u32,
    pub skill_gain_per_use: f64,
    pub skill_yield_bonus: f64,
    /// How much more a craft yields at full skill: outputs are multiplied by 1 + this x skill.
    pub craft_yield_bonus: f64,
    /// The share of itself every skill loses a day. What is not practised fades.
    pub skill_fade_per_day: f64,
    pub fail_chance_base: f64,
    pub fail_chance_min: f64,
    pub health_recovery_per_day: f64,
    pub max_observed_sources: usize,
    pub iq_mean: f64,
    pub iq_sd: f64,
    pub trait_sd: f64,
    pub aspiration_smoothing: f64,
    pub experiment_base: f64,
    pub experiment_urgency_gain: f64,
    pub acceptability_prior: f64,
    pub max_routines: usize,
    pub search_iq_floor: f64,
    pub search_iq_step: f64,
    pub search_depth_max: usize,
    pub noise_iq_ceiling: f64,
    pub noise_iq_scale: f64,
    pub noise_min: f64,
    pub noise_max: f64,
    /// Whether an error of estimate can only misjudge how much, never whether: a loss is not taken
    /// for a gain. Off, an error beyond the whole estimate turns its sign, as in stages 1 and 2.
    pub noise_keeps_sign: bool,
    /// Whether, with no room left to carry, the search looks at setting one thing down and picking
    /// another up as one move. Off as in stages 1 and 2.
    pub swap_when_full: bool,
    pub risk_caution_base: f64,
    pub held_value_share: f64,
    pub trait_mean: f64,
    pub search_width_per_depth: usize,
    pub search_width_base: usize,
    pub consume_max_units: f64,
    pub survival_level: u8,
    pub stress_half_life_minutes: f64,
    pub stress_per_health_lost: f64,
    pub walk_minutes_per_tile: f64,
    pub put_minutes: u32,
    pub take_minutes: u32,
    pub handle_units: f64,
    pub objects_per_type_seen: usize,
    pub infrastructure_tick_minutes: u32,
    pub operate_minutes: u32,
    pub repair_minutes: u32,
    pub repair_step: f64,
    pub ambient_buffer_days: f64,
    pub relieve_minutes: u32,
    pub foul_health_per_day: f64,
    pub chain_discount: f64,
    pub chain_max_steps: usize,
    pub untried_routine_days: f64,
    pub worth_doing_rate: f64,
    pub give_minutes: u32,
    pub attack_minutes: u32,
    pub attack_injury: f64,
    pub attack_hit_chance: f64,
    pub observe_options_minutes: Vec<u32>,
    pub people_seen: usize,
    pub talk_minutes: u32,
    pub max_facts: usize,
    pub facts_shown: usize,
    pub facts_offered: usize,
    pub notice_chance_observing: f64,
    pub notice_chance_idle: f64,
    pub notice_chance_busy: f64,
    pub notice_chance_asleep: f64,
    pub threat_hearsay_share: f64,
    pub threat_wealth_gain: f64,
    pub threat_wealth_units: f64,
    pub skill_gain_per_observation: f64,
    pub agree_minutes: u32,
    pub max_terms: usize,
    pub lapse_after_breaks: u32,
    pub agreements_shown: usize,
    pub terms_refrain: bool,
    pub terms_conditional: bool,
    pub health_weight: f64,
    pub owned_value_share: f64,
    pub durable_horizon_days: f64,
    pub durable_share: f64,
    pub foresight_minutes: u32,
    /// How much expected loss an agent will risk in trying something at random, before its
    /// appetite for risk and its stress are counted. 0: it tries anything, as in stages 1 and 2.
    pub trial_harm_tolerance: f64,
    pub trust_prior: f64,
    pub trust_gift: f64,
    pub trust_kept: f64,
    pub trust_broke: f64,
    pub trust_took: f64,
    pub trust_attacked: f64,
    /// How many days back an agent looks, when it is hurt, for what was done before. 0: it links nothing.
    pub suspicion_days: f64,
    /// Meetings with a kind of act without hurt that are counted in before any was seen.
    pub suspicion_prior: f64,
    /// What doing a wholly suspect act costs the doer in its own eyes.
    pub suspicion_cost: f64,
    /// How much trust is lost in someone seen doing a wholly suspect act.
    pub trust_suspect: f64,
    pub hearsay_share: f64,
    pub belief_learning: f64,
    pub offers_considered_per_depth: usize,
    pub partners_base: usize,
    pub partners_per_eq: f64,
    pub agreement_horizon_days: f64,
    pub ask_share_start: f64,
    pub ask_step: f64,
    pub offer_caution: f64,
    pub counter_min: f64,
    pub scruple_take: f64,
    pub scruple_attack: f64,
    pub scruple_breach: f64,
    pub retaliation_prior: f64,
    pub grudge_gain: f64,
    pub enemy_trust: f64,
    pub deal_review_days: u32,
    pub max_deals: usize,
}

pub fn parse_settings(text: &str) -> Result<Settings, DataError> {
    const F: &str = "settings";
    let s: Settings = toml::from_str(text).map_err(|e| syntax(F, e))?;
    validate_settings(&s)?;
    Ok(s)
}

/// Checks settings that did not come through `parse_settings`, such as those in a saved run.
pub fn validate_settings(s: &Settings) -> Result<(), DataError> {
    const F: &str = "settings";
    if s.level_weights.len() != 5 {
        return Err(invalid(F, "level_weights", "must have exactly five values"));
    }
    let non_negative = [
        ("urgency_exponent", s.urgency_exponent),
        ("urgent_fill", s.urgent_fill),
        ("carry_capacity", s.carry_capacity),
        ("gather_base_yield", s.gather_base_yield),
        ("skill_gain_per_use", s.skill_gain_per_use),
        ("skill_yield_bonus", s.skill_yield_bonus),
        ("craft_yield_bonus", s.craft_yield_bonus),
        ("skill_fade_per_day", s.skill_fade_per_day),
        ("fail_chance_base", s.fail_chance_base),
        ("fail_chance_min", s.fail_chance_min),
        ("health_recovery_per_day", s.health_recovery_per_day),
        ("iq_sd", s.iq_sd),
        ("trait_sd", s.trait_sd),
        ("aspiration_smoothing", s.aspiration_smoothing),
        ("experiment_base", s.experiment_base),
        ("experiment_urgency_gain", s.experiment_urgency_gain),
        ("acceptability_prior", s.acceptability_prior),
        ("noise_min", s.noise_min),
        ("noise_max", s.noise_max),
        ("risk_caution_base", s.risk_caution_base),
        ("held_value_share", s.held_value_share),
        ("consume_max_units", s.consume_max_units),
        ("stress_half_life_minutes", s.stress_half_life_minutes),
        ("stress_per_health_lost", s.stress_per_health_lost),
        ("walk_minutes_per_tile", s.walk_minutes_per_tile),
        ("handle_units", s.handle_units),
        ("repair_step", s.repair_step),
        ("ambient_buffer_days", s.ambient_buffer_days),
        ("foul_health_per_day", s.foul_health_per_day),
        ("chain_discount", s.chain_discount),
        ("untried_routine_days", s.untried_routine_days),
        ("worth_doing_rate", s.worth_doing_rate),
        ("attack_injury", s.attack_injury),
        ("attack_hit_chance", s.attack_hit_chance),
        ("notice_chance_observing", s.notice_chance_observing),
        ("notice_chance_idle", s.notice_chance_idle),
        ("notice_chance_busy", s.notice_chance_busy),
        ("notice_chance_asleep", s.notice_chance_asleep),
        ("threat_hearsay_share", s.threat_hearsay_share),
        ("threat_wealth_gain", s.threat_wealth_gain),
        ("threat_wealth_units", s.threat_wealth_units),
        ("skill_gain_per_observation", s.skill_gain_per_observation),
        ("health_weight", s.health_weight),
        ("owned_value_share", s.owned_value_share),
        ("durable_horizon_days", s.durable_horizon_days),
        ("durable_share", s.durable_share),
        ("trust_prior", s.trust_prior),
        ("trust_gift", s.trust_gift),
        ("trust_kept", s.trust_kept),
        ("trust_broke", s.trust_broke),
        ("trust_took", s.trust_took),
        ("trust_attacked", s.trust_attacked),
        ("suspicion_days", s.suspicion_days),
        ("suspicion_prior", s.suspicion_prior),
        ("suspicion_cost", s.suspicion_cost),
        ("trust_suspect", s.trust_suspect),
        ("hearsay_share", s.hearsay_share),
        ("belief_learning", s.belief_learning),
        ("partners_per_eq", s.partners_per_eq),
        ("agreement_horizon_days", s.agreement_horizon_days),
        ("ask_share_start", s.ask_share_start),
        ("ask_step", s.ask_step),
        ("offer_caution", s.offer_caution),
        ("counter_min", s.counter_min),
        ("scruple_take", s.scruple_take),
        ("scruple_attack", s.scruple_attack),
        ("scruple_breach", s.scruple_breach),
        ("retaliation_prior", s.retaliation_prior),
        ("grudge_gain", s.grudge_gain),
        ("enemy_trust", s.enemy_trust),
    ];
    let weights = s.level_weights.iter().map(|w| ("level_weights", *w));
    for (name, value) in non_negative.into_iter().chain(weights) {
        if !value.is_finite() || value < 0.0 {
            return Err(invalid(F, name, "must be a non-negative number"));
        }
    }
    // Every action must take at least one minute, or time would not advance.
    let durations = [("gather_minutes", s.gather_minutes), ("consume_minutes", s.consume_minutes), ("wait_minutes", s.wait_minutes), ("put_minutes", s.put_minutes), ("take_minutes", s.take_minutes), ("infrastructure_tick_minutes", s.infrastructure_tick_minutes), ("operate_minutes", s.operate_minutes), ("repair_minutes", s.repair_minutes), ("relieve_minutes", s.relieve_minutes), ("give_minutes", s.give_minutes), ("attack_minutes", s.attack_minutes), ("talk_minutes", s.talk_minutes), ("agree_minutes", s.agree_minutes), ("lapse_after_breaks", s.lapse_after_breaks)];
    for (name, value) in durations {
        if value == 0 {
            return Err(invalid(F, name, "must be at least 1"));
        }
    }
    let positive = |x: f64| x.is_finite() && x > 0.0;
    if !positive(s.search_iq_step) || !positive(s.noise_iq_scale) || s.search_depth_max == 0 || s.noise_min > s.noise_max {
        return Err(invalid(F, "search", "search_iq_step and noise_iq_scale must be above 0, search_depth_max at least 1, noise_min at most noise_max"));
    }
    for (name, chance) in [("attack_hit_chance", s.attack_hit_chance), ("notice_chance_observing", s.notice_chance_observing), ("notice_chance_idle", s.notice_chance_idle), ("notice_chance_busy", s.notice_chance_busy), ("notice_chance_asleep", s.notice_chance_asleep)] {
        if chance > 1.0 {
            return Err(invalid(F, name, "is a chance: at most 1"));
        }
    }
    if s.observe_options_minutes.is_empty() || s.observe_options_minutes.contains(&0) {
        return Err(invalid(F, "observe_options_minutes", "needs at least one value, each at least 1"));
    }
    if s.rest_options_minutes.is_empty() || s.rest_options_minutes.contains(&0) {
        return Err(invalid(F, "rest_options_minutes", "needs at least one value, each at least 1"));
    }
    let finite = [
        ("iq_mean", s.iq_mean),
        ("search_iq_floor", s.search_iq_floor),
        ("noise_iq_ceiling", s.noise_iq_ceiling),
        ("trait_mean", s.trait_mean),
    ];
    for (name, value) in finite {
        if !value.is_finite() {
            return Err(invalid(F, name, "must be a finite number"));
        }
    }
    Ok(())
}

// --------------------------------------------------------------- catalogue

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NeedKind {
    /// Drains over time and is refilled by consuming or resting.
    Drain,
    /// Computed from what the agent holds: days of supply against a target.
    Reserve,
    /// The same for everyone: how much of a good the station air holds against what all breathe.
    Ambient,
    /// Computed from what the agent knows: the attacks and unpermitted uses it suffered, saw or heard of.
    Threat,
    /// Falls as other needs are met and is refilled by relieving oneself, which makes a good.
    Pressure,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NeedDef {
    pub key: String,
    pub level: u8,
    pub kind: NeedKind,
    pub drain_per_day: f64,
    pub health_loss_per_day_when_empty: f64,
    pub rest_fill_per_hour: f64,
    pub target_days: f64,
    /// The need is only felt below this fill. 1 means it is felt as soon as it is not full.
    pub felt_below: f64,
    /// How far stress mutes the need: 0 not at all, 1 completely at full stress.
    pub stress_damping: f64,
    /// How many times faster the need drains while walking.
    #[serde(default = "one")]
    pub walk_drain_factor: f64,
    /// Ambient: the good in the air, and how much of it each living agent uses per day.
    #[serde(default)]
    pub good: Option<GoodId>,
    #[serde(default)]
    pub per_agent_per_day: Qty,
    /// Pressure: the good relieving makes, how much per full need, which needs feed it and how fast.
    #[serde(default)]
    pub produces: Option<GoodId>,
    #[serde(default)]
    pub per_fill: Qty,
    #[serde(default)]
    pub fed_by: Vec<NeedId>,
    #[serde(default)]
    pub pressure_per_fill: f64,
    /// Waste lying in the room drags this need down.
    #[serde(default)]
    pub fouled: bool,
    /// Fill gained from a talk or a gift, times what one thinks of the other.
    #[serde(default)]
    pub social_fill: f64,
    /// Threat: how much each incident known of takes off, and for how many days it is remembered.
    #[serde(default)]
    pub per_incident: f64,
    #[serde(default)]
    pub memory_days: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoodDef {
    pub key: String,
    pub weight: f64,
    /// Minutes it takes to consume one unit.
    pub minutes_per_unit: f64,
    /// Fill added to a need per whole unit consumed.
    pub effects: Vec<(NeedId, f64)>,
    /// What it turns into as it decays, and the share that does so per day.
    #[serde(default)]
    pub spoils_into: Option<GoodId>,
    #[serde(default)]
    pub spoil_per_day: f64,
    /// How badly a unit lying on the floor fouls the room.
    #[serde(default)]
    pub fouls: f64,
    /// The share of every quantity of the good, wherever it is, that is lost per day.
    #[serde(default)]
    pub leak_per_day: f64,
    /// How much worse an attack is with one of these in hand: the injury is multiplied by 1 + this.
    #[serde(default)]
    pub attack: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecipeDef {
    pub key: String,
    pub minutes: u32,
    pub inputs: Vec<(GoodId, Qty)>,
    pub outputs: Vec<(GoodId, Qty)>,
    /// The kind of object the recipe is made at; none for anywhere.
    #[serde(default)]
    pub at: Option<ObjectTypeId>,
    /// Power it needs; above 0 it can only be made while the grid is up.
    #[serde(default)]
    pub power: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Catalogue {
    pub needs: Vec<NeedDef>,
    pub goods: Vec<GoodDef>,
    pub recipes: Vec<RecipeDef>,
    #[serde(default)]
    pub objects: Vec<ObjectTypeDef>,
    /// What a body leaves on the floor where an agent dies, besides what it carried.
    #[serde(default)]
    pub body: Vec<(GoodId, Qty)>,
}

impl Catalogue {
    pub fn object(&self, key: &str) -> Option<ObjectTypeId> {
        self.objects.iter().position(|o| o.key == key).map(|i| ObjectTypeId(i as u16))
    }
    pub fn good(&self, key: &str) -> Option<GoodId> {
        self.goods.iter().position(|g| g.key == key).map(|i| GoodId(i as u16))
    }
    pub fn need(&self, key: &str) -> Option<NeedId> {
        self.needs.iter().position(|n| n.key == key).map(|i| NeedId(i as u16))
    }
    pub fn recipe(&self, key: &str) -> Option<RecipeId> {
        self.recipes.iter().position(|r| r.key == key).map(|i| RecipeId(i as u16))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCatalogue {
    #[serde(default)]
    need: Vec<RawNeed>,
    #[serde(default)]
    good: Vec<RawGood>,
    #[serde(default)]
    recipe: Vec<RawRecipe>,
    #[serde(default)]
    object: Vec<RawObject>,
    #[serde(default)]
    body: Vec<RawAmount>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawObject {
    key: String,
    #[serde(default)]
    process: Vec<RawProcess>,
    #[serde(default)]
    input_cap: f64,
    #[serde(default)]
    output_cap: f64,
    #[serde(default)]
    storage: f64,
    #[serde(default)]
    need_effects: Vec<RawEffect>,
    #[serde(default)]
    accepts: Vec<String>,
    #[serde(default)]
    users: u32,
    #[serde(default)]
    wear_per_day: f64,
    #[serde(default)]
    repair: Vec<RawAmount>,
    #[serde(default)]
    vents_to_air: Vec<String>,
    #[serde(default)]
    draws_from_air: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProcess {
    minutes: u32,
    #[serde(default)]
    power: f64,
    #[serde(default)]
    inputs: Vec<RawAmount>,
    #[serde(default)]
    outputs: Vec<RawAmount>,
    #[serde(default)]
    damage_chance: f64,
    #[serde(default)]
    damage: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNeed {
    key: String,
    level: u8,
    kind: String,
    #[serde(default)]
    drain_per_day: f64,
    #[serde(default)]
    health_loss_per_day_when_empty: f64,
    #[serde(default)]
    rest_fill_per_hour: f64,
    #[serde(default)]
    target_days: f64,
    #[serde(default = "one")]
    felt_below: f64,
    #[serde(default)]
    stress_damping: f64,
    #[serde(default = "one")]
    walk_drain_factor: f64,
    good: Option<String>,
    #[serde(default)]
    per_agent_per_day: f64,
    produces: Option<String>,
    #[serde(default)]
    per_fill: f64,
    #[serde(default)]
    fed_by: Vec<String>,
    #[serde(default)]
    pressure_per_fill: f64,
    #[serde(default)]
    fouled: bool,
    #[serde(default)]
    social_fill: f64,
    #[serde(default)]
    per_incident: f64,
    #[serde(default)]
    memory_days: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGood {
    key: String,
    weight: f64,
    #[serde(default)]
    minutes_per_unit: f64,
    #[serde(default)]
    effects: Vec<RawEffect>,
    spoils_into: Option<String>,
    #[serde(default)]
    spoil_per_day: f64,
    #[serde(default)]
    fouls: f64,
    #[serde(default)]
    leak_per_day: f64,
    #[serde(default)]
    attack: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEffect {
    need: String,
    fill: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecipe {
    key: String,
    minutes: u32,
    #[serde(default)]
    inputs: Vec<RawAmount>,
    #[serde(default)]
    outputs: Vec<RawAmount>,
    at: Option<String>,
    #[serde(default)]
    power: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAmount {
    good: String,
    qty: f64,
}

fn ok_rate(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

pub fn parse_catalogue(text: &str) -> Result<Catalogue, DataError> {
    const F: &str = "catalogue";
    let raw: RawCatalogue = toml::from_str(text).map_err(|e| syntax(F, e))?;

    if raw.need.is_empty() || raw.good.is_empty() {
        return Err(invalid(F, "file", "needs at least one need and one good"));
    }

    let mut needs = Vec::with_capacity(raw.need.len());
    for n in &raw.need {
        let entry = format!("need {}", n.key);
        if needs.iter().any(|d: &NeedDef| d.key == n.key) {
            return Err(invalid(F, entry, "duplicate key"));
        }
        if !(1..=5).contains(&n.level) {
            return Err(invalid(F, entry, "level must be 1 to 5"));
        }
        let kind = match n.kind.as_str() {
            "drain" => NeedKind::Drain,
            "reserve" => NeedKind::Reserve,
            "ambient" => NeedKind::Ambient,
            "pressure" => NeedKind::Pressure,
            "threat" => NeedKind::Threat,
            other => return Err(invalid(F, entry, format!("unknown kind \"{other}\""))),
        };
        if ![n.drain_per_day, n.health_loss_per_day_when_empty, n.rest_fill_per_hour, n.target_days, n.walk_drain_factor, n.per_agent_per_day, n.per_fill, n.pressure_per_fill, n.social_fill, n.per_incident, n.memory_days].into_iter().all(ok_rate) {
            return Err(invalid(F, entry, "rates must be non-negative numbers"));
        }
        if !(n.felt_below > 0.0 && n.felt_below <= 1.0) || !(0.0..=1.0).contains(&n.stress_damping) {
            return Err(invalid(F, entry, "felt_below must be above 0 and at most 1, stress_damping between 0 and 1"));
        }
        if kind == NeedKind::Reserve && n.target_days <= 0.0 {
            return Err(invalid(F, entry, "a reserve need needs target_days above 0"));
        }
        needs.push(NeedDef {
            key: n.key.clone(),
            level: n.level,
            kind,
            drain_per_day: n.drain_per_day,
            health_loss_per_day_when_empty: n.health_loss_per_day_when_empty,
            rest_fill_per_hour: n.rest_fill_per_hour,
            target_days: n.target_days,
            felt_below: n.felt_below,
            stress_damping: n.stress_damping,
            walk_drain_factor: n.walk_drain_factor,
            good: None,
            per_agent_per_day: Qty::from_f64(n.per_agent_per_day),
            produces: None,
            per_fill: Qty::from_f64(n.per_fill),
            fed_by: Vec::new(),
            pressure_per_fill: n.pressure_per_fill,
            fouled: n.fouled,
            social_fill: n.social_fill,
            per_incident: n.per_incident,
            memory_days: n.memory_days,
        });
    }
    let need_keys: Vec<String> = needs.iter().map(|n| n.key.clone()).collect();
    let need_id = |key: &str| need_keys.iter().position(|k| k == key).map(|i| NeedId(i as u16));

    let mut goods = Vec::with_capacity(raw.good.len());
    for g in &raw.good {
        let entry = format!("good {}", g.key);
        if goods.iter().any(|d: &GoodDef| d.key == g.key) {
            return Err(invalid(F, entry, "duplicate key"));
        }
        if ![g.weight, g.minutes_per_unit, g.spoil_per_day, g.fouls, g.leak_per_day, g.attack].into_iter().all(ok_rate) {
            return Err(invalid(F, entry, "weight, minutes_per_unit, spoil_per_day, fouls, leak_per_day and attack must be non-negative numbers"));
        }
        let mut effects = Vec::with_capacity(g.effects.len());
        for e in &g.effects {
            let id = need_id(&e.need).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: e.need.clone() })?;
            if !ok_rate(e.fill) {
                return Err(invalid(F, entry, "fill must be a non-negative number"));
            }
            effects.push((id, e.fill));
        }
        goods.push(GoodDef { key: g.key.clone(), weight: g.weight, minutes_per_unit: g.minutes_per_unit, effects, spoils_into: None, spoil_per_day: g.spoil_per_day, fouls: g.fouls, leak_per_day: g.leak_per_day, attack: g.attack });
    }
    let good_keys: Vec<String> = goods.iter().map(|g| g.key.clone()).collect();
    let good_id = |key: &str| good_keys.iter().position(|k| k == key).map(|i| GoodId(i as u16));

    // Second pass: what refers to goods or to other needs, now that all are known.
    let mut spoils = Vec::with_capacity(raw.good.len());
    for g in &raw.good {
        let entry = format!("good {}", g.key);
        let into = match &g.spoils_into {
            Some(key) => Some(good_id(key).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: key.clone() })?),
            None => None,
        };
        if into.is_some_and(|i| good_keys[i.index()] == g.key) {
            return Err(invalid(F, entry, "cannot spoil into itself"));
        }
        spoils.push(into);
    }
    for (def, into) in goods.iter_mut().zip(spoils) {
        def.spoils_into = into;
    }
    for (i, n) in raw.need.iter().enumerate() {
        let entry = format!("need {}", n.key);
        let lookup = |key: &Option<String>| -> Result<Option<GoodId>, DataError> {
            match key {
                Some(k) => good_id(k).map(Some).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: k.clone() }),
                None => Ok(None),
            }
        };
        let (good, produces) = (lookup(&n.good)?, lookup(&n.produces)?);
        let mut fed_by = Vec::with_capacity(n.fed_by.len());
        for key in &n.fed_by {
            fed_by.push(need_id(key).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: key.clone() })?);
        }
        match needs[i].kind {
            NeedKind::Ambient if good.is_none() => return Err(invalid(F, entry, "an ambient need names the good in the air")),
            NeedKind::Pressure if produces.is_none() => return Err(invalid(F, entry, "a pressure need names the good it produces")),
            _ => {}
        }
        let def = &mut needs[i];
        def.good = good;
        def.produces = produces;
        def.fed_by = fed_by;
    }

    let mut recipes = Vec::with_capacity(raw.recipe.len());
    for r in &raw.recipe {
        let entry = format!("recipe {}", r.key);
        if recipes.iter().any(|d: &RecipeDef| d.key == r.key) {
            return Err(invalid(F, entry, "duplicate key"));
        }
        if r.minutes == 0 {
            return Err(invalid(F, entry, "minutes must be at least 1"));
        }
        let inputs = resolve_amounts(F, &entry, &r.inputs, &goods)?;
        let outputs = resolve_amounts(F, &entry, &r.outputs, &goods)?;
        if !ok_rate(r.power) {
            return Err(invalid(F, entry, "power must be a non-negative number"));
        }
        recipes.push(RecipeDef { key: r.key.clone(), minutes: r.minutes, inputs, outputs, at: None, power: r.power });
    }

    let mut objects: Vec<ObjectTypeDef> = Vec::with_capacity(raw.object.len());
    for o in &raw.object {
        let entry = format!("object {}", o.key);
        if objects.iter().any(|d| d.key == o.key) {
            return Err(invalid(F, entry, "duplicate key"));
        }
        if ![o.input_cap, o.output_cap, o.storage, o.wear_per_day].into_iter().all(ok_rate) {
            return Err(invalid(F, entry, "input_cap, output_cap, storage and wear_per_day must be non-negative numbers"));
        }
        let mut processes = Vec::with_capacity(o.process.len());
        for p in &o.process {
            if p.minutes == 0 {
                return Err(invalid(F, entry, "a process needs minutes of at least 1"));
            }
            if !p.power.is_finite() || !(0.0..=1.0).contains(&p.damage_chance) || !(0.0..=1.0).contains(&p.damage) {
                return Err(invalid(F, entry, "power must be a number, damage_chance and damage between 0 and 1"));
            }
            processes.push(ProcessDef {
                inputs: resolve_amounts(F, &entry, &p.inputs, &goods)?,
                outputs: resolve_amounts(F, &entry, &p.outputs, &goods)?,
                minutes: p.minutes,
                power: p.power,
                damage_chance: p.damage_chance,
                damage: p.damage,
            });
        }
        let mut need_effects = Vec::with_capacity(o.need_effects.len());
        for e in &o.need_effects {
            let id = need_id(&e.need).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: e.need.clone() })?;
            if !ok_rate(e.fill) {
                return Err(invalid(F, entry, "fill must be a non-negative number"));
            }
            need_effects.push((id, e.fill));
        }
        let keys = |list: &[String]| -> Result<Vec<GoodId>, DataError> {
            list.iter().map(|k| good_id(k).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: k.clone() })).collect()
        };
        objects.push(ObjectTypeDef {
            key: o.key.clone(),
            processes,
            input_cap: Qty::from_f64(o.input_cap),
            output_cap: Qty::from_f64(o.output_cap),
            storage: Qty::from_f64(o.storage),
            need_effects,
            accepts: keys(&o.accepts)?,
            users: o.users,
            wear_per_day: o.wear_per_day,
            repair: resolve_amounts(F, &entry, &o.repair, &goods)?,
            vents_to_air: keys(&o.vents_to_air)?,
            draws_from_air: keys(&o.draws_from_air)?,
        });
    }
    if objects.len() > u16::MAX as usize {
        return Err(invalid(F, "object", "too many object types"));
    }
    for (r, def) in raw.recipe.iter().zip(recipes.iter_mut()) {
        if let Some(key) = &r.at {
            let id = objects.iter().position(|o| o.key == *key).map(|i| ObjectTypeId(i as u16));
            def.at = Some(id.ok_or_else(|| DataError::UnknownKey { file: F, entry: format!("recipe {}", r.key), key: key.clone() })?);
        }
    }

    let body = resolve_amounts(F, "body", &raw.body, &goods)?;
    Ok(Catalogue { needs, goods, recipes, objects, body })
}

/// Resolves a list of amounts to IDs: every good known, every quantity above 0, no good twice.
fn resolve_amounts(file: &'static str, entry: &str, amounts: &[RawAmount], goods: &[GoodDef]) -> Result<Vec<(GoodId, Qty)>, DataError> {
    let mut out = Vec::with_capacity(amounts.len());
    for a in amounts {
        let id = goods.iter().position(|g| g.key == a.good).map(|i| GoodId(i as u16));
        let id = id.ok_or_else(|| DataError::UnknownKey { file, entry: entry.to_string(), key: a.good.clone() })?;
        if !a.qty.is_finite() || a.qty <= 0.0 {
            return Err(invalid(file, entry, "qty must be above 0"));
        }
        out.push((id, Qty::from_f64(a.qty)));
    }
    let mut ids: Vec<GoodId> = out.iter().map(|(g, _)| *g).collect();
    ids.sort();
    if ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(invalid(file, entry, "lists the same good twice on one side; give it once with the total"));
    }
    Ok(out)
}

// ---------------------------------------------------------------- scenario

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceDef {
    pub good: GoodId,
    pub per_day: Qty,
    pub cap: Qty,
    pub start: Qty,
    /// Index of the owning agent, or none for a source open to all.
    pub owner: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub agents: u32,
    pub start_fill: f64,
    pub endowment: Vec<(GoodId, Qty)>,
    pub sources: Vec<SourceDef>,
    pub known_recipes: Vec<RecipeId>,
    /// The station map; empty for a world without space.
    #[serde(default)]
    pub map: String,
    #[serde(default)]
    pub objects: Vec<ObjectPlacement>,
    #[serde(default)]
    pub rooms: Vec<RoomSetup>,
    /// What the station air holds at the start.
    #[serde(default)]
    pub air: Vec<(GoodId, Qty)>,
    /// Agent `i` starts at `agent_start[i % len]`; empty means `Pos { x: 0, y: 0 }`.
    #[serde(default)]
    pub agent_start: Vec<Pos>,
    /// Routines the founders know from the start.
    #[serde(default)]
    pub routines: Vec<RoutineDef>,
    /// Agreements in force from the start.
    #[serde(default)]
    pub agreements: Vec<AgreementSetup>,
    /// Who may come later; none for a closed world.
    #[serde(default)]
    pub immigration: Option<Immigration>,
}

/// The rule by which newcomers arrive, and what each brings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Immigration {
    /// Nobody comes while this many are alive.
    pub limit: u32,
    /// One may come every so many days.
    pub check_days: u32,
    /// What lies in things and on floors must feed all the living for this long.
    pub spare_food_days: f64,
    pub endowment: Vec<(GoodId, Qty)>,
    /// Where a newcomer starts.
    pub at: Pos,
    /// As the founders: how full the needs are, and the recipes known.
    pub start_fill: f64,
    pub known_recipes: Vec<RecipeId>,
}

/// An agreement between agents `a` and `b` that is in force when the simulation starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgreementSetup {
    pub a: u32,
    pub b: u32,
    pub days: Option<u32>,
    pub terms: Vec<TermSetup>,
}

/// A term of a scenario's agreement, before it is bound to agents and objects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TermSetup {
    /// Whether the term is `a`'s (else `b`'s).
    pub by_a: bool,
    /// A permit, not a duty to act.
    pub permit: bool,
    pub kind: crate::action::ActionKind,
    pub good: Option<GoodId>,
    pub qty: Qty,
    /// A kind of object: the one of that kind the term's party owns, else the first.
    pub object: Option<ObjectTypeId>,
    /// The room the term's party starts in.
    pub room: bool,
    /// Toward `a` (true) or `b` (false).
    pub toward_a: Option<bool>,
    pub minutes: u32,
    pub schedule: crate::agreement::Schedule,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAgreement {
    a: RawAgents,
    b: u32,
    days: Option<u32>,
    #[serde(default)]
    term: Vec<RawTerm>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTerm {
    by: String,
    perform: Option<String>,
    permit: Option<String>,
    good: Option<String>,
    qty: Option<f64>,
    object: Option<String>,
    #[serde(default)]
    room: bool,
    toward: Option<String>,
    #[serde(default)]
    minutes: u32,
    within_minutes: Option<u32>,
    every_minutes: Option<u32>,
}

/// A routine given by the scenario. Its steps name kinds of object; each agent binds them to the
/// nearest of each kind when the simulation starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutineDef {
    /// The agents who know it, by index; none for all.
    pub agents: Option<Vec<u32>>,
    /// The gain per minute an agent expects of it before trying it.
    pub prior_rate: f64,
    pub steps: Vec<StepDef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StepDef {
    GatherFrom { kind: ObjectTypeId, good: GoodId },
    Consume { good: GoodId },
    Put { good: GoodId, into: Option<ObjectTypeId> },
    Take { good: GoodId, from: Option<ObjectTypeId> },
    RestAt { kind: ObjectTypeId, minutes: u32 },
    Rest { minutes: u32 },
    Craft { recipe: RecipeId },
    Relieve { at: Option<ObjectTypeId> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoutine {
    agents: RawAgents,
    prior_rate: f64,
    steps: Vec<RawStep>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawAgents {
    All(String),
    Some(Vec<u32>),
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawStep {
    gather_from: Option<String>,
    good: Option<String>,
    consume: Option<String>,
    put: Option<String>,
    into: Option<String>,
    take: Option<String>,
    from: Option<String>,
    rest_at: Option<String>,
    rest: Option<u32>,
    minutes: Option<u32>,
    craft: Option<String>,
    /// The kind of object to relieve oneself at, or "" for on the spot.
    relieve: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectPlacement {
    pub kind: ObjectTypeId,
    pub pos: Pos,
    /// Index of the owning agent.
    pub owner: Option<u32>,
    pub on: bool,
    pub inputs: Vec<(GoodId, Qty)>,
    pub outputs: Vec<(GoodId, Qty)>,
    pub stored: Vec<(GoodId, Qty)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomSetup {
    /// Any floor tile of the room.
    pub at: Pos,
    pub owner: Option<u32>,
}

impl Scenario {
    /// The station the map describes. The map was checked when the scenario was parsed.
    pub fn station(&self) -> Result<Station, DataError> {
        if self.map.trim().is_empty() { Ok(Station::default()) } else { Station::parse(&self.map) }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlacement {
    kind: String,
    pos: Pos,
    owner: Option<u32>,
    #[serde(default = "yes")]
    on: bool,
    #[serde(default)]
    inputs: Vec<RawAmount>,
    #[serde(default)]
    outputs: Vec<RawAmount>,
    #[serde(default)]
    stored: Vec<RawAmount>,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoomSetup {
    at: Pos,
    owner: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScenario {
    /// The catalogue file the scenario is written for. Read by the command line, not by the core.
    #[allow(dead_code)]
    catalogue: Option<String>,
    #[serde(default)]
    map: String,
    #[serde(default)]
    object: Vec<RawPlacement>,
    #[serde(default)]
    room: Vec<RawRoomSetup>,
    #[serde(default)]
    air: Vec<RawAmount>,
    #[serde(default)]
    agent_start: Vec<Pos>,
    #[serde(default)]
    routine: Vec<RawRoutine>,
    #[serde(default)]
    agreement: Vec<RawAgreement>,
    immigration: Option<RawImmigration>,
    agents: u32,
    start_fill: f64,
    #[serde(default)]
    endowment: Vec<RawAmount>,
    #[serde(default)]
    known_recipes: Vec<String>,
    #[serde(default)]
    source: Vec<RawSource>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawImmigration {
    limit: u32,
    check_days: u32,
    spare_food_days: f64,
    #[serde(default)]
    endowment: Vec<RawAmount>,
    at: Pos,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSource {
    good: String,
    per_day: f64,
    cap: f64,
    start: f64,
    owner: Option<u32>,
}

/// The catalogue file a scenario names, if it names one and is valid TOML.
pub fn scenario_catalogue(text: &str) -> Option<String> {
    let value: toml::Table = toml::from_str(text).ok()?;
    value.get("catalogue")?.as_str().map(str::to_string)
}

pub fn parse_scenario(text: &str, cat: &Catalogue) -> Result<Scenario, DataError> {
    const F: &str = "scenario";
    let raw: RawScenario = toml::from_str(text).map_err(|e| syntax(F, e))?;
    if raw.agents == 0 {
        return Err(invalid(F, "agents", "must be at least 1"));
    }
    if !(0.0..=1.0).contains(&raw.start_fill) {
        return Err(invalid(F, "start_fill", "must be between 0 and 1"));
    }
    let good = |entry: &str, key: &str| cat.good(key).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.to_string(), key: key.to_string() });

    let mut endowment = Vec::with_capacity(raw.endowment.len());
    for a in &raw.endowment {
        if !ok_rate(a.qty) {
            return Err(invalid(F, "endowment", "qty must be a non-negative number"));
        }
        endowment.push((good("endowment", &a.good)?, Qty::from_f64(a.qty)));
    }

    let mut known_recipes = Vec::with_capacity(raw.known_recipes.len());
    for key in &raw.known_recipes {
        let id = cat.recipe(key).ok_or_else(|| DataError::UnknownKey { file: F, entry: "known_recipes".into(), key: key.clone() })?;
        known_recipes.push(id);
    }

    let mut sources = Vec::with_capacity(raw.source.len());
    for (i, s) in raw.source.iter().enumerate() {
        let entry = format!("source {i}");
        if ![s.per_day, s.cap, s.start].into_iter().all(ok_rate) {
            return Err(invalid(F, entry, "per_day, cap and start must be non-negative numbers"));
        }
        if let Some(owner) = s.owner
            && owner >= raw.agents
        {
            return Err(invalid(F, entry, format!("owner {owner} is not an agent (there are {})", raw.agents)));
        }
        sources.push(SourceDef {
            good: good(&entry, &s.good)?,
            per_day: Qty::from_f64(s.per_day),
            cap: Qty::from_f64(s.cap),
            start: Qty::from_f64(s.start),
            owner: s.owner,
        });
    }

    let mut sc = Scenario {
        agents: raw.agents,
        start_fill: raw.start_fill,
        endowment,
        sources,
        known_recipes,
        map: raw.map.clone(),
        objects: Vec::new(),
        rooms: Vec::new(),
        air: Vec::new(),
        agent_start: raw.agent_start.clone(),
        routines: Vec::new(),
        agreements: Vec::new(),
        immigration: None,
    };
    let station = sc.station()?;
    let has_map = !station.rooms.is_empty();
    let on_floor = |p: Pos| station.room_at(p).is_some();
    let owner_ok = |entry: &str, owner: Option<u32>| match owner {
        Some(o) if o >= raw.agents => Err(invalid(F, entry, format!("owner {o} is not an agent (there are {})", raw.agents))),
        _ => Ok(()),
    };
    let amounts = |entry: &str, list: &[RawAmount]| -> Result<Vec<(GoodId, Qty)>, DataError> {
        list.iter()
            .map(|a| {
                if !ok_rate(a.qty) {
                    return Err(invalid(F, entry, "qty must be a non-negative number"));
                }
                Ok((good(entry, &a.good)?, Qty::from_f64(a.qty)))
            })
            .collect()
    };
    if has_map && sc.agent_start.is_empty() {
        return Err(invalid(F, "agent_start", "a scenario with a map needs at least one start position"));
    }
    for p in &sc.agent_start {
        if has_map && !on_floor(*p) {
            return Err(invalid(F, "agent_start", format!("({}, {}) is not floor", p.x, p.y)));
        }
    }
    for (i, r) in raw.room.iter().enumerate() {
        let entry = format!("room {i}");
        if !on_floor(r.at) {
            return Err(invalid(F, entry, format!("({}, {}) is not floor", r.at.x, r.at.y)));
        }
        owner_ok(&entry, r.owner)?;
        sc.rooms.push(RoomSetup { at: r.at, owner: r.owner });
    }
    for (i, o) in raw.object.iter().enumerate() {
        let entry = format!("object {i} ({})", o.kind);
        let kind = cat.object(&o.kind).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: o.kind.clone() })?;
        if !on_floor(o.pos) {
            return Err(invalid(F, entry, format!("({}, {}) is not floor", o.pos.x, o.pos.y)));
        }
        if sc.objects.iter().any(|p: &ObjectPlacement| p.pos == o.pos) {
            return Err(invalid(F, entry, format!("another object already stands at ({}, {})", o.pos.x, o.pos.y)));
        }
        owner_ok(&entry, o.owner)?;
        sc.objects.push(ObjectPlacement {
            kind,
            pos: o.pos,
            owner: o.owner,
            on: o.on,
            inputs: amounts(&entry, &o.inputs)?,
            outputs: amounts(&entry, &o.outputs)?,
            stored: amounts(&entry, &o.stored)?,
        });
    }
    if sc.objects.len() > u32::MAX as usize {
        return Err(invalid(F, "object", "too many objects"));
    }
    sc.air = amounts("air", &raw.air)?;
    for (i, r) in raw.routine.iter().enumerate() {
        let entry = format!("routine {i}");
        let agents = match &r.agents {
            RawAgents::All(word) if word == "all" => None,
            RawAgents::All(word) => return Err(invalid(F, entry, format!("agents is \"all\" or a list of indices, not \"{word}\""))),
            RawAgents::Some(list) => {
                if let Some(bad) = list.iter().find(|a| **a >= raw.agents) {
                    return Err(invalid(F, entry, format!("agent {bad} does not exist (there are {})", raw.agents)));
                }
                Some(list.clone())
            }
        };
        if !r.prior_rate.is_finite() || r.steps.is_empty() {
            return Err(invalid(F, entry, "needs a finite prior_rate and at least one step"));
        }
        let mut steps = Vec::with_capacity(r.steps.len());
        for st in &r.steps {
            steps.push(step(cat, &entry, st)?);
        }
        sc.routines.push(RoutineDef { agents, prior_rate: r.prior_rate, steps });
    }
    for (i, a) in raw.agreement.iter().enumerate() {
        let entry = format!("agreement {i}");
        if a.b >= raw.agents {
            return Err(invalid(F, entry, format!("b = {} is not an agent (there are {})", a.b, raw.agents)));
        }
        let others: Vec<u32> = match &a.a {
            RawAgents::All(word) if word == "all" => (0..raw.agents).collect(),
            RawAgents::All(word) => return Err(invalid(F, entry, format!("a is \"all\" or a list of indices, not \"{word}\""))),
            RawAgents::Some(list) => {
                if let Some(bad) = list.iter().find(|x| **x >= raw.agents) {
                    return Err(invalid(F, entry, format!("agent {bad} does not exist (there are {})", raw.agents)));
                }
                list.clone()
            }
        };
        if a.term.is_empty() || a.days == Some(0) {
            return Err(invalid(F, entry, "needs at least one term, and days of at least 1 if given"));
        }
        let side = |word: &str| match word {
            "a" => Ok(true),
            "b" => Ok(false),
            other => Err(invalid(F, entry.clone(), format!("a party is \"a\" or \"b\", not \"{other}\""))),
        };
        let mut terms = Vec::with_capacity(a.term.len());
        for t in &a.term {
            let (permit, key) = match (&t.perform, &t.permit) {
                (Some(k), None) => (false, k),
                (None, Some(k)) => (true, k),
                _ => return Err(invalid(F, entry, "a term names exactly one of perform and permit")),
            };
            let kind = crate::action::ActionKind::from_key(key).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: key.clone() })?;
            let schedule = match (t.within_minutes, t.every_minutes) {
                (Some(within), None) if within >= 1 => crate::agreement::Schedule::Once { within },
                (None, Some(period)) if period >= 1 => crate::agreement::Schedule::Every { period },
                _ => return Err(invalid(F, entry, "a term has exactly one of within_minutes and every_minutes, at least 1")),
            };
            let qty = t.qty.unwrap_or(0.0);
            if !ok_rate(qty) {
                return Err(invalid(F, entry, "qty must be a non-negative number"));
            }
            terms.push(TermSetup {
                by_a: side(&t.by)?,
                permit,
                kind,
                good: match &t.good {
                    Some(k) => Some(good(&entry, k)?),
                    None => None,
                },
                qty: Qty::from_f64(qty),
                object: match &t.object {
                    Some(k) => Some(cat.object(k).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: k.clone() })?),
                    None => None,
                },
                room: t.room,
                toward_a: match &t.toward {
                    Some(word) => Some(side(word)?),
                    None => None,
                },
                minutes: t.minutes,
                schedule,
            });
        }
        // One agreement per listed agent other than `b`.
        for other in others.into_iter().filter(|x| *x != a.b) {
            sc.agreements.push(AgreementSetup { a: other, b: a.b, days: a.days, terms: terms.clone() });
        }
    }
    if let Some(im) = &raw.immigration {
        const E: &str = "immigration";
        if im.check_days == 0 || !ok_rate(im.spare_food_days) {
            return Err(invalid(F, E, "check_days must be at least 1 and spare_food_days a non-negative number"));
        }
        if has_map && !on_floor(im.at) {
            return Err(invalid(F, E, format!("({}, {}) is not floor", im.at.x, im.at.y)));
        }
        sc.immigration = Some(Immigration {
            limit: im.limit,
            check_days: im.check_days,
            spare_food_days: im.spare_food_days,
            endowment: amounts(E, &im.endowment)?,
            at: im.at,
            start_fill: sc.start_fill,
            known_recipes: sc.known_recipes.clone(),
        });
    }
    Ok(sc)
}

fn step(cat: &Catalogue, entry: &str, st: &RawStep) -> Result<StepDef, DataError> {
    const F: &str = "scenario";
    let unknown = |key: &str| DataError::UnknownKey { file: F, entry: entry.to_string(), key: key.to_string() };
    let good = |key: &Option<String>| -> Result<GoodId, DataError> {
        let key = key.as_deref().ok_or_else(|| invalid(F, entry, "a step needs its good"))?;
        cat.good(key).ok_or_else(|| unknown(key))
    };
    let kind = |key: &str| cat.object(key).ok_or_else(|| unknown(key));
    let maybe_kind = |key: &Option<String>| -> Result<Option<ObjectTypeId>, DataError> {
        match key.as_deref() {
            None | Some("") => Ok(None),
            Some(k) => kind(k).map(Some),
        }
    };
    let actions = [st.gather_from.is_some(), st.consume.is_some(), st.put.is_some(), st.take.is_some(), st.rest_at.is_some(), st.rest.is_some(), st.craft.is_some(), st.relieve.is_some()];
    if actions.iter().filter(|a| **a).count() != 1 {
        return Err(invalid(F, entry, "each step names exactly one action"));
    }
    Ok(if let Some(k) = &st.gather_from {
        StepDef::GatherFrom { kind: kind(k)?, good: good(&st.good)? }
    } else if st.consume.is_some() {
        StepDef::Consume { good: good(&st.consume)? }
    } else if st.put.is_some() {
        StepDef::Put { good: good(&st.put)?, into: maybe_kind(&st.into)? }
    } else if st.take.is_some() {
        StepDef::Take { good: good(&st.take)?, from: maybe_kind(&st.from)? }
    } else if let Some(k) = &st.rest_at {
        StepDef::RestAt { kind: kind(k)?, minutes: st.minutes.ok_or_else(|| invalid(F, entry, "rest_at needs minutes"))? }
    } else if let Some(minutes) = st.rest {
        StepDef::Rest { minutes }
    } else if let Some(k) = &st.craft {
        StepDef::Craft { recipe: cat.recipe(k).ok_or_else(|| unknown(k))? }
    } else {
        StepDef::Relieve { at: maybe_kind(&st.relieve)? }
    })
}
