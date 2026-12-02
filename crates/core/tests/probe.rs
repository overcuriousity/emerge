//! Throwaway probes for tracing. Not committed.
mod common;
use colony_core::*;
use common::*;

fn env(k: &str, d: f64) -> f64 { std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d) }

fn build(seed: u64) -> Simulation {
    let mut settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    settings.foul_health_per_day = env("FOUL", settings.foul_health_per_day);
    settings.experiment_base = env("EXP", settings.experiment_base);
    settings.experiment_urgency_gain = env("EXPU", settings.experiment_urgency_gain);
    settings.suspicion_days = env("SUSP", settings.suspicion_days);
    let mut cat = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let h = cat.good("hydrogen").unwrap();
    cat.goods[h.index()].leak_per_day = env("LEAK", cat.goods[h.index()].leak_per_day);
    let e = cat.object("electrolyser").unwrap();
    cat.objects[e.index()].output_cap = Qty::from_f64(env("CAP", cat.objects[e.index()].output_cap.as_f64()));
    let pr = cat.object("mining_probe").unwrap();
    cat.objects[pr.index()].output_cap = Qty::from_f64(env("PCAP", cat.objects[pr.index()].output_cap.as_f64()));
    for p in &mut cat.objects[pr.index()].processes { p.damage_chance = env("DMG", p.damage_chance); }
    let path = std::env::var("SCENARIO").unwrap_or("../../scenarios/station.toml".into());
    let scenario = parse_scenario(&std::fs::read_to_string(path).unwrap(), &cat).unwrap();
    Simulation::new(settings, cat, &scenario, seed, BrainKind::Readable)
}

fn total(w: &World, g: GoodId) -> f64 {
    let i = g.index();
    let mut t = w.agents.iter().map(|a| a.holdings[i].0).sum::<u64>();
    t += w.objects.iter().map(|o| o.inputs[i].0 + o.outputs[i].0 + o.stored[i].0).sum::<u64>();
    t += w.floor.iter().map(|f| f[i].0).sum::<u64>();
    t as f64 / 1000.0
}

#[test]
#[ignore]
fn overview() {
    let days = env("DAYS", 60.0) as u64;
    let every = env("EVERY", 5.0) as u64;
    let seeds: Vec<u64> = ((env("SEED0", 1.0) as u64)..=(env("SEED1", 3.0) as u64)).collect();
    let outs: Vec<String> = std::thread::scope(|sc| {
        let hs: Vec<_> = seeds.iter().map(|&seed| sc.spawn(move || one(seed, days, every))).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for o in outs { print!("{o}"); }
}

fn one(seed: u64, days: u64, every: u64) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let clock = std::time::Instant::now();
    let mut sim = build(seed);
    let cat = sim.world.catalogue.clone();
    let g = |k: &str| cat.good(k).unwrap();
    let el = object_of(&sim.world, "electrolyser");
    let probe = object_of(&sim.world, "mining_probe");
    let rec = object_of(&sim.world, "recycler");
    let mut sum = Summary::default();
    writeln!(out, "== seed {seed}").unwrap();
    let mut d = 0;
    let mut min_o2 = f64::MAX;
    while d < days {
        d += every;
        sim.run_until(Minutes(d * DAY), &mut sum);
        let w = &sim.world;
        let o = &w.objects;
        min_o2 = min_o2.min(w.air[g("oxygen").index()].as_f64());
        let founders = w.agents.iter().take(20).filter(|a| a.alive).count();
        writeln!(out,
            "day {d:4} alive {:2} (founders {founders}) water {:6.1} ice {:6.1} (probe out {:5.1}) H2: probe in {:4.1} el out {:5.1} | el in water {:4.1} | recycler in {:4.1} out w {:4.1} | air O2 {:5.1} | waste floor {:5.1} | probe cond {:.2} stopped {:?} el stopped {:?}",
            sim.alive(), total(w, g("water")), total(w, g("ice")), o[probe.index()].outputs[g("ice").index()].as_f64(),
            o[probe.index()].inputs[g("hydrogen").index()].as_f64(), o[el.index()].outputs[g("hydrogen").index()].as_f64(),
            o[el.index()].inputs[g("water").index()].as_f64(), o[rec.index()].inputs[g("waste").index()].as_f64(), o[rec.index()].outputs[g("water").index()].as_f64(),
            w.air[g("oxygen").index()].as_f64(), w.floor.iter().map(|f| f[g("waste").index()].as_f64()).sum::<f64>(),
            o[probe.index()].condition, o[probe.index()].stopped, o[el.index()].stopped
        ).unwrap();
    }
    for (a, at, cause) in &sum.deaths {
        writeln!(out, "  died agent {} day {:.2} of {:?}", a.0, at.0 as f64 / DAY as f64, cause.map(|c| cat.needs[c.index()].key.clone())).unwrap();
    }
    writeln!(out, "  shares {:?}", ACTION_NAMES.iter().zip(sum.action_shares()).map(|(n, s)| format!("{n} {:.1}", s * 100.0)).collect::<Vec<_>>()).unwrap();
    writeln!(out, "  seed {seed}: alive {} min O2 at checks {:.1}; {:.0} s wall, {} decisions", sim.alive(), min_o2, clock.elapsed().as_secs_f64(), sum.decisions).unwrap();
    out
}

fn fmt_action(a: &Action, w: &World) -> String {
    let cat = &w.catalogue;
    let g = |g: GoodId| cat.goods[g.index()].key.clone();
    let o = |o: ObjectId| format!("{}#{}", cat.objects[w.objects[o.index()].kind.index()].key, o.0);
    match *a {
        Action::GatherFrom { object, good } => format!("gather {} from {}", g(good), o(object)),
        Action::Put { good, into } => format!("put {} into {}", g(good), into.map_or("floor".into(), o)),
        Action::Take { good, from } => format!("take {} from {}", g(good), from.map_or("floor".into(), o)),
        Action::Consume { good } => format!("consume {}", g(good)),
        Action::Craft { recipe } => format!("craft {}", cat.recipes[recipe.index()].key),
        Action::RestAt { object, minutes } => format!("rest {} at {}", minutes, o(object)),
        Action::Relieve { at } => format!("relieve at {}", at.map_or("floor".into(), o)),
        Action::Repair { object } => format!("repair {}", o(object)),
        other => format!("{other:?}"),
    }
}

fn fmt_obs(ob: &Observation, w: &World) -> String {
    let cat = &w.catalogue;
    let needs: Vec<String> = ob.needs.iter().zip(&cat.needs).map(|(f, d)| format!("{} {:.2}", &d.key[..3.min(d.key.len())], f)).collect();
    let hold: Vec<String> = ob.holdings.iter().zip(&cat.goods).filter(|(q, _)| q.0 > 0).map(|(q, d)| format!("{} {:.1}", d.key, q.as_f64())).collect();
    format!("h {:.2} [{}] holds [{}] room {:?}", ob.health, needs.join(" "), hold.join(", "), ob.room.map(|r| r.0))
}

#[test]
#[ignore]
fn trace() {
    let seed = env("SEED", 1.0) as u64;
    let agent = AgentId(env("AGENT", 16.0) as u32);
    let (from, to) = (env("FROM", 0.0), env("TO", 6.0));
    let mut sim = build(seed);
    let mut v = VecSink::default();
    sim.run_until(Minutes((to * DAY as f64) as u64), &mut v);
    let w = &sim.world;
    for d in v.decisions.iter().filter(|d| d.observation.agent == agent && d.observation.now.0 as f64 >= from * DAY as f64) {
        let ob = &d.observation;
        let plan = match &d.choice { Choice::Plan(p) => p.iter().map(|a| fmt_action(a, w)).collect::<Vec<_>>().join(" ; "), Choice::Act(i) => fmt_action(&d.candidates[*i], w), other => format!("{other:?}"), };
        println!("d{:.2} {} => {}", ob.now.0 as f64 / DAY as f64, fmt_obs(ob, w), plan);
        if env("VIEWS", 0.0) > 0.0 {
            for o in &ob.objects {
                let c = |v: &Vec<Qty>| v.iter().zip(&w.catalogue.goods).filter(|(q, _)| q.0 > 0).map(|(q, d)| format!("{} {:.1}", d.key, q.as_f64())).collect::<Vec<_>>().join(",");
                println!("      {}#{} walk {} in[{}] out[{}] st[{}] cond {:.2}", w.catalogue.objects[o.kind.index()].key, o.id.0, o.walk_minutes, c(&o.inputs), c(&o.outputs), c(&o.stored), o.condition);
            }
        }
    }
    if let AnyBrain::Readable(b) = sim.brain(agent) {
        println!("made {:?} aspiration {:.5}", b.made, b.aspiration);
        for r in &b.routines { println!("  routine {:.5} x{} {}", r.mean_rate, r.runs, r.actions.iter().map(|a| fmt_action(a, w)).collect::<Vec<_>>().join(" ; ")); }
    }
}

#[test]
#[ignore]
fn recompute() {
    use colony_core::brain::readable::{expected_rate, search};
    let seed = env("SEED", 1.0) as u64;
    let agent = AgentId(env("AGENT", 16.0) as u32);
    let at = env("AT", 3.82);
    let mut sim = build(seed);
    let mut v = VecSink::default();
    sim.run_until(Minutes(((at + 0.5) * DAY as f64) as u64), &mut v);
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let d = v.decisions.iter().find(|d| d.observation.agent == agent && d.observation.now.0 as f64 >= (at - 0.005) * DAY as f64).unwrap();
    let ob = &d.observation;
    println!("at d{:.3} {} iq {:.0}", ob.now.0 as f64 / DAY as f64, fmt_obs(ob, w), ob.traits.iq);
    for o in &ob.objects {
        let c = |v: &Vec<Qty>| v.iter().zip(&cat.goods).filter(|(q, _)| q.0 > 0).map(|(q, d)| format!("{} {:.1}", d.key, q.as_f64())).collect::<Vec<_>>().join(",");
        println!("      {}#{} walk {} in[{}] out[{}] st[{}] cond {:.2} free {}", cat.objects[o.kind.index()].key, o.id.0, o.walk_minutes, c(&o.inputs), c(&o.outputs), c(&o.stored), o.condition, o.free_places);
    }
    println!("chosen: {:?}", match &d.choice { Choice::Plan(p) => p.iter().map(|a| fmt_action(a, w)).collect::<Vec<_>>(), _ => vec![] });
    println!("single steps:");
    for c in &d.candidates {
        if let Some(r) = expected_rate(&[*c], ob, &d.candidates, cat, s) { println!("   {:9.5}  {}", r, fmt_action(c, w)); }
    }
    let probe = object_of(w, "mining_probe");
    let g = |k: &str| cat.good(k).unwrap();
    let plans: Vec<Vec<Action>> = vec![
        vec![Action::GatherFrom { object: probe, good: g("ice") }, Action::Craft { recipe: cat.recipe("melt").unwrap() }, Action::Consume { good: g("water") }],
        vec![Action::GatherFrom { object: probe, good: g("ice") }, Action::Craft { recipe: cat.recipe("melt").unwrap() }],
        vec![Action::Rest { minutes: 480 }],
    ];
    for p in &plans {
        println!("plan {:?} => {:?}", p.iter().map(|a| fmt_action(a, w)).collect::<Vec<_>>(), expected_rate(p, ob, &d.candidates, cat, s));
    }
    for k in 0..3u64 {
        use rand::SeedableRng;
        let found = search(ob, &d.candidates, cat, s, &mut SimRng::seed_from_u64(k));
        for f in found.iter().take(4) { println!("  search[{k}] {:9.5} {:?}", f.rate, f.actions.iter().map(|a| fmt_action(a, w)).collect::<Vec<_>>()); }
    }
    if let AnyBrain::Readable(b) = sim.brain(agent) { println!("aspiration {:.5}", b.aspiration); }
}

#[test]
#[ignore]
fn why_zero() {
    use colony_core::brain::valuation::*;
    let seed = env("SEED", 1.0) as u64;
    let agent = AgentId(env("AGENT", 16.0) as u32);
    let at = env("AT", 3.82);
    let mut sim = build(seed);
    let mut v = VecSink::default();
    sim.run_until(Minutes(((at + 0.5) * DAY as f64) as u64), &mut v);
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let d = v.decisions.iter().find(|d| d.observation.agent == agent && d.observation.now.0 as f64 >= (at - 0.005) * DAY as f64).unwrap();
    let ob = &d.observation;
    let take = d.candidates.iter().find(|a| matches!(a, Action::Take { good, from: Some(_) } if *good == cat.good("water").unwrap())).unwrap();
    let f = forecast(ob, take, cat, s);
    let idle = forecast(ob, &Action::Wait { minutes: (f.now.0 - ob.now.0) as u32 }, cat, s);
    for (name, o) in [("now", ob), ("take", &f), ("idle", &idle)] {
        let pot = potential(&o.holdings, o, &Beliefs::new(cat, s), cat, s);
        println!("{name}: {} stress {:.3} pot {:?}", fmt_obs(o, w), o.stress, pot.iter().map(|x| (x * 100.0).round() / 100.0).collect::<Vec<_>>());
        println!("    dissat {:.4} standing {:.4}", dissatisfaction_under(&o.needs, o.stress, cat, s), standing_units(&o.needs, &pot, o.stress, cat, s));
    }
}

#[test]
#[ignore]
fn where_is() {
    let seed = env("SEED", 1.0) as u64;
    let mut sim = build(seed);
    let key = std::env::var("GOOD").unwrap_or("water".into());
    for day in [0.0, env("AT", 25.0)] {
        sim.run_until(Minutes((day * DAY as f64) as u64), &mut NullSink);
        let w = &sim.world;
        let g = w.catalogue.good(&key).unwrap().index();
        println!("== day {day}: {key}; alive {}", sim.alive());
        let hands: f64 = w.agents.iter().map(|a| a.holdings[g].as_f64()).sum();
        println!("  in hands {hands:.1}; floors {:.1}", w.floor.iter().map(|f| f[g].as_f64()).sum::<f64>());
        for o in &w.objects {
            let (i, u, st) = (o.inputs[g].as_f64(), o.outputs[g].as_f64(), o.stored[g].as_f64());
            if i + u + st > 0.0 { println!("  {}#{} room {:?} owner {:?}: in {i:.1} out {u:.1} stored {st:.1}", w.catalogue.objects[o.kind.index()].key, o.id.0, o.room.map(|r| r.0), o.owner.map(|a| a.0)); }
        }
    }
}

#[test]
#[ignore]
fn conditions() {
    let mut sim = build(env("SEED", 1.0) as u64);
    for d in [5u64, 10, 15, 20] {
        sim.run_until(Minutes(d * DAY), &mut NullSink);
        let w = &sim.world;
        let line: Vec<String> = w.objects.iter().filter(|o| o.condition < 0.999).map(|o| format!("{}#{} {:.2}", w.catalogue.objects[o.kind.index()].key, o.id.0, o.condition)).collect();
        println!("day {d}: {}", line.join(", "));
    }
}

#[test]
#[ignore]
fn who_knows() {
    let mut sim = build(env("SEED", 1.0) as u64);
    let el = object_of(&sim.world, "electrolyser");
    for d in [1u64, 3, 6, 10, 20] {
        sim.run_until(Minutes(d * DAY), &mut NullSink);
        let (mut untried, mut tried, mut total) = (0, 0, 0);
        for a in &sim.world.agents {
            if let AnyBrain::Readable(b) = sim.brain(a.id) {
                total += b.routines.len();
                for (i, r) in b.routines.iter().enumerate() {
                    if matches!(r.actions.first(), Some(Action::GatherFrom { object, .. }) if *object == el) && r.actions.len() == 6 {
                        if i < b.untried { untried += 1 } else { tried += 1 }
                    }
                }
            }
        }
        println!("day {d}: refuel routine known untried by {untried}, tried and kept by {tried}; routines per agent {:.1}", total as f64 / 40.0);
    }
}


#[test]
#[ignore]
fn why_take() {
    use colony_core::brain::readable::{expected_rate, standing_of};
    use colony_core::brain::valuation::{estate, potential_tiers};
    let seed = env("SEED", 1.0) as u64;
    let agent = AgentId(env("AGENT", 6.0) as u32);
    let at = env("AT", 2.60);
    let mut sim = build(seed);
    let mut v = VecSink::default();
    sim.run_until(Minutes(((at + 0.2) * DAY as f64) as u64), &mut v);
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let waste = cat.good("waste").unwrap();
    let d = v.decisions.iter().find(|d| d.observation.agent == agent && d.observation.now.0 as f64 >= (at - 0.005) * DAY as f64 && d.candidates.contains(&Action::Take { good: waste, from: None })).unwrap();
    let ob = &d.observation;
    println!("at d{:.3} {} carry_free {:.2} floor waste {:?} own {:?}", ob.now.0 as f64 / DAY as f64, fmt_obs(ob, w), ob.carry_free, ob.floor[waste.index()], ob.floor_own[waste.index()]);
    let take = Action::Take { good: waste, from: None };
    println!("rate of take: {:?}", expected_rate(&[take], ob, &d.candidates, cat, s));
    let f = forecast(ob, &take, cat, s);
    let idle = forecast(ob, &Action::Wait { minutes: 1 }, cat, s);
    for (name, o) in [("take", &f), ("idle", &idle)] {
        let later = forecast(o, &Action::Wait { minutes: s.foresight_minutes }, cat, s);
        println!("{name}: standing now {:.5} later {:.5}; estate {:?}; tiers {:?}", standing_of(o, cat, s), standing_of(&later, cat, s), estate(&later, cat, s).iter().map(|x| (x * 100.0).round() / 100.0).collect::<Vec<_>>(), potential_tiers(&later.holdings, &later, cat, s).1.iter().map(|(n, u)| (*n, u.iter().map(|x| (x * 10.0).round() / 10.0).filter(|x| *x > 0.0).collect::<Vec<_>>())).collect::<Vec<_>>());
        println!("    later needs {}", fmt_obs(&later, w));
    }
}

#[test]
#[ignore]
fn air_attacks() {
    let settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    let cat = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(&std::fs::read_to_string("../../scenarios/air.toml").unwrap(), &cat).unwrap();
    let mut sim = Simulation::new(settings, cat, &scenario, env("SEED", 1.0) as u64, BrainKind::Readable);
    let n = sim.world.agents.len();
    let mut shown = 0;
    for step in 1..=(3 * 1440) {
        let before: Vec<colony_core::brain::readable::DecisionCounts> = (0..n).map(|a| match sim.brain(AgentId(a as u32)) { AnyBrain::Readable(b) => b.made, _ => unreachable!() }).collect();
        let mut v = VecSink::default();
        sim.run_until(Minutes(step), &mut v);
        for d in &v.decisions {
            let Choice::Plan(actions) = &d.choice else { continue };
            if !actions.iter().any(|a| matches!(a, Action::Attack { .. })) { continue }
            let a = d.observation.agent;
            let AnyBrain::Readable(b) = sim.brain(a) else { unreachable!() };
            let (was, now) = (&before[a.index()], &b.made);
            let mode = if now.experiment > was.experiment { "experiment" } else if now.habit > was.habit { "habit" } else if now.known > was.known { "known" } else if now.searched > was.searched { "searched" } else { "other" };
            let costs: Vec<String> = actions.iter().map(|x| format!("{:.3}", colony_core::brain::social::harm_cost(b, &d.observation, x))).collect();
            shown += 1;
            if shown <= 40 {
                println!("t={} agent {} {mode}: {} | routines {:?} | harm {:?} | scruples {:.2} risk {:.2} | people {}", step, a.0, actions.iter().map(|x| fmt_action(x, &sim.world)).collect::<Vec<_>>().join("; "), b.routines.iter().filter(|r| r.actions.iter().any(|x| matches!(x, Action::Attack { .. }))).map(|r| (r.mean_rate, r.runs)).collect::<Vec<_>>(), costs, d.observation.traits.scruples, d.observation.traits.risk_appetite, d.observation.people.len());
            }
        }
        for e in &v.events {
            if let EventKind::Died { cause, by } = &e.kind { println!("t={} agent {} died cause {:?} by {:?}", e.at.0, e.agent.0, cause, by); }
        }
        if sim.alive() == 0 { break }
    }
    println!("attack plans {shown}");
}

#[test]
#[ignore]
fn air_recompute() {
    use colony_core::brain::readable::*;
    let settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    let cat = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(&std::fs::read_to_string("../../scenarios/air.toml").unwrap(), &cat).unwrap();
    let mut sim = Simulation::new(settings, cat, &scenario, 1, BrainKind::Readable);
    let mut v = VecSink::default();
    sim.run_until(Minutes(2), &mut v);
    let d = v.decisions.iter().find(|d| matches!(&d.choice, Choice::Plan(p) if p.iter().any(|a| matches!(a, Action::Attack { .. })))).unwrap();
    let (obs, w) = (&d.observation, &sim.world);
    let (cat, s) = (&w.catalogue, &w.settings);
    let AnyBrain::Readable(b) = sim.brain(obs.agent) else { unreachable!() };
    println!("agent {} at {} iq {:.0}", obs.agent.0, obs.now.0, obs.traits.iq);
    for a in &d.candidates {
        let rate = expected_rate_with(std::slice::from_ref(a), obs, &d.candidates, Some(&b.beliefs), cat, s);
        let harm = colony_core::brain::social::harm_cost(b, obs, a);
        if matches!(a, Action::Attack { .. } | Action::Wait { .. }) || rate.is_some_and(|r| r.abs() > 1e-9) {
            println!("{:<50} rate {rate:?} harm {harm:.3}", fmt_action(a, w));
        }
    }
    let mut rng = <SimRng as rand::SeedableRng>::seed_from_u64(1);
    let harm = |state: &Observation, step: &Action| colony_core::brain::social::harm_cost(b, state, step);
    for f in search_with(obs, &d.candidates, cat, s, &mut rng, Some(&b.beliefs), &harm).iter().take(5) {
        println!("found {:.6}: {}", f.rate, f.actions.iter().map(|x| fmt_action(x, w)).collect::<Vec<_>>().join("; "));
    }
}

#[test]
#[ignore]
fn air_daily() {
    let mut settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    settings.experiment_base = env("EXP", settings.experiment_base);
    settings.experiment_urgency_gain = env("EXPU", settings.experiment_urgency_gain);
    let cat = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(&std::fs::read_to_string("../../scenarios/air.toml").unwrap(), &cat).unwrap();
    let mut sim = Simulation::new(settings, cat.clone(), &scenario, env("SEED", 1.0) as u64, BrainKind::Readable);
    let (ox, water) = (good(&cat, "oxygen"), good(&cat, "water"));
    let el = object_of(&sim.world, "electrolyser");
    let panel = object_of(&sim.world, "solar_panel");
    for day in 1..=(env("DAYS", 20.0) as u64) {
        let mut v = VecSink::default();
        sim.run_until(Minutes(day * DAY), &mut v);
        let mut puts = vec![0u32; 12];
        let mut switches = Vec::new();
        for e in &v.events {
            match &e.kind {
                EventKind::Finished(Action::Put { good: g, into: Some(o) }, _) if *o == el && *g == water => puts[e.agent.index()] += 1,
                EventKind::Finished(Action::Operate { switch, on }, _) => switches.push((e.at.0 % DAY, e.agent.0, format!("{switch:?}"), *on)),
                _ => {}
            }
        }
        let (e, p) = (&sim.world.objects[el.index()], &sim.world.objects[panel.index()]);
        println!("day {day}: alive {} oxygen {:.1} | electrolyser on {} cond {:.2} in water {:.1} out {:?} running {} | panel on {} cond {:.2} | grid {} | puts by agent {:?} | switches {:?}", sim.alive(), sim.world.air[ox.index()].as_f64(), e.on, e.condition, e.inputs[water.index()].as_f64(), e.outputs.iter().map(|q| q.as_f64()).filter(|q| *q > 0.0).collect::<Vec<_>>(), e.running, p.on, p.condition, sim.world.grid_up, puts, switches);
        if sim.alive() == 0 { break }
    }
}

#[test]
#[ignore]
fn station_switches() {
    let mut sim = build(env("SEED", 1.0) as u64);
    let cat = sim.world.catalogue.clone();
    let n = sim.world.agents.len();
    let ox = good(&cat, "oxygen");
    let name = |w: &World, s: &Switch| match s { Switch::Object(o) => format!("{}#{}", w.catalogue.objects[w.objects[o.index()].kind.index()].key, o.0), Switch::Room(r) => format!("room{}", r.0) };
    let mut by_mode = std::collections::BTreeMap::<(String, bool), u32>::new();
    for step in 1..=(env("DAYS", 10.0) as u64 * 1440) {
        let before: Vec<colony_core::brain::readable::DecisionCounts> = (0..n).map(|a| match sim.brain(AgentId(a as u32)) { AnyBrain::Readable(b) => b.made, _ => unreachable!() }).collect();
        let mut v = VecSink::default();
        sim.run_until(Minutes(step), &mut v);
        for d in &v.decisions {
            let Choice::Plan(actions) = &d.choice else { continue };
            let a = d.observation.agent;
            if a.index() >= n { continue }
            let AnyBrain::Readable(b) = sim.brain(a) else { unreachable!() };
            let (was, now) = (&before[a.index()], &b.made);
            let mode = if now.experiment > was.experiment { "experiment" } else if now.habit > was.habit { "habit" } else if now.known > was.known { "known" } else if now.searched > was.searched { "searched" } else { "other" };
            for x in actions {
                if let Action::Operate { switch, on } = x {
                    *by_mode.entry((mode.to_string(), *on)).or_default() += 1;
                    if !matches!(switch, Switch::Room(_)) || env("ROOMS", 0.0) > 0.0 {
                        println!("day {:.2} agent {} {mode} plan of {}: {} -> {} | oxygen {:.1} grid {}", step as f64 / 1440.0, a.0, actions.len(), name(&sim.world, switch), if *on { "on" } else { "off" }, sim.world.air[ox.index()].as_f64(), sim.world.grid_up);
                    }
                }
            }
        }
    }
    println!("switch steps planned, by mode and direction: {by_mode:?}; alive {}", sim.alive());
}

#[test]
#[ignore]
fn air_why_not_on() {
    use colony_core::brain::readable::*;
    let mut settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    settings.experiment_base = 0.0;
    settings.experiment_urgency_gain = 0.0;
    let cat = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(&std::fs::read_to_string("../../scenarios/air.toml").unwrap(), &cat).unwrap();
    let mut sim = Simulation::new(settings, cat.clone(), &scenario, 1, BrainKind::Readable);
    sim.run_until(Minutes((env("AT", 9.5) * 1440.0) as u64), &mut NullSink);
    let mut v = VecSink::default();
    sim.run_until(Minutes((env("AT", 9.5) * 1440.0) as u64 + 120), &mut v);
    let w = &sim.world;
    let s = &w.settings;
    let panel = object_of(w, "solar_panel");
    let air = cat.need("air").unwrap();
    for d in v.decisions.iter().take(env("N", 4.0) as usize) {
        let obs = &d.observation;
        let AnyBrain::Readable(b) = sim.brain(obs.agent) else { unreachable!() };
        let on = Action::Operate { switch: Switch::Object(panel), on: true };
        let offered = d.candidates.contains(&on);
        let rate = expected_rate_with(std::slice::from_ref(&on), obs, &d.candidates, Some(&b.beliefs), &cat, s);
        let next = colony_core::brain::model::forecast(obs, &on, &cat, s);
        let later = colony_core::brain::model::forecast(&next, &Action::Wait { minutes: 480 }, &cat, s);
        let idle = colony_core::brain::model::forecast(obs, &Action::Wait { minutes: 480 }, &cat, s);
        let view = |o: &Observation| o.objects.iter().map(|x| format!("{}#{} on {} powered {} in {:?} out {:?}", cat.objects[x.kind.index()].key, x.id.0, x.on, x.powered, x.inputs.iter().map(|q| q.as_f64()).filter(|q| *q > 0.0).collect::<Vec<_>>(), x.outputs.iter().map(|q| q.as_f64()).filter(|q| *q > 0.0).collect::<Vec<_>>())).filter(|t| t.starts_with("electro") || t.starts_with("solar")).collect::<Vec<_>>();
        println!("t={} agent {} chose {:?}\n  panel-on offered {offered} rate {rate:?}; air need now {:.3}, after on+8h {:.3}, idle 8h {:.3}\n  now   {:?}\n  on+8h {:?}", obs.now.0, obs.agent.0, match &d.choice { Choice::Plan(p) => p.iter().map(|x| fmt_action(x, w)).collect::<Vec<_>>(), other => vec![format!("{other:?}")] }, obs.needs[air.index()], later.needs[air.index()], idle.needs[air.index()], view(obs), view(&later));
    }
}

#[test]
#[ignore]
fn options_count() {
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let mut by_kind = std::collections::BTreeMap::<&'static str, usize>::new();
    let (mut total, mut n, mut objs, mut people, mut facts) = (0, 0, 0, 0, 0);
    for a in w.agents.iter().filter(|a| a.alive) {
        let c = candidates(w, a.id);
        let o = observe(w, a.id);
        total += c.len();
        n += 1;
        objs += o.objects.len();
        people += o.people.len();
        facts += o.facts.len();
        for x in &c { *by_kind.entry(x.kind().key()).or_default() += 1; }
    }
    println!("alive {n}; candidates per agent {:.0}; objects in view {:.0}; people {:.1}; facts {:.0}", total as f64 / n as f64, objs as f64 / n as f64, people as f64 / n as f64, facts as f64 / n as f64);
    println!("per agent by kind: {:?}", by_kind.iter().map(|(k, v)| (k, *v as f64 / n as f64)).collect::<Vec<_>>());
}

#[test]
#[ignore]
fn options_list() {
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let a = AgentId(env("AGENT", 12.0) as u32);
    let held: Vec<String> = w.agents[a.index()].holdings.iter().enumerate().filter(|(_, q)| q.as_f64() > 0.0).map(|(g, q)| format!("{} {:.1}", w.catalogue.goods[g].key, q.as_f64())).collect();
    println!("holds {held:?}");
    for x in candidates(w, a) { println!("{}", fmt_action(&x, w)); }
}

#[test]
#[ignore]
fn save_at() {
    let mut sim = build(env("SEED", 2.0) as u64);
    sim.run_until(Minutes((env("AT", 22.0) * DAY as f64) as u64), &mut NullSink);
    std::fs::write(std::env::var("STATE").unwrap(), sim.save()).unwrap();
    println!("saved at day {} alive {}", sim.world.now.0 / DAY, sim.alive());
}

#[test]
#[ignore]
fn thirst_why() {
    use colony_core::brain::readable::*;
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let mut sim = Simulation::load(&bytes).unwrap();
    let w = sim.world.clone();
    let (cat, s) = (&w.catalogue, &w.settings);
    let (water, ice) = (good(cat, "water"), good(cat, "ice"));
    let probe = object_of(&w, "mining_probe");
    let melt = cat.recipe("melt").unwrap();
    let thirst = cat.need("water").unwrap().index();
    println!("day {:.1}: alive {}; probe ice out {:.1} on {} cond {:.2} stopped {:?}", w.now.0 as f64 / DAY as f64, sim.alive(), w.objects[probe.index()].outputs[ice.index()].as_f64(), w.objects[probe.index()].on, w.objects[probe.index()].condition, w.objects[probe.index()].stopped);
    let mut thirsty: Vec<&Agent> = w.agents.iter().filter(|a| a.alive).collect();
    thirsty.sort_by(|a, b| a.needs.fill[thirst].total_cmp(&b.needs.fill[thirst]));
    for a in thirsty.iter().take(env("N", 6.0) as usize) {
        let obs = observe(&w, a.id);
        let c = candidates(&w, a.id);
        let AnyBrain::Readable(b) = sim.brain(a.id) else { unreachable!() };
        let fetch = Action::GatherFrom { object: probe, good: ice };
        let plan = [fetch, Action::Craft { recipe: melt }, Action::Consume { good: water }];
        let held: Vec<String> = a.holdings.iter().enumerate().filter(|(_, q)| q.as_f64() > 0.05).map(|(g, q)| format!("{} {:.1}", cat.goods[g].key, q.as_f64())).collect();
        let sees_probe = obs.objects.iter().any(|v| v.id == probe);
        let ice_routine = b.routines.iter().any(|r| r.actions.contains(&fetch));
        println!("agent {} thirst {:.2} health {:.2} iq {:.0} room {:?} | holds {:?} free {:.1} | sees probe {sees_probe} | fetch offered {} | knows melt {} | has an ice routine {ice_routine} ({} routines) | rate fetch {:?} plan {:?}",
            a.id.0, a.needs.fill[thirst], a.needs.health, a.traits.iq, a.room.map(|r| r.0), held, obs.carry_free, c.contains(&fetch), a.known_recipes.contains(&melt),
            b.routines.len(), expected_rate_with(&[fetch], &obs, &c, Some(&b.beliefs), cat, s), expected_rate_with(&plan, &obs, &c, Some(&b.beliefs), cat, s));
        let waters: Vec<String> = c.iter().filter(|x| matches!(x, Action::Take { good, .. } | Action::GatherFrom { good, .. } if *good == water)).map(|x| format!("{} {:?} harm {:.2}", fmt_action(x, &w), expected_rate_with(std::slice::from_ref(x), &obs, &c, Some(&b.beliefs), cat, s).map(|r| (r * 1000.0).round() / 1000.0), colony_core::brain::social::harm_cost(b, &obs, x))).collect();
        println!("    ways to water offered: {waters:?}");
    }
    // What the thirstiest then does.
    let mut v = VecSink::default();
    let until = Minutes(w.now.0 + 240);
    sim.run_until(until, &mut v);
    let who = thirsty[0].id;
    for d in v.decisions.iter().filter(|d| d.observation.agent == who).take(6) {
        println!("  t+{} agent {} chooses {}", d.observation.now.0 - w.now.0, who.0, match &d.choice { Choice::Plan(p) => p.iter().map(|x| fmt_action(x, &w)).collect::<Vec<_>>().join("; "), other => format!("{other:?}") });
    }
}

#[test]
#[ignore]
fn thirst_detail() {
    use colony_core::brain::readable::*;
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let (water, waste) = (good(cat, "water"), good(cat, "waste"));
    let melt = cat.recipe("melt").unwrap();
    for id in [env("A", 14.0) as u32, env("B", 17.0) as u32] {
        let a = AgentId(id);
        let obs = observe(w, a);
        let c = candidates(w, a);
        let AnyBrain::Readable(b) = sim.brain(a) else { unreachable!() };
        let rate = |plan: &[Action]| expected_rate_with(plan, &obs, &c, Some(&b.beliefs), cat, s);
        let m = Action::Craft { recipe: melt };
        let drop = Action::Put { good: waste, into: None };
        println!("agent {id}: iq {:.0} depth {} doing {:?}; melt offered {}; rates: melt {:?}, melt+drink {:?}, drop waste {:?}, drop+melt+drink {:?}; standing {:.3}",
            obs.traits.iq, search_depth(obs.traits.iq, s), w.agents[a.index()].doing, c.contains(&m), rate(&[m]), rate(&[m, Action::Consume { good: water }]), rate(&[drop]), rate(&[drop, m, Action::Consume { good: water }]), standing_of(&obs, cat, s));
        let mut rng = <SimRng as rand::SeedableRng>::seed_from_u64(1);
        let harm = |state: &Observation, step: &Action| colony_core::brain::social::harm_cost(b, state, step);
        for f in search_with(&obs, &c, cat, s, &mut rng, Some(&b.beliefs), &harm).iter().take(4) {
            println!("   found {:.5}: {}", f.rate, f.actions.iter().map(|x| fmt_action(x, w)).collect::<Vec<_>>().join("; "));
        }
        let known: Vec<String> = b.routines.iter().filter(|r| rate(&r.actions).is_some_and(|x| x > s.worth_doing_rate)).map(|r| format!("{:.4} now {:.4}: {}", r.mean_rate, rate(&r.actions).unwrap(), r.actions.iter().map(|x| fmt_action(x, w)).collect::<Vec<_>>().join("; "))).collect();
        println!("   routines it could run now: {known:#?}");
    }
}

#[test]
#[ignore]
fn thirst_suspicion() {
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let (water, ice) = (good(cat, "water"), good(cat, "ice"));
    let melt = cat.recipe("melt").unwrap();
    let probe = object_of(w, "mining_probe");
    for a in w.agents.iter().filter(|a| a.alive) {
        let obs = observe(w, a.id);
        let AnyBrain::Readable(b) = sim.brain(a.id) else { unreachable!() };
        let cost = |x: Action| colony_core::brain::social::harm_cost(b, &obs, &x);
        let top: Vec<String> = { let mut v: Vec<_> = b.suspicion.of.iter().map(|(k, _)| (b.suspicion.get(*k, s), k.kind.key())).collect(); v.sort_by(|x, y| y.0.total_cmp(&x.0)); v.iter().take(4).map(|(x, k)| format!("{k} {x:.2}")).collect() };
        println!("agent {:2} thirst {:.2} health {:.2}: cost of melt {:.2}, drink {:.2}, fetch ice {:.2}, rest {:.2}; kinds suspected {} of {}; most {:?}", a.id.0, a.needs.fill[0], a.needs.health, cost(Action::Craft { recipe: melt }), cost(Action::Consume { good: water }), cost(Action::GatherFrom { object: probe, good: ice }), cost(Action::Rest { minutes: 480 }), b.suspicion.of.iter().filter(|(k, _)| b.suspicion.get(*k, s) > 0.2).count(), b.suspicion.of.len(), top);
    }
}

#[test]
#[ignore]
fn waste_value() {
    use colony_core::brain::readable::*;
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let (water, waste, ice) = (good(cat, "water"), good(cat, "waste"), good(cat, "ice"));
    let recycler = object_of(w, "recycler");
    let probe = object_of(w, "mining_probe");
    for id in [2u32, 16, 12] {
        let a = AgentId(id);
        let obs = observe(w, a);
        let c = candidates(w, a);
        let AnyBrain::Readable(b) = sim.brain(a) else { unreachable!() };
        let rate = |plan: &[Action]| expected_rate_with(plan, &obs, &c, Some(&b.beliefs), cat, s).map(|r| (r * 10000.0).round() / 10000.0);
        let mut none = obs.clone();
        none.holdings[waste.index()] = Qty::ZERO;
        if !none.own.is_empty() { none.own[waste.index()] = Qty::ZERO; }
        let mut watered = none.clone();
        watered.holdings[water.index()] = Qty::units(4);
        if !watered.own.is_empty() { watered.own[water.index()] = Qty::units(4); }
        let drop = Action::Put { good: waste, into: None };
        let feed = Action::Put { good: waste, into: Some(recycler) };
        let fetch = Action::GatherFrom { object: probe, good: ice };
        println!("agent {id}: standing as is {:.3}; without its waste {:.3}; without waste but 4 water {:.3} | rates: drink {:?}, waste into recycler {:?} (offered {}), waste on floor {:?}, floor then fetch ice {:?}, recycler then fetch ice {:?}",
            standing_of(&obs, cat, s), standing_of(&none, cat, s), standing_of(&watered, cat, s), rate(&[Action::Consume { good: water }]), rate(&[feed]), c.contains(&feed), rate(&[drop]), rate(&[drop, fetch]), rate(&[feed, fetch]));
        let mut rng = <SimRng as rand::SeedableRng>::seed_from_u64(1);
        let harm = |state: &Observation, step: &Action| colony_core::brain::social::harm_cost(b, state, step);
        for f in search_with(&obs, &c, cat, s, &mut rng, Some(&b.beliefs), &harm).iter().take(3) {
            println!("   found {:.5}: {}", f.rate, f.actions.iter().map(|x| fmt_action(x, w)).collect::<Vec<_>>().join("; "));
        }
    }
    let r = &w.objects[recycler.index()];
    println!("recycler: on {} cond {:.2} stopped {:?} in waste {:.1} out {:?}", r.on, r.condition, r.stopped, r.inputs[waste.index()].as_f64(), r.outputs.iter().map(|q| q.as_f64()).filter(|q| *q > 0.0).collect::<Vec<_>>());
}

#[test]
#[ignore]
fn needs_of() {
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    for id in [2u32, 16] {
        let obs = observe(w, AgentId(id));
        println!("agent {id}: stress {:.2} health {:.2} needs {:?}", obs.stress, obs.health, w.catalogue.needs.iter().zip(&obs.needs).map(|(d, f)| format!("{} {:.2}", d.key, f)).collect::<Vec<_>>());
    }
}

#[test]
#[ignore]
fn why_less_is_more() {
    use colony_core::brain::readable::*;
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let water = good(cat, "water");
    let obs = observe(w, AgentId(2));
    let with = |o: &Observation, units: f64| { let mut x = o.clone(); x.holdings[water.index()] = Qty::from_f64(units); if !x.own.is_empty() { x.own[water.index()] = Qty::from_f64(units); } x };
    let row = |name: &str, o: &Observation| println!("{name:<28} water 0: {:.3}  0.4: {:.3}  1: {:.3}  2: {:.3}  4: {:.3}", standing_of(&with(o, 0.0), cat, s), standing_of(&with(o, 0.4), cat, s), standing_of(&with(o, 1.0), cat, s), standing_of(&with(o, 2.0), cat, s), standing_of(&with(o, 4.0), cat, s));
    row("as it is", &obs);
    let mut calm = obs.clone(); calm.stress = 0.0; row("without stress", &calm);
    let mut well = obs.clone(); well.health = 1.0; row("in full health", &well);
    for (i, def) in cat.needs.iter().enumerate() {
        let mut o = obs.clone();
        o.needs[i] = if obs.needs[i] >= 0.99 { 0.3 } else { 1.0 };
        row(&format!("{} set to {}", def.key, o.needs[i]), &o);
    }
    let mut bare = obs.clone(); bare.holdings.fill(Qty::ZERO); if !bare.own.is_empty() { bare.own.fill(Qty::ZERO); } row("holding nothing else", &bare);
    let mut blind = obs.clone(); blind.objects.clear(); row("seeing no objects", &blind);
    let mut alone = obs.clone(); alone.people.clear(); row("seeing nobody", &alone);
}

#[test]
#[ignore]
fn where_state() {
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    for key in ["water", "ice"] {
        let g = w.catalogue.good(key).unwrap().index();
        println!("== {key}; alive {}", sim.alive());
        let mut hands: Vec<(u32, f64, bool)> = w.agents.iter().filter(|a| a.holdings[g].as_f64() > 0.0).map(|a| (a.id.0, a.holdings[g].as_f64(), a.alive)).collect();
        hands.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!("  in hands of the living {:.1}, of the dead {:.1}; most: {:?}", hands.iter().filter(|h| h.2).map(|h| h.1).sum::<f64>(), hands.iter().filter(|h| !h.2).map(|h| h.1).sum::<f64>(), hands.iter().take(6).map(|h| (h.0, (h.1 * 10.0).round() / 10.0)).collect::<Vec<_>>());
        println!("  floors {:.1}", w.floor.iter().map(|f| f[g].as_f64()).sum::<f64>());
        for o in &w.objects {
            let (i, u, st) = (o.inputs[g].as_f64(), o.outputs[g].as_f64(), o.stored[g].as_f64());
            if i + u + st > 0.5 { println!("  {}#{} room {:?} owner {:?} (alive {:?}): in {i:.1} out {u:.1} stored {st:.1}", w.catalogue.objects[o.kind.index()].key, o.id.0, o.room.map(|r| r.0), o.owner.map(|a| a.0), o.owner.map(|a| w.agents[a.index()].alive)); }
        }
    }
}

#[test]
#[ignore]
fn air_from_state() {
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let mut sim = Simulation::load(&bytes).unwrap();
    let cat = sim.world.catalogue.clone();
    let (ox, water) = (good(&cat, "oxygen"), good(&cat, "water"));
    let el = object_of(&sim.world, "electrolyser");
    let start = sim.world.now.0;
    let name = |w: &World, s: &Switch| match s { Switch::Object(o) => format!("{}#{}", w.catalogue.objects[w.objects[o.index()].kind.index()].key, o.0), Switch::Room(r) => format!("room{}", r.0) };
    for half in 1..=(env("DAYS", 5.0) as u64 * 2) {
        let mut v = VecSink::default();
        sim.run_until(Minutes(start + half * 720), &mut v);
        let w = &sim.world;
        let mut fed = Vec::new();
        let mut switches = Vec::new();
        let mut grid = Vec::new();
        for e in &v.events {
            match &e.kind {
                EventKind::Finished(Action::Put { good: g, into: Some(o) }, Outcome::Left { qty, .. }) if *o == el && *g == water => fed.push((e.agent.0, qty.as_f64())),
                EventKind::Finished(Action::Operate { switch, on }, Outcome::Done) => switches.push(format!("{} {} by {}", name(w, switch), if *on { "on" } else { "off" }, e.agent.0)),
                EventKind::Infra(InfraEvent::GridDown { demand, supply }) => grid.push(format!("down at {} (asked {demand:.1}, given {supply:.1})", (e.at.0 - start) / 60)),
                EventKind::Infra(InfraEvent::GridUp) => grid.push(format!("up at {}", (e.at.0 - start) / 60)),
                _ => {}
            }
        }
        let e = &w.objects[el.index()];
        println!("day {:.1}: alive {} oxygen {:.1} | air machine on {} cond {:.2} water in {:.1} stopped {:?} owner alive {:?} | grid {} {:?} | fed {:?} | switches {:?}", w.now.0 as f64 / DAY as f64, sim.alive(), w.air[ox.index()].as_f64(), e.on, e.condition, e.inputs[water.index()].as_f64(), e.stopped, e.owner.map(|o| w.agents[o.index()].alive), w.grid_up, grid, fed, switches);
    }
}

#[test]
#[ignore]
fn why_not_melt() {
    use colony_core::brain::readable::*;
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let a = AgentId(env("A", 16.0) as u32);
    let obs = observe(w, a);
    let AnyBrain::Readable(b) = sim.brain(a) else { unreachable!() };
    let melt = Action::Craft { recipe: cat.recipe("melt").unwrap() };
    let waste = good(cat, "waste");
    println!("needs {:?} stress {:.2} health {:.2} skills melt {:.2}", cat.needs.iter().zip(&obs.needs).map(|(d, f)| format!("{} {:.2}", d.key, f)).collect::<Vec<_>>(), obs.stress, obs.health, obs.skills.recipes[cat.recipe("melt").unwrap().index()]);
    let rate = |o: &Observation, with: bool| { let c = options(o, cat, s); if with { expected_rate_with(&[melt], o, &c, Some(&b.beliefs), cat, s) } else { expected_rate(&[melt], o, &c, cat, s) } };
    println!("melt as it is: with beliefs {:?}, without {:?}", rate(&obs, true), rate(&obs, false));
    let mut o = obs.clone(); o.stress = 0.0; println!("without stress {:?}", rate(&o, true));
    let mut o = obs.clone(); o.health = 1.0; println!("in full health {:?}", rate(&o, true));
    let mut o = obs.clone(); o.holdings[waste.index()] = Qty::ZERO; o.own[waste.index()] = Qty::ZERO; o.carry_free += 14.8; println!("without the waste {:?}", rate(&o, true));
    for (i, def) in cat.needs.iter().enumerate() { let mut o = obs.clone(); o.needs[i] = if obs.needs[i] > 0.9 { 0.3 } else { 1.0 }; println!("{} set to {}: {:?}", def.key, o.needs[i], rate(&o, true)); }
    let mut o = obs.clone(); o.objects.clear(); println!("seeing no objects {:?}", rate(&o, true));
    let mut o = obs.clone(); o.people.clear(); println!("seeing nobody {:?}", rate(&o, true));
    let mut s2 = s.clone(); s2.foresight_minutes = 0; let c = options(&obs, cat, &s2); println!("without foresight {:?}", expected_rate_with(&[melt], &obs, &c, Some(&b.beliefs), cat, &s2));
}

#[test]
#[ignore]
fn why_not_melt_kinds() {
    use colony_core::brain::readable::*;
    use colony_core::brain::valuation::potential_tiers_with;
    let bytes = std::fs::read(std::env::var("STATE").unwrap()).unwrap();
    let sim = Simulation::load(&bytes).unwrap();
    let w = &sim.world;
    let (cat, s) = (&w.catalogue, &w.settings);
    let a = AgentId(env("A", 16.0) as u32);
    let obs = observe(w, a);
    let melt = Action::Craft { recipe: cat.recipe("melt").unwrap() };
    for (k, def) in cat.objects.iter().enumerate() {
        let mut o = obs.clone();
        o.objects.retain(|v| v.kind.index() != k);
        if o.objects.len() == obs.objects.len() { continue }
        let c = options(&o, cat, s);
        println!("without {}: melt {:?}", def.key, expected_rate(&[melt], &o, &c, cat, s));
    }
    let show = |o: &Observation, name: &str| {
        let (direct, tiers) = potential_tiers_with(&o.holdings, o, None, cat, s, None);
        let named = |v: &[f64]| v.iter().enumerate().filter(|(_, x)| **x > 0.0).map(|(g, x)| format!("{} {:.2}", cat.goods[g].key, x)).collect::<Vec<_>>();
        println!("{name}: standing {:.4}; direct {:?}; tiers {:?}", standing_of(o, cat, s), named(&direct), tiers.iter().map(|(steps, v)| (*steps, named(v))).collect::<Vec<_>>());
    };
    show(&obs, "before");
    let after = colony_core::brain::model::forecast(&obs, &melt, cat, s);
    show(&after, "after melting");
}
