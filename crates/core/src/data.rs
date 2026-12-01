//! The three data files: settings, catalogue and scenario.
//!
//! Each is parsed into raw structs with string keys, then resolved to IDs and validated.

use serde::{Deserialize, Serialize};

use crate::units::{GoodId, NeedId, Qty, RecipeId};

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
    pub risk_caution_base: f64,
    pub held_value_share: f64,
    pub trait_mean: f64,
    pub search_width_per_depth: usize,
    pub search_width_base: usize,
    pub consume_max_units: f64,
    pub survival_level: u8,
    pub stress_half_life_minutes: f64,
    pub stress_per_health_lost: f64,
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
    ];
    let weights = s.level_weights.iter().map(|w| ("level_weights", *w));
    for (name, value) in non_negative.into_iter().chain(weights) {
        if !value.is_finite() || value < 0.0 {
            return Err(invalid(F, name, "must be a non-negative number"));
        }
    }
    // Every action must take at least one minute, or time would not advance.
    let durations = [("gather_minutes", s.gather_minutes), ("consume_minutes", s.consume_minutes), ("wait_minutes", s.wait_minutes)];
    for (name, value) in durations {
        if value == 0 {
            return Err(invalid(F, name, "must be at least 1"));
        }
    }
    let positive = |x: f64| x.is_finite() && x > 0.0;
    if !positive(s.search_iq_step) || !positive(s.noise_iq_scale) || s.search_depth_max == 0 || s.noise_min > s.noise_max {
        return Err(invalid(F, "search", "search_iq_step and noise_iq_scale must be above 0, search_depth_max at least 1, noise_min at most noise_max"));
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoodDef {
    pub key: String,
    pub weight: f64,
    /// Minutes it takes to consume one unit.
    pub minutes_per_unit: f64,
    /// Fill added to a need per whole unit consumed.
    pub effects: Vec<(NeedId, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecipeDef {
    pub key: String,
    pub minutes: u32,
    pub inputs: Vec<(GoodId, Qty)>,
    pub outputs: Vec<(GoodId, Qty)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Catalogue {
    pub needs: Vec<NeedDef>,
    pub goods: Vec<GoodDef>,
    pub recipes: Vec<RecipeDef>,
}

impl Catalogue {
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
            other => return Err(invalid(F, entry, format!("unknown kind \"{other}\""))),
        };
        if ![n.drain_per_day, n.health_loss_per_day_when_empty, n.rest_fill_per_hour, n.target_days].into_iter().all(ok_rate) {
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
        });
    }
    let need_id = |key: &str| needs.iter().position(|n| n.key == key).map(|i| NeedId(i as u16));

    let mut goods = Vec::with_capacity(raw.good.len());
    for g in &raw.good {
        let entry = format!("good {}", g.key);
        if goods.iter().any(|d: &GoodDef| d.key == g.key) {
            return Err(invalid(F, entry, "duplicate key"));
        }
        if !ok_rate(g.weight) || !ok_rate(g.minutes_per_unit) {
            return Err(invalid(F, entry, "weight and minutes_per_unit must be non-negative numbers"));
        }
        let mut effects = Vec::with_capacity(g.effects.len());
        for e in &g.effects {
            let id = need_id(&e.need).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: e.need.clone() })?;
            if !ok_rate(e.fill) {
                return Err(invalid(F, entry, "fill must be a non-negative number"));
            }
            effects.push((id, e.fill));
        }
        goods.push(GoodDef { key: g.key.clone(), weight: g.weight, minutes_per_unit: g.minutes_per_unit, effects });
    }
    let good_id = |key: &str| goods.iter().position(|g| g.key == key).map(|i| GoodId(i as u16));

    let mut recipes = Vec::with_capacity(raw.recipe.len());
    for r in &raw.recipe {
        let entry = format!("recipe {}", r.key);
        if recipes.iter().any(|d: &RecipeDef| d.key == r.key) {
            return Err(invalid(F, entry, "duplicate key"));
        }
        if r.minutes == 0 {
            return Err(invalid(F, entry, "minutes must be at least 1"));
        }
        let resolve = |amounts: &[RawAmount]| -> Result<Vec<(GoodId, Qty)>, DataError> {
            amounts
                .iter()
                .map(|a| {
                    let id = good_id(&a.good).ok_or_else(|| DataError::UnknownKey { file: F, entry: entry.clone(), key: a.good.clone() })?;
                    if !a.qty.is_finite() || a.qty <= 0.0 {
                        return Err(invalid(F, entry.clone(), "qty must be above 0"));
                    }
                    Ok((id, Qty::from_f64(a.qty)))
                })
                .collect()
        };
        let inputs = resolve(&r.inputs)?;
        let outputs = resolve(&r.outputs)?;
        for side in [&inputs, &outputs] {
            let mut goods: Vec<GoodId> = side.iter().map(|(g, _)| *g).collect();
            goods.sort();
            if goods.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(invalid(F, entry, "lists the same good twice on one side; give it once with the total"));
            }
        }
        recipes.push(RecipeDef { key: r.key.clone(), minutes: r.minutes, inputs, outputs });
    }

    Ok(Catalogue { needs, goods, recipes })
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScenario {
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
struct RawSource {
    good: String,
    per_day: f64,
    cap: f64,
    start: f64,
    owner: Option<u32>,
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

    Ok(Scenario { agents: raw.agents, start_fill: raw.start_fill, endowment, sources, known_recipes })
}
