//! How an agent values its situation and its goods, in one private unit:
//! the satisfaction of its own needs.

use serde::{Deserialize, Serialize};

use crate::brain::Observation;
use crate::data::{Catalogue, Settings};
use crate::units::{GoodId, NeedId, Qty};

/// The best known way to turn one unit of a good into something that meets a need.
#[derive(Clone, Debug)]
pub struct Route {
    /// The good with need effects it ends as.
    to: GoodId,
    /// Units of `to` per unit, all steps and discounts included.
    factor: f64,
    /// Units of `to` per unit, without any discount.
    ratio: f64,
    /// How many steps from use the good is by this route: one per recipe, [`PROCESS_STEPS`] per
    /// machine process, one more per partner not in hand.
    steps: u32,
    /// For the first step: partners in hand, as units of the partner needed per unit of this good.
    partners: Vec<(GoodId, f64)>,
    score: f64,
}

/// A conversion by a machine's process is three steps where a recipe made by hand is one: the
/// goods are put in, the machine runs, the product is collected. A count of actions, not a tuning value.
const PROCESS_STEPS: u32 = 3;

/// What the agent believes about exchange. Nothing updates it yet; exchange arrives in stage 3.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beliefs {
    /// Per good, 0 to 1: how readily the agent believes others accept it.
    pub acceptability: Vec<f64>,
    /// `ratio[a][b]`: units of `b` believed obtainable for one unit of `a`. Zero means unknown.
    pub ratio: Vec<Vec<f64>>,
}

impl Beliefs {
    pub fn new(cat: &Catalogue, s: &Settings) -> Beliefs {
        let n = cat.goods.len();
        Beliefs { acceptability: vec![s.acceptability_prior; n], ratio: vec![vec![0.0; n]; n] }
    }
}

pub fn need_weight(cat: &Catalogue, s: &Settings, need: NeedId) -> f64 {
    s.level_weights[(cat.needs[need.index()].level - 1) as usize]
}

/// How badly off the agent is: each need's emptiness, raised to the urgency exponent,
/// weighted by its level. Zero when every need is full. Lower is better.
pub fn dissatisfaction(needs: &[f64], cat: &Catalogue, s: &Settings) -> f64 {
    dissatisfaction_under(needs, 0.0, cat, s)
}

/// How strongly a need is felt, 0 to 1: nothing above its set point, rising to 1 when empty.
/// Stress mutes it as far as the need is damped, but less and less as the need empties:
/// adrenalin hides a mild lack, never an empty need.
pub fn felt(need: NeedId, fill: f64, stress: f64, cat: &Catalogue) -> f64 {
    let def = &cat.needs[need.index()];
    let emptiness = ((def.felt_below - fill) / def.felt_below).clamp(0.0, 1.0);
    emptiness * (1.0 - stress.clamp(0.0, 1.0) * def.stress_damping * (1.0 - emptiness))
}

/// Dissatisfaction as the agent feels it at the given level of stress.
pub fn dissatisfaction_under(needs: &[f64], stress: f64, cat: &Catalogue, s: &Settings) -> f64 {
    needs
        .iter()
        .enumerate()
        .map(|(i, fill)| {
            let need = NeedId(i as u16);
            need_weight(cat, s, need) * felt(need, *fill, stress, cat).powf(s.urgency_exponent)
        })
        .sum()
}

/// How well off the agent judges itself: its needs as they are, plus part of what the goods
/// in hand would do for those needs if used now. Higher is better.
///
/// Without the second part an agent that looks only one step ahead would see no point in
/// fetching anything, because nothing is gained until it is used.
pub fn standing(needs: &[f64], holdings: &[Qty], stress: f64, cat: &Catalogue, s: &Settings) -> f64 {
    let now = dissatisfaction_under(needs, stress, cat, s);
    let mut if_all_used = needs.to_vec();
    for (good, held) in cat.goods.iter().zip(holdings) {
        for (need, fill) in &good.effects {
            let f = &mut if_all_used[need.index()];
            *f = (*f + fill * held.as_f64()).min(1.0);
        }
    }
    -now + s.held_value_share * (now - dissatisfaction_under(&if_all_used, stress, cat, s))
}

/// How well off the agent judges itself, as [`standing`], with goods in hand given as units
/// (for instance from [`potential`]).
pub fn standing_units(needs: &[f64], units: &[f64], stress: f64, cat: &Catalogue, s: &Settings) -> f64 {
    let now = dissatisfaction_under(needs, stress, cat, s);
    let mut if_all_used = needs.to_vec();
    for (good, held) in cat.goods.iter().zip(units) {
        for (need, fill) in &good.effects {
            let f = &mut if_all_used[need.index()];
            *f = (*f + fill * held).min(1.0);
        }
    }
    // Using them would also build the pressure that eating and drinking build.
    for (p, def) in cat.needs.iter().enumerate() {
        if def.kind == crate::data::NeedKind::Pressure {
            let fed: f64 = def.fed_by.iter().map(|n| (if_all_used[n.index()] - needs[n.index()]).max(0.0)).sum();
            if_all_used[p] = (if_all_used[p] - fed * def.pressure_per_fill).clamp(0.0, 1.0);
        }
    }
    -now + s.held_value_share * (now - dissatisfaction_under(&if_all_used, stress, cat, s))
}

/// What the goods in hand could become: each good is counted as the consumable it can best be
/// turned into, through recipes the agent knows and processes of objects it sees, with
/// `chain_discount` per step. Units per `GoodId`.
///
/// A good that meets a need itself counts as itself. A good taken together with others in one
/// step counts only as far as the scarcest partner in hand allows; a partner not in hand at all
/// costs one more discount. A machine's process counts as three steps (put in, run, collect).
pub fn potential(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<f64> {
    let (mut units, tiers) = potential_tiers(holdings, obs, cat, s);
    for (steps, converted) in tiers {
        let discount = s.chain_discount.powi(steps as i32);
        for (u, c) in units.iter_mut().zip(converted) {
            *u += c * discount;
        }
    }
    units
}

/// As [`potential`], kept apart by how far from use the goods are: what is in hand and meets a need
/// as it is; then, per number of steps away (fewest first), what the other goods in hand could
/// become, in undiscounted units.
pub fn potential_tiers(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings) -> (Vec<f64>, Vec<(u32, Vec<f64>)>) {
    potential_tiers_with(holdings, obs, cat, s, None)
}

/// Routes already worked out during one search, by the need levels and the goods in hand they
/// were worked out for. Speed only. A memo is good for one agent's forecasts from one observation,
/// during which the recipes it knows and the objects it sees stay the same.
#[derive(Default)]
pub struct RouteMemo {
    known: std::collections::BTreeMap<RouteKey, Routes>,
}

/// Which goods are in hand (one bit per good) and the need levels, bit for bit.
type RouteKey = (u64, Vec<u64>);
/// The best route per good, shared between the memo and its users.
type Routes = std::rc::Rc<Vec<Option<Route>>>;

/// As [`potential_tiers`], looking routes up in `memo` first.
pub fn potential_tiers_with(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings, memo: Option<&mut RouteMemo>) -> (Vec<f64>, Vec<(u32, Vec<f64>)>) {
    let mut units: Vec<f64> = holdings.iter().map(|q| q.as_f64()).collect();
    let mut tiers: Vec<(u32, Vec<f64>)> = Vec::new();
    let inert = |g: usize| cat.goods[g].effects.is_empty();
    if !holdings.iter().enumerate().any(|(g, q)| *q > Qty::ZERO && inert(g)) {
        return (units, tiers);
    }
    // Routes depend on holdings only through which goods are in hand at all.
    let routes = match memo {
        Some(memo) if holdings.len() <= 64 => {
            let in_hand = holdings.iter().enumerate().fold(0u64, |mask, (g, q)| if *q > Qty::ZERO { mask | 1 << g } else { mask });
            let key = (in_hand, obs.needs.iter().map(|f| f.to_bits()).collect::<Vec<u64>>());
            match memo.known.get(&key) {
                Some(found) => std::rc::Rc::clone(found),
                None => {
                    let found = std::rc::Rc::new(routes(holdings, obs, cat, s));
                    memo.known.insert(key, std::rc::Rc::clone(&found));
                    found
                }
            }
        }
        _ => std::rc::Rc::new(routes(holdings, obs, cat, s)),
    };
    for (g, held) in holdings.iter().enumerate() {
        if *held == Qty::ZERO || !inert(g) {
            continue;
        }
        units[g] = 0.0;
        let Some(r) = &routes[g] else { continue };
        let mut usable = held.as_f64();
        for (p, per_unit) in &r.partners {
            usable = usable.min(holdings[p.index()].as_f64() / per_unit);
        }
        let at = match tiers.binary_search_by_key(&r.steps, |(steps, _)| *steps) {
            Ok(at) => at,
            Err(at) => {
                tiers.insert(at, (r.steps, vec![0.0; units.len()]));
                at
            }
        };
        tiers[at].1[r.to.index()] += usable * r.ratio;
    }
    (units, tiers)
}

/// The needs as they would be if these units were used now on top of `from`, with the pressure
/// that using everything so far builds.
fn if_used(needs: &[f64], from: &[f64], units: &[f64], cat: &Catalogue) -> Vec<f64> {
    let mut after = from.to_vec();
    for (good, held) in cat.goods.iter().zip(units) {
        for (need, fill) in &good.effects {
            let f = &mut after[need.index()];
            *f = (*f + fill * held).min(1.0);
        }
    }
    for (p, def) in cat.needs.iter().enumerate() {
        if def.kind == crate::data::NeedKind::Pressure {
            let fed: f64 = def.fed_by.iter().map(|n| (after[n.index()] - needs[n.index()]).max(0.0)).sum();
            after[p] = (needs[p] - fed * def.pressure_per_fill).clamp(0.0, 1.0);
        }
    }
    after
}

/// How well off the agent judges itself, as [`standing_units`], with what the goods in hand could
/// become counted tier by tier: each tier only for what the nearer ones leave unmet, and at
/// `chain_discount` per step of that. Counted all together, a load of raw goods "fills" a need on
/// paper, and fetching the real thing, or something nearer to it, looks worthless.
pub fn standing_tiers(needs: &[f64], direct: &[f64], tiers: &[(u32, Vec<f64>)], stress: f64, cat: &Catalogue, s: &Settings) -> f64 {
    if tiers.is_empty() {
        return standing_units(needs, direct, stress, cat, s);
    }
    let now = dissatisfaction_under(needs, stress, cat, s);
    let mut state = if_used(needs, needs, direct, cat);
    let mut left = dissatisfaction_under(&state, stress, cat, s);
    let mut gain = now - left;
    for (steps, units) in tiers {
        state = if_used(needs, &state, units, cat);
        let after = dissatisfaction_under(&state, stress, cat, s);
        gain += s.chain_discount.powi(*steps as i32) * (left - after);
        left = after;
    }
    -now + s.held_value_share * gain
}

/// Inputs and outputs of a recipe or a process, and how many steps the conversion is.
type Conversion<'a> = (&'a [(GoodId, Qty)], &'a [(GoodId, Qty)], u32);

/// Per good, the best route to a consumable, working backwards from the consumables for at most
/// `chain_max_steps` conversions. Routes are compared by how much dissatisfaction they would remove now.
fn routes(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<Option<Route>> {
    let n = cat.goods.len();
    // Every conversion the agent knows of: recipes it knows, processes of machines it sees.
    let mut conversions: Vec<Conversion> = Vec::new();
    for r in &obs.known_recipes {
        if let Some(def) = cat.recipes.get(r.index()) {
            conversions.push((&def.inputs, &def.outputs, 1));
        }
    }
    let mut in_view = vec![false; cat.objects.len()];
    for v in &obs.objects {
        in_view[v.kind.index()] = true;
    }
    for (k, _) in in_view.iter().enumerate().filter(|(_, seen)| **seen) {
        for p in &cat.objects[k].processes {
            conversions.push((&p.inputs, &p.outputs, PROCESS_STEPS));
        }
    }
    // A route always ends at a good that meets a need, so only those are worth valuing.
    let worth = use_values(&obs.needs, cat, s);
    let mut best: Vec<Option<Route>> = (0..n)
        .map(|g| (!cat.goods[g].effects.is_empty()).then(|| Route { to: GoodId(g as u16), factor: 1.0, ratio: 1.0, steps: 0, partners: Vec::new(), score: worth[g] }))
        .collect();
    // What this round improves, per good; none where the route so far stands.
    let mut found: Vec<Option<Route>> = vec![None; n];
    for _ in 0..s.chain_max_steps {
        let mut changed = false;
        for (inputs, outputs, conversion_steps) in &conversions {
            for (o, out_qty) in outputs.iter() {
                let Some(via) = &best[o.index()] else { continue };
                for (i, in_qty) in inputs.iter() {
                    if !cat.goods[i.index()].effects.is_empty() || in_qty.0 == 0 {
                        continue;
                    }
                    let ratio = out_qty.as_f64() / in_qty.as_f64() * via.ratio;
                    let mut steps = via.steps + conversion_steps;
                    let mut partners = Vec::new();
                    for (p, p_qty) in inputs.iter().filter(|(p, _)| p != i) {
                        if holdings[p.index()] > Qty::ZERO {
                            partners.push((*p, p_qty.as_f64() / in_qty.as_f64()));
                        } else {
                            steps += 1;
                        }
                    }
                    let factor = ratio * s.chain_discount.powi(steps as i32);
                    let score = factor * worth[via.to.index()];
                    let better = match found[i.index()].as_ref().or(best[i.index()].as_ref()) {
                        None => true,
                        Some(r) => score > r.score || (score == r.score && factor > r.factor),
                    };
                    if better {
                        found[i.index()] = Some(Route { to: via.to, factor, ratio, steps, partners, score });
                        changed = true;
                    }
                }
            }
        }
        // A round that improves nothing leaves nothing for a later round to build on.
        if !changed {
            break;
        }
        for (slot, better) in best.iter_mut().zip(found.iter_mut()) {
            if let Some(route) = better.take() {
                *slot = Some(route);
            }
        }
    }
    best
}

/// What an agent has that is not in its hands, in units per good: `owned_value_share` of what is
/// its own in the things it sees and on the floor of its room; and, for each machine it owns
/// that still works, `durable_share` of what it would make in the days it has left, up to
/// `durable_horizon_days`. Its days left are its condition over what a day of running wears it:
/// the wear, and the damage its runs risk.
pub fn estate(obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<f64> {
    let mut units = vec![0.0; cat.goods.len()];
    if s.owned_value_share > 0.0 {
        let own_elsewhere = obs.objects.iter().map(|v| &v.own).chain(std::iter::once(&obs.floor_own));
        for own in own_elsewhere {
            for (u, q) in units.iter_mut().zip(own) {
                *u += s.owned_value_share * q.as_f64();
            }
        }
    }
    if s.durable_share > 0.0 {
        for v in obs.objects.iter().filter(|v| v.mine && v.condition > 0.0) {
            let def = &cat.objects[v.kind.index()];
            let cycle: f64 = def.processes.iter().map(|p| p.minutes as f64).sum();
            if cycle <= 0.0 {
                continue;
            }
            let cycles_a_day = crate::units::DAY as f64 / cycle;
            let wear_a_day = def.wear_per_day + cycles_a_day * def.processes.iter().map(|p| p.damage_chance * p.damage).sum::<f64>();
            let days = if wear_a_day > 0.0 { (v.condition / wear_a_day).min(s.durable_horizon_days) } else { s.durable_horizon_days };
            for p in &def.processes {
                for (g, q) in p.outputs.iter().filter(|(g, _)| !def.vents_to_air.contains(g)) {
                    units[g.index()] += s.durable_share * q.as_f64() * cycles_a_day * days;
                }
            }
        }
    }
    units
}

/// Dissatisfaction as a share of the worst possible, 0 (content) to 1 (every need empty).
pub fn distress(needs: &[f64], cat: &Catalogue, s: &Settings) -> f64 {
    let worst: f64 = (0..needs.len()).map(|i| need_weight(cat, s, NeedId(i as u16))).sum();
    if worst > 0.0 { dissatisfaction(needs, cat, s) / worst } else { 0.0 }
}

/// Whether a need presses hard enough to break a habit or a plan: when it weighs as much as
/// the most important kind of need does at `urgent_fill`. So a survival need presses once it
/// falls below `urgent_fill`, while a higher need has to be emptier, or never presses at all.
pub fn presses(need: NeedId, fill: f64, stress: f64, cat: &Catalogue, s: &Settings) -> bool {
    let heaviest = s.level_weights.iter().copied().fold(0.0, f64::max);
    let threshold = heaviest * (1.0 - s.urgent_fill).max(0.0).powf(s.urgency_exponent);
    need_weight(cat, s, need) * felt(need, fill, stress, cat).powf(s.urgency_exponent) > threshold
}

/// [`use_value`] of every good at once, 0 for goods that meet no need. The same numbers, with the
/// terms of the needs a good does not touch worked out once.
fn use_values(needs: &[f64], cat: &Catalogue, s: &Settings) -> Vec<f64> {
    let term = |i: usize, fill: f64| {
        let need = NeedId(i as u16);
        need_weight(cat, s, need) * felt(need, fill, 0.0, cat).powf(s.urgency_exponent)
    };
    let terms: Vec<f64> = needs.iter().enumerate().map(|(i, fill)| term(i, *fill)).collect();
    let before: f64 = terms.iter().sum();
    let mut after_fill = needs.to_vec();
    let mut after_terms = terms.clone();
    cat.goods
        .iter()
        .map(|good| {
            if good.effects.is_empty() {
                return 0.0;
            }
            for (need, fill) in &good.effects {
                let f = &mut after_fill[need.index()];
                *f = (*f + fill).min(1.0);
            }
            for (need, _) in &good.effects {
                after_terms[need.index()] = term(need.index(), after_fill[need.index()]);
            }
            let after: f64 = after_terms.iter().sum();
            for (need, _) in &good.effects {
                after_fill[need.index()] = needs[need.index()];
                after_terms[need.index()] = terms[need.index()];
            }
            (before - after).max(0.0)
        })
        .collect()
}

/// The fall in dissatisfaction if one unit of the good were consumed now.
pub fn use_value(good: GoodId, needs: &[f64], cat: &Catalogue, s: &Settings) -> f64 {
    let mut after = needs.to_vec();
    for (need, fill) in &cat.goods[good.index()].effects {
        let f = &mut after[need.index()];
        *f = (*f + fill).min(1.0);
    }
    (dissatisfaction(needs, cat, s) - dissatisfaction(&after, cat, s)).max(0.0)
}

/// What the good is believed to fetch: one lookup into the best thing it can be swapped for,
/// scaled by how readily it is accepted. Deliberately not a chain of swaps.
pub fn exchange_value(good: GoodId, needs: &[f64], beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> f64 {
    let best = beliefs.ratio[good.index()]
        .iter()
        .enumerate()
        .filter(|(other, ratio)| *other != good.index() && **ratio > 0.0)
        .map(|(other, ratio)| ratio * use_value(GoodId(other as u16), needs, cat, s))
        .fold(0.0, f64::max);
    beliefs.acceptability[good.index()] * best
}

pub fn good_value(good: GoodId, needs: &[f64], beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> f64 {
    use_value(good, needs, cat, s).max(exchange_value(good, needs, beliefs, cat, s))
}

/// Everything the agent holds, at its own valuation.
pub fn wealth(obs: &Observation, beliefs: &Beliefs, cat: &Catalogue, s: &Settings) -> f64 {
    obs.holdings
        .iter()
        .enumerate()
        .map(|(g, held)| held.as_f64() * good_value(GoodId(g as u16), &obs.needs, beliefs, cat, s))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::observe;
    use crate::testkit::*;
    use crate::units::*;

    const N_COMFORT: NeedId = NeedId(4);

    #[test]
    fn lower_maslow_levels_weigh_more() {
        let (cat, s) = (catalogue(), settings());
        assert_eq!(need_weight(&cat, &s, NeedId(0)), 16.0);
        assert_eq!(need_weight(&cat, &s, N_RESERVES), 8.0);
        assert_eq!(need_weight(&cat, &s, N_COMFORT), 2.0);
    }

    #[test]
    fn a_survival_need_presses_below_urgent_fill_and_higher_needs_do_not() {
        let (cat, s) = (catalogue(), settings());
        assert!(presses(NeedId(0), 0.2, 0.0, &cat, &s));
        assert!(!presses(NeedId(0), 0.3, 0.0, &cat, &s));
        assert!(!presses(N_RESERVES, 0.0, 0.0, &cat, &s));
        assert!(!presses(N_COMFORT, 0.0, 0.0, &cat, &s));
    }

    #[test]
    fn distress_is_the_share_of_the_worst_possible() {
        let (cat, s) = (catalogue(), settings());
        assert!(near(distress(&[1.0; 5], &cat, &s), 0.0));
        assert!(near(distress(&[0.0; 5], &cat, &s), 1.0));
        assert!(near(distress(&[1.0, 1.0, 1.0, 0.0, 0.0], &cat, &s), 10.0 / 58.0));
    }

    #[test]
    fn held_goods_count_for_part_of_what_they_would_do() {
        let (cat, s) = (catalogue(), settings());
        let needs = [0.2, 1.0, 1.0, 1.0, 1.0];
        let mut holdings = vec![Qty::ZERO; 3];
        assert!(near(standing(&needs, &holdings, 0.0, &cat, &s), -16.0 * 0.64));
        holdings[WATER.index()] = Qty::units(1);
        assert!(near(standing(&needs, &holdings, 0.0, &cat, &s), -16.0 * 0.64 + 0.5 * 16.0 * (0.64 - 0.3025)));
        // More than the need can take adds nothing.
        holdings[WATER.index()] = Qty::units(4);
        let enough = standing(&needs, &holdings, 0.0, &cat, &s);
        holdings[WATER.index()] = Qty::units(40);
        assert!(near(standing(&needs, &holdings, 0.0, &cat, &s), enough));
        assert!(near(enough, -16.0 * 0.64 + 0.5 * 16.0 * 0.64));
    }

    #[test]
    fn a_need_above_its_set_point_is_not_felt() {
        let (mut cat, s) = (catalogue(), settings());
        cat.needs[0].felt_below = 0.8;
        assert!(near(dissatisfaction(&[0.9, 1.0, 1.0, 1.0, 1.0], &cat, &s), 0.0));
        assert!(near(dissatisfaction(&[0.8, 1.0, 1.0, 1.0, 1.0], &cat, &s), 0.0));
        // Halfway between the set point and empty.
        assert!(near(dissatisfaction(&[0.4, 1.0, 1.0, 1.0, 1.0], &cat, &s), 16.0 * 0.25));
        assert!(near(dissatisfaction(&[0.0, 1.0, 1.0, 1.0, 1.0], &cat, &s), 16.0));
    }

    #[test]
    fn stress_mutes_the_needs_it_damps_and_no_others() {
        let (mut cat, s) = (catalogue(), settings());
        cat.needs[1].stress_damping = 1.0;
        // Half empty: water is not damped, food is.
        let peckish_and_thirsty = [0.5, 0.5, 1.0, 1.0, 1.0];
        assert!(near(dissatisfaction_under(&peckish_and_thirsty, 0.0, &cat, &s), 2.0 * 16.0 * 0.25));
        // At full stress a half-empty need is felt half as much: 0.5 x (1 - 0.5) = 0.25.
        assert!(near(dissatisfaction_under(&peckish_and_thirsty, 1.0, &cat, &s), 16.0 * 0.25 + 16.0 * 0.0625));
    }

    #[test]
    fn stress_never_hides_an_empty_need() {
        let (mut cat, s) = (catalogue(), settings());
        cat.needs[1].stress_damping = 1.0;
        assert!(near(felt(NeedId(1), 0.0, 1.0, &cat), 1.0));
        assert!(presses(NeedId(1), 0.0, 1.0, &cat, &s));
        // A mild lack is hidden almost entirely.
        assert!(felt(NeedId(1), 0.9, 1.0, &cat) < 0.02);
    }

    #[test]
    fn dissatisfaction_is_weighted_squared_emptiness() {
        let (cat, s) = (catalogue(), settings());
        assert!(near(dissatisfaction(&[1.0, 1.0, 1.0, 1.0, 1.0], &cat, &s), 0.0));
        assert!(near(dissatisfaction(&[0.5, 1.0, 1.0, 1.0, 0.0], &cat, &s), 16.0 * 0.25 + 2.0));
    }

    #[test]
    fn use_value_falls_as_the_need_fills() {
        let (cat, s) = (catalogue(), settings());
        let thirsty = use_value(WATER, &[0.2, 1.0, 1.0, 1.0, 1.0], &cat, &s);
        let sated = use_value(WATER, &[0.9, 1.0, 1.0, 1.0, 1.0], &cat, &s);
        assert!(near(thirsty, 16.0 * (0.8f64.powi(2) - 0.55f64.powi(2))));
        assert!(near(sated, 16.0 * 0.1f64.powi(2)));
        assert!(thirsty > sated);
        assert!(near(use_value(WATER, &[1.0; 5], &cat, &s), 0.0));
    }

    #[test]
    fn a_meal_is_worth_more_than_plants_through_comfort() {
        let (cat, s) = (catalogue(), settings());
        let n = [1.0, 0.5, 1.0, 1.0, 0.5];
        assert!(use_value(MEAL, &n, &cat, &s) > use_value(PLANTS, &n, &cat, &s));
    }

    #[test]
    fn exchange_value_is_one_lookup_scaled_by_acceptability() {
        let (cat, s) = (catalogue(), settings());
        let n = [0.2, 1.0, 1.0, 1.0, 1.0];
        let mut b = Beliefs::new(&cat, &s);
        assert!(near(exchange_value(PLANTS, &n, &b, &cat, &s), 0.0));
        b.ratio[PLANTS.index()][WATER.index()] = 2.0;
        b.acceptability[PLANTS.index()] = 0.5;
        assert!(near(exchange_value(PLANTS, &n, &b, &cat, &s), 0.5 * 2.0 * use_value(WATER, &n, &cat, &s)));
        assert!(near(good_value(PLANTS, &n, &b, &cat, &s), exchange_value(PLANTS, &n, &b, &cat, &s)));
    }

    #[test]
    fn wealth_sums_holdings_at_their_value() {
        let (cat, s) = (catalogue(), settings());
        let mut o = observe(&world(1), AgentId(0));
        o.needs = vec![0.2, 1.0, 1.0, 1.0, 1.0];
        let b = Beliefs::new(&cat, &s);
        assert!(near(wealth(&o, &b, &cat, &s), 2.0 * use_value(WATER, &o.needs, &cat, &s)));
    }
}
