//! How an agent values its situation and its goods, in one private unit:
//! the satisfaction of its own needs.

use serde::{Deserialize, Serialize};

use crate::brain::Observation;
use crate::data::{Catalogue, Settings};
use crate::units::{GoodId, NeedId, Qty};

/// The best known way to turn one unit of a good into something that meets a need.
#[derive(Clone, Debug)]
struct Route {
    /// The good with need effects it ends as.
    to: GoodId,
    /// Units of `to` per unit, all steps and discounts included.
    factor: f64,
    /// For the first step: partners in hand, as units of the partner needed per unit of this good.
    partners: Vec<(GoodId, f64)>,
    score: f64,
}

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
/// costs one more discount.
pub fn potential(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<f64> {
    let mut units: Vec<f64> = holdings.iter().map(|q| q.as_f64()).collect();
    let inert = |g: usize| cat.goods[g].effects.is_empty();
    if !holdings.iter().enumerate().any(|(g, q)| *q > Qty::ZERO && inert(g)) {
        return units;
    }
    let routes = routes(holdings, obs, cat, s);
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
        units[r.to.index()] += usable * r.factor;
    }
    units
}

/// Inputs and outputs of a recipe or a process.
type Conversion<'a> = (&'a [(GoodId, Qty)], &'a [(GoodId, Qty)]);

/// Per good, the best route to a consumable, working backwards from the consumables for at most
/// `chain_max_steps` steps. Routes are compared by how much dissatisfaction they would remove now.
fn routes(holdings: &[Qty], obs: &Observation, cat: &Catalogue, s: &Settings) -> Vec<Option<Route>> {
    let n = cat.goods.len();
    // Every conversion the agent knows of: recipes it knows, processes of machines it sees.
    let mut conversions: Vec<Conversion> = Vec::new();
    for r in &obs.known_recipes {
        if let Some(def) = cat.recipes.get(r.index()) {
            conversions.push((&def.inputs, &def.outputs));
        }
    }
    let mut kinds: Vec<usize> = obs.objects.iter().map(|v| v.kind.index()).collect();
    kinds.sort();
    kinds.dedup();
    for k in kinds {
        for p in &cat.objects[k].processes {
            conversions.push((&p.inputs, &p.outputs));
        }
    }
    // A route always ends at a good that meets a need, so only those are worth valuing.
    let worth: Vec<f64> = (0..n).map(|g| if cat.goods[g].effects.is_empty() { 0.0 } else { use_value(GoodId(g as u16), &obs.needs, cat, s) }).collect();
    let mut best: Vec<Option<Route>> = (0..n)
        .map(|g| (!cat.goods[g].effects.is_empty()).then(|| Route { to: GoodId(g as u16), factor: 1.0, partners: Vec::new(), score: worth[g] }))
        .collect();
    for _ in 0..s.chain_max_steps {
        let mut next = best.clone();
        for (inputs, outputs) in &conversions {
            for (o, out_qty) in outputs.iter() {
                let Some(via) = &best[o.index()] else { continue };
                for (i, in_qty) in inputs.iter() {
                    if !cat.goods[i.index()].effects.is_empty() || in_qty.0 == 0 {
                        continue;
                    }
                    let mut factor = out_qty.as_f64() / in_qty.as_f64() * via.factor * s.chain_discount;
                    let mut partners = Vec::new();
                    for (p, p_qty) in inputs.iter().filter(|(p, _)| p != i) {
                        if holdings[p.index()] > Qty::ZERO {
                            partners.push((*p, p_qty.as_f64() / in_qty.as_f64()));
                        } else {
                            factor *= s.chain_discount;
                        }
                    }
                    let score = factor * worth[via.to.index()];
                    let better = match &next[i.index()] {
                        None => true,
                        Some(r) => score > r.score || (score == r.score && factor > r.factor),
                    };
                    if better {
                        next[i.index()] = Some(Route { to: via.to, factor, partners, score });
                    }
                }
            }
        }
        best = next;
    }
    best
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
