# Colony core: design for the first version

Dec 1, 2026 · Status: approved by the owner on Dec 1, 2026, after an item-by-item review and an independent review

This document covers the first version only: a headless simulation core.
The server, persistence over months and the browser viewer are later projects (see `docs/roadmap.md`).

Each decision is marked **(decided)** if the owner made it, or **(Claude's call)** if Claude filled it in.
Claude's calls are open to correction.

## 1. Intent

A space station in which every inhabitant is an individual agent, and in which occupations, businesses, crime, protection, money and banking are not scripted.
They arise from agents pursuing needs with scarce resources.
The project is personal and has no commercial goal; the appeal is watching emergence, in the end as an "aquarium" of people going about their lives.

**What it is, in one sentence (decided, Dec 2).** A colony simulation in the manner of RimWorld, with two differences: nobody plays it, and nobody scripts it. Every agent acts and decides by itself, through a brain that learns and changes over its life (in the end a neural network), with no human intervention, inside a small closed world: one space station.

**The scenario the design is measured against (decided, Dec 2).** It must be possible, through behaviour that emerged or was learnt and through nothing written for the purpose, that an agent who has grown wealthy enough to buy a toilet, or skilled enough at making toilets to do it well, sets one up for everyone's use as a business. The toilet earns by paid use. It costs: parts to keep it in repair, and the work of cleaning it. Other agents use it if that suits them better, or buy or build a toilet of their own if that does. Nothing in the code may name this business or any part of it. Section 5a lists what the world must provide for it to be possible.

The first version exists to answer one question before anything else is built: do roles and a medium of exchange actually emerge from the rules?
It runs with no server and no user interface, as fast as the machine allows, and reports what happened.
It also lays the groundwork for agents driven by neural networks.

## 2. Goals, non-goals, anti-goals

**Goals**

- A simulation of about 300 agents (Claude's call) in one space station, run over 50 simulated years (decided as the test horizon).
- The core has no built-in end and can keep running indefinitely (decided).
- Unscripted emergence of at least: agents living from exchange, guards, takers, and a medium of exchange.
- Fast, reproducible runs, so settings can be tuned by running many variations.
- A world model detailed enough for the later aquarium view: a tile grid with rooms, furniture and walking agents (decided).

**Non-goals for this version**

- Server, long-term persistence, the live browser viewer, player nudges. (A viewer that replays a recorded run comes early: section 12a and stage 3c.)
- Neural brains. The socket for them is built; the brains are the next project.
- Step-by-step movement on the grid. It comes with the viewer and the neural brain.
- Everything else in `docs/roadmap.md`, including other stations.
- Banking is made possible (section 8) but is not required to appear.

**Anti-goals: the version has failed, even if it runs, when**

- any occupation, business type, composite activity or currency is named or special-cased in the simulation code;
- roles appear only because a rule was written to produce them;
- the world settles into everyone doing the same thing, or dies out, under every reasonable setting.

## 3. Design rules

1. **Primitives only (decided).** The simulation code contains primitive actions and nothing built from them. Professions and composite activities (trade, theft, guarding, teaching, renting, lending, cleaning) emerge. Only the reporting layer, which reads the event stream afterwards, may give them names.
2. **Nothing from thin air (decided).** Every action states the knowledge, skill, goods, power and equipment it requires. Every good has a physical origin and end.
3. **Agents know only what they saw or were told (decided).** Knowledge has a source and an age and can be wrong.
4. **Memory must change behaviour (decided).** Remembered events feed trust, and trust feeds every choice of partner, employee, employer and target.
5. **The engine does not enforce or judge (Claude's call).** It does not enforce agreements, punish taking or label an act as a crime. Consequences come only from other agents who notice and respond.
6. **Types are data (Claude's call, following the review).** Item types, recipes, furniture and machines are entries in a catalogue file. Adding one changes the file, not the code.

## 4. Approaches considered

**What the first version is**

- Headless core first, viewer later. **Picked (decided)**: emergence is the real risk and can be tested without a server or UI, at high speed.
- Thin end-to-end slice with server and viewer from day one. Rejected: watchable sooner, but slower to tune and proves emergence later.

**How agents decide**

- Score single actions each step. Rejected: agents cannot find multi-step activities unless they are scripted, which breaks rule 1.
- Full multi-step planning. Rejected: slow at this volume, hard to debug, and unlike real behaviour.
- Short search plus learned routines, with three refinements. **Picked (decided)** for the first brain. See section 9.
- A neural network per agent. **Wanted (decided)**, as the next project behind the same socket. Not first, because a failure would be ambiguous between world rules and training.

**Money**

- Fixed supply of an abstract currency. Rejected by the owner.
- A colony authority that issues and collects money. Rejected: a scripted institution.
- No money in the code; a good becomes money through use. **Picked (decided)**, from the start. See sections 8 and 10.

**Space**

- Three abstract locations with routes. The original proposal; replaced at review.
- One station as a network of rooms. Claude's recommendation; not picked.
- One station on a tile grid. **Picked (decided)**: the aquarium is the goal, and a grid lets a neural brain train on movement. Headless runs walk agents along computed paths without stepping tile by tile (section 5).
- Mining sites that agents travel to. Rejected for now (decided): the economy is inside the station; other places are far on the roadmap.

**Language**

- TypeScript. Claude's recommendation. Not picked.
- Python. Rejected: too slow for individual agents at this volume.
- Rust. **Picked (decided)**.

## 5. World

**Time.** The simulation runs in game minutes and jumps from one finished action to the next, so fine time costs little (Claude's call, answering the owner's concern that hourly steps would look choppy). A day is 24 hours, a year 365 days.

**The station (decided).**

- The station is a tile grid. Everything in it has a position: walls, doors, furniture, machines, goods lying around, agents.
- It consists of rooms and hallways. A room is an enclosed area with at least one door.
- It is not fixed. Agents can build new sections, enlarge rooms and repurpose them.
- Rooms have owners. A room is whatever its contents make it: a home, a workshop, a shop, or several at once. People can run a business from their home.
- Hallways are common space (Claude's call: unowned at the start). Agents who cannot afford a room or a bed sleep there or at their workplace, badly.

**Movement (decided: on foot; Claude's call: the two modes).**

- Agents walk. Walking costs time and raises how fast the food need drains.
- The path is computed once, the walk takes as long as the path, and the agent's position along it can be read at any moment. Agents do not block each other.
- Step-by-step movement, tile by tile, belongs to the viewer and neural brain projects (decided). The grid data it needs exists from the start.
- Everything that affects the history (who meets whom, who notices what) is decided per room and per passage from room to room, so a later step mode shows the same history and does not change it (Claude's call).
- An agent passing through a room notices some of what is there (see Noticing).

**Outside the station (decided).** Ice, ore and rare earth come from outside, through an unmanned mining probe. No agent leaves the station.

- An agent with access loads the probe with hydrogen at its dock and sends it for one raw good. It returns hours later with a load. A probe can come back damaged but is never lost; maintenance prevents failure (decided).
- One probe exists at the start. More can be built. Probes wear and need maintenance.
- Deposits do not run out, and there is no artificial cap. How much the colony extracts is limited only by how long a probe trip takes, how much fuel it burns and how many probes exist (decided).

**Shared systems (decided).**

- *Power grid.* All machines draw power from one grid. There are no cells. Solar panels attached to the station are the source; they exist at the start, can be built, and wear slowly. The grid itself stores nothing. A machine without power does not slow down; it stops (decided). When demand exceeds supply the whole grid goes down until demand is back under supply, so operators have a reason to ration access (decided). A stopped machine is not damaged and resumes when power returns (decided). Demand is the sum of the machines switched on; the grid comes back only once enough have been switched off (Claude's call).
- *Energy cells (decided).* A craftable item that stores power: charged from the grid, discharged into the grid or a machine. None exist at the start; whether anyone makes and sells them is left to the agents.
- *Air.* A vent system spreads oxygen evenly through the whole station. Every agent draws on it by breathing.
- *Who pays.* The machines behind both systems have owners, at the start the agents able to maintain them. Owners ask everyone for a regular contribution, as an ordinary agreement. Later they may employ others for maintenance.
- *Not paying.* It is a breach like any other: remembered, talked about, and answered by other agents however they choose, up to killing the non-payer. The engine does nothing.
- *Air and power differ (Claude's call).* Air reaches everyone and cannot be withheld, so only social pressure works. Power can be withheld room by room: each room's connection is a switch that anyone standing at it can operate. Withholding is therefore physical, not a rule, and can be undone by whoever dares.
- *Air is tested early (decided).* Whether contributions for air hold up under social pressure alone is checked in an isolated experiment before anything is built on it. If they do not, the fallback is vents that can be switched room by room, like power.

**Water chemistry (decided; works in both directions).**

| Process | Machine | In | Out |
| --- | --- | --- | --- |
| Melt | none, or any heat | ice | water |
| Split | electrolyser | water + power | hydrogen + oxygen |
| Recombine | generator | hydrogen + oxygen | power + water |

Splitting costs more power than recombining returns, so hydrogen stores energy and is not a source. It is the fuel for the probe and, with energy cells, a reserve for when solar power is short.

**Catalogue for the first version (Claude's call).** The rule: every mechanism appears at least once, and every need can be met in at least two ways of different quality. A small catalogue also keeps tuning and later training fast.

| Group | Types |
| --- | --- |
| Raw, from the probe | ice, ore, rare earth |
| Bulk | water, hydrogen, oxygen, waste, nutrients |
| Materials | parts (from ore), electronic parts (from parts and rare earth, harder to make) |
| Food | paste (dispenser, extremely low quality), plants (hydroponics), cultured meat (stem-cell farm) |
| Carried | tool, weapon, hand truck, energy cell (needs electronic parts; none at the start) |
| Furniture | bed, shelf, toilet, seat |
| Machines | solar panel, electrolyser, generator, hydroponics, stem-cell farm, paste dispenser, workbench, fabricator, recycler, mining probe |
| Structure | wall and floor section, door |

**Machines run by themselves (decided).** Agents build them, maintain them and collect what they produce. Hydroponics and the stem-cell farm grow food without intervention, given water, nutrients and power; the product is gathered from them.

**The recycler (Claude's call).** Turns waste, spoiled food and corpses, with power, into water and nutrients; turns worn-out items into some parts. It closes the loops of a sealed station and makes waste worth collecting.

**The paste dispenser (decided; a stopgap until a better answer is found).** One machine that gives out extremely low quality food for free. It is fuelled by waste or any other organic material, and it is how founders and newcomers without property eat. It serves one agent at a time, so queues of the poor form in front of it. It belongs to nobody, wears like any machine, and gives nothing when nobody has fed or maintained it (Claude's call).

**Furniture satisfies needs (decided).** A bed gives good rest, a toilet takes waste, a seat gives comfort, a shelf stores goods. Furniture is bought or made (section 5a); who may place what in whose room is not a rule but a matter between the people concerned. Locks come in stage 4 (section 5a).

**Stats (decided).**

- Every crafted item has stats: quality, and whatever its type defines (a bed's rest value, a weapon's injury, a tool's output multiplier).
- Stats depend on the crafter's skill, the tool, the machine and luck. A craft can turn out especially good, or flawed.
- Raw ice, ore and rare earth have no stats. Bulk goods have none either (Claude's call). Food has quality.

**Wear, spoilage and decay.**

- Every item, piece of furniture, machine and structure wears with use and needs parts to repair. Repair applies alike to carried items and fixed machinery, and costs more for complex ones (decided).
- Food spoils over time and becomes waste (decided).
- A corpse stays where the agent died, decays, and harms the health and comfort of those nearby until it is removed (decided).
- Waste left on the floor does the same (Claude's call).

**Ownership and access.** Every good, item, room and machine has an owner. An owner can grant access by agreement. The engine records ownership but does not protect it: anyone present can take anything. Ownership holds only as far as the owner, or someone acting for the owner, notices and responds. Collecting from someone else's machine counts as a take. An agent's scruples and choices rest on who it believes the owner is, which can be wrong (Claude's call).

**Carrying.** An agent can carry only so much, limited by weight and size (decided). A hand truck multiplies it. What does not fit must be left somewhere, which is why storage, guards and porters have a reason to exist.

**Noticing.** An agent busy with something else, or walking past, notices only some of what happens nearby and in little detail. An agent performing observe notices nearly everything in full detail. Watching a place is therefore work, and a take can go unseen. Dwarf Fortress is the model (decided).

**Luck (decided).** Actions can fail or succeed unusually at random: a craft is spoiled or turns out excellent, a machine breaks, a probe is lost. Skill shifts the odds but never removes them.

## 5a. What the measuring scenario asks of the world (decided, Dec 2)

Each line is a property of the world for everything of its kind, not for toilets. Where the build falls short of it today, the line says so; the stages in section 14 close the gaps.

- **Anything in the station can be made.** Every kind of furniture and machine has a recipe: goods in, the object out, by craft; put sets it in place (section 7). Today no recipe makes an object; all of them come with the starting station.
- **Anything owned can change owner.** An object, a room or a claim can be given like a good, and so bought, sold and paid with. Today only goods can be given; who owns an object is fixed at the start and cleared at death.
- **Everything wears and costs parts to keep.** This holds for furniture as for machines (section 5, "Stats"). Today the toilet, the bed, the seat and the shelf do not wear.
- **Use leaves dirt, and dirt puts people off.** A thing that is used gathers waste or dirt that someone has to carry away, and its state is seen by those choosing whether to use it. Today a toilet fills and must be emptied; nothing else gets dirty.
- **The alternatives differ in what they are worth.** Meeting a need at a good, clean thing must be enough better than meeting it badly (on the floor, at a worn or dirty thing) that paying for the better can make sense. Today the floor costs little (dirt is only unpleasant), so there is little to pay for.
- **Use can be paid for.** An owner and a user can agree access for payment, per use or per period (section 8). This exists.
- **An owner can refuse those who do not pay, by a thing and not by a rule.** Ownership stays recorded and not enforced: nothing in the world blocks a use because of whose the thing is. What an owner can do is fit a lock: a made good, set on an object or on a room's door, that lets through only those its owner has opened it to. Opening it to someone is what a permit in an agreement then physically does. A lock wears, can be broken with time and noise, and can be made by anyone who knows how (Claude's call, Dec 2: the owner left the placing of locks open; they belong in stage 4, with making and placing things, because the measuring scenario cannot be shown to pay without a way to refuse). Until then anyone can use anything, and an unpermitted use costs the user only its scruples, its fear of what follows and the trust of those who notice.
- **Skill and wealth decide who can.** Making something well takes practised skill, which pays in what is made and fades when unused (section 18); buying takes goods others accept. Neither is granted by the scenario beyond the start.
- **The brain can find it.** Nothing above is offered as a ready plan. Setting up for others' use, charging, keeping up and cleaning have to come out of the same search, trial and learning as everything else, with the readable brain or the neural one.

## 5b. What a scenario may set (decided, Dec 2)

A scenario describes a starting point and nothing else. It sets only:

1. **starting resources**: what goods each agent holds, what lies in the station, and the claims agents hold on one another (agreements in force at the start);
2. **the station at the start**: its map, the rooms, the objects standing in it, and whose each is;
3. **the resource deposits available**: what can be brought in from outside, and from where;
4. **what the agents know beforehand**: recipes, routines and facts given to some or all.

A scenario does not set or change the rules of the world, and it does not set or change what any kind of item is: what a good does, weighs or spoils into, what an object takes, makes, costs to make or to repair, how needs drain. Those are the same in every scenario; they live in the catalogue and the settings, of which the world has one each.

Where the build breaks this today, to be put right in stage 4:

- a scenario names the catalogue it is written for, and there are two catalogues (the stage 1 harness's and the station's);
- the rule by which newcomers arrive (the limit, how often, how much food must be spare) is written in the scenario; it is a rule of the world and belongs in the settings. What a newcomer brings and knows is the scenario's;
- a scenario can start with agreements in force (the contributions for air and power). Decided (Dec 2): it may. An agreement in force at the start is a starting claim, and a claim is property (section 8), so it counts among the starting resources.
- the number of founders and how full their needs are at the start are set by the scenario. These are taken as part of "who is there at the start" and stay.

## 6. Agents

**Needs.** Each need is a level between empty and full. It drains over time or through events, and the emptier it is, the more urgent it becomes. The order follows Maslow: lower levels weigh more when unmet, but higher ones are never switched off entirely (decided).

| Level | Need | How it works |
| --- | --- | --- |
| 1 Physiological | Air | Met by breathing station air; no action needed. If station oxygen runs low, health falls fast for everyone. |
| 1 | Water | Drains steadily. Met by consuming water. |
| 1 | Food | Drains steadily, faster when walking and working. Met by consuming food; better food fills more. |
| 1 | Relief | Fills up after eating and drinking (decided). Met at a toilet. Without one the waste ends up on the floor. |
| 1 | Rest | Drains while awake. Met by rest; a bed makes it fast, the floor slow. When low, actions take longer and fail more. |
| 1 | Health | Lowered by attacks, unmet needs, bad air, nearby waste and corpses. Recovers slowly through rest while fed. At zero the agent dies. |
| 2 Safety | Security | The agent's own estimate of what it stands to lose, built from the takes and attacks it suffered, saw or heard of, and scaled by what it owns. Weapons and watchers raise it only as far as the agent has seen them prevent losses (decided). |
| 2 | Reserves | The agent wants several days' worth of water and food, or goods it trusts it can exchange for them. Below that it prefers saving over spending. |
| 3 Belonging | Belonging | Drains over time. Met by talking with, giving to or receiving from trusted agents. This is why agents talk unpaid and rumour spreads. |
| 4 Esteem | Comfort | Met by consuming beyond survival and by good furniture. The level wanted rises with wealth, so demand never stops. Stands in for status until status exists. |

Air and water were one need, "life support", before the review; splitting them follows from air becoming a shared system (Claude's call).
Deferred: companionship, status, mastery, novelty (see roadmap).

**Traits**, fixed when the agent appears, spread around an average with rare extremes (decided: the four traits; Claude's call: the exact effects). More can be added later.

| Trait | Effect |
| --- | --- |
| IQ | Steps looked ahead; number of options and factors weighed; size of the error in its estimates |
| EQ | How many agents it talks to and how much they tell it; how well it passes knowledge on; how accurately it judges whom to trust |
| Risk appetite | How strongly a possible loss weighs against a possible gain |
| Scruples | An inner cost of harming others: taking without consent, attacking, lying, breaking an agreement |

**Property.** Goods, items, rooms, machines and claims (section 8). There is no cash field.

**Knowledge and skill (decided).**

- *Knowledge* is know-that. It transfers by talk and by observation. Kinds: exchange ratios seen; who owns or holds what and where; what an agent did to another; recipes; routines with their observed return; how readily each good is accepted in exchange. Each item carries its source and age, and confidence in it falls with age.
- *Skill* is know-how per primitive action and recipe. It grows by doing, and more slowly by observing someone more skilled. It cannot be transferred by talk.
- An action can require both: the recipe as knowledge and the skill to do it well.

**Memory.** A log of significant events involving the agent, and a trust score for each agent it knows. Old events are dropped once they are folded into the trust score (Claude's call). Trust is used in choosing partners, employers, employees and targets, including for revenge.

## 7. Primitive actions

Thirteen simple actions; complex behaviour comes from sequencing and combining them (decided).

| Action | What it does |
| --- | --- |
| Move | Walk to another position in the station |
| Gather | Collect the output of a source: a machine that grows things, or a deposit by way of the mining probe |
| Craft | Turn inputs into an output by a known recipe, usually with a tool or machine. Covers making, building and repairing. The output has stats. |
| Consume | Use up a good to meet one's own need |
| Rest | Sleep and recover, anywhere; well only in a bed |
| Put | Set down what one carries: on the floor, into furniture, or in place as part of the station |
| Take | Pick something up, whoever owns it |
| Give | Hand goods, items or claims to another agent |
| Attack | Injure another agent; better with a weapon |
| Observe | Watch a place or an agent; builds knowledge and skill |
| Talk | Pass knowledge to one or more listeners |
| Agree | Enter into an agreement with another agent |
| Operate | Switch a machine, a power connection or the mining probe on or off. Anyone standing at it can do so. |

Notes:

- Building and extending the station is craft (make a section) plus put (set it in place) (decided).
- Cleaning is take plus put: waste and corpses are carried to a recycler (Claude's call).
- Talk and observe can have several listeners or watchers at once (decided). This is what lets a school emerge.
- Talk can pass on something the speaker does not believe (decided). Scruples and the risk of being remembered as a liar hold it in check.
- Agree needs a way to communicate. In this version the only way is being near each other. Networks, on the roadmap, will lift that (decided).
- There is no trade, steal, store, guard, teach, rent, lend or clean action.
- A gift is a give with no agreement. It raises the receiver's trust in the giver.
- Taking from a person is possible only if that person cannot resist. Robbery is an attack, or a threat (an agreement under pressure), followed by a give or a take (Claude's call).

## 8. Agreements and claims

The owner's guidance: a novel concept; implement carefully, do not overthink.

**Agreements are fully general (decided).** The engine has one agreement mechanism and no agreement types. An agreement has:

- two parties in this version (Claude's call; the data model allows more);
- a list of terms, each naming a party and an obligation;
- an obligation is to perform a primitive action with given parameters (what, where, to or for whom), or to refrain from one;
- each term has a schedule: once, repeating, or conditional on an event or on another term being met;
- a duration, or open-ended until a party ends it.

Examples that need no special code: "3 water for 1 plant food, now"; "2 food a day while you watch my room and attack anyone who takes from it"; "1 hydrogen a week and I will not attack you"; "1 part a week for access to this room"; "1 water a day for the air you breathe"; "10 parts now, 12 parts back in thirty days"; "1 food per hour while you talk to us about the fabricator recipe".

**Simple terms first (decided).** The data model holds the full term language above from the start. Agents begin with the simple part: exchange now, pay per period for an action, access for payment, and give now for give later. A guard is then someone paid to watch, and whether to attack a taker is the guard's own choice. Refrain terms and terms conditional on outside events are switched on in a later stage of the build, once the simple part produces exchange and roles.

**No enforcement.** A party can fail to perform. The other parties and any witnesses remember it, lower their trust, talk about it and may retaliate.

**Bookkeeping versus knowing (Claude's call).** The engine keeps the true record of every agreement and whether each term was performed, because claims must end at some point and reports need the facts. That record is not visible to agents. A party knows what it experienced itself and otherwise only what it observed or was told. Undetected cheating is possible.

**Claims are transferable (decided).** An obligation not yet performed is a claim held by the party it is owed to. A claim is property: it can be given, counted as wealth and used as payment. It is worth what the holder believes about the debtor. This is the only thing needed for promissory notes, banks, credit expansion and bank runs to become possible.

**How claims behave (Claude's call).**

- Only obligations to give goods or items are transferable. A service owed passes on only if the performer agrees.
- A claim is a token: an item whose debtor and terms are true and can be read by anyone who inspects it. A spoken "you owe me" can be a lie; a token cannot.
- The debtor owes whoever holds the token.
- A token moves like any item, by give or by take.
- A dead agent's tokens stay with its other property. Killing a creditor does not cancel the debt.

**Making an agreement (Claude's call).** One agent proposes terms (section 9). The other values them by its own needs, knowledge and trust in the proposer, and accepts, rejects or counters once. Agents adjust what they ask for from experience: up after easy acceptance, down after rejection.

## 9. How agents decide

**The brain is a socket (decided).** The world asks every brain the same question in the same form: here is what you know, here are your candidate options, which one? The brain returns one option, or a short sequence it commits to. Nothing else in the simulation depends on how the brain works. A brain can be saved to a file and loaded into another agent or world, and agents with different kinds of brain can share a world.

This version ships one brain, the readable brain described below. A neural brain is the next project (decided). The socket must not assume anything that only the readable brain can provide.

**Where the line runs (Claude's call, after the independent review).**

- *The world side knows only what is physically possible.* It lists the primitive actions open to the agent and the agreement shapes it could propose to those nearby, with no regard to what the agent wants.
- *The brain side owns everything about wanting:* valuing, choosing quantities, routines, trust, whether to accept an offer, and when to reconsider.
- *What the brain is shown* is a bounded record: its needs, what it carries and owns, the most relevant things it knows, and who and what is nearby. Bounded, so a network can take it as input.
- The brain is asked at decision points, not every minute.

**One uniform generator (decided).** Agreement shapes are generated the same way for every primitive action and every good: "you do or do not do this, and I give you that". The test for staying inside design rule 1: no action, good or pattern is singled out anywhere in it. Which shapes are worth proposing, and at what quantities, is the brain's business.

**The readable brain:** short search plus learned routines, with three refinements (decided).

- **Short search.** When it needs to decide, an agent searches a few steps ahead over its candidate options. It values outcomes by its own needs and its own, possibly wrong, knowledge of ratios, risks and people. IQ sets the depth, the number of options and the estimate error.
- **Routines.** A sequence that paid off is remembered as a routine with its observed return. A routine is knowledge: it spreads by talk and observation and can be outdated.
- **Good enough beats best.** An agent keeps its current routine while it meets its needs and expectations, and looks for alternatives only when it falls short.
- **Copy the successful.** When looking, it prefers routines of agents who visibly do well and of agents it trusts.
- **Necessity drives invention.** The worse an agent is doing, the more likely it experiments with untried sequences.
- **When to decide.** Only when a routine ends or fails, an agreement is proposed to it, or a need becomes urgent. Otherwise it continues.

**Valuation (Claude's call).** Each agent measures everything in one private unit: expected satisfaction of its own needs.

- *Use value* of a good comes from how empty the needs it serves are, and falls as they fill.
- *Exchange value* is one lookup, not a chain: how readily the agent believes the good is accepted, times the best ratio it believes it can get into something it currently needs.
- A good is worth the higher of the two.
- Durable things are worth the satisfaction they give over a fixed horizon. Knowledge and skill are worth the return of routines the agent actually holds.
- "Wealth", where needs refer to it, is the agent's own valuation of all it owns.
- Risk appetite weights possible losses; scruples subtract a cost from harmful actions; trust scales the believed chance that another agent performs.
- What an agent assumes before it has any experience (trust in strangers, risk of retaliation, how acceptable each good is) are explicit settings.

Valuation is the heart of the project and is built and tested first, with about 20 agents and no space.

## 10. Exchange and money

- The code has no money (decided). All exchange starts as barter; a price is a ratio between two goods at a time.
- Each agent learns from experience and hearsay how readily each good is accepted by others. A good that is easy to pass on gains exchange value beyond its use.
- A good has become money when most agents accept it without needing it, in order to pass it on. That is what is measured: the share of goods received that are later given on instead of used. Circulating claims count too. Which good, whether there is one or several, and whether claims come to circulate in its place, is for the simulation to show.
- **Conservation check.** Every good and item enters the world only through the probe, a recipe or an arriving immigrant, and leaves only through consumption, recipe inputs, wear, spoilage, decay or a declared random loss. Spoiled food and corpses become waste, not nothing. The totals are checked; any other change is a bug.

## 11. Population

- Agents die when health reaches zero. The corpse and everything the agent carried stay where they are. Its rooms, machines and other property become ownerless and belong to whoever takes or occupies them next (Claude's call).
- The number of founders is a setting; about 300 agents is the size aimed at, not a fixed figure.
- Immigrants arrive with a few goods and with the knowledge the scenario gives them. They arrive when there is room for them (free sleeping places, food to spare), up to a settable limit (Claude's call).
- No ageing, households or inheritance in this version.

**Starting scenario (decided).** Who is there at the start, and what they own and know, is set by a scenario, which is data outside the core. What a scenario may set is limited (section 5b). This version has one scenario, "founders who know how to survive":

- a small station with rooms, hallways, solar panels, the air and power machines, some food machines, one mining probe (decided) and stocks for the first weeks;
- every founder knows all recipes and has plain subsistence routines: gather, craft, consume, swap directly with a neighbour;
- the air and power machines belong to the founders able to maintain them, and contribution agreements with everyone are already in place;
- other endowments are uneven: a few own rooms, machines and weapons, most own little (Claude's call);
- one paste dispenser, so that those who own nothing can eat (decided);
- no founder has a routine for dealing in goods, guarding, taking, lending or teaching. Those have to be found.

Richer seeded scenarios are on the roadmap.

## 12. Output and success

**Event stream.** The simulation's only output is a stream of events: time, actor, action, target, position, parameters and result. Agreements made, performed and broken are events too. 

**Decision log.** A second, optional record of each decision: what the brain was shown, its candidate options and what it chose. This, not the event stream, is the training material for the later neural brain. Reports are computed while the run goes on, so the full streams need not be written during sweeps.

**Reports**, computed from the stream by a separate reporting layer:

- chronicle of notable events;
- one agent's life history;
- job labels, from how each agent spent its recent time. This is the only place where composite patterns are recognised and named;
- exchange ratios over time; share of exchanges with each good on one side;
- population, deaths by cause, wealth distribution, need satisfaction, state of the shared systems.

**Done when**, over 50 simulated years and several seeds, with no scripting:

1. some agents, but not most, live mostly from exchange or carrying, some from guarding, some from taking against the owner's will;
2. a medium of exchange has emerged: agents accept some good, or claims, in order to pass them on (section 10);
3. the population neither dies out nor all settles into the same activity.

The earlier point "prices differ between locations" was dropped with the decision for a single station.
Each point gets a measurable threshold before the sweeps are built, since every run must answer yes or no.
Schools, lending and banks are welcome observations, not requirements.

**What "built" means (Claude's call).** The list above is the outcome of an experiment, not a deliverable. The build is finished when the core, the sweeps and the reports exist and give an honest yes or no on each point. Tuning toward three times yes is an open-ended phase after that.

## 12a. The aquarium (decided, Dec 2)

Something to watch is wanted early, not at the end.

- **The look.** Top-down, crisp tiles and smooth movement, in the manner of RimWorld or Prison Architect; not movement in jerks from tile to tile.
- **Where things run.** The simulation runs on a server and is streamed; the browser does all the drawing. The event stream is the only interface between them: the viewer reads what the reports read, and nothing in the core is written for it beyond what the events must carry.
- **Time.** The viewer runs in real time at a speed that can be set, up to about a hundred times real time. The core is driven by events, not by a tick: an action starts, its end is worked out, and the clock moves there; only the machines advance in fixed steps. So the viewer keeps a clock of its own and draws every action part-way between its start and its end: a walk as a glide along its path, a craft or a rest by how far along it is. Speed is how fast that clock runs. (At a hundred times real time the core has time to spare: a simulated day costs it seconds.)
- **What the events must carry for this.** A started action says when it is expected to end and, for a walk, the tiles of its path. They do not yet.
- **Walking.** Paths are the shortest over the floor and through doors, and people pass through one another. For the viewer that is enough. Moving tile by tile, with people in each other's way and paths found again when the way is blocked, belongs to the neural brain's training on movement (section 5) and to a station whose map changes (stage 6); the viewer must not depend on it.
- **In two steps.** First a viewer that replays a recorded run: a page that loads an event file and the scenario and plays them, with pause, speed and a slider through time. It needs no server, shows a run as it was, and is the tool for finding out why something happened. Then the live viewer: a server that runs the simulation at the chosen speed and sends the same events as they happen. The replay viewer becomes the live one by changing where its events come from.
- **Art.** The tiles are a set that can be exchanged without touching the code. The project ships placeholders that anyone may copy: at first plain signs (letters and symbols, as Dwarf Fortress did), drawn crisply. A tile set bought for the owner's own use is not put in the repository unless its licence allows that; the README names a set that fits, for those who want to buy it. What no set has (this station's machines, goods and people) can be drawn by rule from what the catalogue says about each kind.

## 13. Left out

See `docs/roadmap.md`. The neural brain is the next project. Kinship and households follow, because the household is the basic economic unit in real societies.

## 14. Technical frame

Rust is decided. The rest of this section is Claude's call.

- **Layout.** A library crate with the simulation and no input or output, and a command-line crate that runs, resumes, sweeps and reports.
- **Decide, then apply.** Agents that need to decide choose while the world is read-only; the chosen actions are then applied one by one in a seeded random order. This avoids agents changing each other mid-decision and fits Rust's ownership rules.
- **Data.** Agents, items, agreements, rooms and tiles live in indexed tables and refer to each other by ID, not by reference.
- **Catalogue and scenario are files.** Item types, recipes and the starting scenario are loaded, not compiled in.
- **Reproducible.** One seed determines the whole history. One seeded random generator; no dependence on unordered collection iteration.
- **Settings.** Every tuning value is in one settings file; none are constants in the code.
- **Save and resume.** The whole world state can be written out and loaded again.
- **Sweeps.** Many runs with varied settings and seeds, in parallel across CPU cores, each producing a summary against the "done when" list.
- **Speed.** The aim is a 50-year run of 300 agents within a few minutes on a desktop machine. It is an aim, not a hard limit, and is restated after the first measurements: correct behaviour first, profiling second. Sweeps may use shorter horizons, with full 50-year runs for confirmation. The conservation check runs constantly in tests and at intervals in fast runs.
- **Tests.** Conservation; same seed gives the same event stream; a small scenario test for each primitive action, for the shared systems, and for agreement making, breach and claim transfer.
- **Stages (decided).** The build is large, and the answer to the core question must not arrive last.
  1. Brain socket, valuation and the readable brain, with needs and the catalogue, in a small setup without space.
  2. The station as rooms on the grid, survival, the shared systems, and the isolated test of paying for air.
  3. Exchange and simple agreements, with sweeps and reports. Built; closed on Dec 2 as **not yet measurable**: the station does not keep its people alive long enough for a run to be read (section 18). The go or no-go on money and roles moves to the end of stage 3b.
  3b. A world shown to be livable, and the measurement stage 3 could not make (decided, Dec 2).
     - *A scripted reference station.* Every agent follows a fixed, hand-written schedule (fetch ice, melt, drink, feed the air machine, tend the farms, eat, sleep), with no search and no learning. It runs years in seconds. If it dies, the world's numbers are wrong; if it lives, the world is livable and what still dies is the brain's doing. Its recorded decisions are also what a neural brain can first be trained to imitate.
     - *The world tuned against it.* The water, air, food and power budgets are written down and made to close for the reference station, in the catalogue and settings only (section 5b: not in the scenario).
     - *World-side faults left open by stage 3*, put right: what is poured into a machine that is not running cannot be taken out again; immigration as section 18 describes it; what an agent knows of the things around it becomes what it has seen, not the nearest few (design rule 3).
     - *An exchange scenario where survival is not in question*: a few agents, each able to make one good and in need of another, with air and water secured, to see in simulated days whether deals, settled ratios and a medium of exchange appear. (What is known of money arising in models, from Kiyotaki and Wright 1989 on, has specialisation given at the start; this scenario gives it too. Whether occupations arise unprompted is the full station's question.)
     - *Then stage 3's measurement*: base runs of one year on about four seeds, the owner's thresholds, the sweeps, and the ablations section 18 asks for (suspicion among them). **Go or no-go here on money and roles.**
     Done when the reference station lives ten years on every seed tried, the budgets are written down, the exchange scenario has been run and read, and the measurement has been made or is shown to be still out of reach, with the reason.
  3c. The replay viewer (section 12a; decided, Dec 2): started actions carry their expected end and a walk its path; a page that plays an event file with the scenario, smoothly, with pause, speed and a slider; placeholder tiles that can be exchanged. Done when a recorded run of the reference station can be watched from its first day to its last and any agent followed. The live viewer, with the server, comes with the product (roadmap) and reuses it.
  4. What the measuring scenario asks of the world (section 5a): recipes that make objects, and placing them; objects, rooms and claims changing owner; locks; wear and repair for all furniture; dirt from use; the worth of the alternatives set so that better can be worth paying for; scenarios cut back to what section 5b allows. Done when a hand-written test, with no brain, shows that an owner who builds, charges, repairs and cleans can end better off than one who does not, and that a user can be better off paying than not; and when one run is read for whether any agent came near it.
  5. Refrain and conditional terms, claim tokens changing hands, lying.
  6. Extending the station itself (sections, rooms), full item stats, energy cells.
  Then the neural brain (section 13), measured against the same scenario.

## 15. Left to the builder

- Concrete numbers: drain rates, yields, recipe quantities, walking speed, wear and spoilage rates, trait distributions, the starting station layout and endowments. They start as reasonable guesses in the settings, catalogue and scenario files and are tuned by sweeps.
- The search algorithm, pathfinding, and how routines are stored and compared.
- The formats of the event stream, the settings, catalogue and scenario files and the saved state.
- Crate choices and module structure.
- How the reporting layer recognises composite patterns for labels and the chronicle.

## 16. Decided while building stage 1

Stage 1 (brain socket, valuation, readable brain, 20 agents without space) is built. These decisions were made on the way and bind the later stages.

**Decided by the owner**

- **Needs have a set point.** A need is not felt above a level given per need in the catalogue, as thirst and hunger are not felt until the body is short. Above it the need counts for nothing.
- **Eating and drinking go to satiety.** One consume fills the need as far as the agent has the goods, and takes time by the amount: a meal takes many minutes, a drink a few.
- **Adrenalin.** An agent has a stress level that fades by half-lives. While it lasts it mutes the needs the catalogue marks. In stage 1 the only source of stress is losing health; attacks and witnessed violence feed the same level from stage 3.

**Claude's calls**

- **Stress never hides an empty need.** Muting fades out as a need empties: adrenalin hides a mild lack, not the thing that is killing the agent. Without this, a dying agent ignored the cause of its dying.
- **The socket has a fourth question.** Besides choosing and receiving feedback, a brain is asked between the steps of a plan whether to carry on. The readable brain stops when a need starts to press that did not when the plan was made.
- **Goods in hand count.** An agent judges how well off it is by its needs plus a share of what the goods it holds would do for them now. Without this an agent that looks one step ahead never fetches anything.
- **A need presses** when it weighs as much as a survival need at its urgent level, so empty comfort or reserves do not break habits.
- **Desperation is overall distress**, not the single emptiest need.
- **A remembered routine is used only while the agent expects it to gain something now** and can foresee every step.
- **An agent with nothing to gain waits.**
- **The world decides how much is consumed**, from how empty the need is. The spec puts quantities on the brain side; this one is treated as the body's doing.
- **Unit tests run on frozen copies of the data files**, so tuning never breaks them. Acceptance tests run on the shipped files.

**Measured**

- 20 agents with readable brains survive 5 and 50 simulated years in every seed tried; with random brains all are dead within a year.
- One simulated year of 20 agents takes about 3 seconds. At that rate 300 agents over 50 years would take over half an hour, so the aim of "a few minutes" in section 14 is not met and needs profiling before the population grows.
- Decisions are made about 3% by habit, 52% from a known routine, 41% by fresh search and 3% by experiment.

**Open**

- The spec's valuation by use and exchange value exists in the code but decisions use the simpler "goods in hand" measure. They are to be unified when exchange arrives.
- Health is not valued: an agent never rests in order to heal.
- "Decide, then apply" is not yet needed, because agents cannot affect each other. It must be settled when they can.
- The other minor findings of the stage 1 review are listed in the commit history of the review fix pass.

## 17. Decided while building stage 2

Stage 2 (the station) is built on branch `stage-2`. Details, every ruling with its cost, and the runs are in `docs/superpowers/stage-2-findings.md`. These decisions bind the later stages.

**Decided by the owner**

- **Owning and having access are different.** The engine records ownership and does not enforce it (section 5): anyone present can use or take from any object. Ownership matters through other agents (stage 3) and, later, locks.
- **A brain must be able to foresee what the world does over time.** Whatever the world does to an agent over time from things the agent can see (breathing, machines venting into the air, spoilage, fouling, and every such mechanic added later), the brain's forecast does too. A gap here is a defect, not a tuning problem.
- **Simulation quality is not traded for speed.** Speed work keeps results equal.

**Claude's calls**

- **The station has its own catalogue** (`data/station-catalogue.toml`), named by the scenario; the stage 1 harness keeps `data/catalogue.toml`.
- **A body's goods are catalogue data** (`body`), not a setting.
- **Each step of a plan is measured against idling for that step**, and the gains are summed; routines learn their rate the same way. Measured against idling for a whole plan, long plans looked better only for being long. This changed stage 1 histories; stage 1 acceptance still passes.
- **Reserves count only what is left after the present lack is made good**, so eating when hungry does not spend reserves. This also changed stage 1 histories.
- **Goods in hand count as if used, including the relief pressure using them would build.**
- **The forecast runs machines as the world does**: whole runs, in turn, with their progress.

**Measured**

- The station does not survive: on seeds 1 to 3 everyone is dead within a year, of thirst and of fouled rooms. The air holds once agents can foresee it. Water is the open shortage.
- A station of 40 living agents costs about 0.3 s per simulated day.
- Agents rest about 91% of the time; part of it is forced by floor rest of 0.06 an hour and 20 beds for 40 agents.

**Open**

- Balancing the station's water.
- Agents still do not maintain or switch machines (`Repair` is not valued, `Operate` is not offered).
- The isolated test of paying for air (section 14, stage 2) moved to stage 3.

## 18. Decided while building stage 3

Decisions of the owner, in the order they were made. What was built and measured is in `docs/superpowers/stage-3-findings.md` when that is written.

- **Knowledge can die out (decided).** Routines a scenario gives are not permanent. An untried one fades; if the only agent who knew how to do something dies, it has to be found again.
- **The probe and the air machine are common and fragile (decided).** Both can be damaged by chance. That everyone dies when they break is meant to be found out and prevented by the agents, not by the data.
- **Dirt is unpleasant, not lethal (decided).** Fouling waste will later be told apart from ordinary dirt.
- **Setting down for something more important (decided).** An agent can drop what it carries when there is something more important to pick up.
- **Becoming good at something pays (decided).** Skill gained by practice must raise what an agent makes by enough that doing one thing a lot, and exchanging the surplus, leaves it better off than supplying itself. This is a property of the physics, tested in isolation before any run is read for occupations or money. No money, trade or occupation is named in the code for it (rule 1 stands).
- **Trying things is bounded by expected harm (decided).** A random trial is not drawn evenly over everything possible: what the agent expects to hurt badly it does not try. How much harm it will risk depends on its stress, IQ and related traits.
- **The look-ahead reaches as far as what is at stake (decided).** Not a fixed number of hours: as far as the shortest runway among the stocks life depends on. As built so far: the air is already felt from `ambient_buffer_days` (two days) before it is gone, and the air machine was fed at that point in the traced runs; a second, far look-ahead was tried and dropped because it counted goods in hand twice. How early the air is felt is a setting to sweep.
- **Emergence is claimed only with ablations (decided).** A result on exchange, money or roles is reported beside runs with each built-in social motive (scruples, the steps of trust, the need to belong, the rule for drafting offers) switched off or halved.
- **The readable brain may know the physics (decided).** Rule 3 (agents know only what they saw or were told) does not cover how the world works for this brain: it is born with a model of it, as the neural brain will be trained before use. Rule 3 covers what happened and who did it.
- **Population (decided).** Newcomers need breathable air as well as a bed and food. The station starts with no more people than it has places, or beds can be made; runs may use fewer agents so that sweeps are feasible.
- **Immigration is forced, not invited (decided, Dec 2; to be worked out later).** Newcomers do not wait for a free bed: places to sleep are not limited, only places of a given quality are. Immigration will be limited in number but not held back by room, and it is the society that has to answer it by enlarging what it has. Infancy and reproduction, yet to be designed, build on the same mechanism. As built in stage 3 it is still the earlier rule (a free place among beds and seats, food to spare, air to breathe); that rule is to be replaced, not refined.
- **Pinned histories are renewed (decided).** At the end of stage 3 the stage 1 history is pinned again with the fixes on, and the settings that exist only to keep old defects in the frozen test settings are removed.

- **What counts as surviving well enough to read a run (decided).** At least half the founders alive after one year. A run below that is reported as "died before anything could be measured", not as a result on exchange. If the full station cannot reach it, a simpler scenario is used for the exchange question, and the full station stays as the harder test.
- **Consequences that come later (decided: built Claude's way).** An agent that is hurt holds what it saw, did or was told of in the time before a little more suspect, the more the nearer in time, and only as far as hurt follows that kind of act more often than it follows everything else. It stays in only if runs show it helps: nothing is shipped switched off (below).
- **Nothing is shipped switched off (decided).** A mechanism is either good for the simulation, and then it is in and active, or it is not, and then it is taken out. A setting that turns a mechanism off in the shipped files is not a way to keep it.
- **Run speed (decided).** The search is not made narrower to gain speed. Runs are shorter and fewer: about one year on about four seeds. The owner expects the neural brain to be cheaper, the readable brain's search being in effect a breadth search.
- **Stage 3 is closed without its measurement, and stage 3b follows (decided).** Tuning the readable brain against a world never shown to be livable did not converge on a schedule; the world is to be proven and tuned with scripted agents first (section 14).
- **What is being built (decided).** Most of what stage 3's tracing corrected was in the readable brain, which is to be replaced. What lasts, and what the neural brain builds on, is the world: its physics, what agents are shown of it, and what the events record.
