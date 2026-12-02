//! Stage 3, Task 12: the reporting layer, fed hand-built event lists.
mod common;
use colony_core::*;
use common::*;

const THRESHOLDS: &str = include_str!("../../../data/thresholds.toml");
const TWO_YEARS: Minutes = Minutes(2 * 365 * DAY);

fn cat() -> Catalogue {
    parse_catalogue(SOCIAL_CATALOGUE).unwrap()
}

fn thresholds() -> Thresholds {
    parse_thresholds(THRESHOLDS).unwrap()
}

fn ev(at: u64, agent: u32, kind: EventKind) -> Event {
    Event { at: Minutes(at), agent: AgentId(agent), kind }
}

/// An action begun at `at` and finished a minute later.
fn did(c: &mut Census, at: u64, agent: u32, action: Action, outcome: Outcome) {
    c.event(&ev(at, agent, EventKind::Started(action)));
    c.event(&ev(at + 1, agent, EventKind::Finished(action, outcome)));
}

fn give(c: &mut Census, at: u64, from: u32, to: u32, good: GoodId, qty: f64) {
    let qty = Qty::from_f64(qty);
    did(c, at, from, Action::Give { to: AgentId(to), good, qty }, Outcome::Left { good, qty });
}

fn consume(c: &mut Census, at: u64, agent: u32, good: GoodId, qty: f64) {
    did(c, at, agent, Action::Consume { good }, Outcome::UsedUp { good, qty: Qty::from_f64(qty) });
}

/// Takes from a shelf of someone else's, without leave.
fn take_anothers(c: &mut Census, at: u64, agent: u32, good: GoodId, qty: f64) {
    did(c, at, agent, Action::Take { good, from: Some(ObjectId(0)) }, Outcome::Got { good, qty: Qty::from_f64(qty) });
    c.event(&ev(at + 1, agent, EventKind::Used { owner: AgentId(99), permitted: false }));
}

fn gather(c: &mut Census, at: u64, agent: u32, good: GoodId, qty: f64) {
    did(c, at, agent, Action::GatherFrom { object: ObjectId(1), good }, Outcome::Got { good, qty: Qty::from_f64(qty) });
}

fn deed(kind: ActionKind, good: Option<GoodId>, qty: f64, minutes: u32) -> Deed {
    Deed { kind, good, qty: Qty::from_f64(qty), object: None, room: None, toward: None, minutes }
}

fn term(by: u32, d: Deed) -> Term {
    Term { by: AgentId(by), duty: Duty::Perform(d), schedule: Schedule::Once { within: 60 } }
}

fn agree(c: &mut Census, at: u64, id: u32, a: u32, b: u32, terms: Vec<Term>) {
    c.event(&ev(at, a, EventKind::Agreed { agreement: AgreementId(id), with: AgentId(b), terms, days: None }));
}

fn kept(c: &mut Census, at: u64, id: u32, by: u32, term: u16) {
    c.event(&ev(at, by, EventKind::Kept { agreement: AgreementId(id), term }));
}

fn share(c: &Census, agent: u32, origin: Origin) -> f64 {
    let living = c.living(AgentId(agent));
    let total: f64 = living.iter().map(|(_, x)| x).sum();
    living.iter().find(|(o, _)| *o == origin).unwrap().1 / total
}

#[test]
fn goods_keep_their_origin_in_proportion() {
    let cat = cat();
    let water = good(&cat, "water");
    let mut c = Census::new(&cat, 1);
    c.start_with(AgentId(0), water, Qty::units(2));
    take_anothers(&mut c, 10, 0, water, 2.0);
    consume(&mut c, 20, 0, water, 1.0);
    assert!((share(&c, 0, Origin::Start) - 0.5).abs() < 1e-9 && (share(&c, 0, Origin::Taken) - 0.5).abs() < 1e-9, "{:?}", c.living(AgentId(0)));
    // What is left is still half and half: the rest consumed changes nothing.
    consume(&mut c, 30, 0, water, 3.0);
    assert!((share(&c, 0, Origin::Taken) - 0.5).abs() < 1e-9);
    // What was never seen arriving was there from the start.
    consume(&mut c, 40, 0, water, 4.0);
    assert!((share(&c, 0, Origin::Start) - 0.75).abs() < 1e-9, "{:?}", c.living(AgentId(0)));
}

#[test]
fn a_give_under_an_exchange_is_bought_under_a_wage_is_earned_else_a_gift() {
    let cat = cat();
    let (water, plants) = (good(&cat, "water"), good(&cat, "plants"));
    let mut c = Census::new(&cat, 6);
    // 0 and 1: water for plants. 2 and 3: water for watching. 4 gives 5 water for nothing.
    agree(&mut c, 0, 0, 0, 1, vec![term(0, deed(ActionKind::Give, Some(water), 1.0, 0)), term(1, deed(ActionKind::Give, Some(plants), 1.0, 0))]);
    agree(&mut c, 0, 1, 2, 3, vec![term(2, deed(ActionKind::Give, Some(water), 1.0, 0)), term(3, deed(ActionKind::Observe, None, 0.0, 60))]);
    give(&mut c, 10, 0, 1, water, 1.0);
    give(&mut c, 10, 2, 3, water, 1.0);
    give(&mut c, 10, 4, 5, water, 1.0);
    for agent in [1, 3, 5] {
        consume(&mut c, 20, agent, water, 1.0);
    }
    assert_eq!((share(&c, 1, Origin::Bought), share(&c, 3, Origin::Earned), share(&c, 5, Origin::Gifted)), (1.0, 1.0, 1.0));
    // Once the agreement is over, the same give is a gift.
    c.event(&ev(30, 0, EventKind::Ended { agreement: AgreementId(0), by: None }));
    give(&mut c, 40, 0, 1, water, 1.0);
    consume(&mut c, 50, 1, water, 1.0);
    assert_eq!(share(&c, 1, Origin::Gifted), 0.5);
}

/// Makes `agent` live 60% from one source and 40% from what it started with.
fn lives_from(c: &mut Census, cat: &Catalogue, agent: u32, label: Label) {
    let water = good(cat, "water");
    let other = 1000 + agent;
    let id = agent;
    c.start_with(AgentId(agent), water, Qty::units(4));
    match label {
        Label::Taker => take_anothers(c, 10, agent, water, 6.0),
        Label::SelfSupplier => gather(c, 10, agent, water, 6.0),
        Label::Exchanger => {
            agree(c, 0, id, other, agent, vec![term(other, deed(ActionKind::Give, Some(water), 6.0, 0)), term(agent, deed(ActionKind::Give, Some(good(cat, "plants")), 1.0, 0))]);
            give(c, 10, other, agent, water, 6.0);
        }
        Label::Watcher | Label::Carrier | Label::Worker => {
            let kind = match label {
                Label::Watcher => ActionKind::Observe,
                Label::Carrier => ActionKind::Put,
                _ => ActionKind::Craft,
            };
            agree(c, 0, id, other, agent, vec![term(other, deed(ActionKind::Give, Some(water), 6.0, 0)), term(agent, deed(kind, None, 0.0, 60))]);
            kept(c, 5, id, agent, 1);
            give(c, 10, other, agent, water, 6.0);
        }
        Label::Dependent | Label::Mixed => {}
    }
    consume(c, 20, agent, water, 10.0);
}

fn count(r: &Report, label: Label) -> u32 {
    r.labels.iter().find(|(l, _)| *l == label).unwrap().1
}

#[test]
fn labels_by_where_the_living_came_from() {
    let cat = cat();
    let mut c = Census::new(&cat, 7);
    let wanted = [Label::Taker, Label::Watcher, Label::Carrier, Label::Exchanger, Label::SelfSupplier, Label::Worker, Label::Dependent];
    for (agent, label) in wanted.iter().enumerate() {
        lives_from(&mut c, &cat, agent as u32, *label);
    }
    let r = c.report(TWO_YEARS, &thresholds());
    for label in wanted {
        assert_eq!(count(&r, label), 1, "{label:?}: {:?}", r.labels);
    }
    // The givers were never founders and consumed nothing: they are labelled, as mixed.
    assert_eq!(count(&r, Label::Mixed), 4);
    // Someone who lived too short a time in the window is not labelled at all.
    let mut short = Census::new(&cat, 1);
    lives_from(&mut short, &cat, 0, Label::Taker);
    short.event(&ev(100 * DAY, 0, EventKind::Died { cause: None, by: None }));
    assert_eq!(short.report(TWO_YEARS, &thresholds()).labels.iter().map(|(_, c)| c).sum::<u32>(), 0);
}

#[test]
fn passing_on_is_measured_per_good() {
    let cat = cat();
    let (parts, water) = (good(&cat, "parts"), good(&cat, "water"));
    let mut c = Census::new(&cat, 3);
    give(&mut c, 10, 0, 1, parts, 4.0);
    give(&mut c, 20, 1, 2, parts, 3.0);
    let r = c.report(TWO_YEARS, &thresholds());
    // Agent 1 received 4 and gave 3 on; agent 2 received 3 and gave none on: 3 of 7 in all.
    assert!((r.pass_on[parts.index()] - 3.0 / 7.0).abs() < 1e-9, "{:?}", r.pass_on);
    assert_eq!(r.pass_on[water.index()], 0.0);
    // What it made itself and gives is not passed on.
    let mut own = Census::new(&cat, 2);
    gather(&mut own, 10, 0, parts, 4.0);
    give(&mut own, 20, 0, 1, parts, 4.0);
    assert_eq!(own.report(TWO_YEARS, &thresholds()).pass_on[parts.index()], 0.0);
    // The one who received four and gave three on, alone.
    let mut one = Census::new(&cat, 2);
    give(&mut one, 10, 0, 1, parts, 4.0);
    give(&mut one, 20, 1, 0, parts, 3.0);
    let r = one.report(TWO_YEARS, &thresholds());
    assert!(r.pass_on[parts.index()] > 0.0);
}

/// An exchange of one unit of `a` for `ratio` units of `b`, agreed and, if `both`, kept on both sides.
#[allow(clippy::too_many_arguments)]
fn exchange(c: &mut Census, at: u64, id: u32, x: u32, y: u32, a: GoodId, b: GoodId, ratio: f64, both: bool) {
    agree(c, at, id, x, y, vec![term(x, deed(ActionKind::Give, Some(a), 1.0, 0)), term(y, deed(ActionKind::Give, Some(b), ratio, 0))]);
    kept(c, at + 1, id, x, 0);
    if both {
        kept(c, at + 2, id, y, 1);
    }
}

#[test]
fn a_ratio_needs_both_sides_kept() {
    let cat = cat();
    let (water, plants) = (good(&cat, "water"), good(&cat, "plants"));
    let mut c = Census::new(&cat, 2);
    exchange(&mut c, 10, 0, 0, 1, water, plants, 2.0, false);
    assert!(c.report(TWO_YEARS, &thresholds()).ratios.is_empty());
    exchange(&mut c, 20, 1, 0, 1, water, plants, 2.0, true);
    exchange(&mut c, 30, 2, 1, 0, plants, water, 0.25, true);
    // Two kept in year 1: two plants for a water, and four plants for a water. The mean is three.
    assert_eq!(c.report(TWO_YEARS, &thresholds()).ratios, [(0, water, plants, 3.0)]);
    // A give for a deed is not an exchange of goods.
    agree(&mut c, 40, 3, 0, 1, vec![term(0, deed(ActionKind::Give, Some(water), 1.0, 0)), term(1, deed(ActionKind::Observe, None, 0.0, 60))]);
    kept(&mut c, 41, 3, 0, 0);
    kept(&mut c, 42, 3, 1, 1);
    assert_eq!(c.report(TWO_YEARS, &thresholds()).ratios.len(), 1);
}

#[test]
fn money_needs_most_agents_and_most_exchanges() {
    let cat = cat();
    let (parts, water, plants) = (good(&cat, "parts"), good(&cat, "water"), good(&cat, "plants"));
    let build = |with_parts: u32| {
        let mut c = Census::new(&cat, 10);
        // Four receive ten parts each; three of them give six on.
        for agent in 0..4 {
            give(&mut c, 10, 9, agent, parts, 10.0);
            if agent < 3 {
                give(&mut c, 20, agent, 8, parts, 6.0);
            }
        }
        for id in 0..10 {
            let (a, b) = if id < with_parts { (parts, water) } else { (plants, water) };
            exchange(&mut c, 30 + id as u64 * 10, id, 5, 6, a, b, 1.0, true);
        }
        c.report(TWO_YEARS, &thresholds())
    };
    // Agent 8 received too and passed nothing on: three of five receivers.
    let r = build(6);
    assert_eq!((r.verdict.money, r.money_good), (true, Some(parts)), "{:?} {:?}", r.pass_on, r.exchange_share);
    assert!((r.exchange_share[parts.index()] - 0.6).abs() < 1e-9);
    let r = build(4);
    assert_eq!((r.verdict.money, r.money_good), (false, None));
}

#[test]
fn roles_need_some_but_not_most() {
    let cat = cat();
    let build = |exchangers: u32, watchers: u32, takers: u32| {
        let mut c = Census::new(&cat, 100);
        for agent in 0..100 {
            let label = if agent < exchangers {
                Label::Exchanger
            } else if agent < exchangers + watchers {
                Label::Watcher
            } else if agent < exchangers + watchers + takers {
                Label::Taker
            } else {
                Label::SelfSupplier
            };
            lives_from(&mut c, &cat, agent, label);
        }
        // The givers come after the founders, and die at once so that they are not labelled.
        for other in 1000..1100 {
            c.event(&ev(30, other, EventKind::Arrived));
            c.event(&ev(31, other, EventKind::Died { cause: None, by: None }));
        }
        c.report(TWO_YEARS, &thresholds())
    };
    let r = build(10, 3, 3);
    assert_eq!(r.labels.iter().map(|(_, c)| c).sum::<u32>(), 100, "{:?}", r.labels);
    assert!(r.verdict.roles, "{:?}", r.labels);
    assert!(!build(60, 3, 3).verdict.roles, "most living from exchange is not what was asked");
    assert!(!build(10, 1, 3).verdict.roles, "one watcher is not a role");
    assert!(!build(10, 3, 0).verdict.roles);
}

#[test]
fn nothing_to_measure_is_three_times_no() {
    let cat = cat();
    let water = good(&cat, "water");
    let no = Verdict { roles: false, money: false, population: false };
    let empty = Census::new(&cat, 0);
    let mut all_dead = Census::new(&cat, 3);
    for agent in 0..3 {
        consume(&mut all_dead, 10, agent, water, 1.0);
        all_dead.event(&ev(100 * DAY, agent, EventKind::Died { cause: cat.need("water"), by: None }));
    }
    let mut alone = Census::new(&cat, 1);
    consume(&mut alone, 10, 0, water, 1.0);
    for (name, c, now) in [("empty", &empty, Minutes(0)), ("empty later", &empty, TWO_YEARS), ("all dead", &all_dead, TWO_YEARS), ("alone", &alone, TWO_YEARS)] {
        let r = c.report(now, &thresholds());
        let text = serde_json::to_string(&r).unwrap();
        assert!(!text.contains("NaN") && !text.contains("inf") && text.matches("null").count() == 1, "only the money good may be none: {name}: {text}");
        if name != "alone" {
            assert_eq!(r.verdict, no, "{name}");
        }
        assert!(!r.verdict.roles && !r.verdict.money, "{name}");
        assert!(!report_text(&r, &cat).is_empty());
    }
    assert_eq!(all_dead.report(TWO_YEARS, &thresholds()).deaths, [("water".to_string(), 3)]);
    assert_eq!(all_dead.report(TWO_YEARS, &thresholds()).alive, 0);
}

#[test]
fn the_census_agrees_with_a_stored_stream() {
    let build = || build_social_with(2, BrainKind::Readable, |_, _, _| {});
    let founders = build().world.agents.len() as u32;
    let cat = build().world.catalogue.clone();
    let mut live = Census::new(&cat, founders);
    build().run_until(Minutes(30 * DAY), &mut live);
    let mut stored = VecSink::default();
    build().run_until(Minutes(30 * DAY), &mut stored);
    let mut after = Census::new(&cat, founders);
    for e in &stored.events {
        after.event(e);
    }
    let t = Thresholds { min_days_in_window: 5, ..thresholds() };
    let (a, b) = (live.report(Minutes(30 * DAY), &t), after.report(Minutes(30 * DAY), &t));
    assert_eq!(a, b);
    assert!(a.time_shares.iter().any(|(_, s)| *s > 0.0));
    assert!((a.time_shares.iter().map(|(_, s)| s).sum::<f64>() - 1.0).abs() < 1e-9);
}

#[test]
fn the_chronicle_names_what_happened() {
    let cat = cat();
    let water = good(&cat, "water");
    let events = vec![
        ev(0, 1, EventKind::Agreed { agreement: AgreementId(0), with: AgentId(0), terms: vec![Term { by: AgentId(1), duty: Duty::Perform(deed(ActionKind::Give, Some(water), 0.25, 0)), schedule: Schedule::Every { period: 1440 } }], days: None }),
        ev(100, 2, EventKind::Started(Action::Wait { minutes: 30 })),
        ev(DAY + 61, 1, EventKind::Broke { agreement: AgreementId(0), term: 0 }),
        ev(2 * DAY, AgentId(u32::MAX).0, EventKind::Infra(InfraEvent::GridDown { demand: 2.0, supply: 1.0 })),
        ev(3 * DAY + 5, 3, EventKind::Died { cause: None, by: Some(AgentId(2)) }),
        ev(3 * DAY + 6, 0, EventKind::Died { cause: cat.need("air"), by: None }),
        ev(30 * DAY, 4, EventKind::Arrived),
    ];
    assert_eq!(
        chronicle(&events, &cat),
        [
            "day 0 00:00  agent 1 and agent 0 agree: agent 1 is to give 0.25 water every 1440 minutes",
            "day 1 01:01  agent 1 breaks term 1 of agreement 0",
            "day 2 00:00  the grid goes down (asked 2.0, given 1.0)",
            "day 3 00:05  agent 3 is killed by agent 2",
            "day 3 00:06  agent 0 dies of air",
            "day 30 00:00  agent 4 arrives",
        ]
    );
}

#[test]
fn thresholds_reject_what_they_do_not_know() {
    assert!(parse_thresholds(THRESHOLDS).is_ok());
    assert!(parse_thresholds(&format!("{THRESHOLDS}\nextra = 1\n")).is_err());
    assert!(parse_thresholds(&THRESHOLDS.replace("label_share = 0.5", "label_share = 1.5")).is_err());
    assert!(parse_thresholds(&THRESHOLDS.replace("window_years = 5", "")).is_err());
}
