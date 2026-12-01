//! The readable brain: a short search over what it expects, with reasons that can be read.

use rand_distr::{Distribution, Normal};

use crate::action::Action;
use crate::brain::Observation;
use crate::brain::model::{forecast, options};
use crate::brain::valuation::dissatisfaction;
use crate::data::{Catalogue, Settings};
use crate::world::SimRng;

/// How many steps ahead an agent of this IQ looks.
pub fn search_depth(iq: f64, s: &Settings) -> usize {
    let steps = 1.0 + ((iq - s.search_iq_floor) / s.search_iq_step).floor();
    steps.clamp(1.0, s.search_depth_max as f64) as usize
}

/// How many sequences it keeps in mind at each step.
pub fn search_width(iq: f64, s: &Settings) -> usize {
    2 * search_depth(iq, s) + 2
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

/// The gain per minute of ending up in `end` rather than having done nothing since `start`.
pub fn rate_between(start: &Observation, end: &Observation, cat: &Catalogue, s: &Settings) -> f64 {
    let minutes = end.now.0.saturating_sub(start.now.0);
    if minutes == 0 {
        return 0.0;
    }
    let idle = forecast(start, &Action::Wait { minutes: minutes.min(u32::MAX as u64) as u32 }, cat, s);
    (dissatisfaction(&idle.needs, cat, s) - dissatisfaction(&end.needs, cat, s)) / minutes as f64
}

struct Node {
    actions: Vec<Action>,
    state: Observation,
    rate: f64,
    found: usize,
}

/// The best sequences the agent can find, best first, by beam search over its own forecasts.
/// Each estimate is blurred by the agent's error. Never empty: with nothing else to do,
/// the answer is to wait, at rate zero.
pub fn search(obs: &Observation, candidates: &[Action], cat: &Catalogue, s: &Settings, rng: &mut SimRng) -> Vec<Scored> {
    let depth = search_depth(obs.traits.iq, s);
    let width = search_width(obs.traits.iq, s);
    // The settings are validated, so the deviation is finite and not negative.
    let noise = Normal::new(0.0, estimate_noise_sd(obs.traits.iq, s)).expect("validated settings");

    let mut found = 0;
    let mut extend = |from: &[Action], state: &Observation, steps: &[Action], rng: &mut SimRng| -> Vec<Node> {
        let mut out = Vec::new();
        for step in steps.iter().filter(|a| !matches!(a, Action::Wait { .. })) {
            let next = forecast(state, step, cat, s);
            let rate = rate_between(obs, &next, cat, s) * (1.0 + noise.sample(rng));
            let mut actions = from.to_vec();
            actions.push(*step);
            out.push(Node { actions, state: next, rate, found });
            found += 1;
        }
        out
    };
    let best_first = |a: &Node, b: &Node| b.rate.total_cmp(&a.rate).then(a.actions.len().cmp(&b.actions.len())).then(a.found.cmp(&b.found));

    let mut kept: Vec<Node> = Vec::new();
    let mut frontier = extend(&[], obs, candidates, rng);
    for level in 0..depth {
        frontier.sort_by(best_first);
        frontier.truncate(width);
        let mut next = Vec::new();
        if level + 1 < depth {
            for node in &frontier {
                next.extend(extend(&node.actions, &node.state, &options(&node.state, cat, s), rng));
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
