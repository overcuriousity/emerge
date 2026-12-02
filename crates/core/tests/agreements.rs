//! Stage 3, Task 6: agreements. One mechanism: terms that name a party, a duty and a schedule.
mod common;
use colony_core::*;
use common::*;

const A0: AgentId = AgentId(0);
const A1: AgentId = AgentId(1);
const WAIT: Action = Action::Wait { minutes: 30 };

fn deed(kind: ActionKind) -> Deed {
    Deed { kind, good: None, qty: Qty::ZERO, object: None, room: None, toward: None, minutes: 0 }
}

fn gives(by: AgentId, to: AgentId, good: GoodId, units: f64, schedule: Schedule) -> Term {
    Term { by, duty: Duty::Perform(Deed { good: Some(good), qty: Qty::from_f64(units), toward: Some(to), ..deed(ActionKind::Give) }), schedule }
}

fn goods(w: &World) -> (GoodId, GoodId) {
    (good(&w.catalogue, "water"), good(&w.catalogue, "plants"))
}

fn offer(with: AgentId, terms: Vec<Term>) -> AnyBrain {
    AnyBrain::Scripted(ScriptedBrain { choice: Choice::Offer { with, terms, days: None } })
}

fn answers(reply: Reply) -> AnyBrain {
    AnyBrain::Stub(StubBrain { choice: Choice::Plan(vec![WAIT]), regard: 1.0, reply })
}

/// Agent 0 proposes `terms` to agent 1, who answers with `reply`; run until the answer is in
/// (minute 5), then everyone waits unless given a plan.
fn proposed(terms: Vec<Term>, reply: Reply, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> (Simulation, VecSink) {
    let mut sim = social_with_plans(&[], edit);
    sim.set_brain(A0, offer(A1, terms));
    sim.set_brain(A1, answers(reply));
    let mut v = VecSink::default();
    // The proposal is under way from minute 0 to 5. A scripted brain would propose again as soon
    // as it is asked, so the proposer is given a plain plan before the answer comes.
    sim.run_until(Minutes(4), &mut v);
    scripted(&mut sim, 0, vec![WAIT]);
    sim.run_until(Minutes(5), &mut v);
    (sim, v)
}

/// What happened under agreements after the start: an agreement the scenario begins with is
/// reported as made at minute 0, and is left out here.
fn settled_kinds(v: &VecSink) -> Vec<(u64, AgentId, EventKind)> {
    kinds(v).into_iter().filter(|(at, _, k)| !(*at == 0 && matches!(k, EventKind::Agreed { .. }))).collect()
}

fn kinds(v: &VecSink) -> Vec<(u64, AgentId, EventKind)> {
    v.events.iter().filter(|e| matches!(e.kind, EventKind::Agreed { .. } | EventKind::Declined { .. } | EventKind::Kept { .. } | EventKind::Broke { .. } | EventKind::Ended { .. })).map(|e| (e.at.0, e.agent, e.kind.clone())).collect()
}

#[test]
fn the_generator_treats_every_kind_alike() {
    let w = build_social(1, BrainKind::Random).world;
    let obs = observe(&w, A0);
    let all = deeds(&obs, A1, &w.catalogue);
    let (n_goods, n_objects) = (w.catalogue.goods.len(), obs.objects.len());
    for (doer, other) in [(A0, A1), (A1, A0)] {
        let mine: Vec<&Deed> = all.iter().filter(|(by, _)| *by == doer).map(|(_, d)| d).collect();
        let count = |kind: ActionKind| mine.iter().filter(|d| d.kind == kind).count();
        assert_eq!(count(ActionKind::Give), n_goods);
        for g in 0..n_goods {
            assert_eq!(mine.iter().filter(|d| d.kind == ActionKind::Give && d.good == Some(GoodId(g as u16)) && d.toward == Some(other)).count(), 1);
        }
        for kind in [ActionKind::GatherFrom, ActionKind::Put, ActionKind::Take, ActionKind::RestAt, ActionKind::Repair, ActionKind::Relieve, ActionKind::Operate] {
            assert_eq!(count(kind), n_objects, "{kind:?}");
            for view in &obs.objects {
                assert_eq!(mine.iter().filter(|d| d.kind == kind && d.object == Some(view.id) && d.good.is_none()).count(), 1);
            }
        }
        assert_eq!(mine.iter().filter(|d| d.kind == ActionKind::Observe && d.room == Some(RoomId(0))).count(), 1);
        assert_eq!(count(ActionKind::Observe), 1);
        for kind in [ActionKind::Attack, ActionKind::Talk] {
            assert_eq!(mine.iter().filter(|d| d.kind == kind && d.toward == Some(other)).count(), 1);
            assert_eq!(count(kind), 1);
        }
        // Quantities and lengths are left open for the brain.
        assert!(mine.iter().all(|d| d.qty == Qty::ZERO && d.minutes == 0));
    }
    assert_eq!(all.iter().filter(|(by, _)| *by == A0).count(), all.iter().filter(|(by, _)| *by == A1).count());
    // The decision record carries them, for every person in view, when the sink asks for them.
    let mut sim = build_social(1, BrainKind::Random);
    let mut v = VecSink::default();
    sim.run_until(Minutes(0), &mut v);
    let first = v.decisions.iter().find(|d| d.observation.agent == A0).unwrap();
    assert_eq!(first.deeds, all);
}

#[test]
fn an_exchange_now_is_two_gives() {
    let (water, plants) = goods(&build_social(1, BrainKind::Random).world);
    let terms = vec![gives(A0, A1, water, 3.0, Schedule::Once { within: 60 }), gives(A1, A0, plants, 1.0, Schedule::Once { within: 60 })];
    let (mut sim, mut v) = proposed(terms.clone(), Reply::Accept, |_, sc, _| sc.endowment[0].1 = Qty::units(3));
    let id = AgreementId(0);
    assert_eq!(kinds(&v), vec![(5, A0, EventKind::Agreed { agreement: id, with: A1, terms: terms.clone(), days: None })]);
    assert_eq!((sim.world.agreements[0].status, sim.world.agreements[0].made), (Status::InForce, Minutes(5)));
    // Both know of it for certain.
    for a in [A0, A1] {
        assert!(sim.world.agents[a.index()].knowledge.iter().any(|f| f.source == FactSource::Own && f.what == What::Agreed { agreement: id, a: A0, b: A1, terms: terms.clone() }));
    }
    scripted(&mut sim, 0, vec![Action::Give { to: A1, good: water, qty: Qty::units(3) }, WAIT, WAIT, WAIT]);
    sim.set_brain(A1, AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![Action::Give { to: A0, good: plants, qty: Qty::units(1) }, WAIT, WAIT, WAIT]) }));
    sim.run_until(Minutes(60), &mut v);
    let after: Vec<EventKind> = kinds(&v).into_iter().skip(1).map(|(_, _, k)| k).collect();
    assert_eq!(after.len(), 3, "{after:?}");
    assert!(after[..2].contains(&EventKind::Kept { agreement: id, term: 0 }) && after[..2].contains(&EventKind::Kept { agreement: id, term: 1 }));
    assert_eq!(after[2], EventKind::Ended { agreement: id, by: None });
    assert_eq!(sim.world.agreements[0].status, Status::Over);
    assert_eq!(sim.world.check_conservation(), Ok(()));
}

#[test]
fn a_promise_not_kept_is_broken_once() {
    let (water, plants) = goods(&build_social(1, BrainKind::Random).world);
    let terms = vec![gives(A0, A1, water, 1.0, Schedule::Once { within: 60 }), gives(A1, A0, plants, 1.0, Schedule::Once { within: 60 })];
    let (mut sim, mut v) = proposed(terms, Reply::Accept, |_, _, _| {});
    scripted(&mut sim, 0, vec![Action::Give { to: A1, good: water, qty: Qty::units(1) }, WAIT, WAIT, WAIT, WAIT, WAIT, WAIT]);
    sim.run_until(Minutes(200), &mut v);
    let id = AgreementId(0);
    let broke: Vec<(u64, AgentId, EventKind)> = kinds(&v).into_iter().filter(|(_, _, k)| matches!(k, EventKind::Broke { .. })).collect();
    assert_eq!(broke, vec![(70, A1, EventKind::Broke { agreement: id, term: 1 })], "once, at the first tick after minute 5 + 60, in the name of who owed it");
    assert!(kinds(&v).iter().any(|(_, by, k)| *by == A0 && *k == EventKind::Kept { agreement: id, term: 0 }));
    // Agent 0 knows what it did not receive; agent 1 is told nothing about itself.
    assert!(sim.world.agents[0].knowledge.iter().any(|f| f.source == FactSource::Own && f.what == What::Broke { agreement: id, by: A1, term: 1 }));
    assert!(!sim.world.agents[1].knowledge.iter().any(|f| matches!(f.what, What::Broke { .. })));
    assert!(sim.world.agents[1].knowledge.iter().any(|f| f.what == What::Kept { agreement: id, by: A0, term: 0 }), "it knows what it received");
}

const PAY: &str = r#"
[[agreement]]
a = [1]
b = 0
[[agreement.term]]
by = "a"
perform = "give"
good = "water"
qty = 1.0
toward = "b"
every_minutes = 1440
"#;

fn with_scenario(extra: &str, plans: &[(u32, Vec<Action>)]) -> Simulation {
    let settings = parse_settings(SETTINGS).unwrap();
    let mut cat = parse_catalogue(SOCIAL_CATALOGUE).unwrap();
    // These agents only wait: so that they last the days a test takes, an empty need costs no health.
    for need in &mut cat.needs {
        need.health_loss_per_day_when_empty = 0.0;
    }
    let sc = parse_scenario(&format!("{SOCIAL_SCENARIO}\n{extra}"), &cat).unwrap();
    let mut sim = Simulation::new(settings, cat, &sc, 1, BrainKind::Random);
    for i in 0..4 {
        scripted(&mut sim, i, vec![WAIT]);
    }
    for (agent, plan) in plans {
        scripted(&mut sim, *agent, plan.clone());
    }
    sim
}

/// Agent 1 owes agent 0 one water a day and pays on the first day only.
fn paying() -> Simulation {
    let water = good(&build_social(1, BrainKind::Random).world.catalogue, "water");
    let mut plan = vec![Action::Give { to: A0, good: water, qty: Qty::units(1) }];
    plan.extend([Action::Wait { minutes: 30 }; 400]);
    with_scenario(PAY, &[(1, plan)])
}

#[test]
fn pay_per_period() {
    let mut sim = paying();
    let mut v = VecSink::default();
    sim.run_until(Minutes(6 * DAY), &mut v);
    let id = AgreementId(0);
    assert!(matches!(kinds(&v)[0], (0, A1, EventKind::Agreed { agreement: AgreementId(0), with: A0, .. })), "the scenario's agreement is told at the start");
    let got: Vec<(u64, EventKind)> = settled_kinds(&v).into_iter().map(|(at, by, k)| {
        assert_eq!(by, A1);
        (at, k)
    }).collect();
    assert_eq!(
        got,
        vec![
            (DAY, EventKind::Kept { agreement: id, term: 0 }),
            (2 * DAY, EventKind::Broke { agreement: id, term: 0 }),
            (3 * DAY, EventKind::Broke { agreement: id, term: 0 }),
            (4 * DAY, EventKind::Broke { agreement: id, term: 0 }),
            (4 * DAY, EventKind::Ended { agreement: id, by: None }),
        ]
    );
}

#[test]
fn what_is_due_is_shown() {
    let mut sim = paying();
    let seen = observe(&sim.world, A1);
    assert_eq!(seen.agreements.len(), 1);
    let view = &seen.agreements[0];
    assert_eq!((view.id, view.with, view.made, view.ends), (AgreementId(0), A0, Minutes(0), None));
    assert_eq!(view.due.len(), 1);
    assert_eq!((view.due[0].term, view.due[0].qty_left, view.due[0].by), (0, Qty::units(1), Minutes(DAY)));
    assert!(observe(&sim.world, A0).agreements[0].due.is_empty(), "the one it is owed to owes nothing");
    // What is due can be turned into the action that does it, and once done nothing is due.
    let does = view.due[0].deed.as_action(&seen, &view.due[0], &sim.world.settings).unwrap();
    assert_eq!(does, Action::Give { to: A0, good: good(&sim.world.catalogue, "water"), qty: Qty::units(1) });
    sim.run_until(Minutes(10), &mut NullSink);
    assert!(observe(&sim.world, A1).agreements[0].due.is_empty());
}

#[test]
fn a_duty_measured_in_minutes() {
    let watch = r#"
[[agreement]]
a = [1]
b = 0
[[agreement.term]]
by = "a"
perform = "observe"
room = true
minutes = 120
every_minutes = 1440
"#;
    let look = Action::Observe { minutes: 60 };
    let first_settled = |plan: Vec<Action>| {
        let mut sim = with_scenario(watch, &[(1, plan)]);
        let mut v = VecSink::default();
        sim.run_until(Minutes(DAY), &mut v);
        settled_kinds(&v).into_iter().map(|(_, _, k)| k).next().unwrap()
    };
    let id = AgreementId(0);
    let rest: Vec<Action> = vec![WAIT; 100];
    assert_eq!(first_settled([vec![look], rest.clone()].concat()), EventKind::Broke { agreement: id, term: 0 }, "an hour is not two");
    assert_eq!(first_settled([vec![look, look], rest.clone()].concat()), EventKind::Kept { agreement: id, term: 0 });
    assert_eq!(first_settled([vec![Action::Move { to: at(5, 2) }, look, look], rest].concat()), EventKind::Broke { agreement: id, term: 0 }, "watching another room does not count");
}

#[test]
fn a_permit_makes_a_use_permitted() {
    let w = build_social(1, BrainKind::Random).world;
    let (shelf, plants) = (object_of(&w, "shelf"), good(&w.catalogue, "plants"));
    let permit = Term { by: A0, duty: Duty::Permit(Deed { object: Some(shelf), ..deed(ActionKind::Take) }), schedule: Schedule::Once { within: 1 } };
    let (mut sim, mut v) = proposed(vec![permit], Reply::Accept, |_, _, s| s.notice_chance_idle = 1.0);
    let take = Action::Take { good: plants, from: Some(shelf) };
    assert!(sim.world.permitted(A1, &take));
    assert!(!sim.world.permitted(AgentId(2), &take), "a permit is for the one it was given to");
    assert!(!sim.world.permitted(A1, &Action::Put { good: plants, into: Some(shelf) }), "and for what it names");
    sim.set_brain(A1, AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(vec![take, WAIT, WAIT, WAIT]) }));
    // Agent 1 is in a wait until minute 30; the take comes after it.
    sim.run_until(Minutes(40), &mut v);
    let mine = events_of(&v, 1);
    let done = mine.iter().position(|e| matches!(e, EventKind::Finished(a, _) if *a == take)).unwrap();
    assert_eq!(mine[done + 1], EventKind::Used { owner: A0, permitted: true });
    let knows = sim.world.agents[0].knowledge.iter().find(|f| matches!(&f.what, What::Did { action, .. } if *action == take)).unwrap();
    assert!(matches!(knows.what, What::Did { owner: None, .. }), "a permitted use is no grievance");
    assert_eq!(sim.world.agreements[0].status, Status::InForce, "a permit is never settled");

    // Ended to the other's face, the permit is gone.
    scripted(&mut sim, 0, vec![Action::Agree { with: A1, draft: AgreementId(0) }, WAIT, WAIT, WAIT]);
    sim.run_until(Minutes(120), &mut v);
    assert!(kinds(&v).iter().any(|(_, by, k)| *by == A0 && *k == EventKind::Ended { agreement: AgreementId(0), by: Some(A0) }));
    assert!(!sim.world.permitted(A1, &take));
    assert!(sim.world.agents[1].knowledge.iter().any(|f| f.what == What::Ended { agreement: AgreementId(0) }));
}

#[test]
fn a_declined_offer_and_a_counter() {
    let (water, plants) = goods(&build_social(1, BrainKind::Random).world);
    let terms = vec![gives(A0, A1, water, 1.0, Schedule::Once { within: 60 })];
    let (sim, v) = proposed(terms.clone(), Reply::Reject, |_, _, _| {});
    assert_eq!(kinds(&v), vec![(5, A0, EventKind::Declined { by: A1 })]);
    assert_eq!(sim.world.agreements[0].status, Status::Over);
    for a in [A0, A1] {
        assert!(sim.world.agents[a.index()].knowledge.iter().any(|f| f.what == What::Declined { from: A0, by: A1 }));
    }

    // A counter is put to the proposer once. A scripted brain rejects, as every brain does unless it says otherwise.
    let counter = vec![gives(A0, A1, water, 2.0, Schedule::Once { within: 60 }), gives(A1, A0, plants, 1.0, Schedule::Once { within: 60 })];
    let (_, v) = proposed(terms.clone(), Reply::Counter(counter.clone()), |_, _, _| {});
    assert_eq!(kinds(&v), vec![(5, A0, EventKind::Declined { by: A0 })]);

    // A proposer who accepts the counter is bound by the counter's terms.
    let mut sim = social_with_plans(&[], |_, _, _| {});
    sim.set_brain(A0, AnyBrain::Stub(StubBrain { choice: Choice::Offer { with: A1, terms, days: Some(2) }, regard: 1.0, reply: Reply::Accept }));
    sim.set_brain(A1, answers(Reply::Counter(counter.clone())));
    let mut v = VecSink::default();
    sim.run_until(Minutes(5), &mut v);
    v.events.retain(|e| e.at < Minutes(5) || !matches!(e.kind, EventKind::Started(_)));
    assert_eq!(kinds(&v), vec![(5, A0, EventKind::Agreed { agreement: AgreementId(0), with: A1, terms: counter.clone(), days: Some(2) })]);
    assert_eq!((sim.world.agreements[0].terms.clone(), sim.world.agreements[0].ends), (counter, Some(Minutes(5 + 2 * DAY))));
    // An invalid counter declines.
    let (_, v) = proposed(vec![gives(A0, A1, water, 1.0, Schedule::Once { within: 60 })], Reply::Counter(vec![]), |_, _, _| {});
    assert_eq!(kinds(&v), vec![(5, A0, EventKind::Declined { by: A1 })]);
}

#[test]
fn the_other_must_still_be_there() {
    let water = good(&build_social(1, BrainKind::Random).world.catalogue, "water");
    let mut sim = social_with_plans(&[(1, vec![Action::Move { to: at(5, 2) }, WAIT])], |_, _, _| {});
    sim.set_brain(A0, offer(A1, vec![gives(A0, A1, water, 1.0, Schedule::Once { within: 60 })]));
    let mut v = VecSink::default();
    sim.run_until(Minutes(5), &mut v);
    assert!(events_of(&v, 0).contains(&EventKind::Finished(Action::Agree { with: A1, draft: AgreementId(0) }, Outcome::Failed)));
    assert!(kinds(&v).is_empty());
    assert_eq!(sim.world.agreements[0].status, Status::Over);
}

#[test]
fn nonsense_terms_become_the_wait() {
    let w = build_social(1, BrainKind::Random).world;
    let water = good(&w.catalogue, "water");
    let fine = gives(A0, A1, water, 1.0, Schedule::Once { within: 60 });
    let give = |d: Deed| Term { by: A0, duty: Duty::Perform(d), schedule: Schedule::Once { within: 60 } };
    let base = Deed { good: Some(water), qty: Qty::units(1), toward: Some(A1), ..deed(ActionKind::Give) };
    let cases: Vec<(&str, AgentId, Vec<Term>, Option<u32>)> = vec![
        ("an unknown good", A1, vec![give(Deed { good: Some(GoodId(999)), ..base })], None),
        ("an unknown object", A1, vec![give(Deed { object: Some(ObjectId(999)), ..base })], None),
        ("an unknown agent", A1, vec![give(Deed { toward: Some(AgentId(999)), ..base })], None),
        ("a term by a stranger", A1, vec![Term { by: AgentId(2), ..fine }], None),
        ("itself as partner", A0, vec![fine], None),
        ("someone in another room", AgentId(2), vec![gives(A0, AgentId(2), water, 1.0, Schedule::Once { within: 60 })], None),
        ("a period of 0", A1, vec![Term { schedule: Schedule::Every { period: 0 }, ..fine }], None),
        ("a deadline of 0", A1, vec![Term { schedule: Schedule::Once { within: 0 }, ..fine }], None),
        ("100 terms", A1, vec![fine; 100], None),
        ("no terms", A1, vec![], None),
        ("a quantity beyond any", A1, vec![give(Deed { qty: Qty(u64::MAX), ..base })], None),
        ("a refrain", A1, vec![Term { duty: Duty::Refrain(base), ..fine }], None),
        ("a condition", A1, vec![Term { schedule: Schedule::When { term: 0 }, ..fine }], None),
        ("a trigger", A1, vec![Term { schedule: Schedule::On { deed: base }, ..fine }], None),
        ("no days at all", A1, vec![fine], Some(0)),
    ];
    for (what, with, terms, days) in cases {
        assert!(days.is_some() || !valid(&w, A0, with, &terms), "{what}");
        let mut sim = social_with_plans(&[], |_, _, _| {});
        sim.set_brain(A0, AnyBrain::Scripted(ScriptedBrain { choice: Choice::Offer { with, terms, days } }));
        let mut v = VecSink::default();
        sim.run_until(Minutes(0), &mut v);
        assert_eq!(events_of(&v, 0), vec![EventKind::Started(WAIT)], "{what}");
        assert!(sim.world.agreements.is_empty(), "{what}");
    }
    assert!(valid(&w, A0, A1, &[fine]));
}

#[test]
fn a_dead_party_ends_it() {
    let mut sim = paying();
    sim.run_until(Minutes(30), &mut NullSink);
    sim.world.agents[0].needs.health = 0.0;
    let mut v = VecSink::default();
    sim.run_until(Minutes(3 * DAY), &mut v);
    assert!(!sim.world.agents[0].alive);
    let got: Vec<EventKind> = kinds(&v).into_iter().map(|(_, _, k)| k).collect();
    assert_eq!(got, vec![EventKind::Ended { agreement: AgreementId(0), by: None }], "over at the next tick, with nothing kept or broken after");
    assert!(observe(&sim.world, A1).agreements.is_empty());
}

#[test]
fn a_worn_out_object_breaks_the_term() {
    let tend = r#"
[[agreement]]
a = [1]
b = 0
[[agreement.term]]
by = "a"
perform = "put"
object = "hydroponics"
good = "water"
qty = 1.0
every_minutes = 1440
"#;
    let w0 = build_social(1, BrainKind::Random).world;
    let (hydro, water) = (object_of(&w0, "hydroponics"), good(&w0.catalogue, "water"));
    let mut plan = vec![Action::Put { good: water, into: Some(hydro) }];
    plan.extend([WAIT; 100]);
    let run = |worn: bool| {
        let mut sim = with_scenario(tend, &[(1, plan.clone())]);
        sim.run_until(Minutes(60), &mut NullSink);
        if worn {
            sim.world.objects[hydro.index()].condition = 0.0;
        }
        let mut v = VecSink::default();
        sim.run_until(Minutes(DAY), &mut v);
        kinds(&v).into_iter().map(|(_, _, k)| k).collect::<Vec<_>>()
    };
    assert_eq!(run(false), vec![EventKind::Kept { agreement: AgreementId(0), term: 0 }]);
    assert_eq!(run(true), vec![EventKind::Broke { agreement: AgreementId(0), term: 0 }], "the thing the duty names no longer works");
}

#[test]
fn agreements_survive_save_and_load() {
    let hash = |resume: bool| {
        let mut sim = paying();
        let mut h = HashSink::default();
        sim.run_until(Minutes(2 * DAY), &mut h);
        if resume {
            sim = Simulation::load(&sim.save()).unwrap();
        }
        sim.run_until(Minutes(6 * DAY), &mut h);
        (h.hash, h.events)
    };
    assert_eq!(hash(true), hash(false));
    // A saved agreement that names an agent that does not exist is refused.
    let mut sim = paying();
    sim.world.agreements[0].parties[0] = AgentId(99);
    assert!(Simulation::load(&sim.save()).is_err());
}

#[test]
fn a_scenario_can_start_with_agreements() {
    let all = r#"
[[agreement]]
a = "all"
b = 0
days = 10
[[agreement.term]]
by = "a"
perform = "give"
good = "water"
qty = 0.25
toward = "b"
every_minutes = 1440
[[agreement.term]]
by = "b"
permit = "take"
object = "shelf"
within_minutes = 1
"#;
    let sim = with_scenario(all, &[]);
    let w = &sim.world;
    assert_eq!(w.agreements.len(), 3);
    for (k, a) in w.agreements.iter().enumerate() {
        assert_eq!((a.status, a.made, a.ends), (Status::InForce, Minutes(0), Some(Minutes(10 * DAY))));
        assert_eq!(a.parties, vec![AgentId(k as u32 + 1), A0]);
        assert_eq!(a.terms[0], gives(AgentId(k as u32 + 1), A0, good(&w.catalogue, "water"), 0.25, Schedule::Every { period: 1440 }));
        assert!(matches!(a.terms[1], Term { by: A0, duty: Duty::Permit(Deed { kind: ActionKind::Take, object: Some(_), .. }), .. }));
    }
    assert_eq!(observe(w, A0).agreements.len(), 3);
    let cat = parse_catalogue(SOCIAL_CATALOGUE).unwrap();
    let bad = |text: &str| parse_scenario(&format!("{SOCIAL_SCENARIO}\n{text}"), &cat).is_err();
    assert!(bad(&all.replace("b = 0", "b = 9")), "a party that does not exist");
    assert!(bad(&all.replace("\"give\"", "\"sing\"")), "an action that does not exist");
    assert!(bad(&all.replace("every_minutes = 1440", "")), "a term without a schedule");
}

/// Found by the final review of stage 3: an agent was shown its newest agreements only, so what
/// it owed under older ones (the contributions a scenario starts with have the lowest numbers)
/// dropped out of its sight as it made new ones, and could not be kept. An agreement under which
/// the agent owes something is always among those shown.
#[test]
fn what_is_owed_stays_in_sight() {
    let two = r#"
[[agreement]]
a = [1]
b = 0
[[agreement.term]]
by = "a"
perform = "give"
good = "water"
qty = 0.25
toward = "b"
every_minutes = 1440

[[agreement]]
a = [1]
b = 2
[[agreement.term]]
by = "b"
permit = "take"
object = "shelf"
every_minutes = 1440
"#;
    let mut sim = with_scenario(two, &[]);
    sim.world.settings.agreements_shown = 1;
    let seen = observe(&sim.world, A1).agreements;
    let owed: Vec<_> = seen.iter().filter(|a| !a.due.is_empty()).map(|a| (a.id, a.with)).collect();
    assert_eq!(owed, [(AgreementId(0), A0)], "the older agreement, under which it owes water, is shown: {:?}", seen.iter().map(|a| a.id).collect::<Vec<_>>());
    // Oldest first, and the newest still fills what room is left.
    sim.world.settings.agreements_shown = 2;
    assert_eq!(observe(&sim.world, A1).agreements.iter().map(|a| a.id).collect::<Vec<_>>(), [AgreementId(0), AgreementId(1)]);
}
