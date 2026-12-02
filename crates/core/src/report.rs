//! Reading a run as text: one agent's life history, and the station as a map. Pure functions of
//! events and state; they name things only by their catalogue keys.

use crate::action::{Action, Outcome};
use crate::data::Catalogue;
use crate::event::{Event, EventKind};
use crate::sim::Simulation;
use crate::infrastructure::Switch;
use crate::station::{Pos, Tile};
use crate::units::{AgentId, DAY, GoodId, Minutes, ObjectId, ObjectTypeId, Qty};


fn clock(at: Minutes) -> String {
    let day = at.0 / DAY;
    let minute = at.0 % DAY;
    format!("day {day} {:02}:{:02}", minute / 60, minute % 60)
}

/// What an action was, in plain words from the catalogue's keys.
fn describe(action: &Action, outcome: &Outcome, began: Minutes, ended: Minutes, cat: &Catalogue, kinds: &[ObjectTypeId]) -> String {
    let good = |g: GoodId| cat.goods.get(g.index()).map_or("?", |d| d.key.as_str());
    let object = |o: ObjectId| kinds.get(o.index()).and_then(|k| cat.objects.get(k.index())).map_or("object", |d| d.key.as_str());
    let qty = |q: Qty| {
        let x = q.as_f64();
        if (x - x.round()).abs() < 1e-9 { format!("{x:.0}") } else { format!("{x:.1}") }
    };
    let got = match outcome {
        Outcome::Got { qty: q, .. } | Outcome::Left { qty: q, .. } => Some(qty(*q)),
        _ => None,
    };
    let amount = |g: GoodId| match &got {
        Some(n) => format!("{n} {}", good(g)),
        None => good(g).to_string(),
    };
    let text = match *action {
        Action::Gather { source } => match outcome {
            Outcome::Got { good: g, .. } => format!("gather {} from source {}", amount(*g), source.0),
            _ => format!("gather from source {}", source.0),
        },
        Action::GatherFrom { object: o, good: g } => format!("fetch {} from {}", amount(g), object(o)),
        Action::Craft { recipe } => format!("make {}", cat.recipes.get(recipe.index()).map_or("?", |r| r.key.as_str())),
        Action::Consume { good: g } => format!("consume {}", good(g)),
        Action::Rest { minutes } => format!("rest {minutes} min"),
        Action::RestAt { object: o, minutes } => format!("rest in {} {minutes} min", object(o)),
        Action::Wait { minutes } => format!("wait {minutes} min"),
        Action::Move { to } => format!("walk to ({}, {}), {} min", to.x, to.y, ended.0.saturating_sub(began.0)),
        Action::Put { good: g, into: Some(o) } => format!("put {} into {}", amount(g), object(o)),
        Action::Put { good: g, into: None } => format!("put {} on the floor", amount(g)),
        Action::Take { good: g, from: Some(o) } => format!("take {} from {}", amount(g), object(o)),
        Action::Take { good: g, from: None } => format!("take {} from the floor", amount(g)),
        Action::Operate { switch: Switch::Object(o), on } => format!("switch {} {}", object(o), if on { "on" } else { "off" }),
        Action::Operate { switch: Switch::Room(r), on } => format!("switch room {} {}", r.0, if on { "on" } else { "off" }),
        Action::Repair { object: o } => format!("repair {}", object(o)),
        Action::Relieve { at: Some(o) } => format!("relieve oneself at {}", object(o)),
        Action::Relieve { at: None } => "relieve oneself on the floor".to_string(),
        Action::Give { to, good: g, .. } => format!("give {} to agent {}", amount(g), to.0),
        Action::Attack { target } => format!("attack agent {}", target.0),
        Action::Observe { minutes } => format!("watch the room {minutes} min"),
        Action::Talk { to, .. } => format!("tell agent {} something", to.0),
        Action::Agree { with, .. } => format!("speak with agent {} about an agreement", with.0),
    };
    match outcome {
        Outcome::Failed => format!("{text} (failed)"),
        Outcome::Cut => format!("{text} (cut short)"),
        _ => text,
    }
}

/// One agent's history as text lines from its events, with runs of the same action folded
/// together ("consume water x3"). `kinds` gives each object's kind by `ObjectId`, so that objects
/// can be named. Each line is "day D HH:MM  what", timed at the start of the action.
pub fn life_history(events: &[Event], agent: AgentId, cat: &Catalogue, kinds: &[ObjectTypeId], from: Minutes, to: Minutes) -> Vec<String> {
    let mut lines: Vec<(Minutes, String, u32)> = Vec::new();
    let mut began = None;
    let push = |at: Minutes, text: String, lines: &mut Vec<(Minutes, String, u32)>| match lines.last_mut() {
        Some((_, last, n)) if *last == text => *n += 1,
        _ => lines.push((at, text, 1)),
    };
    for e in events.iter().filter(|e| e.agent == agent) {
        match &e.kind {
            EventKind::Started(_) => began = Some(e.at),
            EventKind::Finished(action, outcome) => {
                let start = began.take().unwrap_or(e.at);
                if start >= from && start <= to {
                    push(start, describe(action, outcome, start, e.at, cat, kinds), &mut lines);
                }
            }
            EventKind::Died { cause, by } => {
                if e.at >= from && e.at <= to {
                    let text = match (cause.and_then(|n| cat.needs.get(n.index())), by) {
                        (Some(need), _) => format!("dies of {}", need.key),
                        (None, Some(killer)) => format!("dies, killed by agent {}", killer.0),
                        (None, None) => "dies".to_string(),
                    };
                    push(e.at, text, &mut lines);
                }
            }
            EventKind::Arrived => {
                if e.at >= from && e.at <= to {
                    push(e.at, "arrives".to_string(), &mut lines);
                }
            }
            EventKind::Entered { .. } | EventKind::Infra(_) | EventKind::Used { .. } | EventKind::Agreed { .. } | EventKind::Declined { .. } | EventKind::Kept { .. } | EventKind::Broke { .. } | EventKind::Ended { .. } => {}
        }
    }
    lines.into_iter().map(|(at, text, n)| if n > 1 { format!("{}  {text} x{n}", clock(at)) } else { format!("{}  {text}", clock(at)) }).collect()
}

/// The letter each object type is drawn with on the map, by `ObjectTypeId`: the first letter of
/// its key that is free, upper case first, else any free letter. Never `D`, which is a door.
pub fn object_letters(cat: &Catalogue) -> Vec<char> {
    let mut used: Vec<char> = vec!['D'];
    let mut out = Vec::with_capacity(cat.objects.len());
    for def in &cat.objects {
        let from_key = def.key.chars().filter(|c| c.is_ascii_alphabetic());
        let tries = from_key.clone().map(|c| c.to_ascii_uppercase()).chain(from_key.map(|c| c.to_ascii_lowercase())).chain('A'..='Z').chain('a'..='z');
        let letter = tries.into_iter().find(|c| !used.contains(c)).unwrap_or('?');
        used.push(letter);
        out.push(letter);
    }
    out
}

/// A legend line per object type and its letter.
pub fn map_legend(cat: &Catalogue) -> Vec<String> {
    object_letters(cat).into_iter().zip(&cat.objects).map(|(c, def)| format!("{c}  {}", def.key)).collect()
}

/// The station as text at one moment: '#' wall, '.' floor, 'D' door, a letter per object type,
/// and '@' for one living agent ('2' to '9' for several on a tile, '*' for more).
pub fn station_map(sim: &Simulation, at: Minutes) -> String {
    let w = &sim.world;
    let st = &w.station;
    let (width, height) = (st.width as usize, st.height as usize);
    let mut grid: Vec<Vec<char>> = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| match st.tile(Pos { x: x as u16, y: y as u16 }) {
                    Tile::Vacuum => ' ',
                    Tile::Wall => '#',
                    Tile::Floor(_) => '.',
                    Tile::Door => 'D',
                })
                .collect()
        })
        .collect();
    let letters = object_letters(&w.catalogue);
    for o in &w.objects {
        if let Some(c) = letters.get(o.kind.index()) {
            grid[o.pos.y as usize][o.pos.x as usize] = *c;
        }
    }
    let mut count = vec![vec![0u32; width]; height];
    for a in w.agents.iter().filter(|a| a.alive) {
        let p = sim.position_at(a.id, at);
        if (p.x as usize) < width && (p.y as usize) < height {
            count[p.y as usize][p.x as usize] += 1;
        }
    }
    for (y, row) in count.iter().enumerate() {
        for (x, n) in row.iter().enumerate() {
            grid[y][x] = match n {
                0 => grid[y][x],
                1 => '@',
                2..=9 => char::from_digit(*n, 10).unwrap_or('*'),
                _ => '*',
            };
        }
    }
    let mut out = String::with_capacity((width + 1) * height);
    for row in grid {
        out.extend(row);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use crate::units::*;

    fn ev(at: u64, kind: EventKind) -> Event {
        Event { at: Minutes(at), agent: AgentId(0), kind }
    }

    fn station_cat() -> Catalogue {
        crate::data::parse_catalogue(STATION_CATALOGUE).unwrap()
    }

    /// The kinds of the fixture's objects, by ID: tap, hydroponics, shelf, bed.
    fn kinds(cat: &Catalogue) -> Vec<ObjectTypeId> {
        ["tap", "hydroponics", "shelf", "bed"].iter().map(|k| cat.object(k).unwrap()).collect()
    }

    fn done(at: u64, a: Action, o: Outcome) -> [Event; 2] {
        [ev(at, EventKind::Started(a)), ev(at + 5, EventKind::Finished(a, o))]
    }

    #[test]
    fn repeated_actions_are_folded() {
        let cat = station_cat();
        let drink = Action::Consume { good: WATER };
        let events: Vec<Event> = [done(60, drink, Outcome::Done), done(70, drink, Outcome::Done), done(80, drink, Outcome::Done)].concat();
        let lines = life_history(&events, AgentId(0), &cat, &kinds(&cat), Minutes(0), Minutes(DAY));
        assert_eq!(lines, vec!["day 0 01:00  consume water x3".to_string()]);
    }

    #[test]
    fn a_history_names_goods_and_objects_by_their_keys() {
        let cat = station_cat();
        let (tap, bed) = (ObjectId(0), ObjectId(3));
        let events: Vec<Event> = [
            done(0, Action::GatherFrom { object: tap, good: WATER }, Outcome::Got { good: WATER, qty: Qty::units(4) }),
            done(30, Action::RestAt { object: bed, minutes: 480 }, Outcome::Done),
            done(600, Action::Put { good: PLANTS, into: None }, Outcome::Left { good: PLANTS, qty: Qty::units(2) }),
            done(700, Action::Operate { switch: Switch::Object(tap), on: false }, Outcome::Done),
        ]
        .concat();
        let mut with_walk = vec![ev(500, EventKind::Started(Action::Move { to: Pos { x: 7, y: 5 } })), ev(512, EventKind::Finished(Action::Move { to: Pos { x: 7, y: 5 } }, Outcome::Done))];
        with_walk.extend(events);
        with_walk.sort_by_key(|e| e.at);
        let lines = life_history(&with_walk, AgentId(0), &cat, &kinds(&cat), Minutes(0), Minutes(DAY));
        assert_eq!(
            lines,
            vec![
                "day 0 00:00  fetch 4 water from tap",
                "day 0 00:30  rest in bed 480 min",
                "day 0 08:20  walk to (7, 5), 12 min",
                "day 0 10:00  put 2 plants on the floor",
                "day 0 11:40  switch tap off",
            ]
        );
        // Other agents' events and events outside the window are left out.
        let only_late = life_history(&with_walk, AgentId(0), &cat, &kinds(&cat), Minutes(590), Minutes(DAY));
        assert_eq!(only_late.len(), 2);
        assert!(life_history(&with_walk, AgentId(1), &cat, &kinds(&cat), Minutes(0), Minutes(DAY)).is_empty());
    }

    #[test]
    fn a_history_ends_with_the_death_and_its_cause() {
        let cat = station_cat();
        let events = vec![ev(DAY + 90, EventKind::Died { cause: cat.need("air"), by: None })];
        assert_eq!(life_history(&events, AgentId(0), &cat, &kinds(&cat), Minutes(0), Minutes(2 * DAY)), vec!["day 1 01:30  dies of air".to_string()]);
    }

    #[test]
    fn the_map_shows_walls_objects_and_agents() {
        let sim = station_sim(1);
        let expected = "\
#########
#4.#.TH.#
#..D....#
#.B#....#
####D####
#S......#
#########
";
        assert_eq!(station_map(&sim, Minutes(0)), expected);
        let legend = map_legend(&sim.world.catalogue);
        assert!(legend.contains(&"T  tap".to_string()), "{legend:?}");
        assert!(legend.contains(&"O  toilet".to_string()), "{legend:?}");
    }

    #[test]
    fn two_object_types_never_share_a_letter() {
        let mut cat = station_cat();
        for key in ["tapestry", "tank", "t", "x", "dd"] {
            let mut def = cat.objects[0].clone();
            def.key = key.into();
            cat.objects.push(def);
        }
        let letters = object_letters(&cat);
        let mut sorted = letters.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), letters.len());
        assert!(letters.iter().all(|c| c.is_ascii_alphabetic() && *c != 'D'));
    }
}
