# Stage 2: findings and handover

Dec 1, 2026 · Branch `stage-2` (not merged into `main`; merging is the owner's decision) · Plan: `docs/superpowers/plans/2026-12-01-stage-2-station.md` · Spec: `docs/superpowers/specs/2026-12-01-colony-core-design.md`

This document is for whoever continues the work in a fresh session.
It records what stage 2 built, what the runs showed, every decision taken on the owner's behalf, and what is still open.

## State

- All eleven tasks of the stage 2 plan are built and committed, followed by fixes from an independent final review and from tracing deaths.
- `cargo test --workspace --release`: 195 passed, 0 failed, 5 ignored. Clippy is clean.
- The 5 ignored tests:
  - three station acceptance tests that need a living station: `the_station_keeps_most_founders_alive_for_two_years`, `the_air_holds`, `nobody_fouls_the_floor_for_long`;
  - `ten_years_in_the_station`;
  - stage 1's 50-year run.
  The three station tests keep the plan's thresholds and name their reason.
- The stage 1 harness still passes all its tests, including 5-year survival. Its event history changed, though, because of brain fixes (see "Decided by the owner" and ruling 10.4). The new hash is pinned in `the_harness_has_no_infrastructure_events` (`crates/core/tests/infrastructure.rs`).

## What stage 2 built

- **The station.** `station.rs` holds a tile grid parsed from an ASCII map, rooms found by flood fill, doors, shortest paths, and legs that end where a new room begins.
- **Objects.** `object.rs` holds object types, which are catalogue data: processes, containers, need effects, wear, repair, venting into and drawing from the air. Goods lie in objects, on room floors and in the shared air, and all of it is in the conservation ledger.
- **Walking.** Acting on a thing implies walking to it, leg by leg, with `Entered` events. Food drains faster while walking (`walk_drain_factor`, catalogue).
- **Actions.**
  - `GatherFrom`, `Put`, `Take`, `RestAt`, `Relieve`, `Repair`;
  - `Operate`, which works but is not offered to brains;
  - recipes made at a machine, which need the grid up if they need power.
- **The infrastructure tick** (`infrastructure.rs`):
  - processes run in whole runs, in turn;
  - one power grid, which goes down while switched-on demand exceeds supply;
  - wear;
  - breathing from the shared air (ambient needs);
  - spoilage, rounded at random so small amounts decay too;
  - fouling by goods on the floor.
- **Needs.** Two new kinds: `ambient` (air) and `pressure` (relief: it builds as one eats and drinks). A death leaves the agent's goods and the catalogue's `body` goods on the floor.
- **The brain's view and forecast** (`brain/mod.rs`, `brain/model.rs`):
  - objects in view, bounded per type, each with walk time and path length;
  - the room's floor, the grid, and the air with how many breathe it;
  - the forecast runs machines, breathes, spoils food in hand and counts a fouled room.
- **Valuation.** `potential()` values goods that do nothing themselves (ice, hydrogen, nutrients) by what known recipes and machines in view can turn them into. Seeded routines come from the scenario; when the object a routine names is out of sight, the routine is rebound to the nearest object of the same kind.
- **Reports** (`report.rs`, CLI): `colony story` prints an agent's life history; `colony map` and `colony run --map-every` print the station as text.
- **Data:**
  - `data/station-catalogue.toml` is the station's own catalogue, so the stage 1 harness keeps `data/catalogue.toml`;
  - `scenarios/station.toml` holds the founders: 40 agents on a 40 × 24 map, generated once with a scratch script, now edited by hand;
  - new tuning values are in `data/settings.toml`.

## What the runs show

The station does not survive.
On seeds 1–3, everyone is dead within the first year:

| Seed | Thirst | Fouled rooms (reported as cause `unknown`) | Air |
|---|---|---|---|
| 1 | 23 | 17 | 0 |
| 2 | 37 | 3 | 0 |
| 3 | 32 | 8 | 0 |

- **Water is the remaining shortage.** Drinking, four hydroponics, two stem-cell farms and the electrolyser (for the air) all draw on it. The probe's ice and the recycler's water do not keep up, nor does anything bring the station's water use back down. Balancing the water economy is tuning the owner has not decided on yet.
- **"Unknown" deaths are health lost to fouled rooms:** waste and bodies on the floor, with no need empty. The world reports the first empty need as the cause, so fouling has no name of its own; giving it one would be a small reporting improvement.
- **Agents rest about 91% of the time.** Part of it is forced by the data: floor rest is 0.06 an hour (the plan's number), so an agent without a bed needs about 17 hours of rest a day, and there are 20 beds for 40 agents. The rest is resting as a default when nothing pays more. It should shrink when stage 3 adds activities agents value (exchange, work for others, talk, the belonging need), but that has to be measured, not assumed.
- **Brains still make moves worth nothing.** For example, they put goods on the floor and take them straight back, because a near-zero estimate sometimes comes out slightly positive. It makes life histories look silly.
- **Speed.** A station with 40 living agents costs about 0.3 s per simulated day, about 110 s per year. A year in which everyone dies takes 14–18 s.

## How the deaths were traced (method worth reusing)

Every survival failure so far was a defect in the brain, not a shortage in the numbers.
The method was:

1. Run the station and pick an early death.
2. Print that agent's decisions before it died: needs, holdings, the plan it chose, the objects it saw.
3. Recompute one bad decision: give a few hand-picked plans to `forecast` and `rate_between` and compare their rates with what the search chose.

The probes were throwaway integration tests; they are not committed.
They used `VecSink` decisions and the public `forecast`, `options`, `search`, `rate_between` and `expected_rate`.
The scenario path was read at run time so a modified copy could be traced.

Defects found and fixed this way, each with a test that failed first:

1. **Phantom production.** The forecast expected a machine to produce from inputs short of one whole run. A hungry agent chased paste that never came and died of thirst beside 82 units of ice. The forecast now runs whole runs in turn, with progress, as the world does.
2. **Reserves blocked eating.** Eating food one needs now counted as spending reserves (level 2), which outweighed starving (level 1). An agent at food 0.17, holding paste, would not eat. Reserves now count only what is left after the present lack is made good (`reserve_fill_net`).
3. **Holding looked better than using.** Goods in hand counted "as if used" without the relief pressure that using them builds. Eating and drinking lost against holding.
4. **Blind to time.** The forecast did not see what the world does over time (breathing, venting, spoilage, fouling). No agent could see that feeding the electrolyser keeps the air.
5. **Long plans favoured.** A plan was measured against idling for its whole length. Because needs weigh by emptiness squared, a day of rest scored ten times one rest per minute. Each step is now measured against idling for that step, in search and when routines learn.

## Decided by the owner during stage 2

- **Ownership is recorded, not enforced (spec section 5).** Owning a thing and having access to it are different. Anyone present can use or take from any object. `World::has_access` still says whose it is, for stage 3 (noticing, scruples, retaliation) and for locks later. The plan's "access follows ownership" was wrong; it has been undone.
- **Gaps in what the brain can foresee are defects and get fixed, generally.** The principle: whatever the world does to an agent over time, from things the agent can see, the forecast should do too. New mechanics must extend `pass_time` in `brain/model.rs` (or its successor) when they act over time.
- **Do not trade simulation quality for speed.** Speed work must keep results equal; the forecast-against-world tests check that.

## Rulings (Claude's calls, each with what it costs if wrong)

**Before Task 1**
- New setting keys also go into the frozen settings fixture: the fixture differs from its stage 1 text.
- Every stage 1 signature is kept and new functions are added beside them (`advance_walking`, `standing_units`, `feedback_steps`): two entry points per function.
- There is no `walk_food_factor` setting, only `NeedDef.walk_drain_factor`: none.
- Legs are timed from the start of the walk, so a whole walk takes `walk_minutes(path length)`: none.

**Tasks 1–5**
- 1: The plan's path length of 12 is really 10: none.
- 3: Walks implied by an action are not saved into routines: routines would replay walks.
- 4.1: Legality does not require an object to be in view: a brain could act on an object it was not shown.
- 4.2: The new outcome `Left` reports how much was set down: one extra variant.
- 4.3: "The bed is empty afterwards" is checked by finishing a rest directly: none.
- 5.1: A machine waiting for a down grid reports `NoPower`; wear applies to what ran or was in use: a machine switched on but idle does not wear.
- 5.2: An object remembers why it stopped, so a stop is reported once: none.
- 5.3: A room's power switch is at its nearest reachable door: agents may walk to a different door.
- 5.4: Repair is legal only below full condition and only if the type names repair goods: none.

**Task 6**
- 6.1: Spoilage rounds at random: more draws on the one random generator.
- 6.2: Breathing keeps a remainder: none.
- 6.3: A death is noticed at the agent's next wake-up, and rest can no longer undo it: deaths are dated late by up to one action.
- 6.4: Relief starts at start_fill and costs health when empty; a toilet needs room for the whole amount: a full toilet sends agents to the floor.

**Task 7**
- 7.1: Safe processes draw no random numbers, tested by comparing the generator: none.
- 7.2: A recipe's power only requires the grid to be up; it adds no load: crafting never takes the grid down.
- 7.3: A crafter occupies the machine, which wears it: none.

**Task 8**
- 8.1: The bounded-view test uses 25 objects, because the fixture map has 25 floor tiles: none.
- 8.2: The forecast keeps the floor of the room the agent started in: a forecast put-on-floor after a walk lands on the wrong floor.

**Task 9**
- 9.1: A good that meets a need itself counts as itself in `potential()`: plants are not valued as future meals.
- 9.2: The partner limit applies only to the first conversion step: deep chains are valued a little high.
- 9.3: `ObjectView.tiles` (path length) decides what is nearest: one extra field.
- 9.4: The brain learns object kinds so it can rebind routines: routines drift to whichever object of a kind is nearest.
- 9.5: Routine steps also allow `take`, `rest` and `relieve = ""`: none.
- 9.6: These tests live in `tests/brain_station.rs`: none.

**Task 10**
- 10.1: The station has its own catalogue, named by the scenario: two catalogues to keep in step.
- 10.2: A body's goods are catalogue data (`body = [...]`): none.
- 10.3: The forecast runs machines in whole runs: none known.
- 10.4: The brain counts reserves net of present need. Stage 1 histories changed; the owner should confirm. Cost if reverted: starving agents again ignore the food they hold.
- 10.5: Speed work keeps results equal (Arc-shared object views settled when read; serde's `rc` feature): none.
- 10.6: Goods in hand are valued including the pressure using them builds: none known.
- 10.7: Data values differ from the plan where its arithmetic cannot work:
  - water fills 1.0 per unit;
  - air 0.2 oxygen per agent a day;
  - hydroponics make 4 plants and 0.5 oxygen per run;
  - the probe makes 240-minute trips and brings 40 ice;
  - paste fills 0.5 food;
  - shelves hold 200;
  - a full relief makes 1.5 waste;
  - the dispenser starts with 600 waste;
  - the electrolyser's hydrogen tank holds 400.

  Cost: the economy is a first guess.
- 10.8: Works, commons and dormitory machines belong to nobody; an "eat from a shelf" routine was added: different access patterns.
- 10.9: Acceptance tests that need a living station are ignored with their reason. The "people use the station" check covers the run, not a year, and needs at least half of the object types used, not all. "Random brains fare worse" compares 60 days. Cost: the plan's acceptance is not met in stage 2.

**Task 11**
- 11.1: A life history needs each object's kind (`colony story --scenario`): one more argument.
- 11.2: A walk reads "walk to (x, y), N min": none.
- 11.3: Histories say "consume water", not "drink": none.

**Final review**
- F.1: Grid demand counts only machines that want to run; machines that supply power or need none keep running in a blackout. This follows the plan's steps over its review note. Cost: a blackout does not stop taps.
- F.2: The stage 1 history change stands; it needs the owner's sign-off.
- F.3: Per-step plan rates replace whole-plan rates (defect 5 above). Stage 1 histories changed again; stage 1 acceptance passes. Cost if wrong: brains prefer shorter plans than the stage 1 design intended.

## Deferred minors (from the final review)

- Two machines drawing from the air in the same tick can overdraw it. Latent: the data has one generator.
- `Simulation::load` does not check `next_process`, floor room IDs, positions against the map, or the walk state in a plan. Only damaged saves are affected.
- An agent standing on a door keeps its previous room, so floor actions, deaths and fouling use that room.
- A death mid-walk leaves a `Started(Move)` with no `Finished`.
- Some scenario contents are not checked: amounts above capacity, hopper goods no process takes, duplicate `[[room]]` entries, a `fed_by` that names itself.
- The CLI resolves `catalogue = ...` against the working directory, not the scenario's folder.
- `GatherFrom` needs condition above 0 but `Take` does not, so a worn-out machine's output waits for repair.

## Open points of the stage 2 plan, as they stand now

1. **Paying for air moved to stage 3.** The air now holds without it, because agents who see the air falling feed the electrolyser. The isolated payment experiment is still owed.
2. **Agents do not maintain or switch machines.** `Repair` is offered but brains do not value condition, and `Operate` is not offered. Wear is slow, so over decades machines would fail.
3. Acting on a thing implies walking to it.
4. The probe brings ice, ore and rare earth in turn.
5. Founders know the nearest two objects of each kind they can reach.
6. Routines are seeded by the scenario.

## Suggested next steps

1. **The owner reviews and merges `stage-2`**, or asks for changes. Two brain changes alter stage 1 histories and need explicit sign-off (10.4 and F.3).
2. **Decide how to balance the station's water** before trusting any stage 3 measurement on it. Options:
   - more probe trips or more probes;
   - a recycler that is fed;
   - lower water use by farms;
   - a lower drink drain.
3. **Stage 3 (exchange and simple agreements)** starts with the isolated air-payment experiment, as the plan moved it there. Ownership now matters only through other agents, so noticing and retaliation are what make it mean anything.
4. **Watch the rest share and the near-zero moves** as new activities arrive. If they persist, look at how the brain treats near-zero estimates and the floor rest numbers.
