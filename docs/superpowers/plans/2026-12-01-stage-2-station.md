# Stage 2: The Station — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace stage 1's self-refilling sources with a physical station: a tile grid of rooms, machines that run by themselves on a shared power grid, shared air, water chemistry, a mining probe, furniture, waste and decay, with agents who walk and keep themselves alive in it.

**Architecture:** The station is a tile grid parsed from an ASCII map in the scenario; rooms are found by flood fill. Everything fixed in place is an *object* (machine, furniture, probe) with a type from the catalogue. Machines, the grid, the air and decay advance together in one infrastructure tick every few minutes; agents keep jumping from action to action as in stage 1. Acting on an object implies walking to it, room by room. The brain socket is unchanged in shape; the observation grows by position and a bounded list of objects.

**Tech Stack:** As stage 1 (Rust 1.100, edition 2024; `serde`, `toml`, `serde_json` with `float_roundtrip`, `rand`, `rand_chacha`, `rand_distr`, `thiserror`, `clap`). No new crates.

**Spec:** `docs/superpowers/specs/2026-12-01-colony-core-design.md`, stage 2 of section 14. Read sections 3, 5, 6, 7, 9 and 16 ("Decided while building stage 1"). Also read `README.md` and skim `crates/core/src` before starting: this plan extends that code and names its existing types.

**Start from:** branch `main` at the commit that adds this plan. Create branch `stage-2`.

## What this stage does not do

- **Paying for air.** The spec lists the isolated air-payment experiment under stage 2, but it needs give, agree, trust and retaliation, which are stage 3. It moves to the first task of stage 3. This is the plan author's call; it is listed for the owner in "Open points".
- **Switching by agents.** `Operate` exists in the world and is tested, but brains are not offered it yet: without ownership, payment and blackouts that matter to someone, a brain has no way to value a switch. Stage 3 offers it.
- **Maintenance by agents.** Repair exists in the world and is tested, but nothing makes a brain value a machine's condition yet. Wear is set slow enough for the stage 2 horizon. See "Open points".
- Building and extending the station, item stats, energy cells, step-by-step movement (stage 5 or later); take from others, give, attack, observe, talk, agree, knowledge, memory, trust, security, belonging (stage 3 and 4).

## Global Constraints

- All stage 1 constraints still hold: nothing named or special-cased in `crates/core`; every tuning value in `data/settings.toml`, every type in `data/catalogue.toml`, the population and layout in the scenario; one seeded `ChaCha8Rng`; no `HashMap`/`HashSet` in core; no I/O in core; quantities exact in `Qty`.
- Object types, processes and furniture effects are catalogue data. The code knows *kinds of mechanism* (a process, a container, a need effect), never a particular machine.
- Conservation is exact for every good, including oxygen in the station's air and goods inside objects and on the floor.
- The stage 1 harness (`scenarios/harness.toml`, sources, all existing tests) keeps working unchanged. Sources stay as they are; the station scenario simply has none.
- Unit and sim tests use frozen fixtures under `crates/core/tests/fixtures/`; add `station-*.toml` fixtures there. Only acceptance tests read the shipped files.
- Everything that affects the history is decided per room and per passage between rooms (spec section 5), never per tile.
- Do not write the project owner's name into any file. Commit after every task.

## Review Focus

1. **A map that is not closed** (floor touching the edge or vacuum) or has an object or agent placed on a wall. Expected: an error naming the scenario, the entry and the position; no panic.
2. **A place no path leads to** (an object in a sealed room). Expected: acting on it is not offered; an agent never waits forever on a walk; no panic.
3. **Demand above supply.** Expected: the whole grid goes down at the next tick, every machine stops, nothing is damaged, and it comes back at the first tick at which switched-on demand is within supply. No flicker: a grid that is down stays down while demand exceeds supply.
4. **The air runs out.** Expected: every agent's health falls together, the run ends cleanly with everyone dead and a summary naming air; no hang.
5. **Two agents use the same object in the same minute** (one toilet, one dispenser, one bed). Expected: one of them uses it, the other waits or goes elsewhere; goods are never duplicated; conservation holds.

---

## File Structure

```
crates/core/src/station.rs        Pos, RoomId, Station: map parsing, rooms, doors, paths
crates/core/src/object.rs         ObjectTypeDef (catalogue), Object, containers, access
crates/core/src/infrastructure.rs the tick: processes, power grid, air, wear, spoilage, decay
crates/core/src/action.rs         + Move, Put, Take, Operate; Gather and Rest take objects; approach
crates/core/src/world.rs          + station, objects, floor piles, air, grid state; ledger covers them
crates/core/src/sim.rs            + infrastructure wake-ups, walking leg by leg
crates/core/src/brain/mod.rs      Observation v2 (position, objects, air, grid)
crates/core/src/brain/model.rs    forecast: walking time, put, take, gather from objects
crates/core/src/brain/valuation.rs + potential(): what goods in hand can be turned into
crates/core/src/brain/readable.rs + seeded routines
crates/core/src/report.rs         life history and station map as text (pure functions)
crates/cli/src/main.rs            + `colony story`, `colony map`
data/catalogue.toml               + station goods, needs, object types, processes
scenarios/station.toml            the founders scenario
crates/core/tests/fixtures/station-{catalogue,scenario}.toml
crates/core/tests/{station,objects,infrastructure,walking,station_acceptance}.rs
```

---

### Task 1: The station grid

**Files:** Create `crates/core/src/station.rs`; test `crates/core/tests/station.rs`.

**Interfaces — Produces:**

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Pos { pub x: u16, pub y: u16 }
pub struct RoomId(pub u16);                                  // same derives, plus index()
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tile { Vacuum, Wall, Floor(RoomId), Door }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room { pub id: RoomId, pub tiles: Vec<Pos>, pub doors: Vec<Pos>, pub owner: Option<AgentId>, pub powered: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Station { pub width: u16, pub height: u16, pub tiles: Vec<Tile>, pub rooms: Vec<Room> }
impl Station {
    /// '#' wall, '.' floor, 'D' door, ' ' vacuum. Rooms are the connected floor areas, numbered in reading order of their first tile.
    pub fn parse(map: &str) -> Result<Station, DataError>;
    pub fn tile(&self, p: Pos) -> Tile;                      // Vacuum outside the map
    pub fn room_at(&self, p: Pos) -> Option<RoomId>;         // None on a door, wall or vacuum
    pub fn walkable(&self, p: Pos) -> bool;                  // floor or door
    /// Shortest path over walkable tiles, 4-connected, excluding `from`, including `to`. None if there is none.
    pub fn path(&self, from: Pos, to: Pos) -> Option<Vec<Pos>>;
    /// The path cut into legs, each ending on the first tile inside a new room or at `to`.
    pub fn legs(&self, from: Pos, to: Pos) -> Option<Vec<Vec<Pos>>>;
}
```

Rules: a map is invalid (`DataError::Invalid { file: "scenario", entry: "map", .. }` with the position in the message) if a floor or door tile touches the edge or a vacuum tile, if a door does not join exactly two different rooms or one room and nothing else walkable, or if it has no floor. Lines may differ in length; missing cells are vacuum. Ties between equal paths are broken by a fixed neighbour order: up, left, right, down. `Room.powered` starts true. Empty station (`Station::default()`: no tiles, no rooms) is valid and is what the stage 1 harness gets.

- [ ] **Step 1: Write the failing tests** using this map (`M`):

```
#########
#..#....#
#..D....#
#..#....#
####D####
#.......#
#########
```

  - `rooms_are_found_in_reading_order`: 3 rooms; room 0 has 6 tiles, room 1 has 12, room 2 has 7; `room_at(Pos{x:1,y:1}) == Some(RoomId(0))`; `room_at(Pos{x:3,y:2}) == None` (door).
  - `doors_belong_to_the_rooms_they_join`: room 0 doors `[(3,2)]`; room 1 doors `[(3,2),(4,4)]`; room 2 doors `[(4,4)]`.
  - `path_is_shortest_and_goes_through_doors`: from (1,1) to (7,5) has length 12 and contains (3,2) and (4,4); from (1,1) to (1,1) is `Some(vec![])`.
  - `legs_end_where_a_new_room_begins`: from (1,1) to (7,5) gives 3 legs, the first ending on (4,2), the second on (4,5), the third on (7,5).
  - `no_path_into_a_sealed_room`: with the door at (3,2) replaced by `#`, `path((1,1),(5,1)) == None`.
  - `a_leaking_map_is_rejected_with_its_position`: `"#.#\n###"` gives `Invalid` whose message contains `(1, 0)`.
  - `an_empty_station_is_valid`: `Station::default().path(Pos{x:0,y:0}, Pos{x:0,y:0}) == Some(vec![])`.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test station`. Expected: fails to compile.
- [ ] **Step 3:** Implement `station.rs` (flood fill for rooms, breadth-first search for paths).
- [ ] **Step 4:** Run again. Expected: 7 passed.
- [ ] **Step 5:** Commit `feat: station grid, rooms and paths`.

---

### Task 2: Object types, objects and where goods can be

**Files:** Create `crates/core/src/object.rs`; modify `data.rs` (catalogue and scenario parsing), `world.rs`; create fixtures `station-catalogue.toml`, `station-scenario.toml`; test `crates/core/tests/objects.rs`.

**Interfaces — Produces:**

```rust
pub struct ObjectId(pub u32);  pub struct ObjectTypeId(pub u16);         // usual ID derives
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessDef { pub inputs: Vec<(GoodId, Qty)>, pub outputs: Vec<(GoodId, Qty)>, pub minutes: u32,
                        pub power: f64 }                                  // power drawn (+) or supplied (-) while running, per minute
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectTypeDef { pub key: String,
    pub processes: Vec<ProcessDef>,          // run by themselves, in turn (round robin), when inputs and power allow
    pub input_cap: Qty, pub output_cap: Qty, // per good
    pub storage: Qty,                        // free-form container capacity (shelf), by total quantity
    pub need_effects: Vec<(NeedId, f64)>,    // fill per hour for an agent resting at it (bed, seat)
    pub accepts: Vec<GoodId>,                // goods an agent's body gives up into it (toilet: waste); see Task 6
    pub users: u32,                          // how many agents can use it at once; 0 = unlimited
    pub wear_per_day: f64,                   // condition lost per day while switched on or in use
    pub repair: Vec<(GoodId, Qty)>,          // goods to restore condition by `repair_step` (settings)
    pub vents_to_air: Vec<GoodId>,           // outputs that go into the station air instead of the buffer
    pub draws_from_air: Vec<GoodId> }        // inputs taken from the station air instead of the hopper
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object { pub id: ObjectId, pub kind: ObjectTypeId, pub pos: Pos, pub room: Option<RoomId>,
    pub owner: Option<AgentId>, pub on: bool, pub condition: f64,
    pub inputs: Vec<Qty>, pub outputs: Vec<Qty>, pub stored: Vec<Qty>,    // each indexed by GoodId
    pub next_process: usize, pub progress: u32,                            // minutes into the current run
    pub running: bool, pub users: Vec<AgentId> }
impl World {
    pub fn object_type(&self, id: ObjectId) -> &ObjectTypeDef;
    /// Whether the agent may use the object: it has no owner, or the agent owns it. (Granting access comes with agreements.)
    pub fn has_access(&self, a: AgentId, id: ObjectId) -> bool;
    /// Goods lying on the floor of a room, indexed by GoodId.
    pub fn floor(&self, room: RoomId) -> &[Qty];
}
```

New world fields: `station: Station`, `objects: Vec<Object>`, `floor: Vec<Vec<Qty>>` (per room), `air: Vec<Qty>` (per good, the station's shared air), `grid_up: bool` (starts true). Agents gain `pos: Pos` and `room: Option<RoomId>`. `Catalogue` gains `objects: Vec<ObjectTypeDef>` and `fn object(&self, key: &str) -> Option<ObjectTypeId>`. `Scenario` gains `map: String`, `objects: Vec<ObjectPlacement { kind, pos, owner, on, inputs, outputs, stored }>`, `rooms: Vec<RoomSetup { at: Pos, owner: Option<u32> }>`, `air: Vec<(GoodId, Qty)>`, `agent_start: Vec<Pos>` (agent `i` starts at `agent_start[i % len]`; empty means `Pos { x: 0, y: 0 }`), and `routines` (Task 9).

`check_conservation` now counts, per good: agents' holdings, sources, every object's `inputs`, `outputs` and `stored`, every room's floor, and `air`. Starting contents of objects, floor and air are booked as inflow.

Catalogue TOML for an object type (all keys except `key` optional, defaulting to empty or zero; `users` defaults to 0):

```toml
[[object]]
key = "hydroponics"
input_cap = 20.0
output_cap = 20.0
wear_per_day = 0.001
repair = [{ good = "parts", qty = 1.0 }]
[[object.process]]
minutes = 240
power = 0.5
inputs = [{ good = "water", qty = 1.0 }, { good = "nutrients", qty = 0.5 }]
outputs = [{ good = "plants", qty = 2.0 }]
```

Validation (all `DataError::Invalid` or `UnknownKey` naming `catalogue`/`scenario`, the entry and the key): unknown good, need or object key; a good listed twice on one side of a process; `minutes` 0; an object placed on a tile that is not floor, or two objects on one tile; a room setup or agent start not on floor; an owner index that is not an agent.

- [ ] **Step 1: Write the fixtures.** `station-catalogue.toml` = the stage 1 fixture catalogue plus goods `nutrients`, `waste` (no effects) and object types `tap` (one process: no inputs, outputs 1 water per 10 min, power 0, output_cap 30), `hydroponics` (as above), `shelf` (storage 50), `bed` (need_effects rest 0.25 per hour, users 1). `station-scenario.toml` = map `M` from Task 1; 4 agents starting at (1,1); a `tap` at (5,1) with 10 water in its outputs; a `hydroponics` at (6,1) owned by agent 0, on; a `shelf` at (1,5) with 5 plants stored; a `bed` at (2,3); room 0 owned by agent 0; endowment 2 water and 2 plants each; no sources.
- [ ] **Step 2: Write the failing tests:**
  - `the_station_scenario_builds_and_conserves`: 4 agents at (1,1) in room 0; 4 objects; `objects[0].room == Some(RoomId(1))`; `check_conservation() == Ok(())`; ledger inflow of water is `4*2 + 10` units and of plants `4*2 + 5`.
  - `access_follows_ownership`: `has_access(AgentId(0), hydroponics)`; `!has_access(AgentId(1), hydroponics)`; `has_access(AgentId(1), tap)`.
  - `goods_in_objects_floor_and_air_count_for_conservation`: add 3 water to `floor[2]` without booking it: error names water; book it as inflow: ok. Same for `air` and for an object's `stored`.
  - `an_object_on_a_wall_is_rejected`: placing the tap at (0,0) gives `Invalid { file: "scenario", .. }` whose message contains `(0, 0)`.
  - `two_objects_on_one_tile_are_rejected`.
  - `unknown_object_type_is_named`: `UnknownKey { file: "scenario", key: "tapp", .. }`.
  - `the_stage_1_harness_still_builds`: fixture `scenario.toml` gives a world with no objects, an empty station and conservation ok.
- [ ] **Step 3:** Run `cargo test -p colony-core --release --test objects`. Expected: fails to compile.
- [ ] **Step 4:** Implement. Extend `Simulation::load`'s consistency checks to the new fields (object and room indices, vector lengths).
- [ ] **Step 5:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 6:** Commit `feat: object types, objects, floor and air`.

---

### Task 3: Walking

**Files:** Modify `action.rs`, `sim.rs`, `event.rs`; test `crates/core/tests/walking.rs`.

**Interfaces — Produces:**

```rust
pub enum Action { /* existing */ Move { to: Pos }, /* Tasks 4-6 add more */ }
pub enum EventKind { /* existing */ Entered { room: RoomId } }
/// Where an action takes place: the tile to stand on. None for actions done on the spot.
pub fn place_of(w: &World, a: AgentId, action: &Action) -> Option<Pos>;
/// Minutes to walk a number of tiles: ceil(tiles * walk_minutes_per_tile), at least 1 for any walk.
pub fn walk_minutes(tiles: usize, s: &Settings) -> u64;
impl Simulation { pub fn position_at(&self, a: AgentId, at: Minutes) -> Pos; }
```

New setting `walk_minutes_per_tile = 0.012` (a tile is one metre; a walk of 84 tiles takes a minute) and `walk_food_factor = 1.5` (food drains this many times faster while walking).

Rules:
- **Acting on a thing implies walking to it.** When an agent starts an action whose `place_of` is a tile other than its own, the simulation first walks it there, leg by leg (`Station::legs`), then starts the action. Each leg is one wake-up: the agent's `pos` and `room` change when the leg ends, and an `Entered { room }` event is emitted for a leg that ends in a new room. The brain is not asked between legs; `carry_on` is asked only before the next action of a plan, as now.
- The walk is reported as `Started(Move { to })` when it begins and `Finished(Move { to }, Done)` when the last leg ends. `Move` can also be chosen directly.
- `Move { to }` is legal if `to` is walkable and a path exists. An action whose place cannot be reached is not legal.
- If the action is no longer legal on arrival (the thing was taken, the object is in use), the plan is cut short exactly as for any illegal next step.
- `position_at` gives the tile the agent is on at a time during a leg, by its progress along the leg; it does not change the history.
- Needs drain during a walk as during any action, with the food need multiplied by `walk_food_factor`. Implement by passing a drain factor per need kind into `Needs::advance`; do not special-case a need by name: add `walk_drain_factor` to `NeedDef` (default 1.0) and set it for food in the catalogue.

- [ ] **Step 1: Write the failing tests** (fixture station scenario; `ScriptedBrain` drives agent 0):
  - `a_walk_takes_time_by_its_length`: `walk_minutes(84, &s) == 2` with the default 0.012 (ceil of 1.008); `walk_minutes(1, &s) == 1`; `walk_minutes(0, &s) == 0`.
  - `moving_changes_position_room_by_room`: plan `[Move { to: (7,5) }]` from (1,1): events for agent 0 in order are `Started(Move)`, `Entered(RoomId(1))`, `Entered(RoomId(2))`, `Finished(Move, Done)`; afterwards `pos == (7,5)` and `room == Some(RoomId(2))`.
  - `position_can_be_read_during_a_walk`: with `walk_minutes_per_tile = 1.0`, three minutes into the walk the position is the third tile of the path.
  - `a_place_that_cannot_be_reached_is_not_legal`: with the door at (3,2) walled up, `is_legal(.., &Action::Move { to: (5,1) }) == false`.
  - `walking_drains_food_faster`: after a 60-minute walk the food need has fallen by `1.5 * 0.5 / 24`, the water need by `1.0 / 24`.
  - `same_seed_same_walks`: two runs of 5 days with readable brains give the same event hash.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test walking`. Expected: fails to compile.
- [ ] **Step 3:** Implement. Keep the per-agent `Course`: add the legs still to walk and the action waiting at the end.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: walking, room by room`.

---

### Task 4: Using objects — gather, put, take, rest

**Files:** Modify `action.rs`, `brain/model.rs` (only enough to compile; modelling comes in Task 9); extend `tests/objects.rs`.

**Interfaces — Produces:**

```rust
pub enum Action { /* existing: Gather { source }, Craft, Consume, Rest { minutes }, Wait, Move */
    GatherFrom { object: ObjectId, good: GoodId },   // collect from the object's output buffer
    Put { good: GoodId, into: Option<ObjectId> },    // None: onto the floor of the room; Some: hopper if a process takes the good, else storage
    Take { good: GoodId, from: Option<ObjectId> },   // None: from the floor; Some: from the object's storage
    RestAt { object: ObjectId, minutes: u32 } }
```

New settings: `put_minutes = 1`, `take_minutes = 1`, `handle_units = 4.0` (the most moved by one gather-from, put or take).

Rules:
- All four take place at the object's tile (`place_of`), `Put`/`Take` with `None` on the spot.
- **GatherFrom:** legal with access, a non-empty output of that good and free carry weight. Takes `gather_minutes`; moves `min(handle_units × (1 + skill bonus), output, what can be carried)`. Uses and raises the gather skill; can fail by luck as a source gather does.
- **Put into an object:** legal with access, holding the good, and room for it: under `input_cap` for a good some process takes, otherwise under `storage` in total. Moves `min(handle_units, held, room)`. **Put on the floor:** legal when holding the good and standing in a room.
- **Take:** from storage with access, or from the floor of the agent's room, limited by carry weight and `handle_units`. Ownership of goods is not tracked yet, so taking from the floor is always allowed; stage 3 adds owners and noticing.
- **RestAt:** legal with access, a `need_effects` entry, and a free place (`users` not reached). The agent is added to `Object.users` at start and removed at finish. Each need effect adds `fill per hour × hours` on top of the ordinary rest; `Rest` on the spot keeps its stage 1 effect. Catalogue beds must therefore be better than the floor: set the rest need's own `rest_fill_per_hour` low and the bed's effect high in the shipped data (Task 10).
- An object whose `condition` is 0 can be neither gathered from, rested at nor put into.
- `candidates()` offers, for the objects the agent is aware of (see below), every legal `GatherFrom`, `Put`, `Take` and `RestAt`, in object order then good order, after the stage 1 candidates and before `Wait`. `Put` onto the floor and `Take` from the floor are offered for goods held or lying there.
- **Awareness is bounded:** `World::visible_objects(a)` returns, per object type, the `objects_per_type_seen` (new setting, 2) nearest reachable objects the agent has access to, by path length, ties by `ObjectId`. Candidates and the observation both use it, as `visible_sources` does.

- [ ] **Step 1: Write the failing tests:**
  - `gather_from_moves_goods_from_the_output_buffer`: agent 1 (after walking) gathers water from the tap: tap outputs 10 → 6, holdings 2 → 6, conservation ok.
  - `put_into_a_hopper_and_into_storage`: putting water into the hydroponics (agent 0) raises `inputs[water]`; putting plants onto the shelf raises `stored[plants]`; putting meal into the hydroponics is not legal (no process takes it, storage 0).
  - `put_respects_caps`: with `input_cap` 1.0 and 0.8 already in, a put moves 0.2.
  - `take_from_storage_and_floor`: take plants from the shelf; put water on the floor then take it back; conservation ok throughout.
  - `others_cannot_use_an_owned_object`: agent 1 has no `GatherFrom`/`Put` candidate for the hydroponics.
  - `a_bed_takes_one_sleeper`: two agents with scripted `RestAt` on the bed starting in the same minute: exactly one `Started(RestAt)`; the other's plan is cut short; afterwards `users` is empty.
  - `resting_in_a_bed_beats_the_floor`: same agent state, 60 minutes: rest need rises more with `RestAt`.
  - `awareness_is_bounded_and_nearest_first`: with five taps placed, `visible_objects` gives the two nearest by path, not by straight line.
  - `a_worn_out_object_cannot_be_used`.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: gather from, put, take and rest at objects`.

---

### Task 5: The infrastructure tick — processes, power, wear

**Files:** Create `crates/core/src/infrastructure.rs`; modify `sim.rs`, `action.rs` (add `Operate`, repair); test `crates/core/tests/infrastructure.rs`.

**Interfaces — Produces:**

```rust
/// Advances every object, the grid and the air from the last tick to `now`. Called by the run loop.
pub fn tick(w: &mut World, now: Minutes, rng: &mut SimRng) -> Vec<InfraEvent>;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum InfraEvent { GridDown { demand: f64, supply: f64 }, GridUp, Stopped { object: ObjectId, why: Stop }, Produced { object: ObjectId } }
pub enum Stop { NoInput, OutputFull, NoPower, Off, WornOut }
pub enum Switch { Object(ObjectId), Room(RoomId) }
pub enum Action { /* ... */ Operate { switch: Switch, on: bool }, Repair { object: ObjectId } }
pub enum EventKind { /* ... */ Infra(InfraEvent) }       // emitted with agent = AgentId(u32::MAX)
```

New settings: `infrastructure_tick_minutes = 10`, `operate_minutes = 1`, `repair_minutes = 60`, `repair_step = 0.25`. New world field `last_tick: Minutes`.

Rules for one tick covering `dt` minutes:
1. **Who wants to run.** An object wants to run if it is switched on, its room is powered (or it is in no room), its condition is above 0, its next process's inputs are in the hopper (or in the air for `draws_from_air`), and there is room for the outputs (not needed for `vents_to_air`). Otherwise it is stopped with the matching reason; `Stopped` is emitted only when the reason changes.
2. **Power.** Supply is the sum of `-power` over objects that want to run a supplying process (power below 0), scaled by `condition`. Demand is the sum of `power` over objects that want to run a drawing process. If demand > supply the grid is down for this tick; it is up otherwise. Emit `GridDown`/`GridUp` on a change. With the grid down, no drawing process advances; supplying processes still do.
3. **Advance.** Each running object adds `dt` to `progress`. Whenever `progress >= minutes`: inputs are removed (booked as outflow), outputs added (booked as inflow) to the buffer or the air, `progress -= minutes`, `next_process` moves on round robin to the next process, and step 1 is re-checked for the next run within the same tick. Inputs are taken when a run completes, so a blackout loses nothing.
4. **Wear.** An object that ran, or has users, loses `wear_per_day × dt / 1440` condition, not below 0.

Run loop: an infrastructure wake-up is queued every `infrastructure_tick_minutes` from minute 0 while the world has objects; it calls `tick` and emits its events. A world without objects (the harness) queues none, so stage 1 histories are unchanged; assert this with the existing determinism tests.

`Operate` (1 minute, at the object, or at any door of the room): sets `Object.on` or `Room.powered`. Legal for anyone standing there. **It is not added to `candidates()` in this stage** (see "What this stage does not do"); tests drive it through `ScriptedBrain`.
`Repair` (60 minutes, at the object): legal with access and the type's `repair` goods in hand; removes them (outflow) and raises condition by `repair_step`, capped at 1. Offered in `candidates()`.

- [ ] **Step 1: Write the failing tests** (fixture; `tick` called directly unless noted):
  - `a_process_turns_inputs_into_outputs_on_time`: hydroponics with 1 water and 0.5 nutrients, powered by a test panel: after 230 minutes no plants and inputs untouched; after 240 minutes 2 plants, inputs empty; conservation ok.
  - `several_runs_fit_in_one_long_tick`: the tap over 60 minutes yields 6 water.
  - `a_full_output_buffer_stops_the_machine`: tap with `output_cap` 30 never exceeds 30 and reports `Stopped { why: OutputFull }` once.
  - `demand_above_supply_takes_the_grid_down_and_nothing_is_lost`: two hydroponics drawing 0.5 each on a panel supplying 0.6: `GridDown`, `grid_up == false`, `progress` of both unchanged across ticks, inputs untouched.
  - `the_grid_stays_down_until_demand_is_shed`: three further ticks emit no `GridUp`; after `Operate { Object(h2), on: false }` the next tick emits `GridUp` and the other machine advances.
  - `a_room_without_power_runs_nothing_and_draws_nothing`: `Room.powered = false` for room 1: its machines are `Stopped { why: NoPower }` and demand excludes them.
  - `supply_scales_with_the_panel_s_condition`: a panel at condition 0.5 supplies half.
  - `wear_stops_a_machine_and_repair_restores_it`: with `wear_per_day = 1.0`, after 1440 minutes condition is 0 and the object is `Stopped { why: WornOut }`; a `Repair` with 1 part raises it to 0.25 and it runs again.
  - `the_harness_has_no_infrastructure_events`: 30 days of the stage 1 fixture give the same event hash as before this task (record the hash in the test before changing `sim.rs`).
  - `infrastructure_is_deterministic_with_agents`: station fixture, readable brains, 20 days, twice: same hash.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: infrastructure tick, power grid, wear and repair`.

---

### Task 6: Air, relief, waste and decay

**Files:** Modify `infrastructure.rs`, `needs.rs`, `data.rs`, `action.rs`, `world.rs`; extend `tests/infrastructure.rs`.

New catalogue need kinds, alongside `drain` and `reserve`:
- `kind = "ambient"` with `good`, `per_agent_per_day` (Qty breathed) and `health_loss_per_day_when_empty`: its fill is `min(1, air[good] / (living agents × per_agent_per_day × ambient_buffer_days))`, the same for everyone. Each tick removes `living × per_agent_per_day × dt/1440` of the good from the air (outflow), as far as there is any. New setting `ambient_buffer_days = 2.0`.
- `kind = "pressure"` with `produces` (a good), `per_fill` (Qty of that good per full need), `fed_by` (a list of needs) and `pressure_per_fill` (a number): its fill *falls* as other needs are met. Whenever a consume adds fill `g` to a need listed in `fed_by`, the pressure need falls by `g × pressure_per_fill`. It does not drain by itself. It is relieved by `Action::Relieve { at: Option<ObjectId> }`.

```rust
pub enum Action { /* ... */ Relieve { at: Option<ObjectId> } }
```

Rules:
- **Relieve** (new setting `relieve_minutes = 5`): refills the pressure need to 1 and creates `per_fill × (1 − fill before)` of the `produces` good (inflow). With `Some(object)` (an object whose `accepts` lists the good, with access and a free place) it goes into the object's `outputs`; with `None` it goes onto the floor of the room.
- **Decay of goods:** `GoodDef` gains `spoils_into: Option<GoodId>` and `spoil_per_day: f64`. Each tick, that share of every quantity of the good held by agents, in objects and on floors turns into the other good (outflow of one, inflow of the other, equal quantities).
- **Fouling:** `GoodDef` gains `fouls: f64`. For each room, `foul = Σ floor quantity × fouls`. Each tick an agent in that room loses `foul × foul_health_per_day × dt/1440` health and the same share of every need whose `NeedDef.fouled` is true (new field, default false). New setting `foul_health_per_day`.
- **Death leaves a body:** when an agent dies, its holdings drop onto the floor of its room and `corpse_goods` (new setting: a list of good and quantity, booked as inflow) is added there. The body is nothing more than those goods; the catalogue makes them foul and spoil into waste.
- The death cause for a run out of air is the ambient need (`first_empty` must cover ambient needs).

- [ ] **Step 1: Write the failing tests:**
  - `breathing_uses_up_the_air`: 4 agents, 0.5 oxygen per agent per day, 10 oxygen in the air: after one day 8 remain and outflow is 2.
  - `everyone_suffers_together_when_the_air_runs_out`: with 0 oxygen all four agents' health falls by the same amount in a tick, and a run ends with 4 `Died` events whose cause is the air need. (Review Focus 4.)
  - `an_electrolyser_feeds_the_air`: a process with `vents_to_air = ["oxygen"]` raises `air[oxygen]`, not the output buffer.
  - `eating_and_drinking_build_pressure_and_relief_makes_waste`: a full drink lowers the relief need; `Relieve { at: None }` restores it and puts the stated waste on the floor; with a toilet it goes into the toilet's outputs; conservation ok.
  - `one_toilet_one_user`: two agents in the same minute, as for the bed. (Review Focus 5.)
  - `food_spoils_into_waste`: 10 plants at `spoil_per_day = 0.1`: after a day 9 plants and 1 waste wherever they lie; conservation ok.
  - `waste_on_the_floor_harms_those_in_the_room_only`.
  - `a_dead_agent_s_goods_and_body_lie_where_it_died`.
- [ ] **Step 2:** Run. Expected: fails to compile.
- [ ] **Step 3:** Implement. `Relieve` joins `candidates()` (on the spot, and at each visible object that accepts the good).
- [ ] **Step 4:** Run `cargo test --workspace --release`. Expected: all pass.
- [ ] **Step 5:** Commit `feat: shared air, relief, spoilage, fouling and bodies`.

---

### Task 7: The mining probe and crafting at machines

**Files:** Modify `object.rs`, `infrastructure.rs`, `data.rs`, `action.rs`; extend `tests/infrastructure.rs`.

- **The probe is an object type like any other.** Its processes take fuel from the hopper and produce a raw good after the trip time; with several processes it brings a different good each trip (round robin). It needs no code of its own. Add to `ProcessDef`: `damage_chance: f64` and `damage: f64`: when a run completes, with that chance the object's condition falls by `damage` (never lost, spec section 5). Draw one random number per completed run of a process whose `damage_chance > 0`, none otherwise.
- **Crafting at a machine.** `RecipeDef` gains `at: Option<ObjectTypeId>`: such a recipe is legal only at a visible object of that type with access and condition above 0, takes place at its tile, needs the grid up if `power > 0` (new field, default 0), and wears the object as use does. Recipes without `at` stay as in stage 1.

- [ ] **Step 1: Write the failing tests:**
  - `a_probe_brings_each_raw_good_in_turn`: fuel for three trips gives ice, then ore, then rare earth; conservation ok.
  - `a_probe_can_come_back_damaged_but_never_vanishes`: with `damage_chance = 1.0`, `damage = 0.3`: condition 0.7 after one trip, the object still exists; at condition 0 it stops.
  - `no_random_number_is_drawn_for_processes_without_risk`: the tap fixture's event hash is unchanged by this task.
  - `a_recipe_tied_to_a_machine_needs_that_machine`: not offered without a visible workbench; offered and performed at one; not legal with the grid down when it needs power.
- [ ] **Step 2-4:** Run red, implement, run `cargo test --workspace --release` green.
- [ ] **Step 5:** Commit `feat: mining probe and crafting at machines`.

---

### Task 8: Observation and forecast for the station

**Files:** Modify `brain/mod.rs`, `brain/model.rs`; tests in `brain/model.rs` and `tests/walking.rs`.

**Interfaces — Produces:**

```rust
pub struct ObjectView { pub id: ObjectId, pub kind: ObjectTypeId, pub walk_minutes: u32, pub on: bool, pub condition: f64,
                        pub outputs: Vec<Qty>, pub inputs: Vec<Qty>, pub stored: Vec<Qty>, pub free_places: bool }
pub struct Observation { /* existing */ pub room: Option<RoomId>, pub objects: Vec<ObjectView>,
                         pub floor: Vec<Qty>, pub grid_up: bool }
```

`Observation.objects` is `visible_objects`, so it is bounded by `object types × objects_per_type_seen`. `walk_minutes` is from the agent's position now.

Forecast rules (the brain's expectation, from the observation alone):
- An action at an object first adds that object's `walk_minutes` (and the drain of walking); afterwards every other object's `walk_minutes` is left as it was. This is knowingly rough: the brain does not carry a map.
- `GatherFrom`, `Put`, `Take`, `RestAt`, `Relieve`, `Repair` and machine recipes change holdings, object views, needs and floor as the world would, with luck discounted as for a source gather.
- A machine the agent can see keeps producing in the forecast: for every forecast step, an object that is on, with the grid up and inputs in its view, gains outputs at its process rate for the minutes that pass, limited by its inputs and cap. This is what lets a plan such as "put water and nutrients in, rest, gather plants" look worthwhile.
- `options()` mirrors `candidates()` from the observation, as in stage 1.

- [ ] **Step 1: Write the failing tests:**
  - `forecast_of_gather_from_matches_the_world`, `forecast_of_put_matches_the_world`, `forecast_of_rest_at_matches_the_world`, `forecast_of_relieve_matches_the_world`: each compares the forecast with the world after the real action, with luck off, on holdings, needs, clock and the object's view.
  - `the_forecast_counts_the_walk`: the forecast clock for a gather at an object 100 tiles away is `gather_minutes + walk_minutes(100)`.
  - `a_fed_machine_is_expected_to_produce`: after a forecast `Put` of water and nutrients and a `Rest { 480 }`, the hydroponics view shows plants.
  - `options_match_the_world_candidates_in_the_station`.
  - `observation_stays_bounded_in_a_big_station`: with 30 objects of 3 types, `objects.len() == 6`.
- [ ] **Step 2-4:** Run red, implement, run `cargo test --workspace --release` green.
- [ ] **Step 5:** Commit `feat: observation and forecast for the station`.

---

### Task 9: Valuing what goods can become, and seeded routines

**Files:** Modify `brain/valuation.rs`, `brain/readable.rs`, `data.rs` (scenario routines); tests in both brain files.

**Why:** in stage 1 a good is worth only what it does for a need directly. Ice, nutrients, hydrogen and waste do nothing directly, so no brain would fetch them. The spec (section 9) values things by what they open up.

**Interfaces — Produces:**

```rust
/// What the goods in hand could become: each good is counted as the consumable it can best be turned into,
/// through recipes the agent knows and processes of objects it sees, with `chain_discount` per step.
pub fn potential(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<f64>;   // units per GoodId
```

- `standing()` uses `potential(holdings)` in place of the raw holdings (pass it in; keep the signature taking quantities as `f64` units).
- A conversion is a known recipe or a process of a visible object type, read as "inputs → outputs". Work backwards from goods with need effects for at most `chain_max_steps` (new setting, 4) steps; for each good keep the single best route by the dissatisfaction it would remove. A good with several inputs is counted by its scarcest partner already in hand or, if none is in hand, at `chain_discount` once more. New settings `chain_discount = 0.8`, `chain_max_steps = 4`.
- **Seeded routines (spec section 11).** The scenario may list routines per agent group: `[[routine]] agents = "all" | [indices]`, `prior_rate`, and `steps` as action tables (`{ gather_from = "tap", good = "water" }`, `{ consume = "water" }`, `{ put = "waste", into = "paste_dispenser" }`, `{ rest_at = "bed", minutes = 480 }`, `{ craft = "melt" }`, `{ relieve = "toilet" }`). At build time each step is bound to the nearest visible object of that type for that agent; a routine with a step that cannot be bound is skipped for that agent. Seeded routines enter `ReadableBrain.routines` with `runs = 1` and `mean_rate = prior_rate`. They are data in the scenario; the code knows no routine.
- A remembered routine that names an object the agent can no longer see is rebound to the nearest visible object of the same type when it is considered (`expected_rate`), so a routine survives a broken machine.

- [ ] **Step 1: Write the failing tests:**
  - `ice_counts_as_the_water_it_can_become`: with a known `melt` recipe (1 ice → 1 water), 2 ice in hand count as `2 × 0.8` water; without the recipe, as nothing.
  - `a_two_step_chain_is_discounted_twice`.
  - `a_one_step_agent_fetches_ice_when_thirsty_and_knows_how_to_melt`: iq 70, no water anywhere but a probe output with ice: the search's best first action is `GatherFrom` ice.
  - `chains_stop_at_the_step_limit`.
  - `seeded_routines_are_bound_to_the_nearest_object`: two taps; each agent's routine names the nearer one.
  - `a_routine_whose_object_type_is_missing_is_skipped`.
  - `a_routine_is_rebound_when_its_object_is_gone`.
- [ ] **Step 2-4:** Run red, implement, run `cargo test --workspace --release` green.
- [ ] **Step 5:** Commit `feat: derived value of goods and seeded routines`.

---

### Task 10: The shipped station — catalogue, scenario and acceptance

**Files:** Modify `data/catalogue.toml`, `data/settings.toml`; create `scenarios/station.toml`; test `crates/core/tests/station_acceptance.rs`; update `README.md`.

Catalogue additions (spec section 5; the numbers are starting guesses to be tuned):

- **Goods:** `ice`, `ore`, `rare_earth`, `hydrogen`, `oxygen`, `waste` (fouls; nothing else), `nutrients`, `parts`, `electronic_parts`, `paste` (food 0.15 per unit and nothing for comfort, 10 minutes per unit), `meat` (food 0.5, comfort 0.4, 30 minutes per unit, spoils into waste at 0.2 per day), `corpse` (fouls strongly, spoils into waste at 0.1 per day). `plants` and `meal` spoil into waste at 0.1 and 0.3 per day. Water does not spoil.
- **Needs:** `air` (level 1, ambient, oxygen, 0.8 units per agent per day, health loss 20 per day when empty); `relief` (level 1, pressure, fed by water and food with `pressure_per_fill` 0.5, produces waste at 1 unit per full need, felt below 0.5, health loss 0.02 per day when empty, stress damping 0.9). Set `fouled = true` on comfort. Lower the rest need's `rest_fill_per_hour` to 0.06 so that a bed matters.
- **Recipes:** `melt` (1 ice → 1 water, 5 minutes, anywhere); `cook` as now; `make_parts` (2 ore → 1 parts, 60 minutes, at a workbench, power 0.3); `make_electronic_parts` (2 parts + 1 rare_earth → 1 electronic_parts, 120 minutes, at a fabricator, power 0.6).
- **Object types and their processes:**

| Type | Process | Notes |
| --- | --- | --- |
| `solar_panel` | supplies 2.0 power | wear 0.0002 per day; repair 1 parts |
| `electrolyser` | 1 water → 1 hydrogen + 0.5 oxygen, 30 min, draws 1.0 | oxygen vents to air |
| `generator` | 1 hydrogen + 0.5 oxygen (from air) → 1 water, 30 min, supplies 0.7 | off at the start |
| `hydroponics` | 1 water + 0.5 nutrients → 2 plants, 240 min, draws 0.5 | |
| `stem_cell_farm` | 2 water + 1 nutrients → 1 meat, 480 min, draws 0.8 | |
| `paste_dispenser` | 1 waste → 1 paste, 5 min, draws 0.1 | owned by nobody; users 1 |
| `recycler` | 1 waste → 0.6 water + 0.4 nutrients, 20 min, draws 0.3 | |
| `mining_probe` | 2 hydrogen → 8 ice; 2 hydrogen → 6 ore; 2 hydrogen → 1 rare_earth; each 360 min | damage chance 0.05, damage 0.1; repair 2 parts |
| `workbench`, `fabricator` | none | sites for recipes |
| `bed` | rest 0.2 per hour, comfort 0.02 per hour | users 1 |
| `seat` | comfort 0.1 per hour | users 1 |
| `toilet` | accepts waste | users 1; output_cap 20 |
| `shelf` | storage 60 | |

`scenarios/station.toml`, "founders who know how to survive" (spec section 11):
- 40 agents. A map of about 40 × 24 tiles: one long hallway; a commons room with the paste dispenser, 2 toilets and 4 seats; a works room with 6 solar panels (power supply 12), electrolyser, generator, recycler, mining probe, workbench and fabricator; a farm room with 4 hydroponics and 2 stem-cell farms; 12 private rooms with a bed and a shelf each, owned by agents 0 to 11, who also own the farm machines between them; a dormitory with 8 unowned beds. The remaining 20 agents own nothing.
- Starting stocks for about three weeks: water and plants on shelves, 40 oxygen in the air, hydrogen in the probe, nutrients in the farm hoppers, 10 parts on a works shelf.
- Every agent knows all recipes. Seeded routines for all: drink (take water from a shelf, consume) and drink recycled (gather water from the recycler, consume); eat paste (relieve at a toilet, gather waste from the toilet, put it into the dispenser, gather paste, consume); sleep (rest at a bed for 480 minutes); and for owners: tend the farm (put water and nutrients into hydroponics, gather plants, consume), fetch ice and melt it.
- Supply must exceed demand: 12 power supplied against about 6.5 drawn with everything on.

- [ ] **Step 1: Write the failing tests** in `station_acceptance.rs` (shipped files, readable brains):
  - `the_station_keeps_most_founders_alive_for_two_years`: for seeds 1 to 3, at least 36 of 40 alive after 730 days; conservation ok.
  - `the_grid_stays_up_and_the_air_holds`: no `GridDown` event; `air[oxygen]` never below 5 at any 30-day check.
  - `people_use_the_station`: over a year, every object type has been used or gathered from at least once; time shares include walking above 0; the poor have eaten paste (paste outflow above 0) and at least one owner has eaten plants or meat.
  - `nobody_fouls_the_floor_for_long`: at the end of a year, total waste on floors is below 40 units.
  - `the_station_is_deterministic`: same seed, same event hash over 60 days.
  - `random_brains_fare_worse_in_the_station`.
  - `ten_years_in_the_station` (`#[ignore]`): conservation ok at the end; report the living, the state of each machine and the wall-clock time in the test output.
- [ ] **Step 2:** Run `cargo test -p colony-core --release --test station_acceptance`. Expected: fails (no such scenario).
- [ ] **Step 3:** Write the catalogue additions and the scenario.
- [ ] **Step 4:** Run the tests. If survival fails, **trace before tuning**: stage 1's first failure was six defects in the brain, not numbers. Write a throwaway probe that prints one dying agent's last decisions with its needs, holdings and choices, find the cause, and fix a real defect test-first. Tune the data files only when the trace shows a shortage and not a mistake. Do not add a rule to the code to make agents survive. If the cause is that nobody maintains or switches anything (see "Open points"), record what the run shows and stop: that is a finding for the owner.
- [ ] **Step 5:** Run the ignored ten-year test and record its output in the README's "Measured" section, with the wall-clock time for 1 and 10 years at 40 agents.
- [ ] **Step 6:** Commit `feat: the shipped station scenario and its acceptance`.

---

### Task 11: Seeing it — life histories and a map

**Files:** Create `crates/core/src/report.rs`; modify `crates/cli/src/main.rs`; tests in `report.rs`.

**Interfaces — Produces:**

```rust
/// One agent's history as text lines from its events, with runs of the same action folded together ("drink x3").
pub fn life_history(events: &[Event], agent: AgentId, cat: &Catalogue, from: Minutes, to: Minutes) -> Vec<String>;
/// The station as text at one moment: the map, with one letter per object type and '@' for agents (a digit for 2 to 9 on one tile).
pub fn station_map(sim: &Simulation, at: Minutes) -> String;
/// A legend line per object type and its letter.
pub fn map_legend(cat: &Catalogue) -> Vec<String>;
```

Each history line is `day D HH:MM  what` in plain words built from the catalogue's keys ("fetch water from tap", "eat meal", "rest in bed 480 min", "walk to farm room" is not available since rooms have no names: say "walk 37 tiles"). Deaths end the history with the cause.

CLI:
- `colony story --events FILE --agent N [--from-day A] [--to-day B] [--catalogue ...]` prints the history.
- `colony map --resume FILE` prints the map and legend of a saved run; `colony run ... --map-every DAYS` prints the map at intervals during a run.

- [ ] **Step 1: Write the failing tests:**
  - `repeated_actions_are_folded`: three consumes of water in a row give one line ending in `x3`.
  - `a_history_names_goods_and_objects_by_their_keys`.
  - `a_history_ends_with_the_death_and_its_cause`.
  - `the_map_shows_walls_objects_and_agents`: for the fixture station at minute 0, the output equals the expected text, with four agents on one tile shown as `4`.
  - `two_object_types_never_share_a_letter`.
- [ ] **Step 2-4:** Run red, implement, run `cargo test --workspace --release` green; run `cargo clippy --workspace --all-targets --release -- -D warnings` clean.
- [ ] **Step 5:** Try it: `colony run --scenario scenarios/station.toml --days 30 --events <scratch>/ev.jsonl --save <scratch>/s.json`, then `colony story --events <scratch>/ev.jsonl --agent 5 --from-day 29` and `colony map --resume <scratch>/s.json`. Read both outputs; they must make sense to someone who has not seen the code. Add an excerpt of each to the README.
- [ ] **Step 6:** Commit `feat: life histories and a text map`.

---

## Open points for the owner

These are decisions this plan made or left, to be raised when the stage is handed over.

1. **Paying for air moved to stage 3.** It needs give, agree, trust and retaliation.
2. **Agents do not maintain or switch machines yet.** Repair and `Operate` work in the world. Brains are offered `Repair` but have no way to value a machine's condition, and are not offered `Operate`. Wear is slow enough for years, but over decades the station would run down. The natural fix belongs to stage 3: an owner who lives from a machine's output, or is paid for it, has a reason to keep it running. If stage 2's ten-year run shows machines failing, that is expected and should be reported, not patched.
3. **Acting on a thing implies walking to it.** `Move` is a primitive and appears in the events, but a brain chooses "fetch water from that tap", not "walk, then fetch". Otherwise an agent that looks one step ahead could never reach anything.
4. **The probe brings ice, ore and rare earth in turn.** Choosing its cargo would be a switch, which brains do not operate yet.
5. **Founders know the whole station they can reach** (the nearest two of each kind of object). Knowing only what one has seen comes with knowledge in stage 3.
6. **Routines are seeded by the scenario**, as the spec's founders scenario says. Without them, agents that look one or two steps ahead would not find the longer chains before the starting stocks run out.

## What this stage hands to stage 3

- A station in which agents walk, meet in rooms, own rooms and machines, and leave goods lying where others can reach them: the setting for take, give, observe, talk and agree.
- `Entered` events and per-room positions, ready for noticing.
- Access as a yes or no per agent and object, ready to be granted by agreement.
- `Operate`, `Repair` and room power switches in the world, waiting for someone with a reason to use them.
- Text histories and a map, for watching what the next stages produce.
