# Stage 1: Brain Socket, Valuation and Readable Brain — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A deterministic, headless Rust simulation in which about 20 agents without space keep themselves alive through decisions made behind a swappable brain socket, with the readable brain (valuation, short search, routines) as the first brain.

**Architecture:** A library crate holds the world, the actions, the brain socket and the brains, with no input or output. Time runs in game minutes and jumps from one finished action to the next through a wake-up queue. The world lists what is physically possible; a brain, shown a bounded observation, picks. A command-line crate loads the data files, runs, and prints a summary.

**Tech Stack:** Rust 1.100 (edition 2024). Crates, added with `cargo add` at their current stable versions: `serde` (derive), `toml`, `serde_json`, `rand`, `rand_chacha` (with its `serde` feature), `rand_distr`, `thiserror`, `clap` (derive, CLI crate only).

**Spec:** `docs/superpowers/specs/2026-12-01-colony-core-design.md`. This plan implements stage 1 of the five stages in its section 14. Read sections 3, 6, 9, 10, 12 and 14 before starting.

**Not in this stage** (later plans): the station grid, rooms and movement; air, power and the paste dispenser; relief, security, belonging; put, take, give, attack, observe, talk, agree, operate; knowledge, memory, trust; copying others' routines; item stats; immigration; sweeps.

## Global Constraints

- No occupation, business type, composite activity or currency is named or special-cased in `crates/core` (spec, anti-goals). Good, need and recipe names appear only in data files and tests.
- Every tuning value comes from `data/settings.toml`; item types, needs and recipes from `data/catalogue.toml`; the starting population from a scenario file. None are constants in the code (spec section 14).
- One seed determines the whole history. One seeded `ChaCha8Rng`. No `HashMap` or `HashSet` in `crates/core`; use `Vec` indexed by ID or `BTreeMap`.
- `crates/core` performs no file, network or console input or output.
- Goods quantities are exact integers in thousandths of a unit (`Qty`). Need levels are `f64` in `0.0..=1.0`.
- Conservation: goods enter only through sources and the scenario's endowments, and leave only through consumption, recipe inputs and declared random loss (spec section 10).
- The brain socket must not expose anything only the readable brain can use (spec section 9).
- Do not write the project owner's name into any file.
- Commit after every task. The repository is created in Task 1.

## Review Focus

1. **A data file is malformed or refers to an unknown key** (a recipe naming a good that does not exist). Expected: an error naming the file, the entry and the key; no panic. Pinned in Task 1.
2. **A need that nothing in the scenario can satisfy.** Expected: agents die of it, the run ends cleanly with everyone dead and a summary; no hang. Pinned in Task 5.
3. **A brain returns an out-of-range index, an empty plan or an illegal action.** Expected: the agent waits instead; time still advances; no loop at one timestamp. Pinned in Task 5.
4. **Gathering from an empty source.** Expected: the action takes its full time and yields nothing; the agent does not spin. Pinned in Task 4.
5. **A run of 50 years.** Expected: no overflow in minutes or quantities, and the conservation check still holds at the end. Pinned in Task 9.

---

## File Structure

```
Cargo.toml                         workspace
crates/core/Cargo.toml             package colony-core
crates/core/src/lib.rs             module list and re-exports
crates/core/src/units.rs           Qty, Minutes, ID newtypes
crates/core/src/data.rs            Settings, Catalogue, Scenario: structs, parsing, validation
crates/core/src/needs.rs           need levels, lazy drain, health
crates/core/src/world.rs           World, Agent, Source, conservation ledger
crates/core/src/action.rs          Action, candidates(), start and finish of actions
crates/core/src/event.rs           Event, DecisionRecord, sinks
crates/core/src/brain/mod.rs       Brain trait, Observation, Candidate, Choice, AnyBrain, RandomBrain
crates/core/src/brain/valuation.rs dissatisfaction, use value, exchange value
crates/core/src/brain/model.rs     the brain's forecast of an action's effect on its own state
crates/core/src/brain/readable.rs  ReadableBrain: search, routines, satisficing, experimenting
crates/core/src/sim.rs             Simulation: wake-up queue, run loop, save and load
crates/core/tests/                 integration tests, one file per task where noted
crates/cli/Cargo.toml              package colony (binary `colony`)
crates/cli/src/main.rs             argument parsing, file loading, JSONL sinks, summary
data/settings.toml
data/catalogue.toml
scenarios/harness.toml
```

---

### Task 1: Workspace, units and data files

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `crates/core/Cargo.toml`, `crates/core/src/lib.rs`, `crates/core/src/units.rs`, `crates/core/src/data.rs`, `data/settings.toml`, `data/catalogue.toml`, `scenarios/harness.toml`
- Test: `crates/core/tests/data.rs`

**Interfaces — Produces:**

```rust
// units.rs — all derive Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize
pub struct Qty(pub u64);                 // thousandths of a unit
impl Qty { pub const ZERO: Qty; pub fn units(n: u64) -> Qty; pub fn from_f64(x: f64) -> Qty; // rounds down, negative -> 0
           pub fn as_f64(self) -> f64; pub fn saturating_add(self, o: Qty) -> Qty; pub fn saturating_sub(self, o: Qty) -> Qty; }
pub struct Minutes(pub u64);
pub const HOUR: u64 = 60; pub const DAY: u64 = 1_440; pub const YEAR: u64 = 525_600;
pub struct AgentId(pub u32); pub struct SourceId(pub u32);
pub struct GoodId(pub u16);  pub struct NeedId(pub u16); pub struct RecipeId(pub u16);

// data.rs
pub struct Settings { /* fields below, same names as the TOML keys */ }
pub struct Catalogue { pub needs: Vec<NeedDef>, pub goods: Vec<GoodDef>, pub recipes: Vec<RecipeDef> }
pub enum NeedKind { Drain, Reserve }
pub struct NeedDef { pub key: String, pub level: u8, pub kind: NeedKind,
                     pub drain_per_day: f64, pub health_loss_per_day_when_empty: f64,
                     pub rest_fill_per_hour: f64, pub target_days: f64 }
pub struct GoodDef { pub key: String, pub weight: f64, pub effects: Vec<(NeedId, f64)> }   // fill added per whole unit consumed
pub struct RecipeDef { pub key: String, pub minutes: u32, pub inputs: Vec<(GoodId, Qty)>, pub outputs: Vec<(GoodId, Qty)> }
pub struct Scenario { pub agents: u32, pub start_fill: f64, pub endowment: Vec<(GoodId, Qty)>, pub sources: Vec<SourceDef>, pub known_recipes: Vec<RecipeId> }
pub struct SourceDef { pub good: GoodId, pub per_day: Qty, pub cap: Qty, pub start: Qty, pub owner: Option<u32> }  // owner = agent index
impl Catalogue { pub fn good(&self, key: &str) -> Option<GoodId>; pub fn need(&self, key: &str) -> Option<NeedId>; pub fn recipe(&self, key: &str) -> Option<RecipeId>; }
pub fn parse_settings(text: &str) -> Result<Settings, DataError>;
pub fn parse_catalogue(text: &str) -> Result<Catalogue, DataError>;
pub fn parse_scenario(text: &str, cat: &Catalogue) -> Result<Scenario, DataError>;
#[derive(thiserror::Error, Debug)]
pub enum DataError { Syntax { file: &'static str, message: String },
                     UnknownKey { file: &'static str, entry: String, key: String },
                     Invalid { file: &'static str, entry: String, message: String } }
```

`data/settings.toml`, initial values (all are tuning guesses):

```toml
level_weights = [16.0, 8.0, 4.0, 2.0, 1.0]   # Maslow levels 1..5
urgency_exponent = 2.0
urgent_fill = 0.25
carry_capacity = 20.0
gather_minutes = 30
gather_base_yield = 2.0
consume_minutes = 5
rest_options_minutes = [60, 480]
wait_minutes = 30
skill_gain_per_use = 0.01
skill_yield_bonus = 1.0
fail_chance_base = 0.05
fail_chance_min = 0.01
health_recovery_per_day = 0.10
max_observed_sources = 8
iq_mean = 100.0
iq_sd = 15.0
trait_sd = 0.2            # eq, risk_appetite, scruples: mean 0.5, clamped to 0..1
aspiration_smoothing = 0.1
experiment_base = 0.02
experiment_urgency_gain = 0.3
acceptability_prior = 0.1
max_routines = 16
```

`data/catalogue.toml`:

```toml
[[need]]
key = "water"; level = 1; kind = "drain"; drain_per_day = 1.0; health_loss_per_day_when_empty = 0.5
[[need]]
key = "food";  level = 1; kind = "drain"; drain_per_day = 0.5; health_loss_per_day_when_empty = 0.1
[[need]]
key = "rest";  level = 1; kind = "drain"; drain_per_day = 1.0; health_loss_per_day_when_empty = 0.05; rest_fill_per_hour = 0.125
[[need]]
key = "reserves"; level = 2; kind = "reserve"; target_days = 3.0
[[need]]
key = "comfort"; level = 4; kind = "drain"; drain_per_day = 0.5; health_loss_per_day_when_empty = 0.0

[[good]]
key = "water";  weight = 1.0; effects = [{ need = "water", fill = 0.25 }]
[[good]]
key = "plants"; weight = 1.0; effects = [{ need = "food", fill = 0.2 }]
[[good]]
key = "meal";   weight = 1.0; effects = [{ need = "food", fill = 0.4 }, { need = "comfort", fill = 0.3 }]

[[recipe]]
key = "cook"; minutes = 30
inputs  = [{ good = "plants", qty = 1.0 }, { good = "water", qty = 0.5 }]
outputs = [{ good = "meal", qty = 1.0 }]
```

(Write each table on separate lines; the semicolons above only save space here.)

`scenarios/harness.toml` (sources are `[[source]]` tables): `agents = 20`, `start_fill = 0.8`, `endowment = [{ good = "water", qty = 2.0 }, { good = "plants", qty = 2.0 }]`, `known_recipes = ["cook"]`, and two unowned sources: water `per_day = 120.0, cap = 60.0, start = 60.0`; plants `per_day = 80.0, cap = 40.0, start = 40.0`.

- [ ] **Step 1: Create the repository and workspace.** `git init`; workspace `Cargo.toml` with `members = ["crates/core", "crates/cli"]`, `resolver = "3"`; `.gitignore` with `/target`. Create only `crates/core` now.

- [ ] **Step 2: Write the failing tests** in `crates/core/tests/data.rs`:

```rust
const SETTINGS: &str = include_str!("../../../data/settings.toml");
const CATALOGUE: &str = include_str!("../../../data/catalogue.toml");
const HARNESS: &str = include_str!("../../../scenarios/harness.toml");

#[test] fn qty_is_exact_thousandths() {
    assert_eq!(Qty::units(2), Qty(2000));
    assert_eq!(Qty::from_f64(0.5), Qty(500));
    assert_eq!(Qty::from_f64(-1.0), Qty::ZERO);
    assert_eq!(Qty(300).saturating_sub(Qty(500)), Qty::ZERO);
    assert_eq!(Qty(u64::MAX).saturating_add(Qty(1)), Qty(u64::MAX));
}
#[test] fn shipped_files_load() {
    let s = parse_settings(SETTINGS).unwrap();
    let c = parse_catalogue(CATALOGUE).unwrap();
    let sc = parse_scenario(HARNESS, &c).unwrap();
    assert_eq!(s.level_weights, [16.0, 8.0, 4.0, 2.0, 1.0]);
    assert_eq!(c.needs.len(), 5); assert_eq!(c.goods.len(), 3); assert_eq!(c.recipes.len(), 1);
    let meal = &c.goods[c.good("meal").unwrap().0 as usize];
    assert_eq!(meal.effects.len(), 2);
    assert_eq!(sc.agents, 20); assert_eq!(sc.sources.len(), 2);
}
#[test] fn unknown_good_in_recipe_is_named() {
    let bad = CATALOGUE.replace("good = \"plants\", qty = 1.0", "good = \"plantz\", qty = 1.0");
    match parse_catalogue(&bad) {
        Err(DataError::UnknownKey { file, entry, key }) => {
            assert_eq!(file, "catalogue"); assert_eq!(entry, "recipe cook"); assert_eq!(key, "plantz");
        }
        other => panic!("expected UnknownKey, got {other:?}"),
    }
}
#[test] fn broken_toml_is_a_syntax_error_not_a_panic() {
    assert!(matches!(parse_settings("level_weights = [1,"), Err(DataError::Syntax { file: "settings", .. })));
}
#[test] fn need_level_outside_1_to_5_is_invalid() {
    let bad = CATALOGUE.replacen("level = 1", "level = 9", 1);
    assert!(matches!(parse_catalogue(&bad), Err(DataError::Invalid { file: "catalogue", .. })));
}
#[test] fn scenario_owner_index_must_exist() {
    let bad = format!("{HARNESS}\n[[source]]\ngood = \"water\"\nper_day = 1.0\ncap = 1.0\nstart = 0.0\nowner = 99\n");
    assert!(matches!(parse_scenario(&bad, &parse_catalogue(CATALOGUE).unwrap()), Err(DataError::Invalid { file: "scenario", .. })));
}
```

- [ ] **Step 3: Run** `cargo test -p colony-core --test data`. Expected: fails to compile (items undefined).

- [ ] **Step 4: Implement `units.rs` and `data.rs`, and write the three data files.** Parse into private raw structs with string keys, then resolve keys to IDs and validate. Missing optional numbers default to `0.0`. Also invalid: negative rates, `start_fill` outside `0..=1`, `level_weights` not exactly five, zero `agents`.

- [ ] **Step 5: Run** `cargo test -p colony-core --test data`. Expected: 6 passed.

- [ ] **Step 6: Commit** `feat: workspace, units and data file loading`.

---

### Task 2: Needs with lazy drain and health

**Files:**
- Create: `crates/core/src/needs.rs`
- Test: unit tests in the same file

**Interfaces:**
- Consumes: `Catalogue`, `NeedDef`, `NeedKind`, `Settings`, `Minutes`, `NeedId` (Task 1).
- Produces:

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Needs { pub fill: Vec<f64>, pub health: f64, pub at: Minutes }   // fill indexed by NeedId; Reserve needs hold 0.0 here
impl Needs {
    pub fn new(cat: &Catalogue, start_fill: f64, at: Minutes) -> Needs;      // health 1.0
    /// Moves the clock to `to`, draining Drain needs and applying health loss for the time each spent empty.
    /// `resting` adds each need's rest_fill_per_hour and, if no Drain need is empty at the end, health recovery.
    pub fn advance(&mut self, cat: &Catalogue, s: &Settings, to: Minutes, resting: bool);
    pub fn add(&mut self, need: NeedId, amount: f64);                         // clamps to 0..=1
    pub fn is_dead(&self) -> bool;                                            // health <= 0.0
    pub fn first_empty(&self, cat: &Catalogue) -> Option<NeedId>;             // lowest NeedId at 0.0 with health loss > 0, for cause of death
}
```

Health loss is exact for the part of the interval a need spent at zero: a need at fill `f` with drain `d` per day empties after `f / d` days; only the remainder costs health. While resting, a need's net change per day is `rest_fill_per_hour * 24 - drain_per_day`.

- [ ] **Step 1: Write the failing tests** (catalogue from `data/catalogue.toml`, settings from `data/settings.toml`; `near(a, b)` means `(a - b).abs() < 1e-9`):

```rust
#[test] fn water_drains_one_full_level_per_day() {
    let mut n = Needs::new(&cat, 0.8, Minutes(0));
    n.advance(&cat, &s, Minutes(720), false);
    assert!(near(n.fill[water], 0.3)); assert!(near(n.fill[food], 0.55)); assert!(near(n.health, 1.0));
}
#[test] fn health_falls_only_for_the_time_spent_empty() {
    let mut n = Needs::new(&cat, 0.5, Minutes(0));          // water empties after 12 h, rest after 12 h
    n.advance(&cat, &s, Minutes(1440), false);              // 12 h empty: water 0.5/day, rest 0.05/day
    assert!(near(n.fill[water], 0.0)); assert!(near(n.health, 1.0 - 0.25 - 0.025));
}
#[test] fn resting_refills_rest_and_recovers_health() {
    let mut n = Needs::new(&cat, 1.0, Minutes(0)); n.fill[rest] = 0.2; n.health = 0.5;
    n.advance(&cat, &s, Minutes(240), true);                // +0.5 rest fill, -1/6 drain
    assert!(near(n.fill[rest], 0.2 + 0.5 - 1.0 / 6.0)); assert!(near(n.health, 0.5 + 0.10 / 6.0));
}
#[test] fn no_recovery_while_a_need_is_empty() {
    let mut n = Needs::new(&cat, 1.0, Minutes(0)); n.fill[water] = 0.0; n.health = 0.5;
    n.advance(&cat, &s, Minutes(60), true);
    assert!(n.health < 0.5);
}
#[test] fn advance_to_an_earlier_time_changes_nothing() {
    let mut n = Needs::new(&cat, 0.8, Minutes(100)); let before = n.clone();
    n.advance(&cat, &s, Minutes(50), false);
    assert_eq!(n.fill, before.fill); assert_eq!(n.at, Minutes(100));
}
#[test] fn death_and_its_cause() {
    let mut n = Needs::new(&cat, 0.0, Minutes(0));
    n.advance(&cat, &s, Minutes(3 * 1440), false);
    assert!(n.is_dead()); assert_eq!(n.first_empty(&cat), Some(water));
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core needs`. Expected: fails to compile.
- [ ] **Step 3: Implement `Needs`** as specified above. Health is clamped to `0.0..=1.0`.
- [ ] **Step 4: Run** `cargo test -p colony-core needs`. Expected: 6 passed.
- [ ] **Step 5: Commit** `feat: needs with lazy drain and health`.

---

### Task 3: World state and conservation

**Files:**
- Create: `crates/core/src/world.rs`
- Test: unit tests in the same file

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces:

```rust
pub type SimRng = rand_chacha::ChaCha8Rng;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Traits { pub iq: f64, pub eq: f64, pub risk_appetite: f64, pub scruples: f64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Skills { pub gather: f64, pub recipes: Vec<f64> }                 // each 0..=1, indexed by RecipeId
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agent { pub id: AgentId, pub needs: Needs, pub holdings: Vec<Qty>,  // indexed by GoodId
                   pub traits: Traits, pub skills: Skills, pub known_recipes: Vec<RecipeId>,
                   pub alive: bool, pub died_of: Option<NeedId> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source { pub id: SourceId, pub good: GoodId, pub per_day: Qty, pub cap: Qty,
                    pub stock: Qty, pub at: Minutes, pub owner: Option<AgentId> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ledger { pub inflow: Vec<Qty>, pub outflow: Vec<Qty> }             // indexed by GoodId
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World { pub now: Minutes, pub settings: Settings, pub catalogue: Catalogue,
                   pub agents: Vec<Agent>, pub sources: Vec<Source>, pub ledger: Ledger }
impl World {
    pub fn new(settings: Settings, catalogue: Catalogue, scenario: &Scenario, rng: &mut SimRng) -> World;
    pub fn advance_source(&mut self, id: SourceId, to: Minutes);              // adds production up to cap, books it as inflow
    pub fn carried_weight(&self, a: AgentId) -> f64;
    pub fn reserve_fill(&self, a: AgentId, need: NeedId) -> f64;
    pub fn check_conservation(&self) -> Result<(), ConservationError>;
}
#[derive(thiserror::Error, Debug, PartialEq)]
#[error("good {good:?}: inflow {inflow:?} - outflow {outflow:?} != held {held:?}")]
pub struct ConservationError { pub good: GoodId, pub inflow: Qty, pub outflow: Qty, pub held: Qty }
```

Rules the signatures do not fix:
- `World::new` draws traits per agent in ID order: `iq` normal(`iq_mean`, `iq_sd`); the other three normal(0.5, `trait_sd`) clamped to `0..=1`. Skills start at 0. Endowments and source starting stocks are booked as inflow.
- Source production is integer: `per_day.0 * elapsed_minutes / 1440`, computed from the last time production was booked so that rounding never loses or invents thousandths (keep the remainder by only moving `at` forward by the minutes actually paid out, or by tracking total minutes and total booked).
- `reserve_fill`: for every level-1 Drain need with `drain_per_day > 0`, days of supply = (sum over held goods of `held units × that good's fill for the need`) ÷ `drain_per_day`. The result is `min(1, smallest days of supply ÷ target_days)`. Needs that no good in the catalogue can fill are skipped.
- `check_conservation`: for every good, `inflow - outflow` equals the sum of all agents' holdings (dead ones included) plus all source stocks.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn new_world_matches_scenario_and_conserves() {
    let w = world(1);                                        // helper: shipped files, seed 1
    assert_eq!(w.agents.len(), 20);
    assert_eq!(w.agents[0].holdings[water.0 as usize], Qty::units(2));
    assert_eq!(w.ledger.inflow[water.0 as usize], Qty::units(20 * 2 + 60));
    assert_eq!(w.check_conservation(), Ok(()));
}
#[test] fn same_seed_same_traits_different_seed_different() {
    assert_eq!(world(1).agents[7].traits.iq, world(1).agents[7].traits.iq);
    assert_ne!(world(1).agents[7].traits.iq, world(2).agents[7].traits.iq);
    assert!(world(1).agents.iter().all(|a| (0.0..=1.0).contains(&a.traits.scruples)));
}
#[test] fn source_fills_to_cap_and_books_inflow() {
    let mut w = world(1); w.sources[0].stock = Qty::ZERO; w.ledger.inflow[water.0 as usize] = Qty::units(40);
    w.advance_source(SourceId(0), Minutes(360));             // 120/day -> 30 in 6 h
    assert_eq!(w.sources[0].stock, Qty::units(30));
    w.advance_source(SourceId(0), Minutes(10 * 1440));
    assert_eq!(w.sources[0].stock, Qty::units(60));          // cap
    assert_eq!(w.ledger.inflow[water.0 as usize], Qty::units(40 + 60));
}
#[test] fn source_production_loses_nothing_to_rounding() {
    let mut w = world(1); w.sources[0].stock = Qty::ZERO; w.sources[0].cap = Qty::units(1_000_000);
    for m in 1..=1440u64 { w.advance_source(SourceId(0), Minutes(m * 7)); }
    assert_eq!(w.sources[0].stock, Qty(120_000 * 7));
}
#[test] fn reserves_are_the_scarcest_survival_good_over_target_days() {
    let mut w = world(1);                                    // 2 water = 0.5 fill = 0.5 days; 2 plants = 0.4 fill = 0.8 days
    assert!(near(w.reserve_fill(AgentId(0), reserves), 0.5 / 3.0));
    w.agents[0].holdings[water.0 as usize] = Qty::units(40);
    assert!(near(w.reserve_fill(AgentId(0), reserves), 0.8 / 3.0));
}
#[test] fn conservation_error_names_the_good() {
    let mut w = world(1); w.agents[3].holdings[plants.0 as usize] = Qty::units(99);
    assert_eq!(w.check_conservation().unwrap_err().good, plants);
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core world`. Expected: fails to compile.
- [ ] **Step 3: Implement `world.rs`.**
- [ ] **Step 4: Run** `cargo test -p colony-core world`. Expected: 6 passed.
- [ ] **Step 5: Commit** `feat: world state, sources and conservation ledger`.

---

### Task 4: Actions

**Files:**
- Create: `crates/core/src/action.rs`, `crates/core/src/event.rs` (the `Event` types only; sinks come in Task 5)
- Test: unit tests in `action.rs`

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action { Gather { source: SourceId }, Craft { recipe: RecipeId }, Consume { good: GoodId },
                  Rest { minutes: u32 }, Wait { minutes: u32 } }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome { Done, Got { good: GoodId, qty: Qty }, Failed }
/// Every action physically open to the agent now, in a fixed order: Gather by SourceId, Craft by RecipeId,
/// Consume by GoodId, Rest by option, then one Wait. Never empty.
pub fn candidates(w: &World, a: AgentId) -> Vec<Action>;
pub fn is_legal(w: &World, a: AgentId, action: &Action) -> bool;
pub fn duration(w: &World, action: &Action) -> Minutes;
/// Called when the action begins. Removes recipe inputs and the consumed good. Panics if !is_legal.
pub fn start(w: &mut World, a: AgentId, action: &Action);
/// Called at the action's end time `at`. Advances the agent's needs to `at`, applies the result, raises skill.
pub fn finish(w: &mut World, a: AgentId, action: &Action, at: Minutes, rng: &mut SimRng) -> Outcome;

// event.rs
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventKind { Started(Action), Finished(Action, Outcome), Died { cause: Option<NeedId> } }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event { pub at: Minutes, pub agent: AgentId, pub kind: EventKind }
```

Rules:
- **Legal:** Gather if the source is unowned or owned by the agent, and the agent's free carry weight is above zero. Craft if the recipe is known and all inputs are held. Consume if the good has at least one effect and the agent holds any of it. Rest only with a length listed in `rest_options_minutes`. Wait only with `wait_minutes`.
- **Durations:** `gather_minutes`, the recipe's `minutes`, `consume_minutes`, or the stated minutes.
- **Failure chance** for Gather and Craft: `max(fail_chance_min, fail_chance_base * (1 - skill))`. On failure a Gather yields nothing; a Craft's inputs are gone and are booked as outflow (declared loss). Draw exactly one random number per Gather or Craft, none for the others.
- **Gather yield:** `gather_base_yield * (1 + skill_yield_bonus * gather_skill)`, limited by the source's stock at `at` (after `advance_source`) and by free carry weight. Yielding zero is `Got { qty: Qty::ZERO }`, not `Failed`.
- **Craft:** outputs are added; inputs were booked as outflow and outputs as inflow.
- **Consume:** the amount is `min(held, one unit)`, removed at start and booked as outflow; at finish each effect adds `fill × amount in units`.
- **Rest:** `needs.advance(.., resting = true)`. All other actions advance with `resting = false`.
- **Skill:** after a Gather or Craft that did not fail, the skill rises by `skill_gain_per_use`, capped at 1.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn candidates_in_fixed_order_and_never_empty() {
    let w = world(1);
    assert_eq!(candidates(&w, AgentId(0)), vec![
        Action::Gather { source: SourceId(0) }, Action::Gather { source: SourceId(1) },
        Action::Craft { recipe: cook },
        Action::Consume { good: water }, Action::Consume { good: plants },
        Action::Rest { minutes: 60 }, Action::Rest { minutes: 480 }, Action::Wait { minutes: 30 } ]);
    let mut w = world(1); w.agents[0].holdings.fill(Qty::ZERO); w.sources.clear();
    assert_eq!(candidates(&w, AgentId(0)).len(), 3);         // two rests and a wait
}
#[test] fn owned_source_is_not_offered_to_others() {
    let mut w = world(1); w.sources[0].owner = Some(AgentId(5));
    assert!(!is_legal(&w, AgentId(0), &Action::Gather { source: SourceId(0) }));
    assert!(is_legal(&w, AgentId(5), &Action::Gather { source: SourceId(0) }));
}
#[test] fn gather_moves_goods_from_source_to_agent() {
    let (mut w, mut rng) = world_no_luck(1);                 // helper: fail_chance_base = fail_chance_min = 0.0
    start(&mut w, AgentId(0), &Action::Gather { source: SourceId(0) });
    let out = finish(&mut w, AgentId(0), &Action::Gather { source: SourceId(0) }, Minutes(30), &mut rng);
    assert_eq!(out, Outcome::Got { good: water, qty: Qty::units(2) });
    assert_eq!(w.agents[0].holdings[water.0 as usize], Qty::units(4));
    assert!(near(w.agents[0].skills.gather, 0.01));
    assert_eq!(w.check_conservation(), Ok(()));
}
#[test] fn gather_from_empty_source_takes_time_and_yields_zero() {
    let (mut w, mut rng) = world_no_luck(1); w.sources[0].stock = Qty::ZERO; w.sources[0].per_day = Qty::ZERO;
    let a = Action::Gather { source: SourceId(0) };
    assert_eq!(duration(&w, &a), Minutes(30));
    start(&mut w, AgentId(0), &a);
    assert_eq!(finish(&mut w, AgentId(0), &a, Minutes(30), &mut rng), Outcome::Got { good: water, qty: Qty::ZERO });
}
#[test] fn gather_is_limited_by_carry_weight() {
    let (mut w, mut rng) = world_no_luck(1); w.agents[0].holdings[plants.0 as usize] = Qty::from_f64(17.5); // + 2 water = 19.5 of 20
    w.ledger.inflow[plants.0 as usize] = w.ledger.inflow[plants.0 as usize].saturating_add(Qty::from_f64(15.5));
    let a = Action::Gather { source: SourceId(0) }; start(&mut w, AgentId(0), &a);
    assert_eq!(finish(&mut w, AgentId(0), &a, Minutes(30), &mut rng), Outcome::Got { good: water, qty: Qty(500) });
}
#[test] fn craft_consumes_inputs_and_makes_output() {
    let (mut w, mut rng) = world_no_luck(1); let a = Action::Craft { recipe: cook };
    start(&mut w, AgentId(0), &a);
    assert_eq!(w.agents[0].holdings[plants.0 as usize], Qty::units(1));
    assert_eq!(w.agents[0].holdings[water.0 as usize], Qty(1500));
    assert_eq!(finish(&mut w, AgentId(0), &a, Minutes(30), &mut rng), Outcome::Got { good: meal, qty: Qty::units(1) });
    assert_eq!(w.check_conservation(), Ok(()));
}
#[test] fn failed_craft_loses_inputs_and_still_conserves() {
    let (mut w, mut rng) = world_no_luck(1); w.settings.fail_chance_base = 1.0; w.settings.fail_chance_min = 1.0;
    let a = Action::Craft { recipe: cook }; start(&mut w, AgentId(0), &a);
    assert_eq!(finish(&mut w, AgentId(0), &a, Minutes(30), &mut rng), Outcome::Failed);
    assert_eq!(w.agents[0].holdings[meal.0 as usize], Qty::ZERO);
    assert!(near(w.agents[0].skills.recipes[cook.0 as usize], 0.0));
    assert_eq!(w.check_conservation(), Ok(()));
}
#[test] fn consume_fills_the_need_and_handles_a_partial_unit() {
    let (mut w, mut rng) = world_no_luck(1); w.agents[0].needs.fill[water_need] = 0.1;
    let a = Action::Consume { good: water }; start(&mut w, AgentId(0), &a);
    finish(&mut w, AgentId(0), &a, Minutes(5), &mut rng);
    assert!(near(w.agents[0].needs.fill[water_need], 0.1 - 5.0 / 1440.0 + 0.25));
    w.agents[0].holdings[water.0 as usize] = Qty(400); w.ledger.outflow[water.0 as usize] = w.ledger.outflow[water.0 as usize].saturating_add(Qty(600));
    let before = w.agents[0].needs.fill[water_need];
    start(&mut w, AgentId(0), &a); finish(&mut w, AgentId(0), &a, Minutes(10), &mut rng);
    assert!(near(w.agents[0].needs.fill[water_need], before - 5.0 / 1440.0 + 0.1));
    assert_eq!(w.check_conservation(), Ok(()));
}
#[test] #[should_panic] fn starting_an_illegal_action_panics() {
    let mut w = world(1); w.agents[0].holdings.fill(Qty::ZERO);
    start(&mut w, AgentId(0), &Action::Craft { recipe: cook });
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core action`. Expected: fails to compile.
- [ ] **Step 3: Implement `action.rs` and the `Event` types.**
- [ ] **Step 4: Run** `cargo test -p colony-core action`. Expected: 9 passed.
- [ ] **Step 5: Commit** `feat: primitive actions for the harness`.

---

### Task 5: Brain socket, run loop, save and load

**Files:**
- Create: `crates/core/src/brain/mod.rs`, `crates/core/src/sim.rs`; extend `crates/core/src/event.rs` with sinks
- Test: `crates/core/tests/sim.rs`

**Interfaces:**
- Consumes: Tasks 1 to 4.
- Produces:

```rust
// brain/mod.rs
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceView { pub id: SourceId, pub good: GoodId, pub stock: Qty }
/// Everything a brain is shown. Bounded: sources are the first `max_observed_sources` accessible ones by SourceId.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Observation { pub now: Minutes, pub agent: AgentId, pub needs: Vec<f64>,   // Reserve needs filled in
                         pub health: f64, pub holdings: Vec<Qty>, pub carry_free: f64,
                         pub traits: Traits, pub skills: Skills, pub known_recipes: Vec<RecipeId>,
                         pub sources: Vec<SourceView> }
pub fn observe(w: &World, a: AgentId) -> Observation;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Choice { Act(usize), Plan(Vec<Action>) }         // index into the candidates, or a sequence to commit to
pub trait Brain {
    fn decide(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice;
    /// Called when a choice has run its course: `done` are the actions actually finished, `completed` is false if it was cut short.
    fn feedback(&mut self, before: &Observation, after: &Observation, done: &[Action], completed: bool);
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RandomBrain;                                    // picks a uniformly random candidate
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum AnyBrain { Random(RandomBrain) }                  // Task 8 adds Readable; implements Brain by delegation
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrainKind { Random }                              // Task 8 adds Readable

// event.rs
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecisionRecord { pub observation: Observation, pub candidates: Vec<Action>, pub choice: Choice }
pub trait Sink { fn event(&mut self, e: &Event); fn decision(&mut self, d: &DecisionRecord); }
pub struct NullSink;
#[derive(Default)] pub struct HashSink { pub hash: u64, pub events: u64 }     // FNV-1a over the serde_json bytes of each event, in order
#[derive(Default)] pub struct VecSink { pub events: Vec<Event>, pub decisions: Vec<DecisionRecord> }

// sim.rs
#[derive(Serialize, Deserialize)]
pub struct Simulation { pub world: World, /* brains, rng, wake-up queue, per-agent plan state */ }
impl Simulation {
    pub fn new(settings: Settings, catalogue: Catalogue, scenario: &Scenario, seed: u64, brain: BrainKind) -> Simulation;
    pub fn run_until(&mut self, end: Minutes, sink: &mut dyn Sink);
    pub fn alive(&self) -> usize;
    pub fn save(&self) -> Vec<u8>;                         // serde_json
    pub fn load(bytes: &[u8]) -> Result<Simulation, serde_json::Error>;
}
/// Turns a brain's answer into the action to start; anything unusable becomes the last candidate (the Wait).
pub fn sanitise(choice: &Choice, candidates: &[Action], w: &World, a: AgentId) -> Action;
```

The run loop:
- The queue holds one entry per living agent: `(wake time, tie, AgentId)`, smallest first. `tie` is a `u64` drawn from the simulation's random generator when the entry is pushed, so the order among agents waking in the same minute is seeded.
- At the start every agent is queued at minute 0.
- Pop an entry with wake time `t <= end`; set `world.now = t`. If the agent has an action in progress, `finish` it and emit `Finished`. If the agent is now dead, set `alive = false` and `died_of = needs.first_empty(..)`, emit `Died`, call nothing further for it and do not requeue.
- Otherwise take the next action of its current plan if there is one and it `is_legal`. If the plan is exhausted, or its next action is illegal, call `feedback` (with `completed` true or false accordingly), then `observe`, `candidates`, `decide`, and record a `DecisionRecord`.
- A `Choice` is sanitised: `Act(i)` with `i` out of range, an empty `Plan`, or a `Plan` whose first action is illegal becomes the last candidate (the Wait).
- `start` the action, emit `Started`, requeue at `t + duration`. Every duration is at least one minute, so time always advances.
- An action still in progress at `end` stays in progress; a later `run_until` continues it.
- When no agent is alive the queue is empty and `run_until` returns at once.

- [ ] **Step 1: Write the failing tests** in `crates/core/tests/sim.rs`:

```rust
fn sim(seed: u64) -> Simulation { /* shipped files, BrainKind::Random */ }

#[test] fn same_seed_gives_the_same_event_stream() {
    let (mut a, mut b, mut c) = (sim(1), sim(1), sim(2));
    let (mut ha, mut hb, mut hc) = (HashSink::default(), HashSink::default(), HashSink::default());
    a.run_until(Minutes(30 * DAY), &mut ha); b.run_until(Minutes(30 * DAY), &mut hb); c.run_until(Minutes(30 * DAY), &mut hc);
    assert!(ha.events > 1000);
    assert_eq!((ha.hash, ha.events), (hb.hash, hb.events));
    assert_ne!(ha.hash, hc.hash);
}
#[test] fn conservation_holds_throughout() {
    let mut s = sim(1);
    for day in 1..=60 { s.run_until(Minutes(day * DAY), &mut NullSink); assert_eq!(s.world.check_conservation(), Ok(())); }
}
#[test] fn save_and_load_continue_identically() {
    let mut straight = sim(3); let mut h1 = HashSink::default();
    straight.run_until(Minutes(20 * DAY), &mut h1); straight.run_until(Minutes(40 * DAY), &mut h1);
    let mut first = sim(3); let mut h2 = HashSink::default();
    first.run_until(Minutes(20 * DAY), &mut h2);
    let mut resumed = Simulation::load(&first.save()).unwrap();
    resumed.run_until(Minutes(40 * DAY), &mut h2);
    assert_eq!(h1.hash, h2.hash);
}
#[test] fn a_need_nothing_can_satisfy_ends_the_run_cleanly() {       // Review Focus 2
    let mut s = sim_with(|sc, _cat| sc.sources.clear());             // helper: edit the scenario before building
    let mut v = VecSink::default();
    s.run_until(Minutes(YEAR), &mut v);
    assert_eq!(s.alive(), 0);
    assert_eq!(v.events.iter().filter(|e| matches!(e.kind, EventKind::Died { .. })).count(), 20);
    assert!(v.events.last().unwrap().at < Minutes(60 * DAY));
    let n = v.events.len(); s.run_until(Minutes(2 * YEAR), &mut v); assert_eq!(v.events.len(), n);
}
#[test] fn bad_choices_from_a_brain_become_a_wait() {                // Review Focus 3
    struct Bad(u8);
    impl Brain for Bad {
        fn decide(&mut self, _: &Observation, c: &[Action], _: &mut SimRng) -> Choice {
            self.0 = (self.0 + 1) % 3;
            match self.0 { 0 => Choice::Act(c.len() + 7), 1 => Choice::Plan(vec![]),
                           _ => Choice::Plan(vec![Action::Craft { recipe: RecipeId(0) }, Action::Craft { recipe: RecipeId(0) }, Action::Craft { recipe: RecipeId(0) }]) }
        }
        fn feedback(&mut self, _: &Observation, _: &Observation, _: &[Action], _: bool) {}
    }
    let w = sim(1).world; let c = candidates(&w, AgentId(0)); let wait = *c.last().unwrap();
    assert_eq!(sanitise(&Choice::Act(c.len() + 7), &c, &w, AgentId(0)), wait);
    assert_eq!(sanitise(&Choice::Plan(vec![]), &c, &w, AgentId(0)), wait);
    let mut w2 = w.clone(); w2.agents[0].holdings.fill(Qty::ZERO); let c2 = candidates(&w2, AgentId(0));
    assert_eq!(sanitise(&Choice::Plan(vec![Action::Craft { recipe: RecipeId(0) }]), &c2, &w2, AgentId(0)), *c2.last().unwrap());
    let _ = Bad(0);
}
#[test] fn a_plan_is_followed_then_feedback_is_given_and_decisions_are_logged() {
    let mut s = sim(1); let mut v = VecSink::default();
    s.run_until(Minutes(DAY), &mut v);
    assert!(!v.decisions.is_empty());
    assert!(v.decisions.iter().all(|d| !d.candidates.is_empty() && d.observation.needs.len() == 5));
    let started = v.events.iter().filter(|e| matches!(e.kind, EventKind::Started(_))).count();
    assert_eq!(started, v.decisions.len());                          // RandomBrain only returns Act, so one decision per action
}
#[test] fn observation_is_bounded() {
    let mut s = sim_with(|sc, _| { let src = sc.sources[0].clone(); for _ in 0..20 { sc.sources.push(src.clone()); } });
    assert_eq!(observe(&s.world, AgentId(0)).sources.len(), 8);
    s.run_until(Minutes(DAY), &mut NullSink);
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core --test sim`. Expected: fails to compile.
- [ ] **Step 3: Implement the sinks, `brain/mod.rs` and `sim.rs`.** The queue is a `BinaryHeap<Reverse<(Minutes, u64, AgentId)>>`; serialise it as a sorted `Vec`.
- [ ] **Step 4: Run** `cargo test -p colony-core --test sim`. Expected: 7 passed.
- [ ] **Step 5: Commit** `feat: brain socket, run loop, save and load`.

---

### Task 6: Valuation

**Files:**
- Create: `crates/core/src/brain/valuation.rs`
- Test: unit tests in the same file

**Interfaces:**
- Consumes: `Observation`, `Catalogue`, `Settings`.
- Produces:

```rust
/// What the agent believes about exchange. Stage 1 never updates it; exchange arrives in stage 3.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beliefs { pub acceptability: Vec<f64>,          // per GoodId, 0..=1, starts at settings.acceptability_prior
                     pub ratio: Vec<Vec<f64>> }            // ratio[a][b]: units of b believed obtainable for one unit of a; 0.0 = unknown
impl Beliefs { pub fn new(cat: &Catalogue, s: &Settings) -> Beliefs; }
pub fn need_weight(cat: &Catalogue, s: &Settings, need: NeedId) -> f64;                       // level_weights[level - 1]
pub fn dissatisfaction(needs: &[f64], cat: &Catalogue, s: &Settings) -> f64;
pub fn use_value(good: GoodId, needs: &[f64], cat: &Catalogue, s: &Settings) -> f64;
pub fn exchange_value(good: GoodId, needs: &[f64], beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> f64;
pub fn good_value(good: GoodId, needs: &[f64], beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> f64;   // the higher of the two
pub fn wealth(obs: &Observation, beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> f64;
```

The formulas (spec section 9, "Valuation"):
- `dissatisfaction = Σ over needs of need_weight × (1 − fill) ^ urgency_exponent`. Lower is better.
- `use_value(g)` = the fall in dissatisfaction if one unit of `g` were consumed now: apply each of the good's effects to a copy of `needs` (clamped at 1) and subtract. Never negative. Reserve needs are not touched here.
- `exchange_value(g) = acceptability[g] × max over goods b ≠ g with ratio[g][b] > 0 of (ratio[g][b] × use_value(b))`. One lookup, no chain. Zero when no ratio is known.
- `wealth = Σ over held goods of units held × good_value`.

- [ ] **Step 1: Write the failing tests** (needs order: water, food, rest, reserves, comfort):

```rust
#[test] fn lower_maslow_levels_weigh_more() {
    assert_eq!(need_weight(&cat, &s, water), 16.0); assert_eq!(need_weight(&cat, &s, reserves), 8.0); assert_eq!(need_weight(&cat, &s, comfort), 2.0);
}
#[test] fn dissatisfaction_is_weighted_squared_emptiness() {
    assert!(near(dissatisfaction(&[1.0, 1.0, 1.0, 1.0, 1.0], &cat, &s), 0.0));
    assert!(near(dissatisfaction(&[0.5, 1.0, 1.0, 1.0, 0.0], &cat, &s), 16.0 * 0.25 + 2.0));
}
#[test] fn use_value_falls_as_the_need_fills() {
    let thirsty = use_value(water_good, &[0.2, 1.0, 1.0, 1.0, 1.0], &cat, &s);
    let sated   = use_value(water_good, &[0.9, 1.0, 1.0, 1.0, 1.0], &cat, &s);
    assert!(near(thirsty, 16.0 * (0.8f64.powi(2) - 0.55f64.powi(2))));
    assert!(near(sated, 16.0 * 0.1f64.powi(2)));             // clamped at full
    assert!(thirsty > sated);
    assert!(near(use_value(water_good, &[1.0; 5], &cat, &s), 0.0));
}
#[test] fn a_meal_is_worth_more_than_plants_through_comfort() {
    let n = [1.0, 0.5, 1.0, 1.0, 0.5];
    assert!(use_value(meal, &n, &cat, &s) > use_value(plants, &n, &cat, &s));
}
#[test] fn exchange_value_is_one_lookup_scaled_by_acceptability() {
    let n = [0.2, 1.0, 1.0, 1.0, 1.0]; let mut b = Beliefs::new(&cat, &s);
    assert!(near(exchange_value(plants, &n, &b, &cat, &s), 0.0));                 // nothing known
    b.ratio[plants.0 as usize][water_good.0 as usize] = 2.0; b.acceptability[plants.0 as usize] = 0.5;
    assert!(near(exchange_value(plants, &n, &b, &cat, &s), 0.5 * 2.0 * use_value(water_good, &n, &cat, &s)));
    assert!(near(good_value(plants, &n, &b, &cat, &s), exchange_value(plants, &n, &b, &cat, &s)));  // fed, so use value is 0
}
#[test] fn wealth_sums_holdings_at_their_value() {
    let mut o = observe(&world(1), AgentId(0)); o.needs = vec![0.2, 1.0, 1.0, 1.0, 1.0];
    let b = Beliefs::new(&cat, &s);
    assert!(near(wealth(&o, &b, &cat, &s), 2.0 * use_value(water_good, &o.needs, &cat, &s)));
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core valuation`. Expected: fails to compile.
- [ ] **Step 3: Implement `valuation.rs`.**
- [ ] **Step 4: Run** `cargo test -p colony-core valuation`. Expected: 6 passed.
- [ ] **Step 5: Commit** `feat: valuation of needs and goods`.

---

### Task 7: The brain's forecast and short search

**Files:**
- Create: `crates/core/src/brain/model.rs`, `crates/core/src/brain/readable.rs` (search only)
- Test: unit tests in both files

**Interfaces:**
- Consumes: Tasks 5 and 6.
- Produces:

```rust
// model.rs — the brain's own expectation, computed from the observation alone. It never reads the World.
/// Expected observation after doing `action`: clock moved on by its duration, needs drained (or rested),
/// holdings and observed source stock changed by the expected yield (skill applied, luck ignored), reserves recomputed.
pub fn forecast(obs: &Observation, action: &Action, cat: &Catalogue, s: &Settings) -> Observation;
/// The actions open in a forecast state, by the same rules and order as action::candidates, using only the observation.
pub fn options(obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<Action>;

// readable.rs
pub fn search_depth(iq: f64) -> usize;                     // clamp(1 + floor((iq - 70) / 15), 1, 5)
pub fn search_width(iq: f64) -> usize;                     // 2 * search_depth + 2
pub fn estimate_noise_sd(iq: f64) -> f64;                  // clamp((130 - iq) / 100, 0.02, 0.60)
#[derive(Clone, Debug, PartialEq)]
pub struct Scored { pub actions: Vec<Action>, pub rate: f64 }
/// Best sequences found, best first. `rate` is the gain per minute against doing nothing for the same time.
pub fn search(obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings, rng: &mut SimRng) -> Vec<Scored>;
```

The search:
- A sequence's **rate** is `(dissatisfaction(idle) − dissatisfaction(end)) ÷ minutes`, where `end` is the forecast after the whole sequence and `idle` is the forecast of the starting observation after waiting the same number of minutes. A positive rate means better than doing nothing.
- **Beam search** to `search_depth(iq)`. At each depth, extend every kept sequence by every option in its forecast state (at depth 1, by the given `candidates`); score each; keep the `search_width(iq)` best.
- **Noise:** each score used for ranking is the true rate multiplied by `1 + noise`, with `noise` drawn from normal(0, `estimate_noise_sd(iq)`). `Scored.rate` holds the noisy value.
- The result is every sequence that was kept at any depth, sorted by rate, best first, ties broken by shorter sequence then by earlier discovery. Sequences never contain a `Wait`, except that if nothing else exists the result is the single-step wait with rate 0.
- `forecast` and `use of risk_appetite`: stage 1 has no losses to weigh except action failure; multiply the expected yield of Gather and Craft by `1 − fail_chance × (1.5 − risk_appetite)`, so a cautious agent discounts risky work more.

- [ ] **Step 1: Write the failing tests:**

```rust
// model.rs
#[test] fn forecast_of_consume_matches_the_world() {
    let (mut w, mut rng) = world_no_luck(1); let o = observe(&w, AgentId(0)); let a = Action::Consume { good: water };
    let f = forecast(&o, &a, &cat, &w.settings);
    start(&mut w, AgentId(0), &a); finish(&mut w, AgentId(0), &a, Minutes(5), &mut rng); w.now = Minutes(5);
    let real = observe(&w, AgentId(0));
    assert_eq!(f.holdings, real.holdings); assert_eq!(f.now, real.now);
    for i in 0..5 { assert!(near(f.needs[i], real.needs[i])); }
}
#[test] fn forecast_of_gather_matches_the_world_without_luck() {
    let (mut w, mut rng) = world_no_luck(1); let o = observe(&w, AgentId(0)); let a = Action::Gather { source: SourceId(0) };
    let mut s0 = w.settings.clone(); s0.fail_chance_base = 0.0; s0.fail_chance_min = 0.0;
    let f = forecast(&o, &a, &cat, &s0);
    start(&mut w, AgentId(0), &a); finish(&mut w, AgentId(0), &a, Minutes(30), &mut rng); w.now = Minutes(30);
    assert_eq!(f.holdings, observe(&w, AgentId(0)).holdings);
    assert_eq!(f.sources[0].stock, Qty::units(58));          // the brain does not know the source's refill rate
}
#[test] fn options_follow_the_forecast_holdings() {
    let mut o = observe(&world(1), AgentId(0)); o.holdings.fill(Qty::ZERO);
    assert!(!options(&o, &cat, &s).iter().any(|a| matches!(a, Action::Consume { .. } | Action::Craft { .. })));
    let after = forecast(&o, &Action::Gather { source: SourceId(0) }, &cat, &s);
    assert!(options(&after, &cat, &s).contains(&Action::Consume { good: water }));
}
// readable.rs
#[test] fn iq_sets_depth_width_and_noise() {
    assert_eq!((search_depth(60.0), search_depth(70.0), search_depth(100.0), search_depth(115.0), search_depth(160.0)), (1, 1, 3, 4, 5));
    assert_eq!(search_width(100.0), 8);
    assert!(near(estimate_noise_sd(100.0), 0.30)); assert!(near(estimate_noise_sd(140.0), 0.02)); assert!(near(estimate_noise_sd(40.0), 0.60));
}
#[test] fn a_thirsty_agent_with_water_drinks() {
    let mut o = observe(&world(1), AgentId(0)); o.traits.iq = 130.0; o.needs = vec![0.1, 0.9, 0.9, 0.9, 0.9];
    let best = &search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1))[0];
    assert_eq!(best.actions[0], Action::Consume { good: water }); assert!(best.rate > 0.0);
}
#[test] fn a_thirsty_agent_without_water_gathers_then_drinks_if_it_can_look_two_steps() {
    let mut o = observe(&world(1), AgentId(0)); o.holdings.fill(Qty::ZERO); o.needs = vec![0.1, 0.9, 0.9, 0.0, 0.9];
    o.traits.iq = 130.0;                                     // depth 5, noise 0.02
    let best = &search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1))[0];
    assert_eq!(&best.actions[..2], &[Action::Gather { source: SourceId(0) }, Action::Consume { good: water }]);
}
#[test] fn a_tired_agent_rests() {
    let mut o = observe(&world(1), AgentId(0)); o.traits.iq = 130.0; o.needs = vec![1.0, 1.0, 0.05, 1.0, 1.0];
    assert!(matches!(search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1))[0].actions[0], Action::Rest { .. }));
}
#[test] fn search_is_deterministic_and_never_returns_empty() {
    let o = observe(&world(1), AgentId(0)); let c = options(&o, &cat, &s);
    assert_eq!(search(&o, &c, &cat, &s, &mut rng(9)), search(&o, &c, &cat, &s, &mut rng(9)));
    let only_wait = [Action::Wait { minutes: 30 }];
    let r = search(&o, &only_wait, &cat, &s, &mut rng(9));
    assert_eq!(r.len(), 1); assert_eq!(r[0].actions, vec![Action::Wait { minutes: 30 }]);
}
#[test] fn low_iq_estimates_scatter_more() {
    let mut o = observe(&world(1), AgentId(0)); o.needs = vec![0.1, 0.9, 0.9, 0.9, 0.9];
    let spread = |iq: f64| { let mut o = o.clone(); o.traits.iq = iq;
        let r: Vec<f64> = (0..200u64).map(|k| search(&o, &[Action::Consume { good: water }], &cat, &s, &mut rng(k))
            .iter().find(|x| x.actions == [Action::Consume { good: water }]).map(|x| x.rate).unwrap_or(0.0)).collect();
        let m = r.iter().sum::<f64>() / r.len() as f64;
        (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / r.len() as f64).sqrt() };
    assert!(spread(70.0) > 5.0 * spread(130.0));
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core brain::`. Expected: fails to compile.
- [ ] **Step 3: Implement `model.rs` and the search in `readable.rs`.**
- [ ] **Step 4: Run** `cargo test -p colony-core brain::`. Expected: the 9 new tests and Task 6's 6 pass.
- [ ] **Step 5: Commit** `feat: brain forecast and short search`.

---

### Task 8: Routines, good enough, and necessity

**Files:**
- Modify: `crates/core/src/brain/readable.rs`, `crates/core/src/brain/mod.rs` (add the `Readable` variants)
- Test: unit tests in `readable.rs`

**Interfaces:**
- Consumes: Task 7.
- Produces:

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Routine { pub actions: Vec<Action>, pub mean_rate: f64, pub runs: u32 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadableBrain { pub routines: Vec<Routine>, pub aspiration: f64, pub beliefs: Beliefs,
                           pub last: Option<usize>, /* catalogue and settings copies */ }
impl ReadableBrain { pub fn new(cat: &Catalogue, s: &Settings) -> ReadableBrain; }
impl Brain for ReadableBrain { .. }
// brain/mod.rs
pub enum AnyBrain { Random(RandomBrain), Readable(ReadableBrain) }
pub enum BrainKind { Random, Readable }
```

Behaviour (spec section 9: routines, good enough beats best, necessity drives invention). Copying the successful needs other agents' knowledge and comes in stage 3.

`decide`, in this order:
1. **Necessity.** Let `u` be the highest `(1 − fill) ^ urgency_exponent` over all needs. With probability `experiment_base + experiment_urgency_gain × u`, return a random sequence: a random length from 1 to `search_depth`, each step drawn uniformly from the `options` of the forecast so far (first step from `candidates`), never a `Wait` unless nothing else exists.
2. **Good enough.** Otherwise, if the routine used last time (`last`) can start now (its first action is among `candidates`), no need is below `urgent_fill`, and its `mean_rate >= aspiration`, return it again as `Choice::Plan`.
3. **Look for something better.** Otherwise run `search`, and also score every stored routine whose first action is among `candidates` by its own `mean_rate`. Return whichever has the highest rate as `Choice::Plan`.

`feedback`:
- The realised rate is `(dissatisfaction(idle) − dissatisfaction(after)) ÷ minutes elapsed`, with `idle` the forecast of `before` after waiting the same time (the same measure as the search).
- If `completed`, find the routine with exactly these actions, or add it; update `mean_rate` as a running mean over `runs`; set `last` to it. If not completed, find the routine that starts with `done` and was `last`, and update it with the realised rate, so that a routine that keeps failing sinks.
- `aspiration` moves toward the realised rate: `aspiration += aspiration_smoothing × (rate − aspiration)`.
- Keep at most `max_routines`; when over, drop the one with the lowest `mean_rate`.

- [ ] **Step 1: Write the failing tests:**

```rust
fn brain() -> ReadableBrain { ReadableBrain::new(&cat, &s_no_experiment()) }   // experiment_base = 0, experiment_urgency_gain = 0

#[test] fn a_finished_plan_becomes_a_routine_with_its_realised_rate() {
    let mut b = brain(); let before = obs_with(&[0.2, 0.9, 0.9, 0.9, 0.9]);
    let plan = vec![Action::Consume { good: water }];
    let after = forecast(&before, &plan[0], &cat, &s);
    b.feedback(&before, &after, &plan, true);
    assert_eq!(b.routines.len(), 1); assert_eq!(b.routines[0].runs, 1); assert_eq!(b.last, Some(0));
    assert!(b.routines[0].mean_rate > 0.0);
    assert!(near(b.aspiration, 0.1 * b.routines[0].mean_rate));
    b.feedback(&before, &after, &plan, true);
    assert_eq!(b.routines.len(), 1); assert_eq!(b.routines[0].runs, 2);
}
#[test] fn good_enough_repeats_the_last_routine_without_searching() {
    let mut b = brain(); let o = obs_with(&[0.6, 0.6, 0.6, 0.6, 0.6]);
    b.routines.push(Routine { actions: vec![Action::Rest { minutes: 60 }], mean_rate: 0.5, runs: 3 });
    b.last = Some(0); b.aspiration = 0.1;
    assert_eq!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(vec![Action::Rest { minutes: 60 }]));
}
#[test] fn an_urgent_need_breaks_the_habit() {
    let mut b = brain(); let mut o = obs_with(&[0.05, 0.6, 0.6, 0.6, 0.6]); o.traits.iq = 130.0;
    b.routines.push(Routine { actions: vec![Action::Rest { minutes: 60 }], mean_rate: 0.5, runs: 3 });
    b.last = Some(0); b.aspiration = 0.1;
    match b.decide(&o, &options(&o, &cat, &s), &mut rng(1)) { Choice::Plan(p) => assert_eq!(p[0], Action::Consume { good: water }), c => panic!("{c:?}") }
}
#[test] fn a_routine_below_aspiration_is_reconsidered() {
    let mut b = brain(); let mut o = obs_with(&[0.3, 0.6, 0.6, 0.6, 0.6]); o.traits.iq = 130.0;
    b.routines.push(Routine { actions: vec![Action::Rest { minutes: 60 }], mean_rate: -0.2, runs: 3 });
    b.last = Some(0); b.aspiration = 0.1;
    assert_ne!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(vec![Action::Rest { minutes: 60 }]));
}
#[test] fn a_plan_cut_short_lowers_its_routine() {
    let mut b = brain(); let before = obs_with(&[0.5; 5]);
    let plan = vec![Action::Gather { source: SourceId(0) }, Action::Consume { good: water }];
    b.routines.push(Routine { actions: plan.clone(), mean_rate: 0.5, runs: 1 }); b.last = Some(0);
    let after = forecast(&before, &Action::Wait { minutes: 30 }, &cat, &s);      // nothing gained
    b.feedback(&before, &after, &plan[..1], false);
    assert!(b.routines[0].mean_rate < 0.5); assert_eq!(b.routines[0].runs, 2);
}
#[test] fn desperate_agents_experiment_more() {
    let mut s2 = s.clone(); s2.experiment_base = 0.0; s2.experiment_urgency_gain = 1.0;
    let habit = Routine { actions: vec![Action::Rest { minutes: 60 }], mean_rate: 9.0, runs: 3 };
    let strays = |fill: f64| (0..300u64).filter(|&k| { let mut b = ReadableBrain::new(&cat, &s2); b.routines.push(habit.clone()); b.last = Some(0);
        let o = obs_with(&[fill, 1.0, 1.0, 1.0, 1.0]);                  // obs_with: agent 0 of world(1) with iq 100 and these needs
        b.decide(&o, &[Action::Rest { minutes: 60 }, Action::Rest { minutes: 480 }, Action::Wait { minutes: 30 }], &mut rng(k)) != Choice::Plan(habit.actions.clone()) }).count();
    assert_eq!(strays(1.0), 0);                              // content: never
    assert!(strays(0.3) > 80);                               // urgency 0.49; experimenting does not wait for urgent_fill
}
#[test] fn routines_are_capped_dropping_the_worst() {
    let mut b = brain(); let before = obs_with(&[0.5; 5]);
    for m in 0..40u32 {                                      // 40 distinct plans: the bits of m choose short or long rests
        let plan: Vec<Action> = (0..6).map(|i| Action::Rest { minutes: if m >> i & 1 == 1 { 60 } else { 480 } }).collect();
        let after = forecast(&before, &Action::Rest { minutes: 60 }, &cat, &s); b.feedback(&before, &after, &plan, true); }
    assert_eq!(b.routines.len(), 16);
}
#[test] fn a_brain_survives_being_saved_and_loaded() {
    let mut b = brain(); b.routines.push(Routine { actions: vec![Action::Rest { minutes: 60 }], mean_rate: 0.5, runs: 3 }); b.aspiration = 0.3;
    let back: ReadableBrain = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(back.routines, b.routines); assert_eq!(back.aspiration, 0.3);
}
```

- [ ] **Step 2: Run** `cargo test -p colony-core readable`. Expected: fails to compile.
- [ ] **Step 3: Implement `ReadableBrain`** and add the `Readable` variants to `AnyBrain` and `BrainKind`. `Simulation::new` builds one brain per agent of the requested kind.
- [ ] **Step 4: Run** `cargo test -p colony-core`. Expected: all tests so far pass.
- [ ] **Step 5: Commit** `feat: readable brain with routines, satisficing and experimenting`.

---

### Task 9: Command line, summary and acceptance

**Files:**
- Create: `crates/cli/Cargo.toml`, `crates/cli/src/main.rs`, `crates/core/src/summary.rs`, `README.md`
- Test: `crates/core/tests/acceptance.rs`

**Interfaces:**
- Consumes: everything above.
- Produces:

```rust
// summary.rs — a Sink that keeps running totals, so no stream needs to be stored
#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary { pub events: u64, pub hash: u64, pub decisions: u64,
                     pub minutes_by_action: [u64; 5],        // gather, craft, consume, rest, wait
                     pub deaths: Vec<(AgentId, Minutes, Option<NeedId>)> }
impl Sink for Summary { .. }
impl Summary { pub fn action_shares(&self) -> [f64; 5]; }
/// Mean dissatisfaction of the living agents now.
pub fn mean_dissatisfaction(sim: &Simulation) -> f64;
```

Command line: `colony run [--settings data/settings.toml] [--catalogue data/catalogue.toml] [--scenario scenarios/harness.toml] [--seed 1] [--days 365] [--brain readable|random] [--events FILE] [--decisions FILE] [--save FILE] [--resume FILE]`.

- `--events` and `--decisions` write one JSON object per line.
- On a data file error it prints the `DataError` text and exits with status 2.
- At the end it prints: seed, simulated days, agents alive of total, deaths with day and cause (the need's key), time share per action, mean dissatisfaction, routines per living agent (mean), event count, event hash in hex, wall-clock seconds, and `conservation: ok` or the error.

- [ ] **Step 1: Write the failing tests** in `crates/core/tests/acceptance.rs`:

```rust
fn run(seed: u64, brain: BrainKind, days: u64) -> (Simulation, Summary) { /* shipped files */ }

#[test] fn readable_brains_keep_the_colony_alive_for_five_years() {
    for seed in 1..=5 {
        let (sim, sum) = run(seed, BrainKind::Readable, 5 * 365);
        assert!(sim.alive() >= 18, "seed {seed}: {} alive, deaths {:?}", sim.alive(), sum.deaths);
        assert_eq!(sim.world.check_conservation(), Ok(()));
    }
}
#[test] fn the_brain_matters_readable_beats_random() {
    let (mut alive_r, mut alive_x) = (0, 0);
    for seed in 1..=5 { alive_r += run(seed, BrainKind::Readable, 365).0.alive(); alive_x += run(seed, BrainKind::Random, 365).0.alive(); }
    assert!(alive_r > alive_x, "readable {alive_r} vs random {alive_x}");
}
#[test] fn agents_form_routines_and_do_not_just_wait() {
    let (sim, sum) = run(1, BrainKind::Readable, 365);
    let shares = sum.action_shares();
    assert!(shares[4] < 0.5, "waiting {:.2}", shares[4]);
    assert!(shares[0] > 0.0 && shares[2] > 0.0 && shares[3] > 0.0);
    assert!(sum.decisions < sum.events / 2);                 // plans and routines, not one decision per action
    let _ = sim;
}
#[test] fn fifty_years_without_overflow_or_drift() {         // Review Focus 5; slow, run with --ignored in CI-less setups
    let (sim, sum) = run(1, BrainKind::Readable, 50 * 365);
    assert_eq!(sim.world.now, Minutes(50 * YEAR));
    assert_eq!(sim.world.check_conservation(), Ok(()));
    assert!(sum.events > 1_000_000);
}
#[test] fn summary_hash_equals_hash_sink() {
    let mut a = build(1, BrainKind::Readable); let mut h = HashSink::default(); a.run_until(Minutes(30 * DAY), &mut h);
    let (_, sum) = run(1, BrainKind::Readable, 30);
    assert_eq!(sum.hash, h.hash);
}
```

Mark `fifty_years_without_overflow_or_drift` with `#[ignore]` only if it takes longer than 60 seconds in a release build; record the measured time in the README either way.

- [ ] **Step 2: Run** `cargo test -p colony-core --test acceptance --release`. Expected: fails to compile.

- [ ] **Step 3: Implement `summary.rs` and the `colony` binary.**

- [ ] **Step 4: Run** `cargo test -p colony-core --test acceptance --release`.

  If `readable_brains_keep_the_colony_alive_for_five_years` or `the_brain_matters_readable_beats_random` fails, this is the tuning the spec expects. Change values in `data/settings.toml`, `data/catalogue.toml` or `scenarios/harness.toml` only; do not add rules to the code to make agents survive. If survival cannot be reached by tuning, stop and report what the runs show: that is a finding for the project owner, not something to work around.

- [ ] **Step 5: Run the binary and check its output:**

  `cargo run --release -p colony -- run --seed 1 --days 365` prints a summary ending in `conservation: ok`.
  Running it twice prints the same event hash.
  `cargo run --release -p colony -- run --catalogue /dev/null` exits with status 2 and names the catalogue.
  Save and resume: run `--days 100 --save a.json --events part1.jsonl`, then `--resume a.json --days 100 --events part2.jsonl`, then a straight `--days 200 --events whole.jsonl`. `cat part1.jsonl part2.jsonl | cmp - whole.jsonl` reports no difference. (`--days` counts from where the run starts or resumes. Write these files to a scratch directory, not into the repository.)

- [ ] **Step 6: Write `README.md`:** what the project is in three sentences, how to run, what each data file holds, the measured time for 1, 5 and 50 simulated years, and a pointer to the spec and roadmap.

- [ ] **Step 7: Run everything:** `cargo test --workspace --release` and `cargo clippy --workspace -- -D warnings`. Expected: all pass, no warnings. Confirm with `grep -rn "HashMap\|HashSet" crates/core/src` that the output is empty.

- [ ] **Step 8: Commit** `feat: command line, summary and stage 1 acceptance`.

---

## What this stage hands to stage 2

- A brain socket (`Brain`, `Observation`, `Choice`) proven with two brains.
- A decision log suitable as training material.
- Valuation, forecast and search that later stages extend with new actions by adding to `Action`, `candidates`, `forecast` and `options`.
- Measured run times, to restate the speed aim.
- Sources are a stand-in: they produce from nothing. Stage 2 replaces them with machines, the probe and the shared systems.
