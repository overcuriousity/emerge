# Colony

A headless simulation of a space colony in which every inhabitant is an individual agent with its own needs, property, skills and decisions.
Nothing an agent does for a living is scripted: the code contains only primitive actions, and occupations are meant to emerge from them.
This repository holds stages 1 to 3: the brain socket, valuation and the first brain (stage 1, 20 agents and no space); the station (stage 2), a tile grid of rooms, machines that run by themselves, and shared air and power; and what goes on between people (stage 3): whose a thing is, giving, attacking, watching, talking, knowledge, agreements, trust, offers, and a reporting layer that reads a run for what people live from and whether a good serves as money.

**Where it stands (Dec 2, 2026).** The station does not yet keep its people alive: in the last measurement the last of twenty founders died between day 80 and day 90, of thirst. So stage 3's question, whether occupations and a medium of exchange emerge, is not answered. The next stage (3b) proves and tunes the world with scripted agents before any brain is judged against it. See the stage 3 findings.

- Design: `docs/superpowers/specs/2026-12-01-colony-core-design.md`
- What is deferred: `docs/roadmap.md`
- Stage 3 findings and handover: `docs/superpowers/stage-3-findings.md` (stage 2: `docs/superpowers/stage-2-findings.md`)
- Every ruling and measurement of stage 3 as it was made: `docs/superpowers/stage-3-ledger.md`
- Plans: `docs/superpowers/plans/2026-12-01-stage-1-brain-and-valuation.md`, `docs/superpowers/plans/2026-12-01-stage-2-station.md`, `docs/superpowers/plans/2026-12-01-stage-3-exchange.md`

## Run

```sh
cargo run --release -p colony -- run --seed 1 --days 365                                # stage 1 harness
cargo run --release -p colony -- run --scenario scenarios/station.toml --days 30        # the station
cargo run --release -p colony -- report --events events.jsonl --scenario scenarios/station.toml --chronicle
cargo run --release -p colony -- sweep --scenario scenarios/station.toml --days 30 --seeds 1-4 --out sweep.jsonl
```

A simulated day of the station takes roughly 20 to 60 seconds on one core, depending on the machine, the seed and how many are alive.

Options of `colony run`:

| Option | Default | Meaning |
| --- | --- | --- |
| `--seed N` | 1 | The same seed gives the same history. |
| `--days N` | 365 | Days to simulate, counted from the start or from where a resumed run left off. |
| `--brain readable\|random` | readable | Which brain the agents get. `random` is the baseline. |
| `--settings`, `--scenario` | the files below | Data files to load. |
| `--catalogue` | the one the scenario names, else `data/catalogue.toml` | The catalogue to load. |
| `--events FILE` | none | Write every event, one JSON object per line. |
| `--decisions FILE` | none | Write every decision: what the brain saw, its options, its choice. |
| `--save FILE` | none | Save the whole state when the run ends. |
| `--resume FILE` | none | Continue from a saved state. |
| `--thresholds FILE` | `data/thresholds.toml` | What the report counts as roles, money and a living population. |

`colony run` ends with a summary, the state of the world (what people hold, how full their needs are, the air, the grid, the worst machine) and the report: what people live from, what is passed on, exchanges and their ratios, deaths, terms kept and broken.

`colony report --events FILE --scenario FILE [--catalogue FILE] [--thresholds FILE] [--chronicle]` makes the same report from an event file; `--chronicle` adds one line per death, agreement, broken term, grid failure and arrival.

`colony sweep --scenario FILE --days N --seeds A-B [--set key=v1,v2,...]... [--settings FILE] [--thresholds FILE] [--jobs J] [--out FILE]` runs every combination of the values given on every seed, side by side, and writes one line of JSON per run in run order: the settings changed, the seed, the report, the event hash, the seconds, or an error. It says when each run is done, and ends with a table of how many seeds said yes to roles, money and population. The thresholds shipped are placeholders: the owner sets them once a colony lives long enough to be read.

A problem with a data file is reported with the file, the entry and the key, and the program exits with status 2.

## Data files

| File | Holds |
| --- | --- |
| `data/settings.toml` | Every tuning value. None are constants in the code. |
| `data/catalogue.toml` | Needs, goods and recipes of the stage 1 harness. Adding a type means editing a catalogue. |
| `data/station-catalogue.toml` | The station's catalogue: the stage 1 types plus air, relief, the station goods, recipes made at machines, and every kind of machine and furniture. |
| `scenarios/harness.toml` | Stage 1: the starting population, what each agent owns and knows, and the sources that refill by themselves. |
| `scenarios/station.toml` | "Founders who know how to survive": 20 agents, the map, rooms and owners (the air machine and the generator are agent 6's, the panels agent 7's), machines, stocks, the routines the founders know, the contributions agreed for air and power, and who may come later. |
| `scenarios/air.toml` | The isolated experiment on paying for air: twelve agents, one owner of the air machine, eleven contributions. |
| `data/thresholds.toml` | What the report counts as roles, money and a living population. Placeholders. |

The two catalogues are separate because the harness has no air, no rooms and no beds: the station's needs would kill its agents.
A scenario names the catalogue it is written for (`catalogue = ...`); the command line loads that one unless `--catalogue` is given.

## Watching a run

```sh
cargo run --release -p colony -- run --scenario scenarios/station.toml --days 8 --events ev.jsonl --save s.json
cargo run --release -p colony -- story --events ev.jsonl --agent 5 --from-day 7
cargo run --release -p colony -- map --resume s.json
```

`colony story` prints one agent's life from an event file, one line per action, with runs of the same action folded together (`--from-day`, `--to-day`, `--scenario` to name the objects).
`colony map` prints the station of a saved run; `colony run --map-every DAYS` prints it during a run.

Agent 5, an owner, on day 7 of seed 1:

```
day 7 05:52  walk to (17, 1), 1 min
day 7 05:53  take 1.8 plants from shelf
day 7 05:54  consume water
day 7 05:57  relieve oneself on the floor
day 7 06:02  take 0.0 meat from shelf
day 7 06:03  consume paste
day 7 06:10  take 2.8 waste from the floor
day 7 06:11  make cook
day 7 06:41  put 2.2 paste on the floor
day 7 06:42  take 2.2 paste from the floor
day 7 06:43  take 0.5 waste from the floor
day 7 06:44  walk to (16, 1), 1 min
day 7 06:45  rest in bed 480 min x2
day 7 22:45  consume water
day 7 22:48  relieve oneself on the floor
day 7 22:53  put 4 water on the floor
```

The station on day 8:

```
day 8
########################################
#@L#@L#@L#@L#BL#BL#BL#BL#BL#@L#BL#BL####
#..#..#..#..#..#..#..#..#..#..#..#..####
#..#..#..#..#..#..#..#..#..#..#..#..####
#..#..#..#..#..#..#..#..#..#..#..#..####
#D##D##D##D##D##D##D##D##D##D##D##D#####
#......................................#
#......................................#
####D##########D###########D#######D####
#........#............#.........#......#
#.5.O.O..#.E.G.R.M.W.F#.H.H.H.H.#B@@B..#
#........#............#.........#......#
#.......6#............#.........#BBBB..#
#........#............#.........#......#
#.2@A2..*#.........4..#.T.T.....#......#
#........#............#.........#......#
#.......L#............#.........#......#
#........#............#.........#......#
#.......L#............#.........#......#
#........#............#.........#......#
#.......L#............#.........#......#
#........#.SSSSSS.....#.........#......#
#........#............#.........#......#
########################################
S  solar_panel
E  electrolyser
G  generator
H  hydroponics
T  stem_cell_farm
P  paste_dispenser
R  recycler
M  mining_probe
W  workbench
F  fabricator
B  bed
A  seat
O  toilet
L  shelf
@  one agent, 2-9  several on one tile, #  wall, .  floor, D  door
```

Some of what the story shows is the brain at its weakest: goods put on the floor and taken straight back, because the estimate of a move worth nothing comes out a little above nothing.

## Test

```sh
cargo test --release
cargo test --release -- --ignored   # adds the 50-year run, the measurements and the tracing harness; hours
```

The whole suite takes about an hour: a simulated day of the station costs about half a minute, and several tests run days of it.
`crates/core/tests/probe.rs` is the tracing harness stage 3's deaths were traced with: ignored tests that print and assert nothing.

Use `--release`: the acceptance tests simulate several years and are very slow otherwise.

## Measured

### Stage 3: the station with people who deal with one another

Shipped station, twenty founders, seeds 1 to 3. Founders alive by day, after the last fix of the stage:

| seed | day 10 | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 20 | 19 | 18 | 15 | 12 | 11 | 10 | 3 | 0 |
| 2 | 20 | 20 | 20 | 8 | 5 | 4 | 2 | 1 | 1 |
| 3 | 20 | 20 | 20 | 19 | 7 | 5 | 4 | 4 | 3 |

Every founder who died, died of thirst. The stored water lasts to about day 30 to 40; after that ice is fetched from the probe and melted too slowly for twenty. At the start of the stage's tracing the same station (then with forty founders) was dead by day 20 to 30, of the air.

Nine defects were traced and fixed on the way; the findings list them. Most were in the readable brain: an error of estimate that turned a loss into a gain, a forecast that did not see a switch reach the grid, a valuation in which more in hand could be worse, routines ranked by a stale number, a search in which many ways of resting crowded out melting ice. Three were in the world and what agents are shown of it, the same one three times over: people did not know of the common store.

Skill (the owner's ruling: becoming good at something pays). On the physics alone, six crafts a day for ninety days: one who only cooks makes 1.97 meals a craft, one who both cooks and melts 1.52. Before, skill only made a craft fail less often and never faded, and the gain was under five percent.

Speed. Ten days of seed 1 take 251 s on a quiet core of the build machine (Xeon 2.1 GHz): 22,389 decisions at 11 ms. A day late in a run costs more per decision (26 ms on day 24), and seeds differ by a factor of two. On a Ryzen 5 7600, day 1 takes 18.5 s. The search's own forecasts are 93 percent of the time: an agent weighs about a hundred options a decision, several steps deep. Nothing was found that makes it faster and leaves the results as they are. A simulated year is hours; the plan's ten-year sweeps were not run.

### Stage 3, Task 10: does paying for air hold?

`scenarios/air.toml`: twelve agents, food and water for years on a common shelf, one air machine
and its panel owned by agent 0, five days of oxygen, and eleven agreements "a quarter of a unit of
water a day to agent 0, nothing owed in return". Run with
`cargo test --release --test air_experiment -- --ignored --nocapture` (seeds 1 to 5, two years).

The rule for judging it was fixed before the run: contributions hold if on at least 4 of 5 seeds
the share kept in year 2 is at least 0.5 and nobody died of the air.

**By that rule they do not hold. But the run does not answer the question it was built for:**
nobody lives to year 2, and they do not die of unpaid contributions.

| seed | alive after year 1 | contributions kept / broken (share kept) | deaths | attacks |
|---|---|---|---|---|
| 1 | 0 of 12 | 122 / 47 (0.72) | air 12 | 102 |
| 2 | 0 of 12 | 63 / 21 (0.75) | air 12 | 47 |
| 3 | 0 of 12 | 59 / 12 (0.83) | hunger 11, thirst 1 | 116 |
| 4 | 0 of 12 | 46 / 12 (0.79) | air 12 | 45 |
| 5 | 0 of 12 | 48 / 13 (0.79) | air 11, killed 1 | 93 |

Measured: the table. From the number of contributions that fell due, the colonies lasted roughly 5
to 15 days (inferred, not counted). While they lived, 72 to 83 percent of what was owed was given.
Trust in the worst and the best payer could not be compared: nobody was left to hold it.

What was traced (seed 1, one commit later, with belonging and security in the catalogue; same
outcome): the machine got no water for two days, and on day 3 one agent switched the solar panel
off as a random experiment. It stayed off for two and a half days, the machine could not run, and
the oxygen was gone on day 5. In the last hours several agents switch the panel and the machine on
and off; it is too late. On seed 3 it is the same over twelve days, with the machine switched on
and off by six different agents. So the cause is that the machine is not kept running, by its
owner or anyone: a switch thrown at random is not thrown back until the air is nearly gone (the
brain looks eight hours ahead, `foresight_minutes`), and the owner feeds the machine rarely.
Whether people would go on paying an owner who does keep the air is still open.

**A defect found by this run, and fixed before the numbers above.** In the first run all twelve
were killed by one another within weeks on every seed (75 to 89 attacks). Traced: the search
multiplied each estimate by (1 + error); for an agent of IQ 74 the error is below -1 about one time
in 25, which turned the sign, so the worst option on the list (an attack, weighed at its harm) came
out best. The error now misjudges how much, never whether (`noise_keeps_sign`; off in the frozen
test settings, whose stage 1 history is pinned). It had been there since stage 1 and will have
coloured stage 2's runs too: goods set down for nothing, switches thrown for nothing.

### Stage 3, Task 1: the station's water, and why the founders still die

Status: Task 1's stop rule was reached and put to the owner (Dec 2, 2026). The thresholds are unchanged and not met; the three survival tests are ignored until Task 11 tests survival again. The owner decided:
- a routine never tried is not ranked by its prior and fades after `untried_routine_days` unused; nothing is kept for good, since knowledge can die out;
- the probe stays common and stays fragile: that a broken probe kills everyone is to be prevented by the agents, not by the data; the electrolyser can be damaged by a run in the same way;
- waste on the floor is unpleasant but no longer deadly (`fouls` 0.5 to 0.002); a body still fouls a room.

**The water budget** (test `the_water_budget_closes`, pure arithmetic over the shipped files).
Per day, 40 founders drink 40 water; four hydroponics at 6 runs use 24; two stem-cell farms at 3 runs use 12; the probe burns 12 hydrogen, which is 12 water through the electrolyser: 88.
The probe made 6 trips a day, every third for ice: 80 ice. That did not close.
The probe now flies ice, ore, ice, rare earth (ice on two trips of four): 120 ice a day against 88, a margin of 36%.
Farm water per run was not changed.

**Hydrogen leaks** (decided by the owner): a twentieth of it per day, wherever it is, as a general mechanism (`leak_per_day` on any good). The electrolyser's tank is back to 40.

**The owner's reading, checked.** With the tank at 400 and no leak (stage 2), the electrolyser on seeds 1 to 3 stopped 100 times in 40 days, every time for want of water and never on a full tank; the deaths of thirst did not follow a stop.
With the tank at 40 and the leak, it stops on a full tank often (136 of 148 stops): hydrogen must be carried to the probe, and until a routine for that was seeded nobody did.
So the reading was not what happened in stage 2, and it is what happens now.

**Traced deaths** (seed 1; method of the stage 2 findings). Brain defects, each fixed with a test that failed first:

1. *Phantom water.* An agent dying of thirst a minute from a shelf holding 108 water rated taking some at nothing. It carried 3.6 hydrogen, which counted as 46 water (the probe turns 2 hydrogen into 40 ice, a melt turns ice into water), so its thirst was already "filled" on paper. Then the same with waste counted as water by way of the recycler, which hid the worth of fetching ice.
   What goods in hand could become is now counted in tiers by how many steps from use it is: each tier only for what the nearer ones leave unmet, at `chain_discount` per step; a machine's process counts as three steps (put in, run, collect).
2. *Forgotten routines.* After a week no founder still knew the routines the scenario gave it: sixteen one-step plans it had happened to finish each remembered a higher rate than a routine never yet needed. A routine never tried is no longer ranked on its prior against routines ranked on what they earned; it fades if left unused for 90 days, and once tried it competes like any other.

Seeded routines added (scenario data): fetch ice and melt it, for everyone; refuel the probe with the electrolyser's hydrogen; carry waste from the floor to the recycler.

**Where that leaves the station** (seeds 1 to 3, 40 founders, measured):

| | Before | After the fixes above |
| --- | --- | --- |
| First death | day 6 to 10 | day 60 to 75 |
| All dead by | day 30 | day 90 to 150 |
| Deaths by cause | thirst | thirst, after the probe stopped |

The founders do not live two years. What still kills, each shown by switching it off in a scratch run (not in the shipped data):

- **The probe clogs.** It flies its loads in turn and stops when any output is full. Ore comes at 9 a day and nothing uses it, so its buffer (120) fills within two weeks of flying and no more ice comes (seed 3, day 45 to 75).
- **The probe wears out.** A trip damages it with chance 0.05 by 0.1, so it is worn out after about 35 days of flying (seeds 1 and 2, day 60 to 90). Nobody repairs it: no agent values the condition of a machine, least of all one that is nobody's.
- **Fouled rooms.** With the probe never clogged or damaged, water is solved (ice piles up to 3,000) and all 40 live for two months; then 109 of 119 deaths within 150 days are from waste on the floors, which nobody clears. A traced agent (seed 3, agent 29, day 54) died with every need met, resting in a fouled room: health is not valued, and what one step does for later steps (a cleaner room) is not credited, since each step is measured against idling for that step.
- With fouling, damage and clogging all switched off, 34 to 37 of 40 are alive after a year; the rest died of hunger (10) and thirst (4), not yet traced.

**After the owner's decisions** (measured, seeds 1 to 3, 200 days): everyone is dead by day 40, the first at day 15 to 25, of thirst and then of the air. The cause was traced: on seed 1 the refuel routine was tried by 31 of 40 founders within three days, at a time when it earned little, and then stood on what it had earned; by day 10 nobody knew it any more, the probe ran out of hydrogen with 20 to 40 units waiting in the electrolyser, and the ice stopped. A memory of 16 routines ranked by gain per minute keeps one-step plans and drops a nine-hour routine. This is the rule as decided, and its result is worse than keeping given routines for good (first death at day 60 to 75). What would change it is for the owner: a larger `max_routines`, not remembering one-step plans as routines, or forgetting by disuse instead of by rate.

The numbers before that paragraph were measured before the owner's decisions (with lethal waste and an electrolyser that only wears). Why nobody prevents the probe's failure: the brain looks one to five steps ahead and measures each step against idling for that step, so a failure weeks away is in no forecast; its standing is its needs and the goods in hand, so a machine's condition counts for nothing and a repair for less; and those who could learn that the probe broke and people died are dead. Task 7 adds wear to the forecast and a worth for machines one owns. The common probe is expected to stay neglected.

**Speed.** With the founders alive, a simulated day of 40 agents cost 3.4 s: they hold more kinds of goods, so there is far more to consider at each decision than in stage 2's dying station. Three changes that leave every event hash equal brought it to about 1.7 s: the idle baseline is shared by sibling steps of the search, use values are worked out once per state, and routes are remembered within one search.

### Stage 2: the station

On the development machine, `scenarios/station.toml`, 40 agents with readable brains, seed 1:

| Simulated | Wall clock | Alive at the end |
| --- | --- | --- |
| 1 year, seeds 1 / 2 / 3 | 15 s / 18 s / 14 s | 0 of 40 (all dead within about 25 days) |
| 9 days, all 40 alive | 2.7 s | 40 of 40 |

The yearly times are short only because everyone is dead within a month.
A station with 40 living agents costs about 0.3 s per simulated day, so about 110 s per year.

**The station does not survive yet.** What the traces showed, in the order it was found and fixed:

1. The brain could not foresee anything the world does over time: the air being breathed, machines venting into it, food spoiling in hand, a fouled room.
   So no agent could see that feeding the electrolyser keeps the air, and agents relieved themselves on the floor freely.
   The forecast now does all four, from what the observation shows (the air, how many breathe, the floor of the room).
2. A plan was measured against idling for its whole length.
   Since unmet needs weigh by their emptiness squared, a day of rest looked ten times better per minute than one rest, and agents slept through thirst and through the air running out.
   Each step is now measured against idling for that step, both when searching and when a routine learns what it earned.
3. With those fixed, agents feed the electrolyser every day, but it stood still because its hydrogen tank (40 units) was full; the tank now holds 400.
   On seeds 1 and 2 nobody died of the air any more; on seed 3, 21 of 40 still did.
4. The engine locked owned objects, so agents without property could not use a farm or take from a private shelf.
   The spec says the engine records ownership but does not protect it: owning a thing and being able to reach it are different.
   Now anyone present can use or take from any object; ownership is kept for later stages to act on (noticing, scruples, retaliation, locks).
   Since then nobody dies of the air on seeds 1 to 3.

What kills them now is thirst, and rooms fouled by waste and bodies (reported as an unknown cause).
Water is the next shortage: the drinking, the farms and now the air all draw on it, and the ice from the probe and the water from the recycler do not keep up.
Balancing the station's water is tuning for the owner.

Agents still rest about 94% of the time.
Part of it is the plan's floor rest (0.06 an hour, so about 17 hours of rest a day without a bed, and there are 20 beds for 40 agents).

Five defects of the brain were found by tracing deaths and are fixed, each with a test:
- the forecast expected machines to produce from inputs short of one whole run;
- eating food one needs now counted as spending reserves, which outweighed starving;
- goods in hand counted as if used without the relief pressure using them builds;
- the forecast did not see what time does (above, 1);
- long plans were favoured by their length (above, 2).

### Stage 1: the harness

On the development machine, 20 agents with readable brains, seed 1:

| Simulated | Wall clock | Alive at the end |
| --- | --- | --- |
| 1 year | 2.9 s | 20 of 20 |
| 5 years | 15 s | 20 of 20 |
| 50 years | 150 s | 20 of 20 |

An agent takes about 27 actions a day: a few drinks, two or three meals, some fetching and cooking, and long rests.
With random brains all 20 agents are dead within the first year.

## Layout

| Path | Responsibility |
| --- | --- |
| `crates/core/src/units.rs` | Exact quantities, time, IDs |
| `crates/core/src/data.rs` | Loading and checking the three data files |
| `crates/core/src/needs.rs` | Need levels and health |
| `crates/core/src/world.rs` | Agents, sources, the station's objects, floors and air, and the goods ledger |
| `crates/core/src/station.rs` | The tile grid: rooms, doors, paths and legs |
| `crates/core/src/object.rs` | Object types from the catalogue, and the objects placed in the station |
| `crates/core/src/infrastructure.rs` | The tick: machines, the power grid, wear, breathing, spoilage, fouling |
| `crates/core/src/action.rs` | The primitive actions: what is possible and what each does |
| `crates/core/src/brain/mod.rs` | The brain socket and the brains that fit it |
| `crates/core/src/brain/valuation.rs` | How an agent values its situation and its goods, including what goods can become |
| `crates/core/src/brain/model.rs` | What a brain expects an action to do, walks and machines included |
| `crates/core/src/brain/readable.rs` | The first brain: short search, routines, habit, experimenting |
| `crates/core/src/sim.rs` | The run loop (agents' wake-ups, walking leg by leg, infrastructure ticks), saving and loading |
| `crates/core/src/event.rs`, `summary.rs` | Events, the decision log and run totals |
| `crates/cli` | The `colony` command |
