//! What the readable brain makes of other people: whom it trusts, and what it has learnt about
//! exchange. All of it is built from the facts it is shown; none of it knows what a trade, a wage
//! or a theft is.

use serde::{Deserialize, Serialize};

use crate::action::{Action, ActionKind, Outcome};
use crate::agreement::{Duty, Term};
use crate::brain::Observation;
use crate::brain::readable::ReadableBrain;
use crate::data::Settings;
use crate::knowledge::{FactSource, What};
use crate::units::{AgentId, GoodId, Qty};

/// How far the brain trusts each agent it has had to do with, 0 to 1.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trust {
    /// Sorted by ID.
    pub of: Vec<(AgentId, f64)>,
}

impl Trust {
    /// The trust in an agent; `trust_prior` for a stranger.
    pub fn get(&self, a: AgentId, s: &Settings) -> f64 {
        match self.of.binary_search_by_key(&a, |(id, _)| *id) {
            Ok(i) => self.of[i].1,
            Err(_) => s.trust_prior,
        }
    }

    fn shift(&mut self, a: AgentId, by: f64, s: &Settings) {
        let value = (self.get(a, s) + by).clamp(0.0, 1.0);
        match self.of.binary_search_by_key(&a, |(id, _)| *id) {
            Ok(i) => self.of[i].1 = value,
            Err(i) => self.of.insert(i, (a, value)),
        }
    }
}

/// The good and quantity of a term that is a duty to give, and who is to give.
pub fn give_of(term: &Term) -> Option<(AgentId, GoodId, Qty)> {
    match &term.duty {
        Duty::Perform(deed) if deed.kind == ActionKind::Give => deed.good.map(|good| (term.by, good, deed.qty)),
        _ => None,
    }
}

impl ReadableBrain {
    /// Folds every fact shown that it has not yet absorbed into trust and beliefs.
    ///
    /// Trust in the one who did a thing moves by what was done: a gift outside any agreement,
    /// a term kept or broken, a use of one's thing without a permit, an attack that hit. Done to
    /// someone else, or only told, it counts `hearsay_share` of that. An agreement of one give
    /// each way teaches the ratio between the two goods; any agreement makes the goods given
    /// under it more acceptable, and an offer of one's own that is declined makes what one
    /// offered to give less so.
    pub fn absorb(&mut self, obs: &Observation) {
        let me = obs.agent;
        let s = self.settings().clone();
        self.absorb_facts(obs, me, &s);
        // Then how it feels: if it is hurt, what was done before is held against those acts.
        let cat = self.catalogue().clone();
        self.suspicion.feel(obs, &cat, &s);
    }

    fn absorb_facts(&mut self, obs: &Observation, me: AgentId, s: &Settings) {
        let s = s.clone();
        for fact in obs.facts.iter() {
            if self.absorbed.contains(&fact.id) {
                continue;
            }
            self.absorbed.push(fact.id);
            if self.absorbed.len() > s.max_facts.max(1) {
                let over = self.absorbed.len() - s.max_facts.max(1);
                self.absorbed.drain(..over);
            }
            let told = matches!(fact.source, FactSource::Told(_));
            // What was done to me, and seen or felt by me, counts whole; anything else as hearsay.
            let weight = |mine: bool| if mine && !told { 1.0 } else { s.hearsay_share };
            match &fact.what {
                What::Did { actor, action, outcome, owner } => {
                    if *actor == me {
                        continue;
                    }
                    // A kind of act that hurt has followed before costs the one seen doing it some
                    // trust; and it is met with once more, for the next time something goes wrong.
                    let kind = crate::brain::suspicion::ActKind::of(action, &self.object_kinds);
                    let suspect = self.suspicion.get(kind, &s);
                    if suspect > 0.0 && s.trust_suspect > 0.0 {
                        self.trust.shift(*actor, -s.trust_suspect * suspect * weight(true), &s);
                    }
                    self.suspicion.met(fact.at, kind, *actor, weight(true), &s);
                    if let (Action::Attack { target }, Outcome::Done) = (action, outcome) {
                        self.trust.shift(*actor, -s.trust_attacked * weight(*target == me), &s);
                    }
                    if let Some(owner) = owner {
                        self.trust.shift(*actor, -s.trust_took * weight(*owner == me), &s);
                    }
                    if let (Action::Give { to, .. }, Outcome::Left { .. }) = (action, outcome) {
                        // A gift is a give that no agreement of mine with the giver asks for.
                        let owed = *to == me && obs.agreements.iter().any(|a| a.with == *actor && a.terms.iter().any(|t| give_of(t).is_some_and(|(by, _, _)| by == *actor)));
                        if !owed {
                            self.trust.shift(*actor, s.trust_gift * weight(*to == me), &s);
                        }
                    }
                }
                What::Kept { by, .. } if *by != me => self.trust.shift(*by, s.trust_kept * weight(fact.source == FactSource::Own), &s),
                What::Broke { by, .. } if *by != me => self.trust.shift(*by, -s.trust_broke * weight(fact.source == FactSource::Own), &s),
                What::Agreed { agreement, a, b, terms } => {
                    // An agreement of my own: it runs from now, and is looked at for what it brings.
                    if (*a == me || *b == me) && !told {
                        let then = self.judge(obs);
                        self.open_deals.push(OpenDeal { id: *agreement, made: fact.at, then, reviewed: fact.at, shape: shape_of(terms, me) });
                    }
                    // An offer of mine taken up: I ask for more next time, and what I offered is more acceptable.
                    if *a == me && !told {
                        self.ask_share = (self.ask_share - s.ask_step).clamp(0.05, 0.95);
                        self.last_offer = None;
                        for term in terms.iter().filter(|t| t.by == me && give_of(t).is_none()) {
                            let d = match &term.duty {
                                Duty::Perform(d) | Duty::Refrain(d) | Duty::Permit(d) => *d,
                            };
                            self.learn_acceptance(d.kind, d.good, true, s.belief_learning);
                        }
                    }
                    let step = s.belief_learning * weight(*a == me || *b == me);
                    let gives: Vec<(AgentId, GoodId, Qty)> = terms.iter().filter_map(give_of).collect();
                    for (_, good, _) in &gives {
                        if let Some(acc) = self.beliefs.acceptability.get_mut(good.index()) {
                            *acc += step * (1.0 - *acc);
                        }
                    }
                    // Exactly one give each way, with both quantities known: a ratio.
                    if let (2, [(by_x, x, p), (by_y, y, q)]) = (terms.len(), gives.as_slice())
                        && by_x != by_y
                        && x != y
                        && p.0 > 0
                        && q.0 > 0
                    {
                        let mut learn = |from: GoodId, to: GoodId, value: f64| {
                            if let Some(r) = self.beliefs.ratio.get_mut(from.index()).and_then(|row| row.get_mut(to.index())) {
                                *r = if *r == 0.0 { value } else { *r + step * (value - *r) };
                            }
                        };
                        learn(*x, *y, q.as_f64() / p.as_f64());
                        learn(*y, *x, p.as_f64() / q.as_f64());
                    }
                }
                What::Declined { from, .. } if *from == me && !told => {
                    // An offer of mine declined: I ask for less next time, and what I offered is less acceptable.
                    self.ask_share = (self.ask_share + s.ask_step).clamp(0.05, 0.95);
                    if let Some((_, terms)) = self.last_offer.take() {
                        for term in terms.iter().filter(|t| t.by == me) {
                            let d = match &term.duty {
                                Duty::Perform(d) | Duty::Refrain(d) | Duty::Permit(d) => *d,
                            };
                            self.learn_acceptance(d.kind, d.good, false, s.belief_learning);
                        }
                    }
                }
                What::Kept { .. } | What::Broke { .. } | What::Declined { .. } | What::Ended { .. } => {}
            }
        }
    }
}

// ---------------------------------------------------------------- offers

use crate::agreement::{AgreementId, AgreementView, Deed, Due, Proposal, Reply, Schedule};
use crate::brain::model::{forecast, offered, options};
use crate::brain::readable::search_depth;
use crate::units::{DAY, Minutes, ObjectId};
use crate::world::SimRng;
use rand::RngExt;

/// What an agreement looks like with quantities and people left out: the kinds and goods on each side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DealShape {
    pub mine: Vec<(ActionKind, Option<GoodId>)>,
    pub theirs: Vec<(ActionKind, Option<GoodId>)>,
}

/// What agreements of one shape were found to bring, per minute they ran.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DealMemory {
    pub shape: DealShape,
    pub mean_rate: f64,
    pub runs: u32,
}

/// An agreement of the brain's own that is running: when it was made, how well off the brain
/// judged itself then, and when it last looked at what the agreement brought.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenDeal {
    pub id: AgreementId,
    pub made: Minutes,
    pub then: f64,
    pub reviewed: Minutes,
    pub shape: DealShape,
}

fn deed_of(term: &Term) -> &Deed {
    match &term.duty {
        Duty::Perform(d) | Duty::Refrain(d) | Duty::Permit(d) => d,
    }
}

/// The shape of terms as `me` sees them.
pub fn shape_of(terms: &[Term], me: AgentId) -> DealShape {
    let side = |mine: bool| {
        let mut side: Vec<(ActionKind, Option<GoodId>)> = terms.iter().filter(|t| (t.by == me) == mine).map(|t| (deed_of(t).kind, deed_of(t).good)).collect();
        side.sort();
        side
    };
    DealShape { mine: side(true), theirs: side(false) }
}

/// Whether the deed, as the agent sees things, covers an action it could do: same kind, and every
/// fixed field equal to the action's. The room is taken to be the room it stands in.
fn covers_seen(deed: &Deed, action: &Action, obs: &Observation) -> bool {
    if action.kind() != deed.kind {
        return false;
    }
    let (good, object, person) = match *action {
        Action::Consume { good } => (Some(good), None, None),
        Action::GatherFrom { object, good } => (Some(good), Some(object), None),
        Action::Put { good, into } => (Some(good), into, None),
        Action::Take { good, from } => (Some(good), from, None),
        Action::RestAt { object, .. } | Action::Repair { object } => (None, Some(object), None),
        Action::Relieve { at } => (None, at, None),
        Action::Operate { switch: crate::infrastructure::Switch::Object(object), .. } => (None, Some(object), None),
        Action::Give { to, good, .. } => (Some(good), None, Some(to)),
        Action::Attack { target } => (None, None, Some(target)),
        Action::Talk { to, .. } => (None, None, Some(to)),
        Action::Agree { with, .. } => (None, None, Some(with)),
        _ => (None, None, None),
    };
    deed.good.is_none_or(|g| good == Some(g)) && deed.object.is_none_or(|o| object == Some(o)) && deed.toward.is_none_or(|p| person == Some(p)) && deed.room.is_none_or(|r| obs.room == Some(r))
}

/// Whose thing an action would touch, as the agent sees things: the owner of the object it acts
/// on, or of the room for what lies on the floor. None for its own, for nobody's, and for nothing.
fn owner_seen(obs: &Observation, action: &Action) -> Option<AgentId> {
    let of = |o: ObjectId| obs.objects.iter().find(|v| v.id == o).and_then(|v| v.owner);
    let owner = match *action {
        Action::GatherFrom { object, .. } | Action::RestAt { object, .. } | Action::Repair { object } => of(object),
        Action::Put { into: Some(object), .. } | Action::Take { from: Some(object), .. } | Action::Relieve { at: Some(object) } => of(object),
        Action::Operate { switch: crate::infrastructure::Switch::Object(object), .. } => of(object),
        Action::Put { into: None, .. } | Action::Take { from: None, .. } | Action::Relieve { at: None } => obs.room_owner,
        _ => None,
    };
    owner.filter(|o| *o != obs.agent)
}

/// Whether an agreement the agent sees lets it do this to the owner's thing.
fn permitted_seen(obs: &Observation, action: &Action) -> bool {
    let Some(owner) = owner_seen(obs, action) else { return false };
    obs.agreements.iter().any(|a| a.with == owner && a.terms.iter().any(|t| t.by == owner && matches!(&t.duty, Duty::Permit(d) if covers_seen(d, action, obs))))
}

/// The chance that at least one of the people in view notices what the agent does.
fn chance_noticed(obs: &Observation, s: &Settings) -> f64 {
    let unseen: f64 = obs
        .people
        .iter()
        .map(|p| {
            1.0 - match p.doing {
                Some(ActionKind::Observe) => s.notice_chance_observing,
                None | Some(ActionKind::Wait) => s.notice_chance_idle,
                Some(ActionKind::Rest | ActionKind::RestAt) => s.notice_chance_asleep,
                Some(_) => s.notice_chance_busy,
            }
        })
        .product();
    1.0 - unseen
}

/// What doing this costs beyond its forecast: scruples, and what may come of being noticed.
///
/// For a step that would bring into the agent's hands, or use up, goods that are another's,
/// without a permit: its scruples, and the chance of being noticed (certain if the owner is in
/// view) times what it assumes that costs. For an attack: its scruples and what it assumes it
/// costs, less what it gains from hurting someone it holds a grudge against. Nothing here says
/// what such a step is called.
pub fn harm_cost(b: &ReadableBrain, state: &Observation, step: &Action) -> f64 {
    let s = b.settings();
    // What it has come to suspect of this kind of act counts against doing it.
    let suspect = if s.suspicion_cost > 0.0 { s.suspicion_cost * b.suspicion.get(crate::brain::suspicion::ActKind::of(step, &b.object_kinds), s) } else { 0.0 };
    suspect + harm_from_others(b, state, step)
}

/// What a step would cost through other people: scruples, and the fear of what follows.
fn harm_from_others(b: &ReadableBrain, state: &Observation, step: &Action) -> f64 {
    let s = b.settings();
    let fear = s.retaliation_prior * (s.risk_caution_base - state.traits.risk_appetite);
    if let Action::Attack { target } = step {
        let grudge = s.grudge_gain * (s.enemy_trust - b.trust.get(*target, s)).max(0.0);
        return state.traits.scruples * s.scruple_attack + fear - grudge;
    }
    // How much of what the step takes or uses up is another's: what is neither the agent's own
    // nor, lying in a thing or on a floor, in a place that is nobody's.
    let another_s = match *step {
        Action::Take { good, from: Some(object) } | Action::GatherFrom { object, good } => state.objects.iter().find(|v| v.id == object).is_some_and(|v| {
            let there = if matches!(step, Action::Take { .. }) { v.stored[good.index()] } else { v.outputs[good.index()] };
            v.owner.is_some_and(|o| o != state.agent) && there > v.own.get(good.index()).copied().unwrap_or_default()
        }),
        Action::Take { good, from: None } => state.room_owner.is_some_and(|o| o != state.agent) && state.floor[good.index()] > state.floor_own.get(good.index()).copied().unwrap_or_default(),
        Action::Consume { good } => !state.own.is_empty() && state.own[good.index()] < state.holdings[good.index()].min(Qty::UNIT),
        _ => false,
    };
    if !another_s || permitted_seen(state, step) {
        return 0.0;
    }
    let owner_here = owner_seen(state, step).is_some_and(|o| state.people.iter().any(|p| p.id == o));
    let noticed = if owner_here { 1.0 } else { chance_noticed(state, s) };
    state.traits.scruples * s.scruple_take + noticed * fear
}

impl ReadableBrain {
    /// The rise in how the agent judges itself from holding so much more of a good.
    fn rise(&self, obs: &Observation, base: f64, good: GoodId, qty: Qty) -> f64 {
        let mut more = obs.clone();
        more.holdings[good.index()] = more.holdings[good.index()].saturating_add(qty);
        if let Some(own) = more.own.get_mut(good.index()) {
            *own = own.saturating_add(qty);
        }
        self.judge(&more) - base
    }

    /// The fall from holding so much less of a good. What it does not hold it would have to get:
    /// that part costs what a unit of the good is worth to it.
    fn fall(&self, obs: &Observation, base: f64, good: GoodId, qty: Qty) -> f64 {
        let held = obs.holdings[good.index()];
        let part = qty.min(held);
        let mut less = obs.clone();
        less.holdings[good.index()] = held.saturating_sub(part);
        if let Some(own) = less.own.get_mut(good.index()) {
            *own = (*own).min(less.holdings[good.index()]);
        }
        let missing = qty.saturating_sub(held);
        let beyond = if missing > Qty::ZERO { missing.as_f64() * self.rise(obs, base, good, Qty::UNIT).max(0.0) } else { 0.0 };
        (base - self.judge(&less)).max(0.0) + beyond
    }

    /// What a term is worth to `me`, as (what comes in, what goes out), before trust.
    fn value_of_term(&self, obs: &Observation, base: f64, term: &Term) -> (f64, f64) {
        let s = self.settings();
        let mine = term.by == obs.agent;
        match &term.duty {
            Duty::Perform(d) if d.kind == ActionKind::Give && d.good.is_some() => {
                let good = d.good.unwrap_or(GoodId(0));
                if mine { (0.0, self.fall(obs, base, good, d.qty)) } else { (self.rise(obs, base, good, d.qty).max(0.0), 0.0) }
            }
            Duty::Perform(d) if mine => {
                // My time, at what it has come to be worth, and whatever doing it is seen to cost.
                let due = Due { term: 0, deed: *d, qty_left: d.qty, minutes_left: d.minutes, by: obs.now };
                let action = d.as_action(obs, &due, s).filter(|a| offered(obs, a, self.catalogue(), s));
                let (minutes, loss) = match action {
                    Some(a) => {
                        let after = forecast(obs, &a, self.catalogue(), s);
                        let minutes = after.now.0.saturating_sub(obs.now.0).max(d.minutes as u64);
                        let idle = forecast(obs, &Action::Wait { minutes: minutes.min(u32::MAX as u64) as u32 }, self.catalogue(), s);
                        (minutes, (self.judge(&idle) - self.judge(&after)).max(0.0))
                    }
                    None => (d.minutes.max(*s.observe_options_minutes.first().unwrap_or(&60)) as u64, 0.0),
                };
                (0.0, minutes as f64 * self.aspiration.max(0.0) + loss)
            }
            // What another's deed does for me is not forecast; it is worth what deals of its shape brought.
            Duty::Perform(_) | Duty::Refrain(_) => (0.0, 0.0),
            Duty::Permit(_) if mine => (0.0, 0.0),
            Duty::Permit(d) => {
                // The best the permitted actions would do for me now.
                let best = options(obs, self.catalogue(), s)
                    .into_iter()
                    .filter(|a| covers_seen(d, a, obs) && owner_seen(obs, a) == Some(term.by))
                    .map(|a| {
                        let after = forecast(obs, &a, self.catalogue(), s);
                        let minutes = after.now.0.saturating_sub(obs.now.0);
                        let idle = forecast(obs, &Action::Wait { minutes: minutes.min(u32::MAX as u64) as u32 }, self.catalogue(), s);
                        self.judge(&after) - self.judge(&idle)
                    })
                    .fold(0.0, f64::max);
                (best, 0.0)
            }
        }
    }

    /// What the agent's own acceptance of a kind of thing it offers has been: for a give, the
    /// acceptability of the good; for anything else, what offers of that kind met with.
    fn acceptance(&self, kind: ActionKind, good: Option<GoodId>) -> f64 {
        let s = self.settings();
        match (kind, good) {
            (ActionKind::Give, Some(g)) => self.beliefs.acceptability.get(g.index()).copied().unwrap_or(s.acceptability_prior),
            _ => self.accepted.iter().find(|(k, _)| *k == (kind, good)).map_or(s.acceptability_prior, |(_, a)| *a),
        }
    }

    /// Moves the acceptance of what was offered: toward 1 when taken up, toward 0 when declined.
    pub(crate) fn learn_acceptance(&mut self, kind: ActionKind, good: Option<GoodId>, taken: bool, step: f64) {
        let prior = self.settings().acceptability_prior;
        let slot = match (kind, good) {
            (ActionKind::Give, Some(g)) => self.beliefs.acceptability.get_mut(g.index()),
            _ => {
                if !self.accepted.iter().any(|(k, _)| *k == (kind, good)) {
                    self.accepted.push(((kind, good), prior));
                }
                self.accepted.iter_mut().find(|(k, _)| *k == (kind, good)).map(|(_, a)| a)
            }
        };
        if let Some(a) = slot {
            *a += if taken { step * (1.0 - *a) } else { -step * *a };
        }
    }

    /// The best offer the agent can think of making now, with its rate: the gain it expects,
    /// per minute of proposing, times how readily what it offers has been accepted. Remembered
    /// shapes that paid are rebuilt for someone present; the rest are fresh: someone among the
    /// most trusted in view, something to ask for, something to offer, due once or daily.
    fn best_offer(&self, obs: &Observation, rng: &mut SimRng) -> Option<(f64, AgentId, Vec<Term>)> {
        let s = self.settings();
        let partners = self.partners(obs);
        if partners.is_empty() {
            return None;
        }
        let mut best: Option<(f64, AgentId, Vec<Term>)> = None;
        let mut weigh = |with: AgentId, terms: Vec<Term>| {
            let (comes, goes) = value_of_terms(self, obs, with, &terms, None);
            let acceptance = terms.iter().filter(|t| t.by == obs.agent).map(|t| self.acceptance(deed_of(t).kind, deed_of(t).good)).fold(f64::NAN, f64::min);
            let acceptance = if acceptance.is_nan() { s.acceptability_prior } else { acceptance };
            let rate = (comes - goes) / s.agree_minutes.max(1) as f64 * acceptance;
            if comes > goes && best.as_ref().is_none_or(|(r, _, _)| rate > *r) {
                best = Some((rate, with, terms));
            }
        };
        for memory in self.deals.iter().filter(|m| m.mean_rate > s.worth_doing_rate) {
            if let Some(terms) = self.rebuild(&memory.shape, obs, partners[0]) {
                weigh(partners[0], terms);
            }
        }
        for _ in 0..s.offers_considered_per_depth * search_depth(obs.traits.iq, s) {
            let with = partners[rng.random_range(0..partners.len())];
            if let Some(terms) = self.fresh_offer(obs, with, rng, true) {
                weigh(with, terms);
            }
        }
        best
    }

    /// The people in view it would deal with: the most trusted, `partners_base + partners_per_eq × EQ` of them.
    fn partners(&self, obs: &Observation) -> Vec<AgentId> {
        let s = self.settings();
        let mut people: Vec<AgentId> = obs.people.iter().map(|p| p.id).collect();
        people.sort_by(|a, b| self.trust.get(*b, s).total_cmp(&self.trust.get(*a, s)).then(a.cmp(b)));
        let n = (s.partners_base as f64 + s.partners_per_eq * obs.traits.eq).floor().max(1.0) as usize;
        people.truncate(n);
        people
    }

    /// What things would look like from the place of someone in view, as far as the agent can
    /// tell: what they carry and how they are, the same things around them, and needs it cannot
    /// see, taken to be half met. The agent's guess at what an offer is worth to the other.
    fn in_their_place(&self, obs: &Observation, person: &crate::brain::PersonView) -> Observation {
        let s = self.settings();
        let mut theirs = obs.clone();
        theirs.agent = person.id;
        theirs.holdings = person.carrying.clone();
        theirs.own = person.carrying.clone();
        theirs.health = person.health;
        theirs.stress = 0.0;
        for (fill, def) in theirs.needs.iter_mut().zip(&self.catalogue().needs) {
            if matches!(def.kind, crate::data::NeedKind::Drain | crate::data::NeedKind::Reserve) {
                *fill = 0.5;
            }
        }
        let carried: f64 = theirs.holdings.iter().zip(&self.catalogue().goods).map(|(q, g)| q.as_f64() * g.weight).sum();
        theirs.carry_free = (s.carry_capacity - carried).max(0.0);
        theirs.people = vec![crate::brain::PersonView { id: obs.agent, doing: None, carrying: obs.holdings.clone(), health: obs.health }];
        theirs.agreements = Default::default();
        theirs.facts = Default::default();
        theirs.floor_own.iter_mut().for_each(|q| *q = Qty::ZERO);
        theirs
    }

    /// Everything that could be asked of the other, and everything the agent could offer: each as
    /// the term it would be. A deed that would touch a thing of the other party's is that party's
    /// permit; any other is a duty to do it. From the uniform generator, for every kind alike.
    fn askable(&self, obs: &Observation, with: AgentId) -> (Vec<Term>, Vec<Term>) {
        let me = obs.agent;
        let owner = |d: &Deed| d.object.and_then(|o| obs.objects.iter().find(|v| v.id == o)).and_then(|v| v.owner);
        let (mut gets, mut gives) = (Vec::new(), Vec::new());
        let once = Schedule::Once { within: 60 };
        for (doer, deed) in crate::agreement::deeds(obs, with, self.catalogue()) {
            let other = if doer == me { with } else { me };
            if owner(&deed) == Some(other) {
                // The doer would touch the other's thing: what is asked or offered is the permit.
                let term = Term { by: other, duty: Duty::Permit(deed), schedule: once };
                if other == me { gives.push(term) } else { gets.push(term) }
            } else {
                let term = Term { by: doer, duty: Duty::Perform(deed), schedule: once };
                if doer == me { gives.push(term) } else { gets.push(term) }
            }
        }
        (gets, gives)
    }

    /// A fresh offer to `with`: one thing asked, one thing offered, due once within the hour or
    /// daily by a coin. With `wanted`, what is asked for is drawn in proportion to what it is
    /// worth to the agent; otherwise anything at all, as an experiment. Open quantities: of a give
    /// asked, a handful or what the other carries; of a give offered, as much as makes what goes
    /// out `ask_share` of what comes in, at most what is held; an open length, the shortest watch.
    fn fresh_offer(&self, obs: &Observation, with: AgentId, rng: &mut SimRng, wanted: bool) -> Option<Vec<Term>> {
        let s = self.settings();
        let me = obs.agent;
        let person = obs.people.iter().find(|p| p.id == with)?;
        let (gets, gives) = self.askable(obs, with);
        if gets.is_empty() || gives.is_empty() {
            return None;
        }
        let base = self.judge(obs);
        let handful = Qty::from_f64(s.handle_units);
        let fill = |term: &Term| -> Term {
            let mut d = *deed_of(term);
            if d.kind == ActionKind::Give && d.qty == Qty::ZERO {
                let has = if term.by == me { obs.holdings.get(d.good.map_or(0, |g| g.index())).copied() } else { person.carrying.get(d.good.map_or(0, |g| g.index())).copied() };
                d.qty = handful.min(has.unwrap_or_default());
            }
            if matches!(d.kind, ActionKind::Observe | ActionKind::Rest | ActionKind::RestAt | ActionKind::Wait) && d.minutes == 0 {
                d.minutes = *s.observe_options_minutes.first().unwrap_or(&60);
            }
            Term { duty: match term.duty { Duty::Perform(_) => Duty::Perform(d), Duty::Refrain(_) => Duty::Refrain(d), Duty::Permit(_) => Duty::Permit(d) }, ..*term }
        };
        // What to ask for.
        let get = if wanted {
            let worth: Vec<f64> = gets.iter().map(|t| self.value_of_term(obs, base, &fill(t)).0.max(0.0)).collect();
            let total: f64 = worth.iter().sum();
            if total <= 0.0 {
                return None;
            }
            let mut at = rng.random::<f64>() * total;
            let mut pick = gets.len() - 1;
            for (i, w) in worth.iter().enumerate() {
                if at < *w {
                    pick = i;
                    break;
                }
                at -= w;
            }
            fill(&gets[pick])
        } else {
            fill(&gets[rng.random_range(0..gets.len())])
        };
        // What to offer: in proportion to what it would be worth to someone in the other's place,
        // by the same rule the agent values what it is offered. (As an experiment, anything.)
        let mut give = if wanted {
            let theirs = self.in_their_place(obs, person);
            let their_base = self.judge(&theirs);
            let worth: Vec<f64> = gives
                .iter()
                .map(|t| {
                    // Only what the agent holds can be given; and by the rule, only a give or a
                    // permit is worth anything to someone who has never had such a deal.
                    let held = give_of(t).is_none_or(|(_, good, _)| obs.holdings[good.index()] > Qty::ZERO);
                    if held { self.value_of_term(&theirs, their_base, &fill(t)).0.max(0.0) } else { 0.0 }
                })
                .collect();
            let total: f64 = worth.iter().sum();
            if total <= 0.0 {
                return None;
            }
            let mut at = rng.random::<f64>() * total;
            let mut pick = gives.len() - 1;
            for (i, w) in worth.iter().enumerate() {
                if at < *w {
                    pick = i;
                    break;
                }
                at -= w;
            }
            fill(&gives[pick])
        } else {
            fill(&gives[rng.random_range(0..gives.len())])
        };
        let schedule = if rng.random::<f64>() < 0.5 { Schedule::Once { within: 60 } } else { Schedule::Every { period: 1440 } };
        // How much of a good to offer: so that what goes out is `ask_share` of what comes in.
        if let Duty::Perform(d) = &mut give.duty
            && d.kind == ActionKind::Give
            && let Some(good) = d.good
        {
            let held = obs.holdings[good.index()];
            if held == Qty::ZERO {
                return None;
            }
            let comes = self.value_of_term(obs, base, &get).0 * self.trust.get(with, s);
            let all = self.fall(obs, base, good, held);
            let share = if all > 0.0 { (self.ask_share * comes / all).clamp(0.0, 1.0) } else { 1.0 };
            d.qty = Qty::from_f64(held.as_f64() * share).min(held).max(Qty(1));
        }
        Some(vec![Term { schedule, ..get }, Term { schedule, ..give }])
    }

    /// Terms of a remembered shape for someone present, if the shape can be rebuilt from kinds
    /// and goods alone: a duty to give is quantified as in a fresh offer.
    fn rebuild(&self, shape: &DealShape, obs: &Observation, with: AgentId) -> Option<Vec<Term>> {
        let s = self.settings();
        let me = obs.agent;
        let person = obs.people.iter().find(|p| p.id == with)?;
        let base = self.judge(obs);
        let handful = Qty::from_f64(s.handle_units);
        let mut terms = Vec::new();
        for (kind, good) in &shape.theirs {
            let good = (*good)?;
            if *kind != ActionKind::Give {
                return None;
            }
            let qty = handful.min(person.carrying.get(good.index()).copied().unwrap_or_default());
            if qty == Qty::ZERO {
                return None;
            }
            terms.push(Term { by: with, duty: Duty::Perform(Deed { good: Some(good), qty, toward: Some(me), ..Deed::of(*kind) }), schedule: Schedule::Once { within: 60 } });
        }
        let comes: f64 = terms.iter().map(|t| self.value_of_term(obs, base, t).0).sum::<f64>() * self.trust.get(with, s);
        let n = shape.mine.len().max(1) as f64;
        for (kind, good) in &shape.mine {
            let good = (*good)?;
            if *kind != ActionKind::Give {
                return None;
            }
            let held = obs.holdings[good.index()];
            if held == Qty::ZERO {
                return None;
            }
            let all = self.fall(obs, base, good, held);
            let share = if all > 0.0 { (self.ask_share * comes / n / all).clamp(0.0, 1.0) } else { 1.0 };
            let qty = Qty::from_f64(held.as_f64() * share).min(held).max(Qty(1));
            terms.push(Term { by: me, duty: Duty::Perform(Deed { good: Some(good), qty, toward: Some(with), ..Deed::of(*kind) }), schedule: Schedule::Once { within: 60 } });
        }
        if terms.is_empty() { None } else { Some(terms) }
    }

    /// The offer to make now, if one beats `beat` (the best plan's rate) and is worth making.
    pub(crate) fn offer_beating(&mut self, obs: &Observation, beat: f64, rng: &mut SimRng) -> Option<(AgentId, Vec<Term>)> {
        if obs.people.is_empty() {
            return None;
        }
        let (rate, with, terms) = self.best_offer(obs, rng)?;
        (rate > beat && rate > self.settings().worth_doing_rate).then_some((with, terms))
    }

    /// A random valid offer to someone in view, whatever it is worth: how an untried shape is ever tried.
    pub(crate) fn random_offer(&self, obs: &Observation, rng: &mut SimRng) -> Option<(AgentId, Vec<Term>)> {
        let partners = self.partners(obs);
        if partners.is_empty() {
            return None;
        }
        let with = partners[rng.random_range(0..partners.len())];
        self.fresh_offer(obs, with, rng, false).map(|terms| (with, terms))
    }

    /// How a proposal is answered: accept if what comes in exceeds what goes out by the margin of
    /// caution; otherwise, if the agent is to give goods, counter with those quantities scaled
    /// down, unless that leaves less than `counter_min` of them; else reject. A counter to its
    /// own offer is accepted or rejected, never countered again.
    pub(crate) fn answer(&mut self, obs: &Observation, p: &Proposal) -> Reply {
        let s = self.settings().clone();
        let (comes, goes) = value_of_terms(self, obs, p.from, &p.terms, p.days);
        let margin = 1.0 + s.offer_caution * (1.0 - obs.traits.risk_appetite);
        if comes > goes * margin {
            return Reply::Accept;
        }
        let countering_mine = self.last_offer.as_ref().is_some_and(|(with, _)| *with == p.from);
        let i_give = p.terms.iter().any(|t| t.by == obs.agent && give_of(t).is_some());
        if countering_mine || !i_give || goes <= 0.0 {
            return Reply::Reject;
        }
        let f = comes / (goes * margin);
        if f < s.counter_min {
            return Reply::Reject;
        }
        let terms = p
            .terms
            .iter()
            .map(|t| match (&t.duty, t.by == obs.agent) {
                (Duty::Perform(d), true) if d.kind == ActionKind::Give => Term { duty: Duty::Perform(Deed { qty: Qty::from_f64(d.qty.as_f64() * f).max(Qty(1)), ..*d }), ..*t },
                _ => *t,
            })
            .collect();
        Reply::Counter(terms)
    }

    /// The plan that does what the agent owes now, if any does better than `beat`: per duty that
    /// can be turned into an action it could do, that action at the rate of its own gain, plus
    /// what the rest of the agreement is still worth to it if anything, plus its scruples about
    /// breaking its word, per minute the action takes.
    pub(crate) fn duty_beating(&self, obs: &Observation, beat: f64) -> Option<(f64, Action)> {
        let s = self.settings();
        let mut best: Option<(f64, Action)> = None;
        for a in obs.agreements.iter() {
            for due in &a.due {
                let Some(action) = due.deed.as_action(obs, due, s).filter(|x| offered(obs, x, self.catalogue(), s)) else { continue };
                let after = forecast(obs, &action, self.catalogue(), s);
                let minutes = after.now.0.saturating_sub(obs.now.0).max(1);
                let idle = forecast(obs, &Action::Wait { minutes: minutes.min(u32::MAX as u64) as u32 }, self.catalogue(), s);
                let gain = self.judge(&after) - self.judge(&idle);
                let rate = (gain + self.rest_worth(obs, a).max(0.0) + obs.traits.scruples * s.scruple_breach) / minutes as f64;
                if rate > beat && best.as_ref().is_none_or(|(r, _)| rate > *r) {
                    best = Some((rate, action));
                }
            }
        }
        best
    }

    /// What an agreement is still worth to the agent: what is yet to come from the other (a term
    /// due once that it knows was kept is not), less what it is yet to give.
    fn rest_worth(&self, obs: &Observation, a: &AgreementView) -> f64 {
        let received = |t: usize| obs.facts.iter().any(|f| matches!(&f.what, What::Kept { agreement, by, term } if *agreement == a.id && *by == a.with && *term as usize == t));
        let rest: Vec<Term> = a
            .terms
            .iter()
            .enumerate()
            .filter(|(t, term)| match term.schedule {
                Schedule::Once { .. } if term.by == a.with => !received(*t),
                Schedule::Once { .. } => a.due.iter().any(|d| d.term as usize == *t),
                _ => true,
            })
            .map(|(_, term)| *term)
            .collect();
        let days = a.ends.map(|end| (end.0.saturating_sub(obs.now.0) / DAY).min(u32::MAX as u64) as u32);
        let (comes, goes) = value_of_terms(self, obs, a.with, &rest, days);
        comes - goes
    }

    /// Looks at what the agent's running agreements have brought: every `deal_review_days` each
    /// has run, and when it is gone. Did the agent get better off while it ran? The answer is
    /// remembered by the agreement's shape, as a routine's rate is by its steps.
    pub(crate) fn review_deals(&mut self, obs: &Observation) {
        if self.open_deals.is_empty() {
            return;
        }
        let s = self.settings().clone();
        let now_standing = self.judge(obs);
        let mut open = std::mem::take(&mut self.open_deals);
        open.retain_mut(|deal| {
            let gone = !obs.agreements.iter().any(|a| a.id == deal.id);
            let due = obs.now.0.saturating_sub(deal.reviewed.0) >= s.deal_review_days as u64 * DAY;
            if gone || due {
                let minutes = obs.now.0.saturating_sub(deal.made.0).max(1);
                self.remember_deal(&deal.shape, (now_standing - deal.then) / minutes as f64);
                deal.reviewed = obs.now;
            }
            !gone
        });
        self.open_deals = open;
    }

    /// One more look at a shape's return.
    pub fn remember_deal(&mut self, shape: &DealShape, rate: f64) {
        let limit = self.settings().max_deals.max(1);
        match self.deals.iter_mut().find(|m| m.shape == *shape) {
            Some(m) => {
                m.mean_rate = (m.mean_rate * m.runs as f64 + rate) / (m.runs as f64 + 1.0);
                m.runs += 1;
            }
            None => self.deals.push(DealMemory { shape: shape.clone(), mean_rate: rate, runs: 1 }),
        }
        while self.deals.len() > limit {
            let worst = self.deals.iter().enumerate().min_by(|(_, a), (_, b)| a.mean_rate.total_cmp(&b.mean_rate)).map(|(i, _)| i).unwrap_or(0);
            self.deals.remove(worst);
        }
    }
}

/// What the terms are worth to the agent `obs` is of, as (in, out): what it is to receive, by its
/// trust in the other, less what it is to give or do. A term due once counts once; a repeating
/// one, as often as it comes round in `agreement_horizon_days` (or in `days`, if that is
/// shorter). What deals of this shape were found to bring is added to what comes in.
pub fn value_of_terms(b: &ReadableBrain, obs: &Observation, with: AgentId, terms: &[Term], days: Option<u32>) -> (f64, f64) {
    let s = b.settings();
    let horizon = s.agreement_horizon_days.min(days.map_or(f64::INFINITY, |d| d as f64)) * DAY as f64;
    let base = b.judge(obs);
    let (mut comes, mut goes, mut runs) = (0.0, 0.0, 0.0f64);
    for term in terms {
        let times = match term.schedule {
            Schedule::Once { within } => {
                runs = runs.max(within as f64);
                1.0
            }
            Schedule::Every { period } => {
                runs = runs.max(horizon);
                (horizon / period.max(1) as f64).max(1.0)
            }
            Schedule::When { .. } | Schedule::On { .. } => 1.0,
        };
        let (i, o) = b.value_of_term(obs, base, term);
        comes += times * i;
        goes += times * o;
    }
    let remembered = b.deals.iter().find(|m| m.shape == shape_of(terms, obs.agent)).map_or(0.0, |m| m.mean_rate * runs);
    (comes * b.trust.get(with, s) + remembered, goes)
}
