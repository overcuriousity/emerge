//! Stage 3, the owner's ruling of Dec 2: becoming good at something pays. Tested on the physics
//! alone, with no brain: practice raises what a craft yields, what is not practised fades, and so
//! two who each do one thing and swap end with more than two who each do both.
mod common;
use colony_core::*;
use common::*;
use rand::SeedableRng;

/// One agent or two with nothing but hands, on the shipped settings and station catalogue.
fn bare(agents: u32, edit: impl FnOnce(&mut Settings)) -> World {
    let mut settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    edit(&mut settings);
    let catalogue = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(&format!("agents = {agents}\nstart_fill = 1.0\nknown_recipes = [\"cook\", \"melt\"]\n"), &catalogue).unwrap();
    World::new(settings, catalogue, &scenario, &mut SimRng::seed_from_u64(1))
}

/// Has the agent craft once at `at`, with the inputs put into its hands, and returns what it made.
fn craft(w: &mut World, a: u32, recipe: &str, at: u64, rng: &mut SimRng) -> f64 {
    let (a, id) = (AgentId(a), w.catalogue.recipe(recipe).unwrap());
    let def = w.catalogue.recipes[id.index()].clone();
    w.now = Minutes(at);
    for (good, qty) in &def.inputs {
        w.create(Place::Hands(a), *good, *qty, Some(a));
    }
    let action = Action::Craft { recipe: id };
    let end = Minutes(at + start(w, a, &action).0);
    let made = match finish(w, a, &action, end, rng) {
        Outcome::Got { qty, .. } => qty.as_f64(),
        _ => 0.0,
    };
    // What was made is used up, so that hands never fill.
    for (good, _) in &def.outputs {
        let held = w.agents[a.index()].holdings[good.index()];
        w.destroy(Place::Hands(a), *good, held, Some(a));
    }
    made
}

#[test]
fn practice_raises_what_a_craft_yields_and_the_forecast_knows() {
    let mut w = bare(1, |s| {
        s.fail_chance_base = 0.0;
        s.fail_chance_min = 0.0;
    });
    let cook = w.catalogue.recipe("cook").unwrap();
    let meal = good(&w.catalogue, "meal");
    let mut rng = SimRng::seed_from_u64(1);
    assert_eq!(craft(&mut w, 0, "cook", 0, &mut rng), 1.0);
    w.agents[0].skills.recipes[cook.index()] = 1.0;
    let expected = {
        for (g, q) in w.catalogue.recipes[cook.index()].inputs.clone() {
            w.create(Place::Hands(AgentId(0)), g, q, Some(AgentId(0)));
        }
        let obs = observe(&w, AgentId(0));
        let f = forecast(&obs, &Action::Craft { recipe: cook }, &w.catalogue, &w.settings);
        for (g, q) in w.catalogue.recipes[cook.index()].inputs.clone() {
            w.destroy(Place::Hands(AgentId(0)), g, q, Some(AgentId(0)));
        }
        f.holdings[meal.index()].as_f64()
    };
    let now = w.now.0;
    let made = craft(&mut w, 0, "cook", now + 1, &mut rng);
    assert!((made - 2.0).abs() < 0.01, "a master makes twice as much of the same: {made}");
    assert!((expected - made).abs() < 0.05, "forecast {expected}, world {made}");
    assert_eq!(w.check_conservation(), Ok(()));
}

#[test]
fn a_skill_not_practised_fades_in_the_world_and_in_the_forecast() {
    let mut w = bare(1, |_| {});
    let (cook, melt) = (w.catalogue.recipe("cook").unwrap(), w.catalogue.recipe("melt").unwrap());
    w.agents[0].skills.recipes[cook.index()] = 0.8;
    w.agents[0].skills.gather = 0.5;
    let obs = observe(&w, AgentId(0));
    let f = forecast(&obs, &Action::Wait { minutes: 20 * DAY as u32 }, &w.catalogue, &w.settings);
    // Twenty days on, something else is done: the unused skill has lost 5% of itself a day.
    let mut rng = SimRng::seed_from_u64(1);
    craft(&mut w, 0, "melt", 20 * DAY - 5, &mut rng);
    let left = 0.8 * 0.95f64.powi(20);
    let skills = &w.agents[0].skills;
    assert!((skills.recipes[cook.index()] - left).abs() < 0.005, "{} against {left}", skills.recipes[cook.index()]);
    assert!((skills.gather - 0.5 * 0.95f64.powi(20)).abs() < 0.005);
    assert!(skills.recipes[melt.index()] > 0.0);
    assert!((f.skills.recipes[cook.index()] - left).abs() < 0.005, "forecast {}", f.skills.recipes[cook.index()]);
}

/// What `per_day` crafts of each recipe a day yield per craft, in the last 30 of 90 days.
fn yield_per_craft(w: &mut World, a: u32, recipes: &[&str], per_day: u64, rng: &mut SimRng) -> Vec<f64> {
    let mut made = vec![0.0; recipes.len()];
    for day in 0..90u64 {
        for k in 0..per_day {
            for (r, recipe) in recipes.iter().enumerate() {
                let at = day * DAY + (k * recipes.len() as u64 + r as u64) * 60;
                let got = craft(w, a, recipe, at, rng);
                if day >= 60 {
                    made[r] += got;
                }
            }
        }
    }
    made.iter().map(|m| m / (30 * per_day) as f64).collect()
}

/// The isolated test the owner asked for: in the physics as shipped, two people who need meals
/// and water are better supplied when one cooks and the other melts, six times a day each, than
/// when each does both three times a day. Whether agents find this out is another question.
#[test]
fn two_who_each_do_one_thing_make_more_than_two_who_each_do_both() {
    let mut rng = SimRng::seed_from_u64(7);
    let mut apart = bare(2, |_| {});
    let cook_only = yield_per_craft(&mut apart, 0, &["cook"], 6, &mut rng)[0];
    let melt_only = yield_per_craft(&mut apart, 1, &["melt"], 6, &mut rng)[0];
    let mut both = bare(2, |_| {});
    let each = yield_per_craft(&mut both, 0, &["cook", "melt"], 3, &mut rng);
    // The same work and the same inputs: twelve crafts of each kind a day in all.
    assert!(cook_only >= 1.2 * each[0], "meals per craft: one who only cooks {cook_only:.2}, one who does both {:.2}", each[0]);
    assert!(melt_only >= 1.2 * each[1], "water per craft: one who only melts {melt_only:.2}, one who does both {:.2}", each[1]);
    println!("per craft: specialist meals {cook_only:.2}, water {melt_only:.2}; generalist meals {:.2}, water {:.2}", each[0], each[1]);

    // Without the yield of practice, or without fading, there is nothing in it: this is what
    // stages 1 and 2 had (skill only made a craft fail less often).
    let mut flat = bare(2, |s| s.craft_yield_bonus = 0.0);
    let one = yield_per_craft(&mut flat, 0, &["cook"], 6, &mut rng)[0];
    let two = yield_per_craft(&mut flat, 1, &["cook", "melt"], 3, &mut rng)[0];
    assert!(one < 1.05 * two, "{one:.2} against {two:.2}");
    let mut lasting = bare(2, |s| s.skill_fade_per_day = 0.0);
    let one = yield_per_craft(&mut lasting, 0, &["cook"], 6, &mut rng)[0];
    let two = yield_per_craft(&mut lasting, 1, &["cook", "melt"], 3, &mut rng)[0];
    assert!(one < 1.05 * two, "once learnt for good, everyone masters everything: {one:.2} against {two:.2}");
}
