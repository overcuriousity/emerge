# Roadmap: deferred from the first version

Things the concept wants that the first version (headless core) leaves out.
Each entry names what has to exist in the world for it to emerge; nothing comes out of thin air.

## Neural brains (next project after the core)

The brain the project is aimed at (spec section 1): every agent decides through a network that keeps learning over its life. It is measured against the same scenario as the readable brain: an agent that sets up a toilet for paid use, keeps it up and is used or passed over as suits the others.

The owner wants this explored. The core is built with a brain socket so that it needs no rewrite.

- Every agent gets a small neural network that picks among its candidate options.
- Blank networks learn too slowly to survive, so brains start pre-trained by imitating the readable brain's recorded decisions, then keep learning from their own experience.
- Brains can be saved, exported and imported: transplanted into other agents or worlds, kept as a gallery of notable minds, or used to seed a scenario.
- With kinship, children inherit a mutated copy of a parent's brain, so selection acts on minds.
- Mixed populations of readable and neural brains allow a side-by-side comparison.
- The tile grid and step-by-step movement mode let a brain also be trained on movement.
- A possible middle step: keep search and routines, and let a small network learn only the valuation of situations.
- Judging whether an agreement paid off. The readable brain's measure in stage 3 is crude: whether the agent got better off while the agreement ran, which cannot tell a good deal from a good week. A learned valuation is the natural place for a better one.
- Known difficulties to plan for: slow learning, instability when all agents learn at once, and decisions whose reasons cannot be read.

## Needs, actions and services

- **Healing.** Needs: injury and illness (injury already exists in v1). Requires medical knowledge, a heal action, and optionally resources (supplies made from parts or other goods). Leads to doctors and clinics.
- **Body parts.** Health per body part, with injuries that disable specific abilities, as in Dwarf Fortress and RimWorld.
- **Arts.** Making and experiencing art, as a way to meet mastery and novelty.
- **Mastery and novelty.** Self-actualisation needs; novelty counters boredom.
- **Companionship and intimacy.** A need that another agent can satisfy as a paid service. Leads to prostitution, among other things.
- **Information network.** An "internet" equivalent: infrastructure that someone builds, operates and charges for, which spreads prices, news and knowledge faster and more accurately than rumour.
- **Status.** Standing in the eyes of others, in addition to comfort.
- **Agreements at a distance.** Once networks exist, agreements no longer need both parties in the same place; someone could run a job board on a network.

## Life cycle

- Ageing, households, kinship and inheritance. In v1, dead agents are replaced by immigrants.

## Organisation

- Groups above the individual: crews, companies, factions.
- Managers: agents paid to arrange other contracts.
- Police and taxes arising from protection.

## World

- Shocks: crop failure, accidents, deposits that run out.
- Fire, which burns oxygen.
- Nature layer: hydroponics and station biospheres as small ecosystems that can fail. Animals as a food source.
- A larger catalogue: more foods, tools, weapons and furniture; storage that locks, heats or cools.
- Crewed trips to the mining sites.
- A few thousand agents.
- **Far ahead: more stations.** Each station is its own market, with trade between them, as Victoria 3 shows. For now the whole economy is inside one station.

## Starting scenarios (later item)

- Seeding is a property of the starting scenario, never of the core. A scenario sets only starting resources, the station at the start, the deposits available and what the agents know beforehand; it never changes the rules of the world or what a kind of item is (spec section 5b).
- The first version has one scenario: founders who know how to survive.
- Later scenarios can seed more, for example a stranded SpaceX Mars mission whose crew arrives with specific knowledge and equipment. Skills and roles are not handed out: they come from what the crew then does.
- Once neural brains exist, a scenario can also import trained brains.

## Product

- Server that keeps ticking, persistent world state, unbounded run time (v1 is tested over about 50 simulated years).
- Live browser viewer: the replay viewer of stage 3c fed by a server that runs the simulation in real time at a speed that can be set; map overview, follow-an-agent view, chronicle (spec section 12a).
- Optional player nudges.

## Carried over from stage 3

What stage 3 found wrong and left, and what it did not measure, is listed in `docs/superpowers/stage-3-findings.md` ("Known to be wrong or unexplained, and left"). Stage 3b takes up the world-side items; the brain-side items stand until the brain is replaced or a run shows they matter.

## Carried over from the stage 1 review (minor)

- A quantity of infinity in a data file becomes zero; a positive quantity that rounds to zero is accepted.
- The catalogue accepts a good that fills a reserve need.
- "Alive" and dissatisfaction in the run summary can be up to one action stale; a death is recorded at the agent's next wake-up.
- A brain gets no feedback when its agent dies.
- A plan cut short can be credited to the wrong routine.
- Every readable brain stores its own copy of the catalogue and settings.
- After a resume, time spent on actions already in progress is not counted in the summary.
- A failed event-file write is reported only after the run.
- A source that starts above its cap is clamped silently; crafting can exceed carry capacity.
- Goods accounting is checked at the end of a run, not at intervals.
- Agents rest about 20 hours a day when they have nothing else to do. Leisure and higher needs will change that.
