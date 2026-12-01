//! Throwaway probes for tracing. Not committed.
mod common;
use colony_core::*;
use common::*;

fn env(k: &str, d: f64) -> f64 { std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d) }

fn build(seed: u64) -> Simulation {
    let mut settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    settings.foul_health_per_day = env("FOUL", settings.foul_health_per_day);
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
        let founders = w.agents.iter().take(40).filter(|a| a.alive).count();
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
        let plan = match &d.choice { Choice::Plan(p) => p.iter().map(|a| fmt_action(a, w)).collect::<Vec<_>>().join(" ; "), Choice::Act(i) => fmt_action(&d.candidates[*i], w), };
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
        let pot = potential(&o.holdings, o, cat, s);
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
