//! The reporting layer: the only place besides `report.rs` where patterns built from primitive
//! actions get names (spec section 12). It reads events and nothing else, and decides nothing in
//! the simulation.

use serde::{Deserialize, Serialize};

use crate::action::{Action, ActionKind, Outcome};
use crate::agreement::{AgreementId, Duty, Term};
use crate::data::{Catalogue, DataError};
use crate::event::{DecisionRecord, Event, EventKind, Sink};
use crate::infrastructure::InfraEvent;
use crate::units::{AgentId, DAY, GoodId, Minutes, YEAR};

/// How a good came into an agent's hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Origin {
    Start,
    Made,
    Bought,
    Earned,
    Gifted,
    Taken,
}

const ORIGINS: usize = 6;

/// So much of each of some goods.
type Amounts = Vec<(GoodId, f64)>;

/// What an agent mostly lives from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Label {
    Taker,
    Watcher,
    Carrier,
    Worker,
    Exchanger,
    SelfSupplier,
    Dependent,
    Mixed,
}

pub const LABELS: [Label; 8] = [Label::Taker, Label::Watcher, Label::Carrier, Label::Worker, Label::Exchanger, Label::SelfSupplier, Label::Dependent, Label::Mixed];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    pub window_years: u32,
    pub min_days_in_window: u32,
    pub label_share: f64,
    pub exchangers_min: f64,
    pub exchangers_max: f64,
    pub watchers_min_share: f64,
    pub watchers_min: u32,
    pub takers_min_share: f64,
    pub takers_min: u32,
    pub money_agents_share: f64,
    pub money_pass_on: f64,
    pub money_exchange_share: f64,
    pub alive_min_share: f64,
    pub largest_label_max: f64,
}

pub fn parse_thresholds(text: &str) -> Result<Thresholds, DataError> {
    const F: &str = "thresholds";
    let t: Thresholds = toml::from_str(text).map_err(|e| DataError::Syntax { file: F, message: e.to_string() })?;
    let shares = [
        ("label_share", t.label_share),
        ("exchangers_min", t.exchangers_min),
        ("exchangers_max", t.exchangers_max),
        ("watchers_min_share", t.watchers_min_share),
        ("takers_min_share", t.takers_min_share),
        ("money_agents_share", t.money_agents_share),
        ("money_pass_on", t.money_pass_on),
        ("money_exchange_share", t.money_exchange_share),
        ("alive_min_share", t.alive_min_share),
        ("largest_label_max", t.largest_label_max),
    ];
    for (key, value) in shares {
        if !(0.0..=1.0).contains(&value) {
            return Err(DataError::Invalid { file: F, entry: key.to_string(), message: "must be between 0 and 1".to_string() });
        }
    }
    if t.window_years == 0 {
        return Err(DataError::Invalid { file: F, entry: "window_years".to_string(), message: "must be at least 1".to_string() });
    }
    Ok(t)
}

/// So much of a good in an agent's hands, by where it came from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Held {
    by: [f64; ORIGINS],
}

impl Held {
    fn total(&self) -> f64 {
        self.by.iter().sum()
    }

    /// Takes so much out, in proportion to the mix. What was never seen arriving was there from the start.
    fn take(&mut self, qty: f64) -> [f64; ORIGINS] {
        let total = self.total();
        let mut out = [0.0; ORIGINS];
        if qty <= 0.0 {
            return out;
        }
        if total > 0.0 {
            let share = (qty / total).min(1.0);
            for (o, held) in out.iter_mut().zip(self.by.iter_mut()) {
                *o = *held * share;
                *held -= *o;
            }
        }
        if qty > total {
            out[Origin::Start as usize] += qty - total;
        }
        out
    }
}

/// What one agent did in one year.
#[derive(Clone, Debug, Default, PartialEq)]
struct YearOf {
    /// Need fill consumed, by the origin of what was consumed.
    living: [f64; ORIGINS],
    /// Minutes credited to duties kept: watching, carrying, anything else.
    duty: [f64; 3],
    /// Units received by give and units of those given on, per good.
    received: Vec<f64>,
    given_on: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Person {
    /// Whether any event named it. Slots below it in the list may belong to nobody.
    known: bool,
    held: Vec<Held>,
    born: Minutes,
    died: Option<Minutes>,
    started: Option<Minutes>,
    /// What the action just finished brought into its hands as made: taken, if the use turns out unpermitted.
    last_in: Option<(GoodId, f64)>,
    years: Vec<YearOf>,
}

#[derive(Clone, Debug, PartialEq)]
struct Deal {
    id: AgreementId,
    a: AgentId,
    b: AgentId,
    terms: Vec<Term>,
    in_force: bool,
    kept: Vec<bool>,
    /// The two goods, if the terms are one give each way.
    exchange: Option<(GoodId, f64, GoodId, f64)>,
    year: u32,
    ratio_recorded: bool,
}

/// A sink that keeps yearly totals, so that no stream has to be stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Census {
    goods: usize,
    /// Per good, the need fill a unit gives, all needs summed.
    fill: Vec<f64>,
    need_keys: Vec<String>,
    recipes: Vec<(Amounts, Amounts)>,
    founders: u32,
    people: Vec<Person>,
    deals: Vec<Deal>,
    ratios: Vec<(u32, GoodId, GoodId, f64)>,
    deaths: Vec<(String, u32)>,
    arrived: u32,
    died: u32,
    kept: u64,
    broke: u64,
    attacks: u64,
    unpermitted_uses: u64,
    minutes: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub roles: bool,
    pub money: bool,
    pub population: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    pub verdict: Verdict,
    pub alive: u32,
    pub labels: Vec<(Label, u32)>,
    pub money_good: Option<GoodId>,
    /// Per good: of what was received by give, the share given on.
    pub pass_on: Vec<f64>,
    /// Per good: the share of exchanges with it on one side.
    pub exchange_share: Vec<f64>,
    /// Per year and pair of goods, the lower ID first: units of the second per unit of the first, averaged.
    pub ratios: Vec<(u32, GoodId, GoodId, f64)>,
    pub deaths: Vec<(String, u32)>,
    pub kept: u64,
    pub broke: u64,
    pub attacks: u64,
    pub unpermitted_uses: u64,
    pub time_shares: Vec<(ActionKind, f64)>,
}

/// The good and quantity of a term that is a duty to give.
fn give_term(t: &Term) -> Option<(GoodId, f64)> {
    match t.duty {
        Duty::Perform(d) if d.kind == ActionKind::Give => d.good.map(|g| (g, d.qty.as_f64())),
        _ => None,
    }
}

impl Census {
    pub fn new(cat: &Catalogue, founders: u32) -> Census {
        let amounts = |list: &[(GoodId, crate::units::Qty)]| list.iter().map(|(g, q)| (*g, q.as_f64())).collect::<Vec<_>>();
        Census {
            goods: cat.goods.len(),
            fill: cat.goods.iter().map(|g| g.effects.iter().map(|(_, fill)| fill.max(0.0)).sum()).collect(),
            need_keys: cat.needs.iter().map(|n| n.key.clone()).collect(),
            recipes: cat.recipes.iter().map(|r| (amounts(&r.inputs), amounts(&r.outputs))).collect(),
            founders,
            people: Vec::new(),
            deals: Vec::new(),
            ratios: Vec::new(),
            deaths: Vec::new(),
            arrived: 0,
            died: 0,
            kept: 0,
            broke: 0,
            attacks: 0,
            unpermitted_uses: 0,
            minutes: vec![0.0; ActionKind::ALL.len()],
        }
    }

    /// What an agent has from the start. The events do not tell it; whoever sets the census up does.
    /// (What leaves an agent's hands without ever having been seen arriving also counts as from the start.)
    pub fn start_with(&mut self, a: AgentId, good: GoodId, qty: crate::units::Qty) {
        self.arrives(a, good, qty.as_f64(), Origin::Start);
    }

    /// What an agent has lived from so far: the need fill it consumed, by where the goods came from.
    pub fn living(&self, a: AgentId) -> Vec<(Origin, f64)> {
        const ALL: [Origin; ORIGINS] = [Origin::Start, Origin::Made, Origin::Bought, Origin::Earned, Origin::Gifted, Origin::Taken];
        ALL.iter().map(|o| (*o, self.people.get(a.index()).map_or(0.0, |p| p.years.iter().map(|y| y.living[*o as usize]).sum()))).collect()
    }

    fn person(&mut self, a: AgentId) -> &mut Person {
        let i = a.index();
        if i >= self.people.len() {
            let goods = self.goods;
            self.people.resize_with(i + 1, || Person { known: false, held: vec![Held::default(); goods], born: Minutes(0), died: None, started: None, last_in: None, years: Vec::new() });
        }
        self.people[i].known = true;
        &mut self.people[i]
    }

    fn year_of(&mut self, a: AgentId, at: Minutes) -> &mut YearOf {
        let (year, goods) = ((at.0 / YEAR) as usize, self.goods);
        let p = self.person(a);
        if year >= p.years.len() {
            p.years.resize_with(year + 1, || YearOf { received: vec![0.0; goods], given_on: vec![0.0; goods], ..Default::default() });
        }
        &mut p.years[year]
    }

    fn arrives(&mut self, a: AgentId, good: GoodId, qty: f64, origin: Origin) {
        if good.index() < self.goods && qty > 0.0 {
            self.person(a).held[good.index()].by[origin as usize] += qty;
        }
    }

    fn leaves(&mut self, a: AgentId, good: GoodId, qty: f64) -> [f64; ORIGINS] {
        if good.index() < self.goods { self.person(a).held[good.index()].take(qty) } else { [0.0; ORIGINS] }
    }

    /// How a give from one to another counts for the receiver, by the agreements between them.
    fn give_origin(&self, giver: AgentId, receiver: AgentId, good: GoodId) -> Origin {
        let covering = self.deals.iter().find(|d| {
            d.in_force && ((d.a == giver && d.b == receiver) || (d.a == receiver && d.b == giver)) && d.terms.iter().any(|t| t.by == giver && give_term(t).is_some_and(|(g, _)| g == good))
        });
        match covering {
            None => Origin::Gifted,
            Some(d) if d.terms.iter().any(|t| t.by == receiver && give_term(t).is_none()) => Origin::Earned,
            Some(_) => Origin::Bought,
        }
    }

    fn finished(&mut self, a: AgentId, action: &Action, outcome: &Outcome, at: Minutes) {
        let kind = action.kind() as usize;
        if let Some(began) = self.person(a).started.take()
            && let Some(slot) = self.minutes.get_mut(kind)
        {
            *slot += at.0.saturating_sub(began.0) as f64;
        }
        self.person(a).last_in = None;
        match (*action, *outcome) {
            (Action::Gather { .. } | Action::GatherFrom { .. } | Action::Take { .. }, Outcome::Got { good, qty }) => {
                self.arrives(a, good, qty.as_f64(), Origin::Made);
                self.person(a).last_in = Some((good, qty.as_f64()));
            }
            (Action::Craft { recipe }, outcome) => {
                let Some((inputs, outputs)) = self.recipes.get(recipe.index()).cloned() else { return };
                for (good, qty) in inputs {
                    self.leaves(a, good, qty);
                }
                // The event names the first output and how much of it; the others came in the same measure.
                if let (Outcome::Got { qty, .. }, Some((_, nominal))) = (outcome, outputs.first()) {
                    let measure = if *nominal > 0.0 { qty.as_f64() / nominal } else { 1.0 };
                    for (good, qty) in outputs {
                        self.arrives(a, good, qty * measure, Origin::Made);
                    }
                }
            }
            (Action::Consume { .. }, Outcome::UsedUp { good, qty }) => {
                let mix = self.leaves(a, good, qty.as_f64());
                let fill = self.fill.get(good.index()).copied().unwrap_or(0.0);
                let year = self.year_of(a, at);
                for (slot, units) in year.living.iter_mut().zip(mix) {
                    *slot += units * fill;
                }
            }
            (Action::Put { .. }, Outcome::Left { good, qty }) => {
                self.leaves(a, good, qty.as_f64());
            }
            (Action::Give { to, .. }, Outcome::Left { good, qty }) => {
                let qty = qty.as_f64();
                let mix = self.leaves(a, good, qty);
                // What it had itself been given and now gives on.
                let on = mix[Origin::Bought as usize] + mix[Origin::Earned as usize] + mix[Origin::Gifted as usize];
                if good.index() < self.goods {
                    self.year_of(a, at).given_on[good.index()] += on;
                    self.year_of(to, at).received[good.index()] += qty;
                }
                let origin = self.give_origin(a, to, good);
                self.arrives(to, good, qty, origin);
            }
            (Action::Attack { .. }, Outcome::Done) => self.attacks += 1,
            _ => {}
        }
    }

    fn agreed(&mut self, id: AgreementId, a: AgentId, b: AgentId, terms: &[Term], at: Minutes) {
        let exchange = match terms {
            [x, y] if x.by != y.by => match (give_term(x), give_term(y)) {
                (Some((g1, q1)), Some((g2, q2))) if g1 != g2 => Some(if g1 < g2 { (g1, q1, g2, q2) } else { (g2, q2, g1, q1) }),
                _ => None,
            },
            _ => None,
        };
        self.deals.retain(|d| d.id != id);
        self.deals.push(Deal { id, a, b, terms: terms.to_vec(), in_force: true, kept: vec![false; terms.len()], exchange, year: (at.0 / YEAR) as u32, ratio_recorded: false });
    }

    fn kept_term(&mut self, id: AgreementId, term: u16, by: AgentId, at: Minutes) {
        self.kept += 1;
        let Some(i) = self.deals.iter().position(|d| d.id == id) else { return };
        let Some(t) = self.deals[i].terms.get(term as usize).copied() else { return };
        self.deals[i].kept[term as usize] = true;
        // The time a duty kept stands for, by what kind of deed it was.
        if let Duty::Perform(d) = t.duty {
            let slot = match d.kind {
                ActionKind::Observe => 0,
                ActionKind::Move | ActionKind::Put | ActionKind::Take | ActionKind::GatherFrom | ActionKind::Give => 1,
                _ => 2,
            };
            self.year_of(by, at).duty[slot] += (d.minutes as f64).max(1.0);
        }
        let d = &mut self.deals[i];
        if let (Some((g1, q1, g2, q2)), false, true) = (d.exchange, d.ratio_recorded, d.kept.iter().all(|k| *k))
            && q1 > 0.0
        {
            d.ratio_recorded = true;
            self.ratios.push(((at.0 / YEAR) as u32, g1, g2, q2 / q1));
        }
    }

    /// The census as it stands at `now`, read against the thresholds.
    pub fn report(&self, now: Minutes, t: &Thresholds) -> Report {
        let this_year = (now.0 / YEAR) as usize;
        let first_year = (this_year + 1).saturating_sub(t.window_years as usize);
        let window_start = first_year as u64 * YEAR;
        fn in_window(p: &Person, first: usize, last: usize) -> impl Iterator<Item = &YearOf> {
            p.years.iter().enumerate().filter(move |(y, _)| *y >= first && *y <= last).map(|(_, y)| y)
        }

        // Labels, for those who lived long enough in the window.
        let mut labels: Vec<(Label, u32)> = LABELS.iter().map(|l| (*l, 0)).collect();
        let founders = self.founders as usize;
        let blank = Person { known: false, held: Vec::new(), born: Minutes(0), died: None, started: None, last_in: None, years: Vec::new() };
        for i in 0..self.people.len().max(founders) {
            let p = self.people.get(i).unwrap_or(&blank);
            // Someone never heard of who is not a founder does not exist.
            if i >= founders && !p.known {
                continue;
            }
            let (from, to) = (p.born.0.max(window_start), p.died.map_or(now.0, |d| d.0.min(now.0)));
            if to.saturating_sub(from) < t.min_days_in_window as u64 * DAY {
                continue;
            }
            let mut living = [0.0; ORIGINS];
            let mut duty = [0.0; 3];
            for y in in_window(p, first_year, this_year) {
                for (sum, x) in living.iter_mut().zip(y.living) {
                    *sum += x;
                }
                for (sum, x) in duty.iter_mut().zip(y.duty) {
                    *sum += x;
                }
            }
            let total: f64 = living.iter().sum();
            let share = |o: Origin| if total > 0.0 { living[o as usize] / total } else { 0.0 };
            let duties: f64 = duty.iter().sum();
            let label = if share(Origin::Taken) >= t.label_share && total > 0.0 {
                Label::Taker
            } else if share(Origin::Earned) >= t.label_share && total > 0.0 {
                if duties > 0.0 && duty[0] > duties / 2.0 {
                    Label::Watcher
                } else if duties > 0.0 && duty[1] > duties / 2.0 {
                    Label::Carrier
                } else {
                    Label::Worker
                }
            } else if share(Origin::Bought) >= t.label_share && total > 0.0 {
                Label::Exchanger
            } else if share(Origin::Made) >= t.label_share && total > 0.0 {
                Label::SelfSupplier
            } else if share(Origin::Start) + share(Origin::Gifted) >= t.label_share && total > 0.0 {
                Label::Dependent
            } else {
                Label::Mixed
            };
            if let Some(slot) = labels.iter_mut().find(|(l, _)| *l == label) {
                slot.1 += 1;
            }
        }
        let n: u32 = labels.iter().map(|(_, c)| *c).sum();
        let count = |l: Label| labels.iter().find(|(x, _)| *x == l).map_or(0, |(_, c)| *c);

        // Passing on, and the exchanges of the window.
        let mut received = vec![0.0; self.goods];
        let mut given_on = vec![0.0; self.goods];
        let mut receivers = 0u32;
        let mut passers = vec![0u32; self.goods];
        for p in &self.people {
            let mut got = vec![0.0; self.goods];
            let mut on = vec![0.0; self.goods];
            for y in in_window(p, first_year, this_year) {
                for g in 0..self.goods {
                    got[g] += y.received.get(g).copied().unwrap_or(0.0);
                    on[g] += y.given_on.get(g).copied().unwrap_or(0.0);
                }
            }
            if got.iter().sum::<f64>() > 0.0 {
                receivers += 1;
            }
            for g in 0..self.goods {
                received[g] += got[g];
                given_on[g] += on[g];
                if got[g] > 0.0 && on[g] / got[g] >= t.money_pass_on {
                    passers[g] += 1;
                }
            }
        }
        let pass_on: Vec<f64> = received.iter().zip(&given_on).map(|(r, o)| if *r > 0.0 { (o / r).min(1.0) } else { 0.0 }).collect();
        let exchanges: Vec<&Deal> = self.deals.iter().filter(|d| d.exchange.is_some() && d.year as usize >= first_year && d.year as usize <= this_year).collect();
        let exchange_share: Vec<f64> = (0..self.goods)
            .map(|g| {
                let with = exchanges.iter().filter(|d| d.exchange.is_some_and(|(g1, _, g2, _)| g1.index() == g || g2.index() == g)).count();
                if exchanges.is_empty() { 0.0 } else { with as f64 / exchanges.len() as f64 }
            })
            .collect();
        let money_good = (0..self.goods)
            .filter(|g| !exchanges.is_empty() && receivers > 0 && passers[*g] as f64 / receivers as f64 >= t.money_agents_share && passers[*g] > 0 && exchange_share[*g] >= t.money_exchange_share)
            .max_by(|a, b| exchange_share[*a].total_cmp(&exchange_share[*b]).then(b.cmp(a)))
            .map(|g| GoodId(g as u16));

        // Ratios: one mean per year and pair.
        let mut ratios: Vec<(u32, GoodId, GoodId, f64, u32)> = Vec::new();
        for (year, g1, g2, ratio) in &self.ratios {
            match ratios.iter_mut().find(|(y, a, b, ..)| y == year && a == g1 && b == g2) {
                Some(entry) => {
                    entry.3 += ratio;
                    entry.4 += 1;
                }
                None => ratios.push((*year, *g1, *g2, *ratio, 1)),
            }
        }
        ratios.sort_by_key(|x| (x.0, x.1, x.2));

        let alive = (self.founders + self.arrived).saturating_sub(self.died);
        let at_least = |least: u32, share: f64| (least as f64).max(share * n as f64);
        let trading = (count(Label::Exchanger) + count(Label::Carrier)) as f64;
        let roles = n > 0
            && trading >= t.exchangers_min * n as f64
            && trading < t.exchangers_max * n as f64
            && count(Label::Watcher) as f64 >= at_least(t.watchers_min, t.watchers_min_share)
            && count(Label::Taker) as f64 >= at_least(t.takers_min, t.takers_min_share);
        let population = n > 0 && alive > 0 && alive as f64 >= t.alive_min_share * self.founders as f64 && labels.iter().all(|(_, c)| *c as f64 <= t.largest_label_max * n as f64);
        let all_minutes: f64 = self.minutes.iter().sum();
        Report {
            verdict: Verdict { roles, money: money_good.is_some(), population },
            alive,
            labels,
            money_good,
            pass_on,
            exchange_share,
            ratios: ratios.into_iter().map(|(y, a, b, sum, count)| (y, a, b, sum / count as f64)).collect(),
            deaths: self.deaths.clone(),
            kept: self.kept,
            broke: self.broke,
            attacks: self.attacks,
            unpermitted_uses: self.unpermitted_uses,
            time_shares: ActionKind::ALL.iter().zip(&self.minutes).map(|(k, m)| (*k, if all_minutes > 0.0 { m / all_minutes } else { 0.0 })).collect(),
        }
    }
}

impl Sink for Census {
    fn event(&mut self, e: &Event) {
        match &e.kind {
            EventKind::Started(_) => self.person(e.agent).started = Some(e.at),
            EventKind::Finished(action, outcome) => self.finished(e.agent, action, outcome, e.at),
            EventKind::Used { permitted, .. } => {
                if !*permitted {
                    self.unpermitted_uses += 1;
                    // What the action just finished brought in was another's, taken without leave.
                    if let Some((good, qty)) = self.person(e.agent).last_in.take() {
                        let held = &mut self.person(e.agent).held[good.index()];
                        let moved = qty.min(held.by[Origin::Made as usize]);
                        held.by[Origin::Made as usize] -= moved;
                        held.by[Origin::Taken as usize] += moved;
                    }
                }
            }
            EventKind::Agreed { agreement, with, terms, .. } => self.agreed(*agreement, e.agent, *with, terms, e.at),
            EventKind::Kept { agreement, term } => self.kept_term(*agreement, *term, e.agent, e.at),
            EventKind::Broke { .. } => self.broke += 1,
            EventKind::Ended { agreement, .. } => {
                if let Some(d) = self.deals.iter_mut().find(|d| d.id == *agreement) {
                    d.in_force = false;
                }
            }
            EventKind::Died { cause, by } => {
                self.died += 1;
                self.person(e.agent).died = Some(e.at);
                let name = match (cause.and_then(|n| self.need_keys.get(n.index())), by) {
                    (Some(key), _) => key.clone(),
                    (None, Some(_)) => "killed".to_string(),
                    (None, None) => "unknown".to_string(),
                };
                match self.deaths.iter_mut().find(|(k, _)| *k == name) {
                    Some((_, count)) => *count += 1,
                    None => self.deaths.push((name, 1)),
                }
            }
            EventKind::Arrived => {
                self.arrived += 1;
                self.person(e.agent).born = e.at;
            }
            EventKind::Declined { .. } | EventKind::Entered { .. } | EventKind::Infra(_) => {}
        }
    }

    fn decision(&mut self, _: &DecisionRecord) {}
}

fn clock(at: Minutes) -> String {
    format!("day {} {:02}:{:02}", at.0 / DAY, at.0 % DAY / 60, at.0 % 60)
}

fn term_text(t: &Term, cat: &Catalogue) -> String {
    let (verb, d) = match &t.duty {
        Duty::Perform(d) => ("is to", d),
        Duty::Refrain(d) => ("is not to", d),
        Duty::Permit(d) => ("lets the other", d),
    };
    let mut text = format!("agent {} {verb} {}", t.by.0, d.kind.key());
    if let Some(g) = d.good.and_then(|g| cat.goods.get(g.index())) {
        let q = d.qty.as_f64();
        text += &if q > 0.0 { format!(" {q} {}", g.key) } else { format!(" {}", g.key) };
    }
    if let crate::agreement::Schedule::Every { period } = t.schedule {
        text += &format!(" every {period} minutes");
    }
    text
}

/// One line per death, killing, agreement made, broken term, grid failure and arrival.
pub fn chronicle(events: &[Event], cat: &Catalogue) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| {
            let who = e.agent.0;
            let what = match &e.kind {
                EventKind::Died { cause, by } => match (cause.and_then(|n| cat.needs.get(n.index())), by) {
                    (Some(need), _) => format!("agent {who} dies of {}", need.key),
                    (None, Some(killer)) => format!("agent {who} is killed by agent {}", killer.0),
                    (None, None) => format!("agent {who} dies"),
                },
                EventKind::Agreed { with, terms, .. } => format!("agent {who} and agent {} agree: {}", with.0, terms.iter().map(|t| term_text(t, cat)).collect::<Vec<_>>().join("; ")),
                EventKind::Broke { agreement, term } => format!("agent {who} breaks term {} of agreement {}", term + 1, agreement.0),
                EventKind::Infra(InfraEvent::GridDown { demand, supply }) => format!("the grid goes down (asked {demand:.1}, given {supply:.1})"),
                EventKind::Arrived => format!("agent {who} arrives"),
                _ => return None,
            };
            Some(format!("{}  {what}", clock(e.at)))
        })
        .collect()
}

/// The report in words, for someone who has not seen the code.
pub fn report_text(r: &Report, cat: &Catalogue) -> Vec<String> {
    let good = |g: GoodId| cat.goods.get(g.index()).map_or("?", |d| d.key.as_str());
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut out = vec![
        format!("verdict: roles {}, money {}, population {}", yes(r.verdict.roles), yes(r.verdict.money), yes(r.verdict.population)),
        format!("alive: {}", r.alive),
    ];
    let labelled: u32 = r.labels.iter().map(|(_, c)| *c).sum();
    out.push(format!("what people live from ({labelled} lived long enough to say): {}", r.labels.iter().filter(|(_, c)| *c > 0).map(|(l, c)| format!("{l:?} {c}")).collect::<Vec<_>>().join(", ")));
    out.push(match r.money_good {
        Some(g) => format!("a medium of exchange: {}", good(g)),
        None => "a medium of exchange: none".to_string(),
    });
    let passed: Vec<String> = r.pass_on.iter().enumerate().filter(|(_, p)| **p > 0.0).map(|(g, p)| format!("{} {:.0}%", good(GoodId(g as u16)), p * 100.0)).collect();
    out.push(format!("given on, of what was received by give: {}", if passed.is_empty() { "nothing".to_string() } else { passed.join(", ") }));
    let sides: Vec<String> = r.exchange_share.iter().enumerate().filter(|(_, p)| **p > 0.0).map(|(g, p)| format!("{} {:.0}%", good(GoodId(g as u16)), p * 100.0)).collect();
    out.push(format!("on one side of an exchange: {}", if sides.is_empty() { "no exchanges".to_string() } else { sides.join(", ") }));
    for (year, a, b, ratio) in &r.ratios {
        out.push(format!("year {}: {ratio:.2} {} for 1 {}", year + 1, good(*b), good(*a)));
    }
    out.push(format!("deaths: {}", if r.deaths.is_empty() { "none".to_string() } else { r.deaths.iter().map(|(k, c)| format!("{k} {c}")).collect::<Vec<_>>().join(", ") }));
    out.push(format!("terms kept {}, broken {}; attacks {}; uses of another's things without leave {}", r.kept, r.broke, r.attacks, r.unpermitted_uses));
    out.push(format!("time: {}", r.time_shares.iter().filter(|(_, s)| *s >= 0.001).map(|(k, s)| format!("{} {:.1}%", k.key(), s * 100.0)).collect::<Vec<_>>().join(", ")));
    out
}
