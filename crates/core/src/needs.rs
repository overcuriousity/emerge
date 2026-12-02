//! Need levels with lazy drain, and health.

use serde::{Deserialize, Serialize};

use crate::data::{Catalogue, NeedKind, Settings};
use crate::units::{DAY, Minutes, NeedId};

/// An agent's need levels at one moment. Levels are only brought up to date when
/// the agent is touched, which is what lets the simulation jump between events.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Needs {
    /// Fill per need, 0 (empty) to 1 (full), indexed by `NeedId`. Reserve needs hold 0 here.
    pub fill: Vec<f64>,
    pub health: f64,
    /// Adrenalin, 0 to 1. Rises as health is lost, fades by half-lives, and mutes some needs.
    #[serde(default)]
    pub stress: f64,
    /// The moment `fill` and `health` are valid for.
    pub at: Minutes,
}

impl Needs {
    pub fn new(cat: &Catalogue, start_fill: f64, at: Minutes) -> Needs {
        let fill = cat
            .needs
            .iter()
            .map(|n| match n.kind {
                NeedKind::Drain | NeedKind::Pressure => start_fill,
                // The world sets it from the air.
                NeedKind::Ambient => 1.0,
                NeedKind::Reserve | NeedKind::Threat => 0.0,
            })
            .collect();
        Needs { fill, health: 1.0, stress: 0.0, at }
    }

    /// Moves the clock to `to`. Drain needs fall (or rise, for needs that rest refills while
    /// `resting`), and health falls for exactly the time each need spent empty.
    /// While resting, health recovers if no need that costs health is empty at the end.
    pub fn advance(&mut self, cat: &Catalogue, s: &Settings, to: Minutes, resting: bool) {
        self.advance_walking(cat, s, to, resting, false);
    }

    /// As [`Needs::advance`]; while `walking`, each need drains by its `walk_drain_factor` times faster.
    pub fn advance_walking(&mut self, cat: &Catalogue, s: &Settings, to: Minutes, resting: bool, walking: bool) {
        if to <= self.at {
            return;
        }
        let days = (to.0 - self.at.0) as f64 / DAY as f64;
        // An empty ambient need (the air) harms too, though the tick does the harm.
        let mut harmful_need_empty = cat
            .needs
            .iter()
            .zip(&self.fill)
            .any(|(def, fill)| def.kind == NeedKind::Ambient && *fill <= 0.0 && def.health_loss_per_day_when_empty > 0.0);
        let health_before = self.health;
        for (def, fill) in cat.needs.iter().zip(self.fill.iter_mut()) {
            // A pressure need does not change by itself but costs health while empty.
            if !matches!(def.kind, NeedKind::Drain | NeedKind::Pressure) {
                continue;
            }
            let gain = if resting { def.rest_fill_per_hour * 24.0 } else { 0.0 };
            let drain = if walking { def.drain_per_day * def.walk_drain_factor } else { def.drain_per_day };
            let rate = gain - drain;
            let empty_days = if rate < 0.0 {
                let days_until_empty = *fill / -rate;
                if days_until_empty < days {
                    *fill = 0.0;
                    days - days_until_empty
                } else {
                    *fill += rate * days;
                    0.0
                }
            } else if rate == 0.0 && *fill <= 0.0 {
                days
            } else {
                *fill = (*fill + rate * days).min(1.0);
                0.0
            };
            *fill = fill.clamp(0.0, 1.0);
            self.health -= def.health_loss_per_day_when_empty * empty_days;
            if *fill <= 0.0 && def.health_loss_per_day_when_empty > 0.0 {
                harmful_need_empty = true;
            }
        }
        let lost = (health_before - self.health).max(0.0);
        let faded = if s.stress_half_life_minutes > 0.0 { self.stress * 0.5f64.powf(days * DAY as f64 / s.stress_half_life_minutes) } else { 0.0 };
        self.stress = (faded + lost * s.stress_per_health_lost).clamp(0.0, 1.0);
        // Rest heals the living, never the dead: health that reached 0 stays there.
        if resting && !harmful_need_empty && health_before > 0.0 && self.health > 0.0 {
            self.health += s.health_recovery_per_day * days;
        }
        self.health = self.health.clamp(0.0, 1.0);
        self.at = to;
    }

    pub fn add(&mut self, need: NeedId, amount: f64) {
        let f = &mut self.fill[need.index()];
        *f = (*f + amount).clamp(0.0, 1.0);
    }

    pub fn is_dead(&self) -> bool {
        self.health <= 0.0
    }

    /// The first empty need that costs health, for reporting a cause of death.
    pub fn first_empty(&self, cat: &Catalogue) -> Option<NeedId> {
        cat.needs
            .iter()
            .zip(&self.fill)
            .position(|(def, fill)| !matches!(def.kind, NeedKind::Reserve | NeedKind::Threat) && *fill <= 0.0 && def.health_loss_per_day_when_empty > 0.0)
            .map(|i| NeedId(i as u16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use crate::units::Minutes;

    const WATER: usize = 0;
    const FOOD: usize = 1;
    const REST: usize = 2;

    #[test]
    fn water_drains_one_full_level_per_day() {
        let (cat, s) = (catalogue(), settings());
        let mut n = Needs::new(&cat, 0.8, Minutes(0));
        n.advance(&cat, &s, Minutes(720), false);
        assert!(near(n.fill[WATER], 0.3));
        assert!(near(n.fill[FOOD], 0.55));
        assert!(near(n.health, 1.0));
    }

    #[test]
    fn health_falls_only_for_the_time_spent_empty() {
        let (cat, s) = (catalogue(), settings());
        let mut n = Needs::new(&cat, 0.5, Minutes(0));
        n.advance(&cat, &s, Minutes(1440), false);
        assert!(near(n.fill[WATER], 0.0));
        assert!(near(n.health, 1.0 - 0.25 - 0.025));
    }

    #[test]
    fn resting_refills_rest_and_recovers_health() {
        let (cat, s) = (catalogue(), settings());
        let mut n = Needs::new(&cat, 1.0, Minutes(0));
        n.fill[REST] = 0.2;
        n.health = 0.5;
        n.advance(&cat, &s, Minutes(240), true);
        assert!(near(n.fill[REST], 0.2 + 0.5 - 1.0 / 6.0));
        assert!(near(n.health, 0.5 + 0.10 / 6.0));
    }

    #[test]
    fn no_recovery_while_a_need_is_empty() {
        let (cat, s) = (catalogue(), settings());
        let mut n = Needs::new(&cat, 1.0, Minutes(0));
        n.fill[WATER] = 0.0;
        n.health = 0.5;
        n.advance(&cat, &s, Minutes(60), true);
        assert!(n.health < 0.5);
    }

    #[test]
    fn advance_to_an_earlier_time_changes_nothing() {
        let (cat, s) = (catalogue(), settings());
        let mut n = Needs::new(&cat, 0.8, Minutes(100));
        let before = n.clone();
        n.advance(&cat, &s, Minutes(50), false);
        assert_eq!(n.fill, before.fill);
        assert_eq!(n.at, Minutes(100));
    }

    #[test]
    fn stress_rises_as_health_is_lost_and_fades_by_half_lives() {
        let (cat, mut s) = (catalogue(), settings());
        s.stress_per_health_lost = 2.0;
        s.stress_half_life_minutes = 60.0;
        let mut n = Needs::new(&cat, 1.0, Minutes(0));
        n.advance(&cat, &s, Minutes(600), false);
        assert!(near(n.stress, 0.0), "no health lost, no stress");
        n.fill[WATER] = 0.0;
        n.advance(&cat, &s, Minutes(660), false);
        // One hour without water costs 0.5 / 24 health.
        assert!(near(n.stress, 2.0 * 0.5 / 24.0));
        n.fill[WATER] = 1.0;
        let before = n.stress;
        n.advance(&cat, &s, Minutes(720), false);
        assert!(near(n.stress, before / 2.0));
    }

    #[test]
    fn death_and_its_cause() {
        let (cat, s) = (catalogue(), settings());
        let mut n = Needs::new(&cat, 0.0, Minutes(0));
        n.advance(&cat, &s, Minutes(3 * 1440), false);
        assert!(n.is_dead());
        assert_eq!(n.first_empty(&cat), Some(crate::units::NeedId(0)));
    }
}
