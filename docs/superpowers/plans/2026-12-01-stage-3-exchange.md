# Stage 3: Exchange and Simple Agreements — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let agents affect each other (give, attack, watch, talk, agree), remember it and act on it, then measure with sweeps and reports whether roles and a medium of exchange emerge: the go or no-go of spec section 14.

**Architecture:** Agents in one room are near each other; everything between agents is decided per room. The world gains five primitives, a knowledge store per agent (facts with a source and an age), and one agreement mechanism whose true record the engine keeps and agents do not see. The brain socket gains one question (how do you answer this proposal) and one kind of answer (an offer). The readable brain gains trust, learned exchange beliefs and a memory of deals, built on its existing search, routines and experiments. A reporting sink computes labels, ratios and a yes or no per "done when" point while a run goes on; a sweep command runs many runs in parallel.

**Tech Stack:** As stage 2 (Rust, edition 2024; `serde`, `toml`, `serde_json`, `rand`, `rand_chacha`, `rand_distr`, `thiserror`, `clap`). No new crates; the CLI crate additionally depends on `toml`, which the workspace already locks. Parallel sweeps use `std::thread::scope`.

**Spec:** `docs/superpowers/specs/2026-12-01-colony-core-design.md`, stage 3 of section 14. Read sections 3, 5 (ownership, noticing), 6, 7, 8, 9, 10, 12, 16 and 17. Read `docs/superpowers/stage-2-findings.md` whole: its tracing method and its rulings bind this stage. Skim `crates/core/src` before starting; this plan names its existing types.

**Start from:** branch `stage-2` at the commit that adds this plan (it is not merged into `main`; merging is the owner's decision). Create branch `stage-3`.

## What this stage does not do

- Refrain terms, terms conditional on outside events, claim tokens, lying (stage 4). Their types exist from Task 6; `Agree` rejects them while the settings `terms_refrain` and `terms_conditional` are false.
- Taking from a living person, threats (stage 4: a threat is an agreement with a refrain term).
- Building, item stats, energy cells (stage 5). A weapon is a good with an `attack` number.
- Wrong beliefs about who owns a thing. An agent who notices an act learns the true owner. See "Open points".
- 300 agents. The go or no-go is run at the founders' 40 plus immigration up to 60, over 10 years (decided by the owner); Task 14 measures what 300 would cost.
- **Execution:** native (decided by the owner): one agent implements every task in its session, then a fresh reviewer checks the whole branch.

## Global Constraints

- All earlier constraints hold: nothing named or special-cased in `crates/core` outside `report.rs` and `census.rs`; every tuning value in `data/settings.toml`; every type in a catalogue; population and layout in the scenario; one seeded `ChaCha8Rng`; no `HashMap`/`HashSet` in core; no I/O in core; quantities exact in `Qty`; conservation exact.
- **Design rule 1 test for this stage:** no action kind, good or pattern is singled out in the generator of deeds (Task 6), in bookkeeping, or in the brain's valuing of terms. Code may branch on what an action physically does (moves goods, takes time, touches another's thing), never on which composite activity it would be.
- **The engine does not judge.** It records whose a thing was and whether a permit was in force. It never blocks, punishes or labels.
- **The forecast sees what the world does** (spec section 17). Every new mechanic that acts over time or through an action extends `forecast`/`pass_time` in `brain/model.rs`, with a forecast-against-world test.
- **Speed work keeps results equal** (section 17).
- `Settings` has no defaults and denies unknown keys: every new key goes into `data/settings.toml` **and** `crates/core/tests/fixtures/settings.toml`. In the frozen fixture, `health_weight`, `worth_doing_rate`, `owned_value_share` and `durable_share` are `0.0`, so stage 1 and 2 unit tests keep their numbers; all other new keys carry the shipped value.
- The frozen station fixtures are not edited. Tests of this stage use new fixtures `social-catalogue.toml` and `social-scenario.toml` (Task 2).
- **The stage 1 harness history must not change in this stage.** The hash pinned in `the_harness_has_no_infrastructure_events` stays as it is. The harness has no rooms, so nobody is ever near anybody.
- New fields on saved types carry `#[serde(default)]`; new fields on `EventKind` variants that existing runs emit also carry `skip_serializing_if`, so old event text is unchanged. `Simulation::load` checks every new ID against its table.
- Do not write the project owner's name into any file. Commit after every task. `cargo clippy --workspace --all-targets --release -- -D warnings` is clean at every commit.

## Review Focus

1. **The partner is gone when an interaction finishes** (left the room, died): give, attack, talk, agree. Expected: outcome `Failed`, nothing moves, no fact, conservation ok, no panic. (Tasks 4, 5, 6.)
2. **An agent is attacked or killed in the middle of an action** (walking, in a bed, crafting at a machine, relieving). Expected: one `Finished(.., Cut)`, its place at the object is free again, one `Died`, the wake-up already queued for it is ignored, no `Started` without a `Finished`. (Task 4.)
3. **Nonsense terms from a brain** (unknown IDs, itself as partner, a period of 0, 100 terms, `Qty(u64::MAX)`, a `Refrain`). Expected: the choice becomes the wait, as any unusable choice does; no panic, no overflow. (Task 6.)
4. **A party to an agreement dies, or the object a term names is worn out.** Expected: the agreement is over at the next tick with `Ended`, no further `Kept` or `Broke`; a run saved with agreements in force resumes to the same event hash as the unbroken run. (Task 6.)
5. **A sweep run with nothing to measure** (everyone dead in the first year, no exchange at all, one agent, a setting value that fails validation). Expected: that run reports three times "no" or its error text, no division by zero, and the other runs finish; the same seeds give the same lines whatever `--jobs` is. (Tasks 12, 13.)

---

## File Structure

```
crates/core/src/action.rs        + ActionKind, Give, Attack, Observe, Talk, Agree; abort; Operate offered
crates/core/src/knowledge.rs     NEW  Fact, Source, What; noticing; telling
crates/core/src/agreement.rs     NEW  Deed, Duty, Schedule, Term, Agreement; deeds(); valid(); book(); settle()
crates/core/src/population.rs    NEW  immigration
crates/core/src/world.rs         + present, together, owner_touched, permitted; lots (Place, Lot, create, destroy, shift); agreements; next_fact
crates/core/src/sim.rs           + cut_short, stale wake-ups, proposals, agreement and immigration wake-ups
crates/core/src/event.rs         + Used, Agreed, Declined, Kept, Broke, Ended, Arrived; Died gains `by`
crates/core/src/needs.rs, data.rs + need kind "threat", `social_fill`, good `attack`, scenario agreements and immigration
crates/core/src/brain/mod.rs     Observation v3 (people, facts, agreements, owners); Choice::Offer; Brain::consider
crates/core/src/brain/model.rs   forecast and options for the new actions; wear; room power
crates/core/src/brain/valuation.rs + health, estate, swaps in potential()
crates/core/src/brain/social.rs  NEW  Trust, absorbing facts, value_of_terms, harm_cost, offers, DealMemory
crates/core/src/brain/readable.rs wires social.rs into decide, consider, carry_on
crates/core/src/census.rs        NEW  the reporting sink: origins, labels, ratios, pass-on shares, verdict
crates/core/src/report.rs        + chronicle, report text
crates/cli/src/main.rs           + `colony report`, `colony sweep`
data/thresholds.toml             NEW  the measurable thresholds of "done when"
scenarios/air.toml               NEW  the isolated air experiment
crates/core/tests/fixtures/social-{catalogue,scenario}.toml
crates/core/tests/{social,lots,knowledge,agreements,brain_social,census,air_experiment}.rs
docs/superpowers/stage-3-findings.md   written in Task 15
```

`readable.rs` is already 800 lines; everything new about other agents goes into `brain/social.rs`.

---

### Task 1: A station that lives

Nothing measured on a dying station means anything, so this comes first. Stage 2's rule holds: **trace before tuning**; every survival failure so far was a brain defect.

**Files:** Modify `data/station-catalogue.toml`, `scenarios/station.toml`, `data/settings.toml`; `crates/core/tests/station_acceptance.rs`; brain files only for defects found, each test-first; `README.md` ("Measured").

**What the data says now** (40 agents, per day): drinking 40 water; four hydroponics at 6 runs use 24 and vent 12 oxygen against 8 breathed; two stem-cell farms use 12; so about 76 water plus cooking. The probe makes 6 trips a day, every third for ice: 80 ice for 12 hydrogen. On paper the water closes if the probe never waits for fuel and the ice is carried and melted; that is 20 gathers and 80 melts of 5 minutes a day. The shortage is therefore expected to be labour or foresight, not arithmetic.

- [ ] **Step 1: Write the budget test** `the_water_budget_closes` in `station_acceptance.rs`, pure arithmetic over the shipped catalogue and scenario (no run): `supply = ice per day from the probe's processes at continuous running`; `demand = agents × water drain per day ÷ water's fill + Σ over placed objects of water per run × runs per day + hydrogen for the probe`. Assert `supply >= 1.2 × demand`. Compute both from the parsed files by good key `"water"`, `"ice"`, `"hydrogen"` (test code may name goods).
- [ ] **Step 2:** Run it. If it fails, change **data only**, in this order, until it passes: the probe's ice process listed twice (ice on two trips of four); then farm water per run. Record the arithmetic in the README.
- [ ] **Step 3: Remove `#[ignore]`** from `the_station_keeps_most_founders_alive_for_two_years`, `the_air_holds`, `nobody_fouls_the_floor_for_long`. Run `cargo test -p colony-core --release --test station_acceptance`. Expected: they fail.
- [ ] **Step 4: Hydrogen leaks (decided by the owner).** The owner's reading of stage 2: the electrolyser stops when its hydrogen outlet is full, which is bound to happen while nothing uses hydrogen up; and real hydrogen diffuses through anything. Build it as a mechanism, not a special case: `GoodDef` gains `leak_per_day: f64` (catalogue key, default 0), the share of every quantity of the good, wherever it is, that is lost per day. The tick removes it with the same random rounding as spoilage and books it as outflow: a declared loss (spec section 10). The forecast's `pass_time` leaks goods in hand, and `settle` those in a view, as the world does. Tests first, in `tests/infrastructure.rs`: `a_leaking_good_dwindles_wherever_it_is` (10 units at `leak_per_day = 0.1` in hand, in an output buffer and on a floor: 9 each after a day; conservation ok); `a_good_that_does_not_leak_draws_no_random_number`; `the_forecast_sees_the_leak`. Then set `leak_per_day = 0.05` for hydrogen in `data/station-catalogue.toml` and put the electrolyser's `output_cap` back to a size a tank would have (40).
- [ ] **Step 5: Check the owner's reading by tracing**, since it may be a misreading: on seeds 1 to 3, list every `Stopped` event of the electrolyser with its reason before and after the leak, and whether deaths of thirst follow a stop. Record what was found, whichever way it comes out. Then trace the remaining deaths (findings, "How the deaths were traced"): pick an early death, print its decisions, recompute one bad decision with `forecast` and `rate_between`. Fix each defect with a test that failed first. Candidates the findings name: nobody carries waste to the recycler; nobody refuels the probe; melting 1 ice per craft is too slow to be worth it. Seeded routines in the scenario are data and may be added (for example fetch hydrogen from the electrolyser and put it into the probe; take waste to the recycler). No rule in the code to make agents survive.
- [ ] **Step 6:** Run the three tests until they pass with their stage 2 thresholds (36 of 40 alive after 730 days on seeds 1 to 3; oxygen never below 5; floor waste below 40).
- [ ] **Step 7:** Run `cargo test --workspace --release`. Expected: all pass, 2 ignored (the two long runs).
- [ ] **Step 8:** Commit `fix: the station's water closes and the founders live`.

**Stop rule:** if the thresholds cannot be met by defect fixes, seeded routines, the leak and the two data changes of Step 2, stop and report the traces to the owner. Do not lower the thresholds.

---

### Task 2: Who is near, whose a thing is, and switches

**Files:** Modify `world.rs`, `action.rs`, `event.rs`, `sim.rs`, `brain/mod.rs`, `brain/model.rs`, `summary.rs`; create the social fixtures; extend `testkit.rs` and `tests/common/mod.rs`; test `crates/core/tests/social.rs`.

**Fixtures.** `social-catalogue.toml` = a copy of `station-catalogue.toml` (fixture) plus good `club` (`weight = 1.0`, no effects, `attack = 1.0`, Task 4), need `belonging` (level 3, drain 0.2 per day, `felt_below = 0.8`, `social_fill = 0.1`, Task 5) and need `security` (level 2, `kind = "threat"`, `per_incident = 0.25`, `memory_days = 30`, Task 5). Until those tasks add the keys, leave them out and add them with the task. `social-scenario.toml` = map `M` of the stage 2 plan; 4 agents, `agent_start = [(1,1), (1,1), (5,2), (5,2)]` (agents 0 and 1 in room 0, agents 2 and 3 in room 1); room 0 owned by agent 0; a `shelf` at (2,1) owned by agent 0 with 5 plants; a `tap` at (5,1), unowned, 10 water; a `hydroponics` at (6,1) owned by agent 0; a `bed` at (2,3), unowned; endowment 2 water and 2 plants; 1000 oxygen in the air. Helpers: `testkit::social_sim(seed)`, `common::build_social(seed, brain)`, `common::build_social_with(seed, brain, edit)`.

**Interfaces — Produces:**

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum ActionKind { Gather, Craft, Consume, Rest, Wait, Move, GatherFrom, Put, Take, RestAt, Operate, Repair, Relieve }
impl Action { pub fn kind(&self) -> ActionKind; }
impl World {
    /// The living agents whose room this is, by ID.
    pub fn present(&self, room: RoomId) -> Vec<AgentId>;
    /// Both alive and in the same room.
    pub fn together(&self, a: AgentId, b: AgentId) -> bool;
    /// Whose thing the action touches, if someone else's: the object's owner (gather from, put into,
    /// take from, rest at, relieve at, repair, switch, craft at), the room's owner (anything on the
    /// floor, the room's switch). None if it has no owner, is the agent's own, or the action touches nothing.
    pub fn owner_touched(&self, a: AgentId, action: &Action) -> Option<AgentId>;
    /// Whether an agreement in force lets the agent do this to the owner's thing. Always false until Task 6.
    pub fn permitted(&self, a: AgentId, action: &Action) -> bool;
}
pub enum EventKind { /* ... */ Used { owner: AgentId, permitted: bool } }   // right after Finished, same agent
pub struct ObjectView { /* ... */ pub owner: Option<AgentId>, pub room: Option<RoomId>, pub powered: bool }   // serde defaults: None, None, true
pub struct Observation { /* ... */ pub room_owner: Option<AgentId>, pub room_powered: bool }   // defaults: None, true
```

Rules:
- `Used` is emitted after every `Finished` whose `owner_touched` is `Some`, whatever the outcome. `Summary` ignores it.
- **`Operate` is offered.** `candidates()` adds, per object in view whose type has processes, `Operate { switch: Object(o), on: !o.on }` after its `Repair`; and after the floor actions, `Operate { switch: Room(r), on: !powered }` for the agent's own room. `options()` mirrors both.
- **Forecast.** `settle` treats a view with `powered == false` as stopped, as `infrastructure::blocked` does. `forecast` of `Operate` on an object brings the view up to date, then sets `on`; on a room, sets `room_powered` and `powered` of every view whose object is in that room.

- [ ] **Step 1: Write the failing tests** in `tests/social.rs`:
  - `those_in_a_room_are_present_by_id`: `present(RoomId(0)) == [AgentId(0), AgentId(1)]`; `together(0, 1)`; `!together(0, 2)`; after agent 1 dies, `present(RoomId(0)) == [AgentId(0)]`.
  - `using_another_s_thing_is_recorded_not_stopped`: agent 1 scripted `Take { good: plants, from: Some(shelf) }`: events contain `Finished(Take, Got { qty: 4 })` directly followed by `Used { owner: AgentId(0), permitted: false }`; agent 0 doing the same emits no `Used`; agent 2 gathering from the unowned tap emits no `Used`.
  - `using_an_owned_room_s_floor_is_recorded`: agent 1 puts water on the floor of room 0: `Used { owner: AgentId(0), .. }` (the room is used; whose the water is comes with Task 3).
  - `switches_are_offered_and_forecast`: `candidates(w, AgentId(2))` contains `Operate { switch: Object(hydroponics), on: false }` and `Operate { switch: Room(RoomId(1)), on: false }`; `options(observe(..))` equals `candidates(..)`; after a forecast of the first, a forecast `Rest { 480 }` leaves the hydroponics view's outputs unchanged though its hopper holds a run's inputs.
  - `the_forecast_of_a_room_switch_matches_the_world`: after `Operate { Room(1), false }` and one tick, the world reports `Stopped { why: NoPower }` and the forecast view has `powered == false`.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test social`. Expected: fails to compile.
- [ ] **Step 3:** Implement. Update `candidates_in_fixed_order_and_never_empty`-style order tests of stage 2 where `Operate` now appears.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: presence, whose a thing is, switches offered`.

---

### Task 3: Lots — every quantity has an owner

Decided by the owner, after Dwarf Fortress: there every item is a thing of its own that carries its owner, and taking an item that is someone else's is what a theft is. Goods here are quantities, so the equivalent is lots: wherever goods are, they are kept per owner.

**Files:** Modify `world.rs`, `action.rs`, `infrastructure.rs`, `object.rs`, `sim.rs`, `brain/mod.rs`, `brain/model.rs`; test `crates/core/tests/lots.rs`.

**Interfaces — Produces:**

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Place { Hands(AgentId), Inputs(ObjectId), Outputs(ObjectId), Stored(ObjectId), Floor(RoomId), Air }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Lot { pub place: Place, pub good: GoodId, pub owner: Option<AgentId>, pub qty: Qty }
pub struct World { /* ... */ pub lots: Vec<Lot> }           // sorted by (place, good, owner); no empty lots; serde default
impl World {
    /// How much of the good at the place is this owner's.
    pub fn owned(&self, place: Place, good: GoodId, owner: Option<AgentId>) -> Qty;
    /// Everything of every good the agent owns, anywhere, in units.
    pub fn owned_units(&self, a: AgentId) -> f64;
    /// Goods enter the world at a place, owned by `owner`. Books inflow.
    pub fn create(&mut self, place: Place, good: GoodId, qty: Qty, owner: Option<AgentId>);
    /// Goods leave the world from a place. Books outflow. Returns what left, per owner.
    pub fn destroy(&mut self, place: Place, good: GoodId, qty: Qty, first: Option<AgentId>) -> Vec<(Option<AgentId>, Qty)>;
    /// Moves goods between places. Lots owned by `first` go first, then nobody's, then others' by owner ID.
    /// With `to_owner`, the moved lots that were `first`'s or nobody's become that owner's.
    pub fn shift(&mut self, from: Place, to: Place, good: GoodId, qty: Qty, first: Option<AgentId>, to_owner: Option<AgentId>) -> Vec<(Option<AgentId>, Qty)>;
}
pub struct Observation { /* ... */ pub own: Vec<Qty>, pub floor_own: Vec<Qty> }   // of holdings and of the floor: what is the agent's
pub struct ObjectView { /* ... */ pub own: Vec<Qty> }                              // of all it holds: what is the observer's
```

Rules:
- The existing quantity vectors (`Agent.holdings`, `Object.inputs`/`outputs`/`stored`, `World.floor`, `World.air`) stay as the totals every existing reader uses. `lots` says whose each part is. **Invariant:** for every place and good, the lots sum to the total; `check_conservation` checks it and names the place. Nothing writes a total except `create`, `destroy` and `shift`; every direct write in `action.rs`, `infrastructure.rs` and `World::bury` is replaced by them.
- **Whose new goods are.** Endowment and what an agent crafts or its body gives up: the agent's. What a machine's process makes: the machine's owner's, nobody's for a machine without one. Starting contents of an object or floor: the object's or room's owner's. What spoils or is recycled keeps its owner. The air is nobody's.
- **What changes hands.** `Give` moves the giver's own lots first and makes them the receiver's; anything beyond what the giver owns moves as it is and stays its owner's. `Take`, `GatherFrom` and `Put` move lots without changing whose they are, with one exception: goods that are nobody's become the taker's when taken into its hands (spec section 11: what is ownerless belongs to whoever takes it next). What a dead agent owned, anywhere, becomes nobody's.
- **What is used up** (consume, recipe and process inputs, repair goods, breathing) is destroyed, the user's own lots first.
- **`Used` now also speaks of goods.** After a `Finished` in which lots owned by someone else came into the agent's hands, or were used up by it, one `Used { owner, permitted }` is emitted per such owner, in ID order, beside the one for the thing's owner (once if they are the same). `World::owner_touched` keeps its meaning for the thing; `World::others_goods(a, moved: &[(Option<AgentId>, Qty)]) -> Vec<AgentId>` gives the rest.
- **Forecast.** A forecast take from a view or floor counts the agent's own part first; `own` moves with the totals. A brain can therefore see how much of what it would take is not its own.

- [ ] **Step 1: Write the failing tests** in `tests/lots.rs` (social fixture):
  - `everything_has_an_owner_from_the_start`: agent 1's 2 water are agent 1's; the 5 plants on the shelf are agent 0's; the tap's water is nobody's; lots are sorted and none is empty; `check_conservation() == Ok(())`.
  - `a_total_that_disagrees_with_its_lots_is_reported`: adding to `agents[0].holdings` directly gives an error naming `Place::Hands(AgentId(0))`.
  - `taken_goods_stay_the_owner_s_in_the_taker_s_hands`: agent 1 takes 4 plants from the shelf: `owned(Hands(1), plants, Some(AgentId(0))) == 4`, and its own 2 are still its own.
  - `a_gift_gives_one_s_own_first`: agent 1, holding 2 own and 4 of agent 0's plants, gives agent 2 three: agent 2 owns 2 of them, and 1 is still agent 0's.
  - `what_nobody_owns_becomes_the_taker_s`: water gathered from the tap is the gatherer's.
  - `eating_another_s_goods_is_recorded`: agent 1 consumes 3 plants holding 2 own and 4 of agent 0's: the 2 own go first, and the `Finished(Consume)` is followed by `Used { owner: AgentId(0), permitted: false }`.
  - `a_machine_s_product_is_its_owner_s`: plants made by agent 0's hydroponics are agent 0's whoever fed it; water from the unowned tap is nobody's.
  - `the_dead_own_nothing`: after agent 0 dies, the shelf's plants and what agent 1 carried of them are nobody's.
  - `the_forecast_takes_one_s_own_first`: a forecast take from a view with 5 plants of which `own` is 2 leaves `own == 0` after taking 4.
  - `lots_survive_save_and_load`.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test lots`. Expected: fails to compile.
- [ ] **Step 3:** Implement. Keep `lots` sorted with binary search; the totals stay the fast path for every reader.
- [ ] **Step 4:** Run `cargo test --workspace --release` and the station acceptance tests. Expected: all pass; no history changes, since lots draw no random numbers and change no total (assert it: the harness hash and a 20-day station fixture hash taken before this task are unchanged).
- [ ] **Step 5:** Commit `feat: every quantity has an owner`.

---

### Task 4: Give, attack and observe; being cut short

**Files:** Modify `action.rs`, `sim.rs`, `event.rs`, `world.rs`, `data.rs`, `summary.rs`, `report.rs`; extend `tests/social.rs`.

**Interfaces — Produces:**

```rust
pub enum Action { /* ... */
    Give { to: AgentId, good: GoodId, qty: Qty },
    Attack { target: AgentId },
    /// Watch the room one stands in.
    Observe { minutes: u32 } }
pub enum ActionKind { /* ... */ Give, Attack, Observe }
pub enum Outcome { /* ... */ Cut }                       // stopped before its end
pub enum EventKind { /* ... */ Died { cause: Option<NeedId>,
    #[serde(default, skip_serializing_if = "Option::is_none")] by: Option<AgentId> } }
pub struct Agent { /* ... */ pub doing: Option<Action>, pub hurt_by: Option<AgentId> }   // serde defaults
pub struct GoodDef { /* ... */ pub attack: f64 }         // catalogue key `attack`, default 0
/// Ends an action before its time: needs are brought to `at` (as rest, for a rest), a rest at an object
/// counts for the minutes spent, the place at an object is freed. A consume takes its full effect;
/// a craft loses its inputs. Nothing else happens.
pub fn abort(w: &mut World, a: AgentId, action: &Action, began: Minutes, at: Minutes);
```

New settings: `give_minutes = 1`, `attack_minutes = 1`, `attack_injury = 0.15`, `attack_hit_chance = 0.8`, `observe_options_minutes = [60, 240]`, `people_seen = 8`.

Rules:
- `Agent.doing` is set by the run loop when an action starts (the walk, while walking) and cleared when it ends.
- **Give:** legal when `together`, `to != a`, the good exists, `qty > 0` and something of it is held. On finish, if no longer together: `Failed`. Otherwise it moves `min(qty, held, what the receiver can carry)` by Task 3's rule for a gift and returns `Left { good, qty }`. `candidates()` offers, per person in view (below) and good held, one `Give` of `min(held, handle_units)`; a plan may name any quantity.
- **People in view:** the first `people_seen` agents present in the room in ID order, starting after the agent's own ID and wrapping. `World::people(a) -> Vec<AgentId>`. Candidates and (Task 5) the observation use it.
- **Attack:** legal when `together`. On finish: one random number; if not together or it exceeds `attack_hit_chance`: `Failed`. On a hit the run loop first cuts the target short (below), then takes `attack_injury × (1 + the largest `attack` among goods the attacker holds at least one unit of)` from its health, raises its stress by `stress_per_health_lost` per health lost, and sets `hurt_by`. Offered per person in view.
- **Observe:** legal in a room, for a length in `observe_options_minutes`. It does nothing by itself; Task 5 makes an observer notice.
- **Cut short.** `Simulation::cut_short(agent, at, sink)`: if the agent has an action under way, `abort` it, emit `Finished(action, Cut)`, drop its remaining legs and plan, and queue a wake-up for it at `at`. `Course` gains `began: Minutes` and `expect: Option<Minutes>`; every wake-up queued for an agent sets `expect`, and a popped wake-up whose time differs from `Some(expect)` is ignored (`None`, from old saves, accepts any). The brain gets its feedback as for any plan cut short.
- **Death by another.** When an agent is found dead and `hurt_by` is set and no need that costs health is empty, `Died.by` is that agent. `life_history` ends "killed by agent N".
- **"Decide, then apply" (open since stage 1) is settled here:** one agent decides and starts at each wake-up, in the queue's seeded order; every action that involves another agent checks the other again when it finishes and fails cleanly if the other is gone. No two agents ever decide on a half-applied world.

- [ ] **Step 1: Write the failing tests:**
  - `a_gift_moves_goods_between_people`: agent 0 gives agent 1 `1.5` water: holdings `0.5` and `3.5`; `Left { qty: 1.5 }`; conservation ok.
  - `a_gift_to_someone_who_left_fails`: agent 1's scripted plan walks out to (5,2) first; agent 0's give started in the same minute finishes `Failed`, holdings unchanged. (Review Focus 1.)
  - `a_gift_is_limited_by_what_the_receiver_can_carry`.
  - `an_attack_injures_and_a_weapon_injures_more`: with `attack_hit_chance = 1.0`, target health `1.0 → 0.85`; with one `club` in the attacker's hands `→ 0.70`; `hurt_by == Some(AgentId(0))`; target stress above 0.
  - `a_miss_changes_nothing`: with `attack_hit_chance = 0.0`: `Failed`, health 1.0.
  - `an_attack_wakes_a_sleeper`: agent 1 in `RestAt { bed, 480 }` since minute 0, attacked at minute 60: events for agent 1 are `Finished(RestAt, Cut)` at 60, then a `Started` at 60; the bed's `users` is empty; its rest need rose by `60/480` of the bed's effect for 480 minutes; no event for agent 1 at minute 480 from the old wake-up. (Review Focus 2.)
  - `killed_while_walking`: target at health 0.1 on a walk: one `Finished(Move, Cut)`, one `Died { cause: None, by: Some(AgentId(0)) }`, its goods and the body's on the floor of the room it was last in; conservation ok.
  - `old_event_text_is_unchanged`: `event_json` of `Died { cause: None, by: None }` equals `{"at":0,"agent":0,"kind":{"Died":{"cause":null}}}`.
  - `people_in_view_are_bounded`: with `people_seen = 1` and three in a room, `people(AgentId(0)) == [AgentId(1)]`, `people(AgentId(1)) == [AgentId(2)]`.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement. `Summary::ACTION_NAMES` gains `"give"`, `"attack"`, `"observe"` (and `"talk"`, `"agree"` with Tasks 5 and 6).
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: give, attack, observe; actions can be cut short`.

---

### Task 5: Knowledge — noticing, talking, and the two social needs

**Files:** Create `crates/core/src/knowledge.rs`; modify `action.rs`, `sim.rs`, `world.rs`, `needs.rs`, `data.rs`, `brain/mod.rs`; test `crates/core/tests/knowledge.rs`.

**Interfaces — Produces:**

```rust
id!(FactId, u32);
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source { Own, Saw, Told(AgentId) }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    /// Someone finished an action. `owner`: whose thing it touched, if another's and without a permit.
    Did { actor: AgentId, action: Action, outcome: Outcome, owner: Option<AgentId> },
    /* Task 6 adds Agreed, Declined, Kept, Broke, Ended */ }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact { pub id: FactId, pub at: Minutes, pub source: Source, pub detail: bool, pub what: What }
/// Lets those present learn of something: the people it was done to for certain, the others by chance.
pub fn notice(w: &mut World, room: RoomId, actor: AgentId, to: Option<AgentId>, what: What, at: Minutes, rng: &mut SimRng) -> FactId;
pub struct Agent { /* ... */ pub knowledge: Vec<Fact> }        // oldest first, at most `max_facts`
pub enum Action { /* ... */ Talk { to: AgentId, fact: FactId } }      // and ActionKind::Talk
pub struct PersonView { pub id: AgentId, pub doing: Option<ActionKind>, pub carrying: Vec<Qty>, pub health: f64 }
pub struct Observation { /* ... */ pub people: Vec<PersonView>, pub facts: Vec<Fact> }   // serde default: empty
pub trait Brain { /* ... */ fn regard(&self, _other: AgentId) -> f64 { 1.0 } }
```

New settings: `talk_minutes = 5`, `max_facts = 64`, `facts_shown = 16`, `facts_offered = 3`, `notice_chance_observing = 0.95`, `notice_chance_idle = 0.5`, `notice_chance_busy = 0.2`, `notice_chance_asleep = 0.02`, `threat_hearsay_share = 0.3`, `threat_wealth_gain = 1.0`, `threat_wealth_units = 50.0`, `skill_gain_per_observation = 0.002`. New world field `next_fact: u32`.

Rules:
- **What can be noticed** is every finished action in a room (decided by the owner). The run loop calls `notice` for each. Noticing has two modes, as the spec round settled: passively, an agent takes in some of what happens around it, by chance and in little detail; actively, by `Observe`, nearly all of it in full.
- `What::Did.owner` is the first owner the action's `Used` events name without a permit, if any.
- **Who notices.** The person it was done to (`to`: the receiver, the target, the listener) and the owner if present get the fact for certain, `source: Own`, full detail, with no random number. Every other agent present, in ID order, draws one random number against the chance for what it is `doing`: `Observe` → observing; nothing or `Wait` → idle; `Rest`/`RestAt` → asleep; anything else, walking included → busy. A hit stores the fact with `source: Saw`. `detail` is true for an observer; otherwise it is false and the stored copy has every quantity zeroed and the outcome reduced to `Done` or `Failed`. The actor stores nothing.
- A fact keeps its `id` and its `at` wherever it goes; an agent never stores the same `id` twice. Beyond `max_facts` the oldest is dropped.
- **Talk:** legal when `together` and the speaker holds the fact. On finish, if together, the listener stores a copy with `source: Told(speaker)` unless it knows the `id`; otherwise `Failed`. `candidates()` offers, per person in view, the `facts_offered` newest facts not told to the speaker by that person. A talk is itself noticed (by the listener for certain).
- **Learning by watching.** An observer who notices a `Did` whose actor is more skilled in what the action uses (gather skill; the recipe's skill) gains `skill_gain_per_observation` in it.
- **Belonging (decided by the owner: ask the brain).** `NeedDef.social_fill` (catalogue key, default 0): after a finished `Talk` or `Give`, each side gains `social_fill ×` its regard for the other in every need that has it. Regard is a new question of the socket: `fn regard(&self, _other: AgentId) -> f64 { 1.0 }` on `Brain`, 0 to 1, clamped by the world. Trust stays the brain's; the readable brain answers with its trust in the other from Task 8 on. The need drains like any `drain` need.
- **Security.** New `NeedKind::Threat` (catalogue `kind = "threat"`, keys `per_incident`, `memory_days`), computed when observed, like `Reserve`: `fill = 1 − min(1, Σ per_incident × weight)` over the agent's facts younger than `memory_days` that are a `Did` with a successful `Attack`, or with `owner: Some(_)`. `weight` is 1 if the agent is the target or the owner, else `threat_hearsay_share`. The sum is scaled by what the agent owns (decided by the owner; spec section 6): times `1 + threat_wealth_gain × min(1, World::owned_units(a) ÷ threat_wealth_units)`. It holds 0 in `Needs.fill`, as reserves do, and costs no health.
- **Observation.** `people` = `World::people(a)` as `PersonView`s; `facts` = the newest `facts_shown`.

- [ ] **Step 1: Write the failing tests:**
  - `the_owner_present_knows_for_certain`: agent 1 takes plants from agent 0's shelf with agent 0 in the room: agent 0 holds one fact `Did { actor: 1, action: Take.., owner: Some(0) }`, `source: Own`, `detail: true`; the generator drew no number for it (compare `rng` with a clone, as stage 2's ruling 7.1 does).
  - `a_bystander_notices_by_chance_and_in_little_detail`: with `notice_chance_idle = 1.0`, a third agent placed in room 0 holds the fact with `source: Saw`, `detail: false`, quantity 0; with `0.0` it holds none.
  - `an_observer_sees_it_all`: the third agent in `Observe { 60 }` with `notice_chance_observing = 1.0`: `detail: true`, the true quantity.
  - `an_absent_owner_learns_nothing`: agent 0 scripted out to room 1: after the take, `agents[0].knowledge` is empty.
  - `a_private_act_is_noticed_passively_too`: agent 3 drinks its own water with agent 2 idle in the room and `notice_chance_idle = 1.0`: agent 2 holds a `Did` with `owner: None`, `detail: false`.
  - `telling_passes_a_fact_on_once`: agent 0 tells agent 1 fact `f`: agent 1 holds it with `Told(AgentId(0))` and the original `at`; telling it again adds nothing; `Talk` with a `FactId` the speaker lacks is not legal.
  - `telling_someone_who_left_fails`: the listener walks out during the talk: `Failed`, no fact, no belonging gained. (Review Focus 1.)
  - `knowledge_is_bounded`: with `max_facts = 2`, three facts leave the two newest.
  - `talking_and_giving_feed_belonging_by_regard`: with brains answering 1.0, both sides' belonging rises by `0.1` after a talk and after a give; a test brain answering 0.3 gains `0.03`; one answering 7.0 gains `0.1`.
  - `security_falls_with_what_one_suffered_and_heard`: with `threat_wealth_gain = 0.0`: after one attack on agent 1, `observe(1).needs[security] == 0.75`; a witness has `0.925`; a stranger `1.0`; 31 days later all are `1.0`.
  - `the_more_one_owns_the_less_safe_one_feels`: with `threat_wealth_gain = 1.0`, `threat_wealth_units = 50.0` and 25 units owned, the victim's security is `1 − 0.25 × 1.5 = 0.625`.
  - `watching_the_skilled_teaches_a_little`.
  - `the_observation_shows_who_is_here_and_what_they_carry`.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test knowledge`. Expected: fails to compile.
- [ ] **Step 3:** Implement. Add `belonging` and `security` to the social fixture catalogue.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: facts, noticing, talk, belonging and security`.

---

### Task 6: Agreements

The spec's guidance: a novel concept; implement carefully, do not overthink. One mechanism, no agreement types.

**Files:** Create `crates/core/src/agreement.rs`; modify `action.rs`, `sim.rs`, `world.rs`, `event.rs`, `knowledge.rs`, `data.rs`, `brain/mod.rs`; test `crates/core/tests/agreements.rs`.

**Interfaces — Produces:**

```rust
id!(AgreementId, u32);
/// An action with some of its parameters fixed. A `None` or zero field is left open.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deed { pub kind: ActionKind, pub good: Option<GoodId>, pub qty: Qty, pub object: Option<ObjectId>,
                  pub room: Option<RoomId>, pub toward: Option<AgentId>, pub minutes: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Duty { Perform(Deed), Refrain(Deed), /** The owner lets the other do this to its things. */ Permit(Deed) }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Schedule { Once { within: u32 }, Every { period: u32 }, When { term: u16 }, On { deed: Deed } }   // minutes
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Term { pub by: AgentId, pub duty: Duty, pub schedule: Schedule }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status { Drafted, InForce, Over }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agreement { pub id: AgreementId, pub parties: Vec<AgentId>, pub terms: Vec<Term>, pub status: Status,
                       pub made: Minutes, pub ends: Option<Minutes>, pub progress: Vec<Progress> }   // one per term
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress { pub period: u64, pub qty: Qty, pub minutes: u32, pub count: u32, pub settled: bool, pub broken_running: u32 }
impl Deed {
    /// Whether the finished action is this deed: same kind, and every fixed field equal to the action's
    /// (`room` is the actor's room; `toward` is the receiver, target or listener).
    pub fn covers(&self, actor: AgentId, action: &Action, w: &World) -> bool;
    /// The action that would do it now, for an actor who sees `obs`; `left` is what remains owed.
    pub fn as_action(&self, obs: &Observation, left: &Due, s: &Settings) -> Option<Action>;
}
/// Every deed either of the two could be asked for, as the proposer sees things. The uniform generator of spec section 9.
pub fn deeds(obs: &Observation, with: AgentId, cat: &Catalogue) -> Vec<(AgentId, Deed)>;
pub fn valid(w: &World, from: AgentId, with: AgentId, terms: &[Term]) -> bool;
/// Credits a finished action to every duty it covers. Called for each `Finished`.
pub fn book(w: &mut World, actor: AgentId, action: &Action, outcome: &Outcome);
/// Settles what has fallen due by `now`. Called at every infrastructure tick, before the machines.
pub fn settle(w: &mut World, now: Minutes) -> Vec<(AgentId, EventKind)>;

pub enum Choice { /* ... */ Offer { with: AgentId, terms: Vec<Term>, days: Option<u32> } }
pub enum Action { /* ... */ Agree { with: AgentId, draft: AgreementId } }
pub struct Proposal { pub from: AgentId, pub terms: Vec<Term>, pub days: Option<u32> }
pub enum Reply { Accept, Reject, Counter(Vec<Term>) }
pub trait Brain { /* ... */ fn consider(&mut self, _obs: &Observation, _p: &Proposal, _rng: &mut SimRng) -> Reply { Reply::Reject } }
pub enum EventKind { /* ... */
    Agreed { agreement: AgreementId, with: AgentId, terms: Vec<Term>, days: Option<u32> },
    Declined { by: AgentId },
    Kept { agreement: AgreementId, term: u16 }, Broke { agreement: AgreementId, term: u16 },
    Ended { agreement: AgreementId, by: Option<AgentId> } }
pub enum What { /* ... */ Agreed { agreement: AgreementId, a: AgentId, b: AgentId, terms: Vec<Term> }, Declined { from: AgentId, by: AgentId },
    Kept { agreement: AgreementId, by: AgentId, term: u16 }, Broke { agreement: AgreementId, by: AgentId, term: u16 }, Ended { agreement: AgreementId } }
pub struct Due { pub term: u16, pub deed: Deed, pub qty_left: Qty, pub minutes_left: u32, pub by: Minutes }
pub struct AgreementView { pub id: AgreementId, pub with: AgentId, pub terms: Vec<Term>, pub made: Minutes, pub ends: Option<Minutes>, pub due: Vec<Due> }
pub struct Observation { /* ... */ pub agreements: Vec<AgreementView> }   // the agent's own, in force, newest `agreements_shown`
pub struct DecisionRecord { /* ... */ pub deeds: Vec<(AgentId, Deed)> }    // serde default; for every person in view
```

New settings: `agree_minutes = 5`, `max_terms = 6`, `lapse_after_breaks = 3`, `agreements_shown = 8`, `terms_refrain = false`, `terms_conditional = false`. New world field `agreements: Vec<Agreement>`. `ActionKind` gains `Agree` (`Talk` came with Task 5).

Rules:
- **The generator.** For each of the two parties as doer and the other as counterpart, for every `ActionKind` in declaration order: one deed per value of each parameter that kind of action has, drawn from what the proposer sees. A good: every good of the catalogue. An object: every object in view. A person: the counterpart. A room: the proposer's room. A quantity or a length is left open (zero) for the brain. A kind with a good and an object gives one deed per object with the good left open. No kind, good or object is treated differently.
- **A measure.** A deed with `qty > 0` is met by the summed quantities of the outcomes of the actions it covers; with `minutes > 0`, by their summed lengths; otherwise by one covered action.
- **Valid terms:** 1 to `max_terms`; two different living parties who are together; every `by` one of them; every ID exists; `within` and `period` at least 1; no `Refrain` unless `terms_refrain`; no `When` or `On` unless `terms_conditional`. A term list may bind only one side (a pledge).
- **Proposing.** A `Choice::Offer` with valid terms becomes a `Drafted` agreement and the action `Agree { with, draft }`, which takes `agree_minutes`. Invalid, it becomes the wait. On finish, if together, the other's brain is asked `consider` with its own observation; it is not interrupted. `Counter(t)` with valid `t` is put to the proposer's brain once; any answer but `Accept` declines. Accepted: `InForce`, `made = now`, `ends = now + days` if given; `Agreed` for the proposer; both parties get an `Own` fact, bystanders may notice. Otherwise `Declined { by }`, a fact for both, and the draft is `Over`.
- **Ending.** `Agree { with, draft }` naming an agreement in force that the agent is party to ends it (`Ended { by: Some(agent) }`), if together. It also ends (`by: None`) at the first tick after `ends`; when a party is dead; when a `Once` term has been settled for every term and there are none repeating; and when one term has been broken `lapse_after_breaks` periods running.
- **Settling.** `Once { within }`: `Kept` when its measure is met, `Broke` at the first tick after `made + within` otherwise; either way once. `Every { period }`: at the first tick after each period ends, `Kept` or `Broke` for that period, then the measure starts again. A `Perform` naming an object whose condition is 0 is `Broke`. A `Permit` is never settled. The event's agent is the term's `by`.
- **Who knows.** The engine's record is not shown to anyone. A `Kept` or `Broke` becomes an `Own` fact for the other party only if the deed was `toward` it: it knows what it did or did not receive. Anything else it knows only by noticing the action.
- **Permits.** `World::permitted(a, action)`: some agreement in force has a `Permit` term by `owner_touched(a, action)` whose deed covers the action, and `a` is its other party.
- **Scenario.** `[[agreement]]` with `a` (`"all"` or a list of agent indices; one agreement per listed agent other than `b`), `b`, optional `days`, and `[[agreement.term]]` entries: `by = "a" | "b"`; one of `perform`, `permit` naming an action kind in snake case; optional `good`, `qty`, `object` (an object type: bound to the object of that type owned by the term's `by`, else the first by ID), `toward = "a" | "b"`, `minutes`; one of `within_minutes`, `every_minutes`. They are in force at minute 0.

- [ ] **Step 1: Write the failing tests** (social fixture; `ScriptedBrain` proposes, a test brain with a fixed `Reply` answers):
  - `the_generator_treats_every_kind_alike`: for agent 0 with agent 1 present, `deeds` contains for each party exactly one `Give` deed per catalogue good, one `GatherFrom`, `Put`, `Take`, `RestAt`, `Repair`, `Relieve` and `Operate` deed per object in view, one `Observe` deed with the room, one `Attack` and one `Talk` deed toward the counterpart; and the count for agent 0 as doer equals the count for agent 1.
  - `an_exchange_now_is_two_gives`: terms "0 gives 1: 3 water, once within 60" and "1 gives 0: 1 plants, once within 60", accepted: `Agreed`; after both gives and one tick: `Kept` twice, then `Ended { by: None }`.
  - `a_promise_not_kept_is_broken_once`: only agent 0 gives: one `Broke { term: 1 }` at the first tick after minute `made + 60`, with agent 1 as its agent; agent 0 holds a `Broke` fact, `source: Own`; agent 1's side shows no fact about itself.
  - `pay_per_period`: "1 gives 0: 1 water every 1440": a give of 1 water on day 1 → `Kept` after minute 1440; nothing on days 2 to 4 → three `Broke`, then `Ended { by: None }`.
  - `a_duty_measured_in_minutes`: "1 observes room 0 for 120 minutes every 1440": one `Observe { 60 }` in room 0 → `Broke`; two → `Kept`; two in room 1 → `Broke`.
  - `a_permit_makes_a_use_permitted`: with "0 permits 1: take from the shelf", agent 1's take emits `Used { owner: AgentId(0), permitted: true }` and agent 0's fact has `owner: None`; after the agreement ends, `permitted: false`.
  - `a_declined_offer_and_a_counter`: `Reject` → `Declined { by: AgentId(1) }`; `Counter(t)` accepted by the proposer → `Agreed` with `t`.
  - `the_other_must_still_be_there`: the partner walks out during the 5 minutes: `Finished(Agree, Failed)`, the draft is `Over`. (Review Focus 1.)
  - `nonsense_terms_become_the_wait`: each of the six cases of Review Focus 3 starts `Wait`.
  - `a_dead_party_ends_it`, `a_worn_out_object_breaks_the_term`. (Review Focus 4.)
  - `agreements_survive_save_and_load`: save at day 2 of `pay_per_period`, load, run to day 6: same event hash as the unbroken run.
  - `a_scenario_can_start_with_agreements`: `a = "all"`, `b = 0` gives three agreements in force at minute 0.
  - `what_is_due_is_shown`: on day 1 of `pay_per_period`, `observe(1).agreements[0].due == [Due { term: 0, qty_left: 1.0, by: Minutes(1440), .. }]`.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test agreements`. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: agreements, permits and their bookkeeping`.

---

### Task 7: The forecast and the standing for a world with others

**Files:** Modify `brain/model.rs`, `brain/valuation.rs`, `brain/readable.rs`; tests in those files and `crates/core/tests/brain_social.rs`.

New settings: `health_weight = 4.0`, `worth_doing_rate = 0.000001`, `owned_value_share = 0.25`, `durable_horizon_days = 30.0`, `durable_share = 0.05` (the first four `0.0` in the frozen fixture; see Global Constraints).

Rules:
- **Forecast of the new actions**, from the observation alone: `Give` lowers holdings, raises the receiver's `carrying`, and adds `social_fill`; `Talk` adds `social_fill`; `Attack` lowers the target's `health` by the injury times `attack_hit_chance` and, at 0, moves its `carrying` to `floor` and removes it from `people`; `Observe` and `Agree` pass time. `options()` mirrors `candidates()` for all of them.
- **Wear** (the forecast sees what time does): `settle` lowers a running view's `condition` by `wear_per_day` for the time it ran, and stops it at 0.
- **Health is valued.** `standing_of` subtracts `health_weight × (1 − health)^urgency_exponent`. (Open since stage 1: an agent never rested to heal.)
- **What one owns counts.** `estate(obs, cat, s) -> Vec<f64>`, units per good: `owned_value_share ×` what is the agent's own in the views it sees and on the floor of its room (`ObjectView.own`, `floor_own`); plus, for each owned view with processes and `condition > 0`, `durable_share ×` the outputs of the runs it could finish in `min(durable_horizon_days, condition ÷ wear_per_day)` days. `standing_of` passes holdings plus estate into `potential`.
- **Moves worth nothing are not made.** In `ReadableBrain::decide`, "nothing better than doing nothing" becomes `best <= worth_doing_rate`; a habit or routine counts only above it.

- [ ] **Step 1: Write the failing tests:**
  - `forecast_of_give_matches_the_world`, `forecast_of_talk_matches_the_world`, `forecast_of_operate_matches_the_world`: holdings, needs, clock and the views against the world after the real action, luck off.
  - `forecast_of_attack_counts_the_chance`: target health in the forecast is `1 − 0.15 × 0.8`.
  - `a_killing_blow_is_foreseen_to_leave_the_goods`: target at health 0.1 carrying 2 water: the forecast floor holds 2 water more and `people` is one shorter.
  - `options_match_the_world_candidates_among_people`.
  - `a_machine_is_expected_to_wear_out`: with `wear_per_day = 1.0`, a forecast `Rest { 480 }` × 3 leaves the fed hydroponics view at condition 0 and its outputs short of what an unworn one would hold.
  - `an_injured_agent_rests_to_heal`: needs all at 1.0, health 0.4, `health_weight = 4.0`: the search's best first action is a rest; with `health_weight = 0.0` it is not.
  - `goods_of_mine_elsewhere_count_for_me_not_for_you`: `standing_of` rises for agent 0 when 4 plants of its own appear in the hydroponics outputs, and is unchanged for agent 1 seeing the same view.
  - `repair_is_worth_it_only_near_the_end`: owner holding parts, `wear_per_day = 0.01`: at condition 0.9 the standing gain of a forecast `Repair` is `<= 0`; at condition 0.1 (10 days left of 30) it is `> 0`.
  - `a_move_worth_nothing_is_not_made`: an observation where the best plan found has a rate of `1e-9` gives the wait and counts as `idle`.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`, then the shipped stage 1 and station acceptance tests. Expected: all pass. If station survival falls below Task 1's thresholds, trace (Task 1, Step 5) before changing any number.
- [ ] **Step 5:** Commit `feat: the forecast sees other people; health, estate and wear are valued`.

---

### Task 8: Trust, learned beliefs, and one worth for a good

**Files:** Create `crates/core/src/brain/social.rs`; modify `brain/valuation.rs`, `brain/readable.rs`; extend `tests/brain_social.rs`.

**Interfaces — Produces:**

```rust
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trust { pub of: Vec<(AgentId, f64)> }          // sorted by ID
impl Trust { pub fn get(&self, a: AgentId, s: &Settings) -> f64; }   // `trust_prior` for a stranger
pub struct ReadableBrain { /* ... */ pub trust: Trust, pub absorbed: Vec<FactId> }   // serde defaults
impl ReadableBrain { /// Folds every fact shown that it has not yet absorbed into trust and beliefs.
    pub fn absorb(&mut self, obs: &Observation); }
pub fn potential(holdings: &[Qty], obs: &Observation, beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> Vec<f64>;   // gains `beliefs`
```

New settings: `trust_prior = 0.5`, `trust_gift = 0.05`, `trust_kept = 0.1`, `trust_broke = 0.3`, `trust_took = 0.3`, `trust_attacked = 0.6`, `hearsay_share = 0.3`, `belief_learning = 0.2`.

Rules:
- `absorb` runs at the start of `decide` and of `consider`. `absorbed` holds at most `max_facts` IDs, oldest dropped.
- **Trust** in the actor of a fact moves, clamped to 0..1: a give to me outside any agreement of mine `+trust_gift`; `Kept` toward me `+trust_kept`; `Broke` toward me `−trust_broke`; a `Did` with me as `owner` `−trust_took`; a successful attack on me `−trust_attacked`. The same acts against someone else, and any fact with `source: Told`, count `hearsay_share` of that. (How accurately EQ judges is left for tuning; see "Open points".)
- **Ratios.** A fact `Agreed` whose terms are exactly one give each way (good `x`, quantity `p` one way; good `y`, quantity `q` the other) teaches `ratio[x][y]` toward `q ÷ p` and `ratio[y][x]` toward `p ÷ q`: an unknown ratio (0) takes the value; a known one moves by `belief_learning`, times `hearsay_share` if the agent is not a party.
- **Acceptability.** For each good in a give term of an `Agreed` fact, `acceptability += belief_learning × (1 − acceptability)`; when the agent's own offer is declined, for each good it offered to give, `acceptability −= belief_learning × acceptability`. Scaled by `hearsay_share` for others' deals.
- **One worth (open since stage 1).** `routes` gains a swap as a conversion: good `x` becomes `acceptability[x] × ratio[x][y]` units of `y`, allowed only as a route's single step and only into a good with need effects. "One lookup, not a chain" (spec section 9). Every caller of `potential` passes the brain's beliefs; `exchange_value`, `good_value` and `wealth` are rewritten on top of it or removed if unused.

- [ ] **Step 1: Write the failing tests:**
  - `trust_follows_what_was_done_to_me`: from 0.5: a `Kept` → 0.6; then a `Broke` → 0.3; an attack on me → 0.0.
  - `trust_follows_what_i_saw_done_to_others_less`: a witnessed attack on another → `0.5 − 0.6 × 0.3 = 0.32`.
  - `a_fact_is_absorbed_once`: the same observation twice moves trust once.
  - `a_deal_teaches_a_ratio`: own deal 3 water for 1 plants: `ratio[water][plants] == 1/3`, `ratio[plants][water] == 3`; a second own deal at 2 for 1: `1/3 + 0.2 × (1/2 − 1/3)`.
  - `a_deal_seen_teaches_less`: starting from a known `1/3`, a witnessed deal at 2 for 1 moves it by `0.2 × 0.3 × (1/2 − 1/3)`.
  - `being_accepted_makes_a_good_more_acceptable_and_being_declined_less`.
  - `a_good_i_cannot_use_counts_as_what_it_fetches`: `club` held, `ratio[club][water] = 2`, `acceptability[club] = 0.5`: `potential` counts 1 club as 1.0 water; with ratio 0, as nothing.
  - `a_swap_is_never_chained`: `ratio[club][ice] = 5` and a known `melt` recipe: the club counts as nothing.
  - `with_no_beliefs_nothing_changes`: for a brain with fresh beliefs, `potential` equals its stage 2 value on the station fixture observation.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass; the harness hash is unchanged.
- [ ] **Step 5:** Commit `feat: trust and exchange beliefs from facts; one worth for a good`.

---

### Task 9: Offers — proposing, answering, keeping one's word, and the cost of harm

This is where exchange can begin. Nothing here knows what a trade, a wage or a theft is.

**Files:** Modify `brain/social.rs`, `brain/readable.rs`; extend `tests/brain_social.rs`.

**Interfaces — Produces:**

```rust
/// What an agreement looks like with quantities and people left out: the kinds and goods on each side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DealShape { pub mine: Vec<(ActionKind, Option<GoodId>)>, pub theirs: Vec<(ActionKind, Option<GoodId>)> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DealMemory { pub shape: DealShape, pub mean_rate: f64, pub runs: u32 }
pub struct ReadableBrain { /* ... */ pub deals: Vec<DealMemory>, pub ask_share: f64 }
/// What the terms are worth to `me`, in standing: what I am to receive, by my trust in the other, less what I am to give or do.
pub fn value_of_terms(b: &ReadableBrain, obs: &Observation, with: AgentId, terms: &[Term], days: Option<u32>) -> (f64 /*in*/, f64 /*out*/);
/// What doing this costs beyond its forecast: scruples, and what may come of being noticed.
pub fn harm_cost(b: &ReadableBrain, state: &Observation, step: &Action) -> f64;
pub fn search_with(obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings, rng: &mut SimRng,
                   extra_cost: &dyn Fn(&Observation, &Action) -> f64) -> Vec<Scored>;   // `search` calls it with a zero cost
```

New settings: `offers_considered_per_depth = 4`, `partners_base = 1`, `partners_per_eq = 4.0`, `agreement_horizon_days = 14.0`, `ask_share_start = 0.5`, `ask_step = 0.05`, `offer_caution = 0.5`, `counter_min = 0.25`, `scruple_take = 0.5`, `scruple_attack = 2.0`, `scruple_breach = 0.5`, `retaliation_prior = 1.0`, `grudge_gain = 1.0`, `enemy_trust = 0.2`, `deal_review_days = 7`, `max_deals = 16`.

Rules (all brain side):
- **Value of terms.** Each term counts once for `Once`, and `agreement_horizon_days` (or `days`, if shorter) `÷ period` times for `Every`.
  - A give to me: the rise in `standing_of` from holding that much more. A give by me: the fall from holding that much less.
  - Any other deed by me: its length times my `aspiration` (what my time is worth), plus any fall in standing the forecast of doing it shows.
  - Any other deed by the other: the rise in standing of the forecast with its effect applied to what I see (my estate included), plus the remembered `mean_rate` of this deal's shape times the minutes it would run; 0 for a shape never tried.
  - A permit by me costs nothing in itself; a permit for me is worth the best rise in standing among the permitted actions I could do now.
  - `in` is the sum of the other's side times `trust.get(other)`; `out` the sum of mine.
- **Answering** (`consider`): accept if `in > out × (1 + offer_caution × (1 − risk_appetite))`. Otherwise, if I have give terms and scaling all their quantities by `f = in ÷ (out × that factor)` leaves `f >= counter_min`, counter with those quantities; else reject. Asked about a counter to my own offer: accept by the same test, never counter again.
- **Proposing.** When people are in view, `decide` weighs offers beside plans. It considers its remembered deals (those above `worth_doing_rate`, rebuilt for a partner present) and `offers_considered_per_depth × search_depth(iq)` fresh ones. A fresh one: a partner drawn from the `partners_base + partners_per_eq × eq` most trusted in view; one deed drawn from `deeds` for each side; `Once { within: 60 }` or `Every { period: 1440 }` by a coin; an open quantity of a give by the other set to `handle_units` or what it carries, the lower; an open quantity of a give by me set so that `out = ask_share × in`, capped by what I hold; an open length set to the first of `observe_options_minutes`. An offer's rate is `(in − out) ÷ agree_minutes × acceptability` of the good I give (the acceptability prior if I give none). The best offer is made if its rate beats the best plan's and `worth_doing_rate`.
- **Experiments include offers.** The existing experiment branch, with someone in view, makes a random valid fresh offer half the time, whatever its value. This is how an untried shape (paying someone to watch, to carry, to repair) is ever tried.
- **Regard.** `ReadableBrain::regard(other)` is `trust.get(other)`.
- **Asking.** `ask_share` starts at `ask_share_start`. After an offer of mine is accepted as made, it falls by `ask_step` (I ask more next time); after a decline, it rises by `ask_step`; clamped to 0.05..0.95.
- **Deal memory.** Every `deal_review_days` an agreement of mine has run, and when it ends, the shape's `mean_rate` is updated like a routine's, with `(standing_of(now) − standing_of(when it was made)) ÷ minutes`: did I get better off while it ran. At most `max_deals`, worst dropped. A deal shape is knowledge as a routine is; passing it on by talk is stage 4.
- **Keeping one's word.** For each `Due` of mine that `Deed::as_action` can turn into a legal action, the plan `[that action]` competes with the others at `(its step gain + what the rest of the agreement is still worth to me, if positive + scruples × scruple_breach) ÷ its minutes`. `carry_on` also stops a plan when a duty of mine falls due within the plan's next step.
- **The cost of harm**, subtracted from a step's gain in the search through `search_with`: for a step that would bring into my hands, or use up, goods that are not mine and not nobody's (the forecast's `own` against the totals) without a permit of mine, `scruples × scruple_take + p × retaliation_prior × (risk_caution_base − risk_appetite)`, where `p = 1 − Π (1 − notice chance of each person in view for what it is doing)`, 1 if the owner is in view. For an attack: `scruples × scruple_attack + retaliation_prior × (risk_caution_base − risk_appetite) − grudge_gain × max(0, enemy_trust − trust in the target)`.

- [ ] **Step 1: Write the failing tests** (`ReadableBrain` built on the social fixture, experiments off unless stated):
  - `a_thirsty_agent_accepts_water_for_plants_it_has_too_many_of`: water need 0.1, food 1.0, holding 6 plants; offered "you give 2 plants, I give 2 water": `Accept`. With trust in the proposer at 0.0: not `Accept`.
  - `a_bad_offer_is_countered_then_refused`: "you give 6 plants, I give 0.5 water" gives `Counter` whose plants quantity is below 6 and at least `6 × 0.25`; "you give 6 plants, I give 0.01 water" gives `Reject`.
  - `an_agent_with_a_surplus_and_a_lack_proposes`: over seeds 0 to 49, agent 0 (thirsty, 6 plants, no water) with agent 1 in view carrying 6 water makes a `Choice::Offer` in at least 10; every offer made has `in > out` for itself.
  - `nobody_in_view_nothing_offered`.
  - `asking_adjusts_with_experience`: after an `Agreed` fact for its own offer `ask_share == 0.45`; after a `Declined`, back to `0.5`.
  - `a_duty_due_is_done_when_the_agreement_is_worth_keeping`: "I give 1 water a day, you give 2 plants a day", hungry, holding water: the chosen plan starts with `Give { good: water, qty: 1.0, .. }`.
  - `scruples_decide_a_one_off_debt`: having received its side of a one-off exchange, an agent with scruples 1.0 gives what it owes; with scruples 0.0 and nothing further to gain, it does not.
  - `the_owner_watching_deters_a_taker`: hungry agent 1, plants on agent 0's shelf: with agent 0 in view and `retaliation_prior = 5.0` the best plan does not take from the shelf; alone in the room with scruples 0.0 it does; alone with scruples 1.0 and `scruple_take = 5.0` it does not.
  - `a_permit_removes_the_cost`: `harm_cost` of the take is 0 with a permit in `obs.agreements`.
  - `a_grudge_can_outweigh_the_cost_of_attacking`: trust in the target 0.0, scruples 0.0, `grudge_gain = 10.0`: `harm_cost(Attack) < 0`; at trust 0.5 it is `> 0`.
  - `a_deal_that_paid_is_remembered_by_its_shape`: after a review with a positive rate, `deals` holds one entry whose shape has no agent ID and no quantity, `runs == 1`.
  - `two_readable_brains_strike_a_deal_in_the_world`: social fixture, agents 0 and 1 readable; agent 0 thirsty with 6 plants and no water, agent 1 hungry with 6 water and no plants, both shelves and the tap emptied: within 2 days over seeds 1 to 5, at least 3 runs contain an `Agreed` followed by two `Kept`; conservation ok in all.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release` and the station acceptance tests. Expected: all pass. If survival fell, trace first.
- [ ] **Step 5:** Commit `feat: the readable brain proposes, answers, keeps its word and weighs harm`.

---

### Task 10: The isolated experiment — does paying for air hold?

Owed since stage 2 (spec section 5, "Air is tested early"). The question: air cannot be withheld, so do contributions hold up under social pressure alone?

**Files:** Create `scenarios/air.toml`; test `crates/core/tests/air_experiment.rs`.

`scenarios/air.toml` (station catalogue): one hall and two rooms; 12 agents; one `electrolyser` and one `solar_panel` owned by agent 0; one unowned `shelf` with 6000 water and 6000 plants, so that survival is not in question; two unowned `bed`s and a `toilet`; 12 oxygen in the air (about 5 days). Agent 0 has a seeded routine "take water from the shelf, put it into the electrolyser". One agreement per other agent with agent 0: "a gives b 0.25 water every 1440 minutes", open-ended, nothing owed in return.

- [ ] **Step 1: Write the tests:**
  - `the_air_scenario_loads_and_conserves` (not ignored): 11 agreements in force; conservation ok after 10 days.
  - `paying_for_air` (`#[ignore]`, a measurement): seeds 1 to 5, 730 days. Prints per seed and year: the share of due contributions kept (`Kept ÷ (Kept + Broke)`), the lowest oxygen, deaths by cause, the number of attacks on agents with a `Broke` in the 30 days before, and the mean trust the others hold in the worst payer against the best. Asserts only conservation.
- [ ] **Step 2:** Run the first; run the second with `--ignored --nocapture` and keep its output.
- [ ] **Step 3: Judge it** by this rule, fixed before the run: contributions **hold** if on at least 4 of 5 seeds the kept share in year 2 is at least 0.5 and nobody died of air. Record the numbers and the verdict in the README and, in Task 15, the findings. If they do not hold, that is a finding for the owner; the fallback of spec section 5 (vents switched room by room) is not built in this stage.
- [ ] **Step 4:** Commit `test: the isolated air-payment experiment`.

---

### Task 11: The founders' scenario for stage 3, and immigration

**Files:** Create `crates/core/src/population.rs`; modify `sim.rs`, `data.rs`, `event.rs`, `scenarios/station.toml`, `data/station-catalogue.toml`; tests in `tests/social.rs` and `station_acceptance.rs`.

**Interfaces — Produces:**

```rust
pub struct Immigration { pub limit: u32, pub check_days: u32, pub spare_food_days: f64, pub endowment: Vec<(GoodId, Qty)>, pub at: Pos }
pub struct Scenario { /* ... */ pub immigration: Option<Immigration>, pub agreements: Vec<AgreementSetup> }
pub const IMMIGRATION: AgentId = AgentId(u32::MAX - 1);        // its wake-ups, as INFRASTRUCTURE's
pub enum EventKind { /* ... */ Arrived }
/// Whether one more can come now, and adds the agent if so.
pub fn arrive(w: &mut World, im: &Immigration, rng: &mut SimRng) -> Option<AgentId>;
```

Rules:
- Every `check_days`, one immigrant arrives if the living are fewer than `limit`; there is a free sleeping place (the summed `users` of objects with need effects exceeds the living); and food to spare: goods lying in objects and on floors would fill the survival drain needs of all the living for `spare_food_days`. (Spec section 11.)
- An immigrant gets the next agent ID, traits drawn as founders' are, the scenario's `known_recipes`, the endowment (booked as inflow), a fresh brain of the run's kind seeded with the scenario's routines for `"all"`, and starts at `at`. `Simulation` keeps the scenario's immigration and routines for this; every per-agent table grows by one.
- **The scenario** (spec section 11): the electrolyser and the generator belong to agent 6, the six solar panels to agent 7. One agreement per other agent with each: "0.25 water every 1440 minutes" to agent 6 for the air, "0.1 water every 1440 minutes" to agent 7 for power. The recycler, the probe, the benches, the dispenser, the toilets, the seats, the dormitory and the hallways stay common: nobody's (decided by the owner: there are common goods, and they are expected to be neglected against private ones, as in life). Two `club`s (`attack = 1.0`, to the station catalogue) lie on shelves of agents 0 and 1. The catalogue gains `belonging` and `security` as in the social fixture. `[immigration] limit = 60, check_days = 30, spare_food_days = 5.0`, endowment 2 water and 2 plants, at a hallway tile.

- [ ] **Step 1: Write the failing tests:**
  - `an_immigrant_arrives_when_there_is_room_and_food`: social fixture with a bed free, 5 plants on a shelf and `limit = 5`: after `check_days` there are 5 agents, an `Arrived` event for `AgentId(4)`, conservation ok; with `limit = 4`, none; with the shelf emptied, none.
  - `an_immigrant_knows_what_the_scenario_gives_everyone`.
  - `a_run_with_immigrants_survives_save_and_load`: same hash as the unbroken run.
  - `the_station_still_lives_with_owners_and_contributions` (shipped files): Task 1's thresholds on seeds 1 to 3 over 730 days, counting founders.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement. If the last test fails, trace before tuning (Task 1, Step 5 and its stop rule).
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: immigration; the founders' scenario gets owners and contributions`.

---

### Task 12: The reporting layer

The only place where composite patterns get names (spec section 12). It reads events and nothing else.

**Files:** Create `crates/core/src/census.rs`, `data/thresholds.toml`; modify `report.rs`, `crates/cli/src/main.rs`; test `crates/core/tests/census.rs`.

**Interfaces — Produces:**

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Origin { Start, Made, Bought, Earned, Gifted, Taken }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Label { Taker, Watcher, Carrier, Worker, Exchanger, SelfSupplier, Dependent, Mixed }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thresholds { pub window_years: u32, pub min_days_in_window: u32, pub label_share: f64,
    pub exchangers_min: f64, pub exchangers_max: f64, pub watchers_min_share: f64, pub watchers_min: u32,
    pub takers_min_share: f64, pub takers_min: u32, pub money_agents_share: f64, pub money_pass_on: f64,
    pub money_exchange_share: f64, pub alive_min_share: f64, pub largest_label_max: f64 }
pub fn parse_thresholds(text: &str) -> Result<Thresholds, DataError>;
/// A sink that keeps yearly totals, so that no stream has to be stored.
pub struct Census { /* private */ }
impl Census { pub fn new(cat: &Catalogue, founders: u32) -> Census;  pub fn report(&self, now: Minutes, t: &Thresholds) -> Report; }
impl Sink for Census { /* ... */ }
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict { pub roles: bool, pub money: bool, pub population: bool }
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report { pub verdict: Verdict, pub alive: u32, pub labels: Vec<(Label, u32)>,
    pub money_good: Option<GoodId>, pub pass_on: Vec<f64>, pub exchange_share: Vec<f64>,       // per good
    pub ratios: Vec<(u32 /*year*/, GoodId, GoodId, f64)>, pub deaths: Vec<(String, u32)>,
    pub kept: u64, pub broke: u64, pub attacks: u64, pub unpermitted_uses: u64, pub time_shares: Vec<(ActionKind, f64)> }
pub fn chronicle(events: &[Event], cat: &Catalogue) -> Vec<String>;
pub fn report_text(r: &Report, cat: &Catalogue) -> Vec<String>;
```

`data/thresholds.toml` holds **placeholders** (decided by the owner: the real numbers are set after the base runs, in Task 15, Step 2): `window_years = 5`, `min_days_in_window = 365`, `label_share = 0.5`, `exchangers_min = 0.05`, `exchangers_max = 0.5`, `watchers_min_share = 0.02`, `watchers_min = 2`, `takers_min_share = 0.02`, `takers_min = 2`, `money_agents_share = 0.5`, `money_pass_on = 0.5`, `money_exchange_share = 0.5`, `alive_min_share = 0.5`, `largest_label_max = 0.8`.

Rules:
- **Where goods came from.** Per agent and good the census keeps a mix over `Origin`; whatever leaves (consumed, given, put down, used in a craft) leaves in proportion to the mix. Arriving: the endowment is `Start`; a give received is `Bought` if an agreement in force between the two has a give term by the giver covering it and the receiver's own terms are all gives, `Earned` if the receiver has a term that is not a give, else `Gifted`; goods that came into the agent's hands or were used up by it in an action followed by `Used { permitted: false }` for goods are `Taken`; everything else (gathered, crafted, picked up from an unowned place) is `Made`. Agreements are followed from `Agreed` and `Ended`.
- **A living.** Per agent and window, each consume counts by the need fill it gave (units × the good's summed effects), split by the mix.
- **Labels**, for agents alive at least `min_days_in_window` of the window, the first that fits: `Taker` if `Taken` is at least `label_share` of its living; then, if `Earned` is: `Watcher` when most of its minutes credited to duties were `Observe`, `Carrier` when most were `Move`, `Put`, `Take`, `GatherFrom` or `Give`, else `Worker`; `Exchanger` if `Bought` is; `SelfSupplier` if `Made` is; `Dependent` if `Start` plus `Gifted` is; else `Mixed`.
- **Passing on.** Per agent and good in the window: of the units received by give, the share given on to someone else rather than consumed, crafted or still held.
- **Exchanges.** An `Agreed` whose terms are one give each way is an exchange; its ratio is recorded per year when both terms are `Kept`. `exchange_share[g]` is the share of those with `g` on one side.
- **Verdict.**
  - `roles`: with `n` labelled agents, `Exchanger + Carrier` is at least `exchangers_min × n` and below `exchangers_max × n`; `Watcher` at least `max(watchers_min, watchers_min_share × n)`; `Taker` likewise.
  - `money`: some good is passed on at `money_pass_on` or more by at least `money_agents_share` of the agents who received any good by give, and is on one side of at least `money_exchange_share` of exchanges. `money_good` is the best such good.
  - `population`: alive at least `alive_min_share ×` founders, and no label above `largest_label_max × n`.
  - With nobody labelled, no exchange or nobody alive, the point is `false`.
- **Chronicle:** one line per death, killing, agreement made, broken term, grid failure and arrival, as `day D HH:MM  what`.
- **CLI.** `colony run` gains `--thresholds FILE` (default `data/thresholds.toml`) and prints `report_text` after the summary. What the events cannot show is printed from the world at the end of the run, beside the existing summary: holdings per living agent as quartiles of total units (the wealth distribution), mean fill per need, and for the shared systems the air per good, whether the grid is up and the lowest machine condition. `colony report --events FILE --scenario FILE [--catalogue ..] [--thresholds ..] [--chronicle]` computes the same from an event file.

- [ ] **Step 1: Write the failing tests** (hand-built event lists; no run needed for most):
  - `goods_keep_their_origin_in_proportion`: 2 `Start` and 2 `Taken` water, 1 consumed: the living is half `Start`, half `Taken`.
  - `a_give_under_an_exchange_is_bought_under_a_wage_is_earned_else_a_gift`.
  - `labels_by_where_the_living_came_from`: one agent each living 60% from `Taken`, from `Earned` with observe duties, from `Earned` with put duties, from `Bought`, from `Made`: `Taker`, `Watcher`, `Carrier`, `Exchanger`, `SelfSupplier`.
  - `passing_on_is_measured_per_good`: an agent receives 4 parts, gives 3 on, consumes none: 0.75.
  - `a_ratio_needs_both_sides_kept`.
  - `money_needs_most_agents_and_most_exchanges`: three of four receivers pass a good on at 0.6 and it is in 6 of 10 exchanges: `money == true`, `money_good == Some(it)`; in 4 of 10: `false`.
  - `roles_need_some_but_not_most`: 100 labelled with 10 exchangers, 3 watchers, 3 takers: `true`; with 60 exchangers: `false`; with 1 watcher: `false`.
  - `nothing_to_measure_is_three_times_no`: an empty census; one where everyone died in year 1; one with a single agent. No panic, no NaN in the serialised report. (Review Focus 5.)
  - `the_census_agrees_with_a_stored_stream`: a 30-day social-fixture run fed live gives the same `Report` as the same events fed afterwards.
  - `the_chronicle_names_what_happened`.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test census`. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Try `colony run --scenario scenarios/station.toml --days 60` and read the report; it must make sense to someone who has not seen the code.
- [ ] **Step 5:** Commit `feat: census, labels, ratios and the verdict`.

---

### Task 13: Sweeps

**Files:** Modify `crates/cli/src/main.rs`, `crates/cli/Cargo.toml` (`toml`); test `crates/cli/tests/sweep.rs`.

`colony sweep --scenario FILE [--settings FILE] [--thresholds FILE] --days N --seeds A-B [--set key=v1,v2,...]... [--jobs J] [--out FILE]`

Rules:
- The runs are the product of all `--set` values and all seeds. A value is put into the settings text as a TOML table entry, then parsed and validated like any settings file.
- Runs go to `J` threads (`std::thread::scope`; default: the machine's parallelism) through a shared index; each uses a `Census` and nothing else, so no stream is stored. Conservation is checked every 365 simulated days and at the end.
- One JSON object per run, written in run order whatever finished first: the settings changed, the seed, the `Report`, the event hash, seconds, and `error` (a failed validation, a conservation error) with the rest null.
- At the end, a table per combination of settings: how many seeds said yes to each of the three points, and to all three.
- Exit status 0 if every run finished, whatever it found.

- [ ] **Step 1: Write the failing tests** (they run the built binary on the fixture files with `--days 20`):
  - `a_sweep_writes_one_line_per_run_in_order`: `--seeds 1-3 --set attack_hit_chance=0.5,0.9` gives 6 lines; seeds read 1, 2, 3, 1, 2, 3.
  - `the_result_does_not_depend_on_the_number_of_jobs`: the output of `--jobs 1` equals that of `--jobs 4` apart from the seconds.
  - `a_bad_setting_fails_its_runs_only`: `--set attack_hit_chance=-1,0.5`: three lines with `error`, three without; exit status 0. (Review Focus 5.)
  - `an_unknown_setting_is_refused_before_any_run`: exit status not 0, the key named.
- [ ] **Step 2:** Run `cargo test -p colony --release`. Expected: fails.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: parallel sweeps`.

---

### Task 14: Speed, with equal results

At stage 2's 0.3 s per simulated day for 40 agents, one 50-year run takes about an hour and a half, and a sweep is out of reach.

**Files:** Whatever the profile names; test `crates/core/tests/station_acceptance.rs`.

- [ ] **Step 1: Pin the histories.** Add `the_station_history_is_pinned`: the event hashes of the shipped station over 60 days on seeds 1 to 3, as constants taken from the code as it stands now. Add the same for the social fixture with readable brains, 30 days. Run them: pass.
- [ ] **Step 2: Measure.** Time 30 days of the shipped station (40 agents) and of a copy with `immigration.limit = 300` and beds and food to match (a scratch scenario, not committed). Profile the first with `perf` if the machine has it, otherwise with timers around `observe`, `candidates`, `search`, `forecast` and the tick. Write down the five largest shares.
- [ ] **Step 3: Fix the largest, one at a time,** re-running Step 1 after each. Places the code suggests, to be confirmed by the profile and not assumed: `Station::distances` is a whole-grid search per `observe`, per `candidates` and per `place_of` (cache per tile, invalidated never, since the map does not change in this stage); `step_gain` forecasts a wait for every step searched; `forecast` clones the whole observation, facts and agreements included (share them behind `Arc` as the object views are).
- [ ] **Step 4: Stop** when 30 days at 40 agents take a third of Step 2's time or less, or when the largest share left is the search's own forecasts. Do not shorten the search, lower the tick rate or drop a draw: results stay equal.
- [ ] **Step 5:** Record before and after, at 40 and at 300, in the README's "Measured" section, with what a 50-year run would take at each.
- [ ] **Step 6:** Commit `perf: <what was done>, histories unchanged`.

---

### Task 15: Go or no-go

**Files:** Create `docs/superpowers/stage-3-findings.md`; modify the spec (new section 18), `README.md`, `docs/roadmap.md`.

- [ ] **Step 1: The base runs.** `colony sweep --scenario scenarios/station.toml --days 3650 --seeds 1-8`. If Task 14's speed allows a 50-year run in under two hours, also one seed at `--days 18250`. Keep the output files outside the repository; quote the tables.
- [ ] **Step 2: The owner sets the thresholds.** Show the owner the base runs' reports beside the placeholder thresholds: for each measure, its value per seed and where the placeholder falls. **Stop here and ask**; do not sweep on placeholders. Write the owner's numbers into `data/thresholds.toml` and re-read the base runs' verdicts with `colony report`.
- [ ] **Step 3: Look before sweeping.** For one seed, read the report, the chronicle and three life histories (`colony story`): one labelled agent of each kind that appears, or the three with the most agreements if no label does. Note anything silly (stage 2's method): it is more likely a brain defect than a tuning matter, and is traced and fixed test-first before any setting is varied.
- [ ] **Step 4: The sweeps.** One variable at a time around the shipped values, 8 seeds, 10 years: `retaliation_prior`, `scruple_take`, `notice_chance_busy`, `acceptability_prior`, `ask_share_start`, `experiment_base`, `trust_prior`, `attack_injury`. Then the two that moved the verdict most, crossed.
- [ ] **Step 5: Write `stage-3-findings.md`** in the form of the stage 2 findings: state (tests, ignored tests and why), what was built, what the runs show, every ruling with what it costs if wrong, deferred minors, and a section **Go or no-go** that answers, with the numbers:
  1. Do agents exchange at all, and at ratios that settle?
  2. Does any good pass the money test, or come near it; which, and under which settings?
  3. Which labels appear, and under which settings?
  4. Does the population hold?
  5. Did paying for air hold (Task 10)?
  6. Share of time resting, against stage 2's 91%.
  7. Are common things neglected? Mean condition, and repairs done, of machines nobody owns against machines someone owns; the owner expects the commons to fare worse, as the electrolyser nobody tended did in stage 2.
  8. Does the crude measure of a deal's return mislead agents (deals kept that cost them, or dropped that paid)?
  The verdict is the owner's. The document says plainly what the experiment showed, including "nothing emerged" if that is what it showed, and what it would suggest trying next.
- [ ] **Step 6:** Add section 18, "Decided while building stage 3", to the spec: the owner's decisions, Claude's calls from "Open points" below and from the work, what was measured, what is open. Update the README (run, report, sweep, measured) and move anything deferred to the roadmap.
- [ ] **Step 7:** Run `cargo test --workspace --release` and clippy. Commit `docs: stage 3 findings, go or no-go; spec section 18`.

---

## Decisions settled before the build

All open points of the first draft of this plan were put to the owner on Dec 1, 2026. Nothing is left open; Task 15 writes these into the spec as section 18.

**Decided by the owner**

1. **Water.** Hydrogen leaks, as a general mechanism for any good (Task 1, Step 4). The owner's reading, that the electrolyser stops on a full hydrogen outlet, is checked by tracing, and other causes are traced as before.
2. **Thresholds of "done when"** are placeholders until the base runs exist; the owner then sets them (Task 15, Step 2).
3. **Scale:** 40 founders with immigration to 60, sweeps over 10 years, one 50-year run if speed allows.
4. **Execution:** native.
5. **Goods are owned per lot**, as items are in Dwarf Fortress (Task 3). Taken goods stay their owner's in the taker's hands.
6. **Noticing has two modes**: passive, of everything in the room, by chance and in little detail; active, by `Observe`, effective (Task 5).
7. **Belonging asks the brain** how much it thinks of the other (Task 5).
8. **Common goods exist.** Only the air and power machines get owners and contributions; the rest is common and expected to be neglected (Tasks 11, 15).
9. **Security is scaled by what the agent owns** (Task 5).
10. **A deal's observed return stays crude** in this stage: whether the agent got better off while it ran. A better measure is on the roadmap, with the neural brain.

**Claude's calls, accepted by the owner**

11. **Who notices learns the true owner.** Wrong beliefs about ownership wait for stage 4, with lying.
12. **Access is a third kind of duty, `Permit`.** It obliges nobody to act; it makes a use count as permitted.
13. **An attack cuts the victim's action short; a proposal does not.**
14. **An agreement lapses after three periods broken in a row**, and can be ended by saying so to the other's face.
15. **Left for stage 4:** EQ shaping how accurately trust is judged, and copying the routines of agents who visibly do well.

## What this stage hands to stage 4

- The full term language in the data model, with `Refrain`, `When` and `On` behind two settings.
- Debts recorded by the engine (a give owed later), ready to become tokens that change hands.
- Facts with a source, ready to be false.
- A census and a sweep command that say yes or no on each "done when" point for any later change.
