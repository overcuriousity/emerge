//! The readable brain: a short search over what it expects, with reasons that can be read.

use rand::RngExt;
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::brain::valuation::Beliefs;
use crate::brain::{Brain, Choice, Observation};
use crate::brain::model::{forecast, offered, options};
use crate::brain::valuation::{RouteMemo, distress, estate, potential_tiers_with, presses, standing_tiers};
use crate::data::{Catalogue, RoutineDef, Settings, StepDef};
use crate::units::{Minutes, NeedId, ObjectId, ObjectTypeId, Qty};
use crate::world::SimRng;

/// How many steps ahead an agent of this IQ looks.
pub fn search_depth(iq: f64, s: &Settings) -> usize {
    let steps = 1.0 + ((iq - s.search_iq_floor) / s.search_iq_step).floor();
    (steps.clamp(1.0, s.search_depth_max as f64) as usize).max(1)
}

/// How many sequences it keeps in mind at each step.
pub fn search_width(iq: f64, s: &Settings) -> usize {
    s.search_width_per_depth * search_depth(iq, s) + s.search_width_base
}

/// The relative error of its estimates, as a standard deviation.
pub fn estimate_noise_sd(iq: f64, s: &Settings) -> f64 {
    ((s.noise_iq_ceiling - iq) / s.noise_iq_scale).clamp(s.noise_min, s.noise_max)
}

/// A sequence of actions and what the brain believes it gains per minute.
#[derive(Clone, Debug, PartialEq)]
pub struct Scored {
    pub actions: Vec<Action>,
    pub rate: f64,
}

/// How well off the agent judges itself in a state: needs, and part of what its goods could become.
pub fn standing_of(o: &Observation, cat: &Catalogue, s: &Settings) -> f64 {
    standing_with(o, None, cat, s, None)
}

/// As [`standing_of`], with a memo of routes shared by the forecasts of one search.
fn standing_with(o: &Observation, beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings, memo: Option<&mut RouteMemo>) -> f64 {
    // What it holds, and what it has elsewhere: its own goods in things it sees, and its machines.
    let standing = if s.owned_value_share > 0.0 || s.durable_share > 0.0 {
        let having: Vec<Qty> = o.holdings.iter().zip(estate(o, cat, s)).map(|(held, more)| held.saturating_add(Qty::from_f64(more))).collect();
        let (direct, tiers) = potential_tiers_with(&having, o, beliefs, cat, s, memo);
        standing_tiers(&o.needs, &direct, &tiers, o.stress, cat, s)
    } else {
        let (direct, tiers) = potential_tiers_with(&o.holdings, o, beliefs, cat, s, memo);
        standing_tiers(&o.needs, &direct, &tiers, o.stress, cat, s)
    };
    // Health counts like a need: what is lost of it, raised to the urgency exponent.
    if s.health_weight > 0.0 { standing - s.health_weight * (1.0 - o.health).clamp(0.0, 1.0).powf(s.urgency_exponent) } else { standing }
}

/// How a state looks to the agent: how well off it would be after doing nothing more for
/// `foresight_minutes` from it. What a step sets going (a machine fed, a room left) then counts
/// for the step. With no foresight, the state as it stands.
fn outlook(o: &Observation, beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings, memo: Option<&mut RouteMemo>) -> f64 {
    if s.foresight_minutes == 0 {
        return standing_with(o, beliefs, cat, s, memo);
    }
    standing_with(&forecast(o, &Action::Wait { minutes: s.foresight_minutes }, cat, s), beliefs, cat, s, memo)
}

/// What one step gained: how much better off `next` is than having done nothing for the same time
/// since `prev` (needs drained, and whatever else time does: the air breathed, food spoiled, a
/// fouled room), so that only the step's own effect counts. `next_standing` is `standing_of(next)`.
fn step_gain(prev: &Observation, next: &Observation, next_standing: f64, beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings) -> f64 {
    next_standing - idle_standing(prev, next.now.0.saturating_sub(prev.now.0), beliefs, cat, s, None)
}

/// How well off the agent would be after doing nothing for `minutes` from `prev`.
fn idle_standing(prev: &Observation, minutes: u64, beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings, memo: Option<&mut RouteMemo>) -> f64 {
    if minutes == 0 {
        return outlook(prev, beliefs, cat, s, memo);
    }
    let idle = forecast(prev, &Action::Wait { minutes: minutes.min(u32::MAX as u64) as u32 }, cat, s);
    outlook(&idle, beliefs, cat, s, memo)
}

/// The gain per minute along a sequence of states, one per step and the last after it: each step
/// is measured against idling for that step's own length, and the gains are summed. Measuring a
/// whole long plan against idling for its whole length would favour long plans, since needs weigh
/// by their emptiness squared and a long idle empties them far.
pub fn rate_along(states: &[Observation], cat: &Catalogue, s: &Settings) -> f64 {
    rate_along_with(states, None, cat, s)
}

/// As [`rate_along`], judged with what the agent believes about exchange.
pub fn rate_along_with(states: &[Observation], beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings) -> f64 {
    let (Some(first), Some(last)) = (states.first(), states.last()) else { return 0.0 };
    let minutes = last.now.0.saturating_sub(first.now.0);
    if minutes == 0 {
        return 0.0;
    }
    let gain: f64 = states.windows(2).map(|w| step_gain(&w[0], &w[1], outlook(&w[1], beliefs, cat, s, None), beliefs, cat, s)).sum();
    gain / minutes as f64
}

/// The states a plan is expected to pass through from `obs`, or none if some step cannot be done.
fn states_along(actions: &[Action], obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings) -> Option<Vec<Observation>> {
    let (first, rest) = actions.split_first()?;
    if !candidates.contains(first) {
        return None;
    }
    let mut states = vec![obs.clone(), forecast(obs, first, cat, s)];
    for step in rest {
        let state = states.last().expect("never empty");
        if !offered(state, step, cat, s) {
            return None;
        }
        let next = forecast(state, step, cat, s);
        states.push(next);
    }
    Some(states)
}

/// The plan without the steps that add nothing: a step is left out when the rest can still be
/// done and gains no less per minute, to within `worth_doing_rate`. The search lets such a step
/// ride along with a good one, since the agent's error is applied to a plan as a whole; this
/// compares a plan with its own parts without that error. Does nothing while `worth_doing_rate`
/// is zero.
pub fn without_idle_steps(actions: Vec<Action>, obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings) -> Vec<Action> {
    without_idle_steps_with(actions, obs, candidates, None, cat, s)
}

/// As [`without_idle_steps`], judged with what the agent believes about exchange.
pub fn without_idle_steps_with(mut actions: Vec<Action>, obs: &Observation, candidates: &[Action], beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings) -> Vec<Action> {
    if s.worth_doing_rate <= 0.0 {
        return actions;
    }
    let rate = |plan: &[Action]| states_along(plan, obs, candidates, cat, s).map(|states| rate_along_with(&states, beliefs, cat, s));
    let Some(mut best) = rate(&actions) else { return actions };
    let mut i = 0;
    while actions.len() > 1 && i < actions.len() {
        let mut shorter = actions.clone();
        shorter.remove(i);
        match rate(&shorter) {
            Some(r) if r >= best - s.worth_doing_rate => {
                actions = shorter;
                best = r;
                i = 0;
            }
            _ => i += 1,
        }
    }
    actions
}

/// The gain per minute of ending up in `end` rather than having done nothing since `start`.
pub fn rate_between(start: &Observation, end: &Observation, cat: &Catalogue, s: &Settings) -> f64 {
    rate_along(&[start.clone(), end.clone()], cat, s)
}

struct Node {
    actions: Vec<Action>,
    state: Observation,
    /// What the steps so far gained, summed, before the agent's error is applied.
    gain: f64,
    rate: f64,
    found: usize,
}

/// The best sequences the agent can find, best first, by beam search over its own forecasts.
/// Each estimate is blurred by the agent's error. Never empty: with nothing else to do,
/// the answer is to wait, at rate zero.
pub fn search(obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings, rng: &mut SimRng) -> Vec<Scored> {
    search_with(obs, candidates, cat, s, rng, None, &|_, _| 0.0)
}

/// As [`search`], judged with what the agent believes about exchange, and with a cost the brain
/// puts on a step beyond what its forecast shows (taken from the step's gain).
pub fn search_with(obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings, rng: &mut SimRng, beliefs: Option<&Beliefs>, extra_cost: &dyn Fn(&Observation, &Action) -> f64) -> Vec<Scored> {
    let depth = search_depth(obs.traits.iq, s);
    let width = search_width(obs.traits.iq, s);
    // An agent whose IQ is not a number gets the largest error rather than a crash.
    let sd = estimate_noise_sd(obs.traits.iq, s);
    let sd = if sd.is_finite() && sd >= 0.0 { sd } else { s.noise_max };
    let noise = Normal::new(0.0, sd).unwrap_or_else(|_| Normal::new(0.0, 0.0).expect("zero deviation is valid"));

    let mut found = 0;
    let mut memo = RouteMemo::default();
    let mut extend = |from: &[Action], state: &Observation, gain_so_far: f64, steps: &[Action], rng: &mut SimRng| -> Vec<Node> {
        let mut out = Vec::new();
        // What idling from this state for so many minutes would leave: the same for every step of
        // that length, so worked out once. (Speed only; the numbers are those of `step_gain`.)
        let mut idle: Vec<(u64, f64)> = Vec::new();
        // One step from a state: where it leads and what it gains over idling as long, or none
        // for a step that is waiting by another name.
        let mut judge = |state: &Observation, step: &Action, idle: &mut Vec<(u64, f64)>| -> Option<(Observation, f64)> {
            let next = forecast(state, step, cat, s);
            let minutes = next.now.0.saturating_sub(state.now.0);
            let baseline = match idle.iter().find(|(m, _)| *m == minutes) {
                Some((_, standing)) => *standing,
                None => {
                    let standing = idle_standing(state, minutes, beliefs, cat, s, Some(&mut memo));
                    idle.push((minutes, standing));
                    standing
                }
            };
            let step_gain = outlook(&next, beliefs, cat, s, Some(&mut memo)) - baseline - extra_cost(state, step);
            // A step that leaves exactly what idling would is waiting by another name, and waiting
            // is not searched: idling first makes whatever follows score better, for nothing.
            if s.worth_doing_rate > 0.0 && step_gain == 0.0 && minutes > 0 && extra_cost(state, step) == 0.0 && next == forecast(state, &Action::Wait { minutes: minutes.min(u32::MAX as u64) as u32 }, cat, s) {
                return None;
            }
            Some((next, step_gain))
        };
        let mut push = |actions: Vec<Action>, state: Observation, gain: f64, rng: &mut SimRng, out: &mut Vec<Node>| {
            let minutes = state.now.0.saturating_sub(obs.now.0);
            // The error misjudges how much, never whether: it cannot make a loss look like a gain.
            let rate = if minutes == 0 { 0.0 } else { gain / minutes as f64 } * { let factor = 1.0 + noise.sample(rng); if s.noise_keeps_sign { factor.max(0.0) } else { factor } };
            out.push(Node { actions, state, gain, rate, found });
            found += 1;
        };
        for step in steps.iter().filter(|a| !matches!(a, Action::Wait { .. })) {
            let Some((next, step_gain)) = judge(state, step, &mut idle) else { continue };
            let gain = gain_so_far + step_gain;
            let mut actions = from.to_vec();
            actions.push(*step);
            // With no room left to carry, setting something down and picking something up is
            // looked at as one move: by itself the setting down gains nothing, and an agent that
            // looks one step ahead would never see what it is for.
            if s.swap_when_full && state.carry_free <= crate::units::NO_ROOM && next.carry_free > crate::units::NO_ROOM {
                let mut idle_after: Vec<(u64, f64)> = Vec::new();
                for follow in options(&next, cat, s).iter().filter(|a| !matches!(a, Action::Wait { .. })) {
                    let Some((after, follow_gain)) = judge(&next, follow, &mut idle_after) else { continue };
                    if after.carry_free < next.carry_free {
                        let mut both = actions.clone();
                        both.push(*follow);
                        push(both, after, gain + follow_gain, rng, &mut out);
                    }
                }
            }
            push(actions, next, gain, rng, &mut out);
        }
        out
    };
    let best_first = |a: &Node, b: &Node| b.rate.total_cmp(&a.rate).then(a.actions.len().cmp(&b.actions.len())).then(a.found.cmp(&b.found));

    let mut kept: Vec<Node> = Vec::new();
    let mut frontier = extend(&[], obs, 0.0, candidates, rng);
    for level in 0..depth {
        frontier.sort_by(best_first);
        // Which to follow further: the best by rate, but at most two whose last step is of one
        // kind, as long as others are left. A step that gains little by itself but opens the way
        // (melting ice, to drink) is then not crowded out by many ways of doing one thing
        // (resting, one for every bed and seat).
        if frontier.len() > width {
            const OF_A_KIND: usize = 2;
            let mut kinds: Vec<(Option<crate::action::ActionKind>, usize)> = Vec::new();
            let mut keep: Vec<usize> = Vec::with_capacity(width);
            let mut passed: Vec<usize> = Vec::new();
            for (i, node) in frontier.iter().enumerate() {
                if keep.len() == width {
                    break;
                }
                let kind = node.actions.last().map(|a| a.kind());
                let at = match kinds.iter().position(|(k, _)| *k == kind) {
                    Some(at) => at,
                    None => {
                        kinds.push((kind, 0));
                        kinds.len() - 1
                    }
                };
                if kinds[at].1 < OF_A_KIND {
                    kinds[at].1 += 1;
                    keep.push(i);
                } else {
                    passed.push(i);
                }
            }
            keep.extend(passed.into_iter().take(width - keep.len()));
            keep.sort_unstable();
            let mut picked = Vec::with_capacity(width);
            for (i, node) in std::mem::take(&mut frontier).into_iter().enumerate() {
                if keep.binary_search(&i).is_ok() {
                    picked.push(node);
                }
            }
            frontier = picked;
        }
        let mut next = Vec::new();
        if level + 1 < depth {
            for node in &frontier {
                next.extend(extend(&node.actions, &node.state, node.gain, &options(&node.state, cat, s), rng));
            }
        }
        kept.append(&mut frontier);
        frontier = next;
        if frontier.is_empty() {
            break;
        }
    }

    if kept.is_empty() {
        let wait = candidates.iter().copied().find(|a| matches!(a, Action::Wait { .. })).unwrap_or(Action::Wait { minutes: s.wait_minutes });
        return vec![Scored { actions: vec![wait], rate: 0.0 }];
    }
    kept.sort_by(best_first);
    kept.into_iter().map(|n| Scored { actions: n.actions, rate: n.rate }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::model::options;
    use crate::brain::observe;
    use crate::testkit::*;
    use crate::units::*;

    fn obs() -> Observation {
        observe(&world(1), AgentId(0))
    }

    #[test]
    fn iq_sets_depth_width_and_noise() {
        let s = settings();
        let d = |iq| search_depth(iq, &s);
        assert_eq!((d(60.0), d(70.0), d(100.0), d(115.0), d(160.0)), (1, 1, 3, 4, 5));
        assert_eq!(search_width(100.0, &s), 8);
        assert!(near(estimate_noise_sd(100.0, &s), 0.30));
        assert!(near(estimate_noise_sd(140.0, &s), 0.02));
        assert!(near(estimate_noise_sd(40.0, &s), 0.60));
    }

    #[test]
    fn a_thirsty_agent_with_water_drinks() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs();
        o.traits.iq = 130.0;
        o.needs = vec![0.1, 0.9, 0.9, 0.9, 0.9];
        let best = &search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1))[0];
        assert_eq!(best.actions[0], Action::Consume { good: WATER });
        assert!(best.rate > 0.0);
    }

    #[test]
    fn a_thirsty_agent_without_water_gathers_then_drinks_if_it_can_look_two_steps() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs();
        o.holdings.fill(Qty::ZERO);
        o.needs = vec![0.1, 0.9, 0.9, 0.0, 0.9];
        o.traits.iq = 130.0;
        let best = &search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1))[0];
        assert_eq!(&best.actions[..2], &[Action::Gather { source: SourceId(0) }, Action::Consume { good: WATER }]);
    }

    #[test]
    fn an_agent_that_looks_one_step_cannot_find_gather_then_drink() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs();
        o.holdings.fill(Qty::ZERO);
        o.needs = vec![0.1, 0.9, 0.9, 0.0, 0.9];
        o.traits.iq = 70.0;
        assert!(search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1)).iter().all(|x| x.actions.len() == 1));
    }

    #[test]
    fn an_agent_that_looks_one_step_still_fetches_water_when_thirsty() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs();
        o.holdings.fill(Qty::ZERO);
        o.needs = vec![0.1, 0.9, 0.9, 0.0, 0.9];
        o.traits.iq = 70.0;
        let hits = (0..50u64).filter(|k| search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(*k))[0].actions == [Action::Gather { source: SourceId(0) }]).count();
        assert!(hits >= 45, "{hits} of 50");
    }

    #[test]
    fn a_tired_agent_rests() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs();
        o.traits.iq = 130.0;
        o.needs = vec![1.0, 1.0, 0.05, 1.0, 1.0];
        assert!(matches!(search(&o, &options(&o, &cat, &s), &cat, &s, &mut rng(1))[0].actions[0], Action::Rest { .. }));
    }

    #[test]
    fn search_is_deterministic_and_never_returns_empty() {
        let (cat, s) = (catalogue(), settings());
        let o = obs();
        let c = options(&o, &cat, &s);
        assert_eq!(search(&o, &c, &cat, &s, &mut rng(9)), search(&o, &c, &cat, &s, &mut rng(9)));
        let only_wait = [Action::Wait { minutes: 30 }];
        let r = search(&o, &only_wait, &cat, &s, &mut rng(9));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].actions, vec![Action::Wait { minutes: 30 }]);
        assert_eq!(r[0].rate, 0.0);
    }

    /// An error of estimate misjudges how much, never whether: a loss is not taken for a gain.
    #[test]
    fn an_estimate_error_never_turns_a_loss_into_a_gain() {
        let (cat, mut s) = (catalogue(), settings());
        s.noise_keeps_sign = true;
        let mut o = obs();
        o.traits.iq = 60.0;
        let c = options(&o, &cat, &s);
        // Every step costs more than anything gains.
        let dear = |_: &Observation, _: &Action| 1000.0;
        for k in 0..300u64 {
            let best = &search_with(&o, &c, &cat, &s, &mut rng(k), None, &dear)[0];
            assert!(best.rate <= 0.0, "seed {k}: {:?} at {}", best.actions, best.rate);
        }
    }

    #[test]
    fn low_iq_estimates_scatter_more() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs();
        o.needs = vec![0.1, 0.9, 0.9, 0.9, 0.9];
        let drink = [Action::Consume { good: WATER }];
        let spread = |iq: f64| {
            let mut o = o.clone();
            o.traits.iq = iq;
            let r: Vec<f64> = (0..200u64)
                .map(|k| search(&o, &drink, &cat, &s, &mut rng(k)).iter().find(|x| x.actions == drink).map(|x| x.rate).unwrap())
                .collect();
            let m = r.iter().sum::<f64>() / r.len() as f64;
            (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / r.len() as f64).sqrt()
        };
        assert!(spread(70.0) > 5.0 * spread(130.0));
    }
}

/// A sequence of actions the agent has carried out, with what it actually gained per minute.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    pub actions: Vec<Action>,
    pub mean_rate: f64,
    pub runs: u32,
}

/// How many decisions were made in each way. This is what makes the brain's habits visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionCounts {
    /// Repeated the routine used last, without looking further.
    pub habit: u64,
    /// Looked, and a remembered routine beat what the search found.
    pub known: u64,
    /// Looked, and went with what the search found.
    pub searched: u64,
    /// Tried a random sequence.
    pub experiment: u64,
    /// Looked, found nothing worth doing, and waited.
    #[serde(default)]
    pub idle: u64,
    /// Proposed terms to someone.
    #[serde(default)]
    pub offered: u64,
    /// Did what it owed under an agreement.
    #[serde(default)]
    pub duty: u64,
}

/// The first brain: it searches a few steps ahead, remembers what paid off, sticks with what
/// is good enough, and tries something new when it is doing badly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReadableBrain {
    pub routines: Vec<Routine>,
    /// The gain per minute the agent has come to expect; a moving average of what it got.
    pub aspiration: f64,
    pub beliefs: Beliefs,
    /// The routine used last, as an index into `routines`.
    pub last: Option<usize>,
    pub made: DecisionCounts,
    /// The kind of every object it has seen, by ID, so that a routine can be moved to another
    /// object of the same kind when the one it names is out of sight.
    #[serde(default)]
    pub object_kinds: Vec<(ObjectId, ObjectTypeId)>,
    /// How many routines it was given and has never carried out: the first so many of `routines`.
    /// They are not ranked against what it has tried, and fade when left unused.
    #[serde(default)]
    pub untried: usize,
    /// When it was given them.
    #[serde(default)]
    pub untried_since: Minutes,
    /// How far it trusts each agent it has had to do with.
    #[serde(default)]
    pub trust: crate::brain::social::Trust,
    /// The facts it has already folded into trust and beliefs, oldest first, at most `max_facts`.
    #[serde(default)]
    pub absorbed: Vec<crate::knowledge::FactId>,
    /// The offer it made last, and to whom, until it hears what came of it.
    #[serde(default)]
    pub last_offer: Option<(crate::units::AgentId, Vec<crate::agreement::Term>)>,
    /// What agreements of each shape it has had were found to bring.
    #[serde(default)]
    pub deals: Vec<crate::brain::social::DealMemory>,
    /// Of what it stands to receive, the share it offers to give. Falls as offers are accepted,
    /// rises as they are declined.
    #[serde(default)]
    pub ask_share: f64,
    /// How readily what it offered, other than goods, was taken up: per kind of thing offered.
    #[serde(default)]
    pub accepted: Vec<((crate::action::ActionKind, Option<crate::units::GoodId>), f64)>,
    /// Its agreements that are running, for looking at what they bring.
    #[serde(default)]
    pub open_deals: Vec<crate::brain::social::OpenDeal>,
    /// What it has come to suspect of the kinds of act that came before it was hurt.
    #[serde(default)]
    pub suspicion: crate::brain::suspicion::Suspicion,
    catalogue: Catalogue,
    settings: Settings,
}

impl ReadableBrain {
    pub fn new(cat: &Catalogue, s: &Settings) -> ReadableBrain {
        ReadableBrain {
            routines: Vec::new(),
            aspiration: 0.0,
            beliefs: Beliefs::new(cat, s),
            last: None,
            made: DecisionCounts::default(),
            object_kinds: Vec::new(),
            untried: 0,
            untried_since: Minutes(0),
            trust: Default::default(),
            absorbed: Vec::new(),
            last_offer: None,
            deals: Vec::new(),
            ask_share: s.ask_share_start,
            accepted: Vec::new(),
            open_deals: Vec::new(),
            suspicion: Default::default(),
            catalogue: cat.clone(),
            settings: s.clone(),
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }

    /// How a state looks to it: as [`ReadableBrain::standing`], with its foresight.
    pub fn judge(&self, o: &Observation) -> f64 {
        outlook(o, Some(&self.beliefs), &self.catalogue, &self.settings, None)
    }

    /// How well off it judges itself in a state, with what it believes about exchange.
    pub fn standing(&self, o: &Observation) -> f64 {
        standing_with(o, Some(&self.beliefs), &self.catalogue, &self.settings, None)
    }

    /// Whether this brain was built for the given catalogue and settings.
    pub fn fits(&self, cat: &Catalogue, s: &Settings) -> bool {
        self.catalogue == *cat && self.settings == *s
    }

    /// A random sequence of things that can be done, for trying something new.
    fn experiment(&self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Option<Vec<Action>> {
        let (cat, s) = (&self.catalogue, &self.settings);
        let length = rng.random_range(1..=search_depth(obs.traits.iq, s));
        let mut actions = Vec::with_capacity(length);
        let mut state = obs.clone();
        let mut open: Vec<Action> = candidates.to_vec();
        for _ in 0..length {
            open.retain(|a| !matches!(a, Action::Wait { .. }));
            if open.is_empty() {
                break;
            }
            let step = open[rng.random_range(0..open.len())];
            let next = forecast(&state, &step, cat, s);
            // What it expects to hurt badly it does not try. The loss is what the step is
            // forecast to cost against idling, and what it would cost beyond that (scruples,
            // being noticed), misjudged as its IQ misjudges; how much it will risk grows with its
            // appetite for risk and its stress.
            if s.trial_harm_tolerance > 0.0 {
                let minutes = next.now.0.saturating_sub(state.now.0);
                let loss = idle_standing(&state, minutes, Some(&self.beliefs), cat, s, None) - outlook(&next, Some(&self.beliefs), cat, s, None) + crate::brain::social::harm_cost(self, &state, &step);
                let sd = estimate_noise_sd(obs.traits.iq, s);
                let error = Normal::new(0.0, if sd.is_finite() && sd >= 0.0 { sd } else { s.noise_max }).map_or(0.0, |n| n.sample(rng));
                if loss * (1.0 + error).max(0.0) > s.trial_harm_tolerance * obs.traits.risk_appetite * (1.0 + obs.stress) {
                    break;
                }
            }
            state = next;
            actions.push(step);
            open = options(&state, cat, s);
        }
        if actions.is_empty() { None } else { Some(actions) }
    }

    /// A plan has run its course at this rate; remember it as a routine if it was carried out.
    pub fn learn(&mut self, rate: f64, done: &[Action], completed: bool) {
        if completed {
            let index = match self.routines.iter().position(|r| r.actions == done) {
                Some(i) => i,
                None => {
                    self.routines.push(Routine { actions: done.to_vec(), mean_rate: 0.0, runs: 0 });
                    self.routines.len() - 1
                }
            };
            let index = self.now_tried(index);
            self.record(index, rate);
            self.last = Some(index);
            self.forget_beyond_limit();
        } else if let Some(i) = self.last.filter(|i| self.routines.get(*i).is_some_and(|r| r.actions.starts_with(done))) {
            // A habit that keeps being cut short sinks until it is dropped.
            self.record(i, rate);
        }
        self.aspiration += self.settings.aspiration_smoothing * (rate - self.aspiration);
    }

    /// Remembers the kind of every object in view.
    pub fn learn_objects(&mut self, obs: &Observation) {
        for v in &obs.objects {
            if let Err(at) = self.object_kinds.binary_search_by_key(&v.id, |(id, _)| *id) {
                self.object_kinds.insert(at, (v.id, v.kind));
            }
        }
    }

    /// Adds routines the scenario gives the agent, bound to the objects nearest to it now.
    /// A routine with a step that cannot be bound is skipped.
    pub fn seed(&mut self, routines: &[RoutineDef], obs: &Observation) {
        self.learn_objects(obs);
        for def in routines {
            if let Some(actions) = bind_routine(def, obs, &self.settings) {
                self.routines.insert(self.untried, Routine { actions, mean_rate: def.prior_rate, runs: 1 });
                if let Some(last) = &mut self.last
                    && *last >= self.untried
                {
                    *last += 1;
                }
                self.untried += 1;
                self.untried_since = obs.now;
            }
        }
    }

    /// Per need, whether it presses now.
    fn pressing(&self, obs: &Observation) -> Vec<bool> {
        obs.needs.iter().enumerate().map(|(i, fill)| presses(NeedId(i as u16), *fill, obs.stress, &self.catalogue, &self.settings)).collect()
    }

    /// Records one more run of a routine at the given realised rate.
    fn record(&mut self, index: usize, rate: f64) {
        let r = &mut self.routines[index];
        r.mean_rate = (r.mean_rate * r.runs as f64 + rate) / (r.runs as f64 + 1.0);
        r.runs += 1;
    }

    /// A routine it was given has now been carried out: from here on it stands on what it earns.
    fn now_tried(&mut self, index: usize) -> usize {
        if index >= self.untried {
            return index;
        }
        let routine = self.routines.remove(index);
        self.routines.push(routine);
        self.untried -= 1;
        if let Some(last) = &mut self.last
            && *last > index
        {
            *last -= 1;
        }
        self.routines.len() - 1
    }

    /// Forgets what it was given and never carried out, once that has lain unused long enough.
    fn fade_untried(&mut self, now: Minutes) {
        let limit = self.settings.untried_routine_days * crate::units::DAY as f64;
        if self.untried == 0 || (now.0.saturating_sub(self.untried_since.0) as f64) <= limit {
            return;
        }
        let gone = self.untried.min(self.routines.len());
        self.routines.drain(..gone);
        self.untried = 0;
        self.last = self.last.and_then(|i| i.checked_sub(gone));
    }

    /// Forgets the worst routines beyond the limit, never the one just used. What it has never
    /// tried is not ranked here; the limit is on what it has carried out.
    fn forget_beyond_limit(&mut self) {
        let taught = self.untried.min(self.routines.len());
        while self.routines.len() - taught > self.settings.max_routines.max(1) {
            let worst = self
                .routines
                .iter()
                .enumerate()
                .skip(taught)
                .filter(|(i, _)| Some(*i) != self.last)
                .min_by(|(_, a), (_, b)| a.mean_rate.total_cmp(&b.mean_rate))
                .map(|(i, _)| i);
            let Some(worst) = worst else { break };
            self.routines.remove(worst);
            if let Some(last) = &mut self.last
                && *last > worst
            {
                *last -= 1;
            }
        }
    }
}

impl ReadableBrain {
    /// What it did itself is met with like anything it saw.
    fn note_own(&mut self, done: &[Action], at: Minutes, me: crate::units::AgentId) {
        for action in done {
            let kind = crate::brain::suspicion::ActKind::of(action, &self.object_kinds);
            self.suspicion.met(at, kind, me, 1.0, &self.settings);
        }
    }

    fn decide_now(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice {
        // A routine naming an object out of sight is moved to the nearest one of its kind in view.
        self.learn_objects(obs);
        self.fade_untried(obs.now);
        self.absorb(obs);
        for r in &mut self.routines {
            r.actions = rebind(&r.actions, obs, &self.object_kinds);
        }
        self.review_deals(obs);
        let s = self.settings.clone();
        let wait = candidates.iter().copied().find(|a| matches!(a, Action::Wait { .. })).unwrap_or(Action::Wait { minutes: s.wait_minutes });

        // Necessity drives invention: the worse off, the likelier to try something untried.
        let how_badly_off = distress(&obs.needs, &self.catalogue, &s);
        if rng.random::<f64>() < s.experiment_base + s.experiment_urgency_gain * how_badly_off {
            // With someone in view, half of what is tried is an offer, whatever it is worth.
            if !obs.people.is_empty()
                && rng.random::<f64>() < 0.5
                && let Some((with, terms)) = self.random_offer(obs, rng)
            {
                self.made.experiment += 1;
                self.last_offer = Some((with, terms.clone()));
                return Choice::Offer { with, terms, days: None };
            }
            if let Some(actions) = self.experiment(obs, candidates, rng) {
                self.made.experiment += 1;
                return Choice::Plan(actions);
            }
        }

        // Good enough beats best: keep the habit while it serves and nothing is pressing.
        // A remembered routine counts only if every step can be done and it is expected to gain
        // something now. What it earned in the past says nothing if the need it served is met.
        // A move worth nothing is not made: a routine counts only if it is expected to gain more than that.
        let pressed = self.pressing(obs).iter().any(|p| *p);
        let owes = obs.agreements.iter().any(|a| !a.due.is_empty());
        let (best_plan, by) = {
            let this = &*self;
            let beliefs = Some(&this.beliefs);
            let can_do = |r: &Routine| expected_rate_with(&r.actions, obs, candidates, beliefs, &this.catalogue, &s).is_some_and(|rate| rate > s.worth_doing_rate);
            // A habit is kept without looking further, unless something presses or is owed.
            if let Some(habit) = this.last.and_then(|i| this.routines.get(i))
                && !pressed
                && !owes
                && habit.mean_rate >= this.aspiration
                && can_do(habit)
            {
                let actions = habit.actions.clone();
                self.made.habit += 1;
                return Choice::Plan(actions);
            }

            // Otherwise look: what a fresh search finds, against what is already known to work.
            // What a step would cost beyond what its forecast shows (scruples, being noticed)
            // is taken from its gain.
            let harm = |state: &Observation, step: &Action| crate::brain::social::harm_cost(this, state, step);
            let found = search_with(obs, candidates, &this.catalogue, &s, rng, beliefs, &harm).swap_remove(0);
            // What it knows how to do counts for what it earned before or for what is expected
            // of it now, whichever is more; one never tried has earned nothing yet and counts
            // for what is expected of it. (Ranked only by what a routine earned before, one never
            // tried stood at the scenario's guess and lost to any single step; and one that paid
            // little when the agent was well off counted as little when it was dying.)
            let untried = this.untried;
            let worth = |i: usize, r: &Routine| -> Option<f64> {
                let now = expected_rate_with(&r.actions, obs, candidates, beliefs, &this.catalogue, &s).filter(|rate| *rate > s.worth_doing_rate)?;
                Some(if i < untried { now } else { now.max(r.mean_rate) })
            };
            let known = this.routines.iter().enumerate().filter_map(|(i, r)| worth(i, r).map(|rate| (rate, r))).max_by(|a, b| a.0.total_cmp(&b.0));
            match known {
                Some((rate, routine)) if rate > found.rate => ((rate, routine.actions.clone()), 1),
                _ => {
                    let rate = found.rate;
                    ((rate, without_idle_steps_with(found.actions, obs, candidates, beliefs, &this.catalogue, &s)), 2)
                }
            }
        };
        let (mut best, mut plan) = best_plan;

        // What it owes under an agreement competes with its plans.
        if owes
            && let Some((rate, action)) = self.duty_beating(obs, best)
        {
            self.made.duty += 1;
            best = rate;
            plan = vec![action];
            // Nothing below beats a duty except an offer; fall through to compare.
            if let Some((with, terms)) = self.offer_beating(obs, best, rng) {
                self.made.duty -= 1;
                self.made.offered += 1;
                self.last_offer = Some((with, terms.clone()));
                return Choice::Offer { with, terms, days: None };
            }
            return Choice::Plan(plan);
        }

        // With people in view, an offer competes too: the best one is made if it beats the best plan.
        if let Some((with, terms)) = self.offer_beating(obs, best.max(s.worth_doing_rate), rng) {
            self.made.offered += 1;
            self.last_offer = Some((with, terms.clone()));
            return Choice::Offer { with, terms, days: None };
        }

        // Nothing found or remembered is better than doing nothing: do nothing.
        if best <= s.worth_doing_rate {
            self.made.idle += 1;
            return Choice::Plan(vec![wait]);
        }
        if by == 1 {
            self.made.known += 1;
        } else {
            self.made.searched += 1;
        }
        Choice::Plan(plan)
    }
}

impl Brain for ReadableBrain {
    fn decide(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice {
        self.decide_now(obs, candidates, rng)
    }

    fn feedback(&mut self, before: &Observation, after: &Observation, done: &[Action], completed: bool) {
        self.note_own(done, after.now, after.agent);
        let rate = rate_along_with(&[before.clone(), after.clone()], Some(&self.beliefs), &self.catalogue, &self.settings);
        self.learn(rate, done, completed);
    }

    /// Learns from the states before each step and after the last, each step measured on its own.
    fn feedback_steps(&mut self, states: &[Observation], done: &[Action], completed: bool) {
        if let Some(last) = states.last() {
            self.note_own(done, last.now, last.agent);
        }
        let rate = rate_along_with(states, Some(&self.beliefs), &self.catalogue, &self.settings);
        self.learn(rate, done, completed);
    }

    /// A plan is dropped when a need starts to press that did not when the plan was made.
    /// A need that pressed from the start was known about; the plan stands. It is also dropped
    /// when something the agent owes has come within an hour of falling due meanwhile.
    fn carry_on(&mut self, start: &Observation, now: &Observation) -> bool {
        let (before, after) = (self.pressing(start), self.pressing(now));
        let due_soon = |o: &Observation| o.agreements.iter().any(|a| a.due.iter().any(|d| d.by.0 <= o.now.0.saturating_add(crate::units::HOUR)));
        !before.iter().zip(&after).any(|(was, is)| *is && !*was) && !(due_soon(now) && !due_soon(start))
    }

    /// Terms put to it by another: it takes in what it has seen since, then answers.
    fn consider(&mut self, obs: &Observation, proposal: &crate::agreement::Proposal, _rng: &mut SimRng) -> crate::agreement::Reply {
        self.absorb(obs);
        self.answer(obs, proposal)
    }

    /// What it thinks of another is its trust in them.
    fn regard(&self, other: crate::units::AgentId) -> f64 {
        self.trust.get(other, &self.settings)
    }
}

fn nearest_of(obs: &Observation, kind: ObjectTypeId) -> Option<ObjectId> {
    obs.objects.iter().filter(|v| v.kind == kind).min_by_key(|v| (v.tiles, v.id)).map(|v| v.id)
}

/// Binds a routine from the scenario to objects: each step goes to the nearest object of its kind
/// in view. None if some step cannot be bound.
pub fn bind_routine(def: &RoutineDef, obs: &Observation, s: &Settings) -> Option<Vec<Action>> {
    let near = |kind: Option<ObjectTypeId>| -> Option<Option<ObjectId>> {
        match kind {
            None => Some(None),
            Some(k) => nearest_of(obs, k).map(Some),
        }
    };
    def.steps
        .iter()
        .map(|step| {
            Some(match *step {
                StepDef::GatherFrom { kind, good } => Action::GatherFrom { object: nearest_of(obs, kind)?, good },
                StepDef::Consume { good } => Action::Consume { good },
                StepDef::Put { good, into } => Action::Put { good, into: near(into)? },
                StepDef::Take { good, from } => Action::Take { good, from: near(from)? },
                StepDef::RestAt { kind, minutes } if s.rest_options_minutes.contains(&minutes) => Action::RestAt { object: nearest_of(obs, kind)?, minutes },
                StepDef::Rest { minutes } if s.rest_options_minutes.contains(&minutes) => Action::Rest { minutes },
                StepDef::RestAt { .. } | StepDef::Rest { .. } => return None,
                StepDef::Craft { recipe } => Action::Craft { recipe },
                StepDef::Relieve { at } => Action::Relieve { at: near(at)? },
            })
        })
        .collect()
}

/// The routine with every object out of sight replaced by the nearest object of the same kind in
/// view. An object whose kind is unknown, or with none of its kind in view, is left as it is.
pub fn rebind(actions: &[Action], obs: &Observation, kinds: &[(ObjectId, ObjectTypeId)]) -> Vec<Action> {
    let swap = |o: ObjectId| -> ObjectId {
        if obs.objects.iter().any(|v| v.id == o) {
            return o;
        }
        kinds.binary_search_by_key(&o, |(id, _)| *id).ok().and_then(|i| nearest_of(obs, kinds[i].1)).unwrap_or(o)
    };
    actions
        .iter()
        .map(|a| match *a {
            Action::GatherFrom { object, good } => Action::GatherFrom { object: swap(object), good },
            Action::Put { good, into: Some(o) } => Action::Put { good, into: Some(swap(o)) },
            Action::Take { good, from: Some(o) } => Action::Take { good, from: Some(swap(o)) },
            Action::RestAt { object, minutes } => Action::RestAt { object: swap(object), minutes },
            Action::Repair { object } => Action::Repair { object: swap(object) },
            Action::Relieve { at: Some(o) } => Action::Relieve { at: Some(swap(o)) },
            other => other,
        })
        .collect()
}

/// What the agent expects the sequence to gain per minute if started now, or nothing if,
/// as far as it can foresee, some step cannot be done.
pub fn expected_rate(actions: &[Action], obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings) -> Option<f64> {
    expected_rate_with(actions, obs, candidates, None, cat, s)
}

/// As [`expected_rate`], judged with what the agent believes about exchange.
pub fn expected_rate_with(actions: &[Action], obs: &Observation, candidates: &[Action], beliefs: Option<&Beliefs>, cat: &Catalogue, s: &Settings) -> Option<f64> {
    let (first, rest) = actions.split_first()?;
    if !candidates.contains(first) {
        return None;
    }
    let mut states = vec![obs.clone(), forecast(obs, first, cat, s)];
    for step in rest {
        let state = states.last().expect("never empty");
        if !offered(state, step, cat, s) {
            return None;
        }
        let next = forecast(state, step, cat, s);
        states.push(next);
    }
    Some(rate_along_with(&states, beliefs, cat, s))
}

#[cfg(test)]
mod routine_tests {
    use super::*;
    use crate::brain::model::{forecast, options};
    use crate::brain::{Brain, Choice, observe};
    use crate::data::Settings;
    use crate::testkit::*;
    use crate::units::*;

    fn s_no_experiment() -> Settings {
        let mut s = settings();
        s.experiment_base = 0.0;
        s.experiment_urgency_gain = 0.0;
        s
    }

    fn brain() -> ReadableBrain {
        ReadableBrain::new(&catalogue(), &s_no_experiment())
    }

    /// Agent 0 of the shipped world, with an IQ of 100 and the given need levels.
    fn obs_with(needs: &[f64]) -> Observation {
        let mut o = observe(&world(1), AgentId(0));
        o.traits.iq = 100.0;
        o.needs = needs.to_vec();
        o
    }

    const REST_60: Action = Action::Rest { minutes: 60 };
    const DRINK: Action = Action::Consume { good: WATER };

    #[test]
    fn a_finished_plan_becomes_a_routine_with_its_realised_rate() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let before = obs_with(&[0.2, 0.9, 0.9, 0.9, 0.9]);
        let plan = vec![DRINK];
        let after = forecast(&before, &plan[0], &cat, &s);
        b.feedback(&before, &after, &plan, true);
        assert_eq!(b.routines.len(), 1);
        assert_eq!(b.routines[0].runs, 1);
        assert_eq!(b.last, Some(0));
        assert!(b.routines[0].mean_rate > 0.0);
        assert!(near(b.aspiration, 0.1 * b.routines[0].mean_rate));
        b.feedback(&before, &after, &plan, true);
        assert_eq!(b.routines.len(), 1);
        assert_eq!(b.routines[0].runs, 2);
    }

    #[test]
    fn good_enough_repeats_the_last_routine_without_searching() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let o = obs_with(&[0.6, 0.6, 0.6, 0.6, 0.6]);
        b.routines.push(Routine { actions: vec![REST_60], mean_rate: 0.5, runs: 3 });
        b.last = Some(0);
        b.aspiration = 0.1;
        assert_eq!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(vec![REST_60]));
    }

    #[test]
    fn an_agent_with_nothing_to_gain_waits() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let mut o = obs_with(&[1.0, 1.0, 1.0, 1.0, 1.0]);
        // Looking one step ahead, so that no far-off shortage comes into view.
        o.traits.iq = 70.0;
        // Enough in hand for three days, so fetching more gains nothing either.
        o.holdings = vec![Qty::units(12), Qty::units(8), Qty::ZERO];
        let mut cat2 = cat.clone();
        for need in &mut cat2.needs {
            need.felt_below = 0.5;
        }
        let mut b2 = ReadableBrain::new(&cat2, &s_no_experiment());
        assert_eq!(b2.decide(&o, &options(&o, &cat2, &s), &mut rng(1)), Choice::Plan(vec![Action::Wait { minutes: 30 }]));
        // With every need felt all the way up, the same agent finds something worth doing.
        assert_ne!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(vec![Action::Wait { minutes: 30 }]));
    }

    #[test]
    fn a_habit_that_would_gain_nothing_now_is_dropped() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        // Not thirsty at all, but tired: drinking is the habit, resting is what would help.
        let o = obs_with(&[1.0, 1.0, 0.3, 1.0, 1.0]);
        b.routines.push(Routine { actions: vec![DRINK], mean_rate: 0.5, runs: 50 });
        b.last = Some(0);
        b.aspiration = 0.1;
        match b.decide(&o, &options(&o, &cat, &s), &mut rng(1)) {
            Choice::Plan(p) => assert!(matches!(p[0], Action::Rest { .. }), "{p:?}"),
            c => panic!("{c:?}"),
        }
    }

    #[test]
    fn the_brain_counts_how_each_decision_was_made() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let o = obs_with(&[0.6, 0.6, 0.6, 0.6, 0.6]);
        b.decide(&o, &options(&o, &cat, &s), &mut rng(1));
        assert_eq!(b.made, DecisionCounts { searched: 1, ..Default::default() });
        b.routines.push(Routine { actions: vec![REST_60], mean_rate: 99.0, runs: 3 });
        b.decide(&o, &options(&o, &cat, &s), &mut rng(1));
        assert_eq!(b.made.known, 1);
        b.last = Some(0);
        b.decide(&o, &options(&o, &cat, &s), &mut rng(1));
        assert_eq!(b.made.habit, 1);
        let mut desperate = ReadableBrain::new(&cat, &{
            let mut s2 = settings();
            s2.experiment_base = 1.0;
            s2
        });
        desperate.decide(&o, &options(&o, &cat, &s), &mut rng(1));
        assert_eq!(desperate.made.experiment, 1);
    }

    #[test]
    fn an_urgent_need_breaks_the_habit() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let mut o = obs_with(&[0.05, 0.6, 0.6, 0.6, 0.6]);
        o.traits.iq = 130.0;
        b.routines.push(Routine { actions: vec![REST_60], mean_rate: 0.05, runs: 3 });
        b.last = Some(0);
        b.aspiration = 0.01;
        match b.decide(&o, &options(&o, &cat, &s), &mut rng(1)) {
            Choice::Plan(p) => assert_eq!(p[0], DRINK),
            c => panic!("{c:?}"),
        }
    }

    #[test]
    fn a_routine_below_aspiration_is_reconsidered() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let mut o = obs_with(&[0.3, 0.6, 0.6, 0.6, 0.6]);
        o.traits.iq = 130.0;
        b.routines.push(Routine { actions: vec![REST_60], mean_rate: -0.2, runs: 3 });
        b.last = Some(0);
        b.aspiration = 0.1;
        assert_ne!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(vec![REST_60]));
    }

    #[test]
    fn a_known_routine_can_beat_what_a_short_search_finds() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let mut o = obs_with(&[0.6, 0.6, 0.6, 0.6, 0.6]);
        o.traits.iq = 70.0;
        let known = vec![Action::Gather { source: SourceId(0) }, DRINK];
        b.routines.push(Routine { actions: known.clone(), mean_rate: 99.0, runs: 5 });
        b.aspiration = 100.0;
        assert_eq!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(known));
    }

    #[test]
    fn a_plan_cut_short_lowers_its_routine() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let before = obs_with(&[0.5; 5]);
        let plan = vec![Action::Gather { source: SourceId(0) }, DRINK];
        b.routines.push(Routine { actions: plan.clone(), mean_rate: 0.5, runs: 1 });
        b.last = Some(0);
        let after = forecast(&before, &Action::Wait { minutes: 30 }, &cat, &s);
        b.feedback(&before, &after, &plan[..1], false);
        assert!(b.routines[0].mean_rate < 0.5);
        assert_eq!(b.routines[0].runs, 2);
    }

    /// How often, in 300 tries, a brain with a strong habit strays from it.
    fn strays(needs: &[f64]) -> usize {
        let cat = catalogue();
        let mut s2 = settings();
        s2.experiment_base = 0.0;
        s2.experiment_urgency_gain = 1.0;
        let habit = Routine { actions: vec![REST_60], mean_rate: 9.0, runs: 3 };
        let offered = [REST_60, Action::Rest { minutes: 480 }, Action::Wait { minutes: 30 }];
        (0..300u64)
            .filter(|&k| {
                let mut b = ReadableBrain::new(&cat, &s2);
                b.routines.push(habit.clone());
                b.last = Some(0);
                b.decide(&obs_with(needs), &offered, &mut rng(k)) != Choice::Plan(habit.actions.clone())
            })
            .count()
    }

    #[test]
    fn desperate_agents_experiment_more() {
        assert_eq!(strays(&[1.0, 1.0, 1.0, 1.0, 1.0]), 0);
        // Three survival needs at 0.3: 3 x 16 x 0.49 of a possible 58, so about 0.4 of decisions.
        assert!(strays(&[0.3, 0.3, 0.3, 1.0, 1.0]) > 60);
    }

    #[test]
    fn lacking_only_comfort_and_reserves_is_not_desperation() {
        let comfortable_lack = strays(&[1.0, 1.0, 1.0, 0.0, 0.0]);
        let survival_trouble = strays(&[0.3, 0.3, 0.3, 1.0, 1.0]);
        assert!(comfortable_lack < survival_trouble / 2, "{comfortable_lack} vs {survival_trouble}");
    }

    #[test]
    fn an_empty_higher_need_does_not_break_the_habit() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let o = obs_with(&[0.6, 0.6, 0.6, 0.0, 0.0]);
        // A habit so modest that any fresh search would beat it.
        b.routines.push(Routine { actions: vec![REST_60], mean_rate: 0.0001, runs: 3 });
        b.last = Some(0);
        b.aspiration = 0.0;
        assert_eq!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(vec![REST_60]));
    }

    #[test]
    fn a_routine_that_cannot_be_carried_out_is_not_chosen() {
        let (cat, s) = (catalogue(), settings());
        let mut o = obs_with(&[0.6, 0.6, 0.6, 0.6, 0.6]);
        o.holdings.fill(Qty::ZERO);
        let rest_then_drink = vec![REST_60, DRINK];
        // As a habit:
        let mut b = brain();
        b.routines.push(Routine { actions: rest_then_drink.clone(), mean_rate: 99.0, runs: 5 });
        b.last = Some(0);
        assert_ne!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(rest_then_drink.clone()));
        // And as a known routine weighed against a fresh search:
        b.last = None;
        assert_ne!(b.decide(&o, &options(&o, &cat, &s), &mut rng(1)), Choice::Plan(rest_then_drink));
    }

    #[test]
    fn a_need_turning_urgent_stops_a_plan_but_a_known_one_does_not() {
        let mut b = brain();
        let start = obs_with(&[0.5, 0.6, 0.6, 0.0, 0.0]);
        let mut now = start.clone();
        assert!(b.carry_on(&start, &now), "nothing changed");
        now.needs[0] = 0.2;
        assert!(!b.carry_on(&start, &now), "water became urgent on the way");
        let thirsty_from_the_start = obs_with(&[0.1, 0.6, 0.6, 0.0, 0.0]);
        let mut later = thirsty_from_the_start.clone();
        later.needs[0] = 0.05;
        assert!(b.carry_on(&thirsty_from_the_start, &later), "the plan was made knowing this");
    }

    #[test]
    fn routines_are_capped_dropping_the_worst() {
        let (cat, s) = (catalogue(), settings());
        let mut b = brain();
        let before = obs_with(&[0.5; 5]);
        let after = forecast(&before, &REST_60, &cat, &s);
        for m in 0..40u32 {
            let plan: Vec<Action> = (0..6).map(|i| Action::Rest { minutes: if m >> i & 1 == 1 { 60 } else { 480 } }).collect();
            b.feedback(&before, &after, &plan, true);
            assert!(b.last.is_some_and(|i| b.routines[i].actions == plan), "the routine just used must survive");
        }
        assert_eq!(b.routines.len(), 16);
    }

    #[test]
    fn a_brain_survives_being_saved_and_loaded() {
        let mut b = brain();
        b.routines.push(Routine { actions: vec![REST_60], mean_rate: 0.5, runs: 3 });
        b.aspiration = 0.3;
        let back: ReadableBrain = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(back, b);
    }
}
