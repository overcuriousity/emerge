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
                What::Agreed { a, b, terms, .. } => {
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
                    if let Some((_, terms)) = self.last_offer.take() {
                        for (by, good, _) in terms.iter().filter_map(give_of) {
                            if by == me
                                && let Some(acc) = self.beliefs.acceptability.get_mut(good.index())
                            {
                                *acc -= s.belief_learning * *acc;
                            }
                        }
                    }
                }
                What::Kept { .. } | What::Broke { .. } | What::Declined { .. } | What::Ended { .. } => {}
            }
        }
    }
}
