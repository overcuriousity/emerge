# Colony

A headless simulation of a space colony in which every inhabitant is an individual agent with its own needs, property, skills and decisions.
Nothing an agent does for a living is scripted: the code contains only primitive actions, and occupations are meant to emerge from them.
This repository currently holds stage 1 of five: the brain socket, valuation and the first brain, tested with 20 agents and no space.

- Design: `docs/superpowers/specs/2026-12-01-colony-core-design.md`
- What is deferred: `docs/roadmap.md`
- Plan for this stage: `docs/superpowers/plans/2026-12-01-stage-1-brain-and-valuation.md`

## Run

```sh
cargo run --release -p colony -- run --seed 1 --days 365
```

Options of `colony run`:

| Option | Default | Meaning |
| --- | --- | --- |
| `--seed N` | 1 | The same seed gives the same history. |
| `--days N` | 365 | Days to simulate, counted from the start or from where a resumed run left off. |
| `--brain readable\|random` | readable | Which brain the agents get. `random` is the baseline. |
| `--settings`, `--catalogue`, `--scenario` | the files below | Data files to load. |
| `--events FILE` | none | Write every event, one JSON object per line. |
| `--decisions FILE` | none | Write every decision: what the brain saw, its options, its choice. |
| `--save FILE` | none | Save the whole state when the run ends. |
| `--resume FILE` | none | Continue from a saved state. |

A problem with a data file is reported with the file, the entry and the key, and the program exits with status 2.

## Data files

| File | Holds |
| --- | --- |
| `data/settings.toml` | Every tuning value. None are constants in the code. |
| `data/catalogue.toml` | Needs, goods and recipes. Adding a type means editing this file. |
| `scenarios/harness.toml` | The starting population, what each agent owns and knows, and the sources. |

In this stage water and plants come from sources that refill by themselves.
They stand in for the machines, the mining probe and the shared systems of stage 2.

## Test

```sh
cargo test --release
cargo test --release -- --ignored   # adds the 50-year run, a few minutes
```

Use `--release`: the acceptance tests simulate several years and are very slow otherwise.

## Measured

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
| `crates/core/src/world.rs` | Agents, sources and the goods ledger |
| `crates/core/src/action.rs` | The primitive actions: what is possible and what each does |
| `crates/core/src/brain/mod.rs` | The brain socket and the brains that fit it |
| `crates/core/src/brain/valuation.rs` | How an agent values its situation and its goods |
| `crates/core/src/brain/model.rs` | What a brain expects an action to do |
| `crates/core/src/brain/readable.rs` | The first brain: short search, routines, habit, experimenting |
| `crates/core/src/sim.rs` | The run loop, saving and loading |
| `crates/core/src/event.rs`, `summary.rs` | Events, the decision log and run totals |
| `crates/cli` | The `colony` command |
