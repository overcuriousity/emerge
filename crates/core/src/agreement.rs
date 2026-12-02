//! Agreements: one mechanism and no agreement types. An agreement is a list of terms, each
//! naming a party, a duty (to do a primitive action with some parameters fixed, or to let the
//! other do one to one's things) and a schedule. The engine keeps the true record of what was
//! done and never enforces anything; agents know only what they experienced, saw or were told.

use serde::{Deserialize, Serialize};

use crate::action::{Action, ActionKind, Outcome};
use crate::brain::Observation;
use crate::data::{Catalogue, Settings};
use crate::event::EventKind;
use crate::infrastructure::Switch;
use crate::knowledge::{Fact, FactId, FactSource, What};
use crate::station::RoomId;
use crate::units::{AgentId, GoodId, Minutes, ObjectId, Qty};
use crate::world::World;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct AgreementId(pub u32);

/// An action with some of its parameters fixed. A `None` or zero field is left open.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deed {
    pub kind: ActionKind,
    pub good: Option<GoodId>,
    /// How much, summed over the actions that count; zero if no quantity is asked.
    pub qty: Qty,
    pub object: Option<ObjectId>,
    /// The room the doer is in when it does it.
    pub room: Option<RoomId>,
    /// Whom it is done to: the receiver, the target, the listener.
    pub toward: Option<AgentId>,
    /// For how long, summed; zero if no length is asked.
    pub minutes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Duty {
    Perform(Deed),
    Refrain(Deed),
    /// The owner lets the other do this to its things. It obliges nobody to act.
    Permit(Deed),
}

/// When a term falls due, in minutes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Schedule {
    Once { within: u32 },
    Every { period: u32 },
    When { term: u16 },
    On { deed: Deed },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Term {
    pub by: AgentId,
    pub duty: Duty,
    pub schedule: Schedule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Drafted,
    InForce,
    Over,
}

/// How far a term has been performed in its current period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Which period of a repeating term this is.
    pub period: u64,
    pub qty: Qty,
    pub minutes: u32,
    pub count: u32,
    /// A term due once has been settled, kept or broken.
    pub settled: bool,
    /// Periods broken in a row.
    pub broken_running: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agreement {
    pub id: AgreementId,
    /// The proposer first.
    pub parties: Vec<AgentId>,
    pub terms: Vec<Term>,
    pub status: Status,
    pub made: Minutes,
    /// When it runs out, if it does. While only drafted: how long it is to run.
    pub ends: Option<Minutes>,
    /// One per term.
    pub progress: Vec<Progress>,
}

/// What is put to a brain: these terms, from this agent, for so many days or open-ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub from: AgentId,
    pub terms: Vec<Term>,
    pub days: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Accept,
    Reject,
    Counter(Vec<Term>),
}

/// What a party still owes under a term, and by when.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Due {
    pub term: u16,
    pub deed: Deed,
    pub qty_left: Qty,
    pub minutes_left: u32,
    pub by: Minutes,
}

/// An agreement as one of its parties sees it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgreementView {
    pub id: AgreementId,
    pub with: AgentId,
    pub terms: Vec<Term>,
    pub made: Minutes,
    pub ends: Option<Minutes>,
    /// What the observer itself still owes.
    pub due: Vec<Due>,
}

/// A quantity no term may exceed. A numerical guard against overflow, not a tuning value.
const MOST: Qty = Qty(u64::MAX / 1_000_000);

/// Which parameters a kind of action has: a good, an object, a room, a person. This says what the
/// action physically takes, for every kind alike; it says nothing of what anyone wants.
fn parameters(kind: ActionKind) -> (bool, bool, bool, bool) {
    match kind {
        ActionKind::Gather | ActionKind::Craft | ActionKind::Rest | ActionKind::Wait => (false, false, false, false),
        ActionKind::Consume => (true, false, false, false),
        ActionKind::Move | ActionKind::Observe => (false, false, true, false),
        ActionKind::GatherFrom | ActionKind::Put | ActionKind::Take => (true, true, false, false),
        ActionKind::RestAt | ActionKind::Operate | ActionKind::Repair | ActionKind::Relieve => (false, true, false, false),
        ActionKind::Give => (true, false, false, true),
        ActionKind::Attack | ActionKind::Talk | ActionKind::Agree => (false, false, false, true),
    }
}

/// The good, the object and the person an action names, if it names one.
fn names(action: &Action) -> (Option<GoodId>, Option<ObjectId>, Option<AgentId>) {
    match *action {
        Action::Consume { good } => (Some(good), None, None),
        Action::GatherFrom { object, good } => (Some(good), Some(object), None),
        Action::Put { good, into } => (Some(good), into, None),
        Action::Take { good, from } => (Some(good), from, None),
        Action::RestAt { object, .. } | Action::Repair { object } => (None, Some(object), None),
        Action::Relieve { at } => (None, at, None),
        Action::Operate { switch: Switch::Object(object), .. } => (None, Some(object), None),
        Action::Give { to, good, .. } => (Some(good), None, Some(to)),
        Action::Attack { target } => (None, None, Some(target)),
        Action::Talk { to, .. } => (None, None, Some(to)),
        Action::Agree { with, .. } => (None, None, Some(with)),
        Action::Gather { .. } | Action::Craft { .. } | Action::Rest { .. } | Action::Wait { .. } | Action::Move { .. } | Action::Observe { .. } | Action::Operate { .. } => (None, None, None),
    }
}

impl Deed {
    /// A deed of this kind with everything left open.
    pub fn of(kind: ActionKind) -> Deed {
        Deed { kind, good: None, qty: Qty::ZERO, object: None, room: None, toward: None, minutes: 0 }
    }

    /// Whether the finished action is this deed: same kind, and every fixed field equal to the
    /// action's (`room` is the actor's room; `toward` is the receiver, target or listener).
    pub fn covers(&self, actor: AgentId, action: &Action, w: &World) -> bool {
        if action.kind() != self.kind {
            return false;
        }
        let (good, object, person) = names(action);
        self.good.is_none_or(|g| good == Some(g))
            && self.object.is_none_or(|o| object == Some(o))
            && self.toward.is_none_or(|p| person == Some(p))
            && self.room.is_none_or(|r| w.agents.get(actor.index()).and_then(|a| a.room) == Some(r))
    }

    /// The action that would do it now, for an actor who sees `obs`; `left` is what remains owed.
    /// None for a deed that cannot be turned into one action from what the actor sees.
    pub fn as_action(&self, obs: &Observation, left: &Due, s: &Settings) -> Option<Action> {
        let handful = Qty::from_f64(s.handle_units);
        let rest = *s.rest_options_minutes.first()?;
        Some(match self.kind {
            ActionKind::Give => {
                let good = self.good?;
                let held = *obs.holdings.get(good.index())?;
                let qty = if left.qty_left > Qty::ZERO { left.qty_left.min(held) } else { held.min(handful) };
                Action::Give { to: self.toward?, good, qty }
            }
            ActionKind::Consume => Action::Consume { good: self.good? },
            ActionKind::GatherFrom => Action::GatherFrom { object: self.object?, good: self.good? },
            ActionKind::Put => Action::Put { good: self.good?, into: Some(self.object?) },
            ActionKind::Take => Action::Take { good: self.good?, from: Some(self.object?) },
            ActionKind::RestAt => Action::RestAt { object: self.object?, minutes: rest },
            ActionKind::Rest => Action::Rest { minutes: rest },
            ActionKind::Wait => Action::Wait { minutes: s.wait_minutes },
            ActionKind::Repair => Action::Repair { object: self.object? },
            ActionKind::Relieve => Action::Relieve { at: Some(self.object?) },
            ActionKind::Operate => {
                let object = self.object?;
                let on = obs.objects.iter().find(|v| v.id == object)?.on;
                Action::Operate { switch: Switch::Object(object), on: !on }
            }
            ActionKind::Attack => Action::Attack { target: self.toward? },
            ActionKind::Observe => Action::Observe { minutes: *s.observe_options_minutes.first()? },
            ActionKind::Talk => {
                let to = self.toward?;
                Action::Talk { to, fact: crate::action::tellable(&obs.facts, to, 1).next()? }
            }
            ActionKind::Gather | ActionKind::Craft | ActionKind::Move | ActionKind::Agree => return None,
        })
    }
}

/// Every deed either of the two could be asked for, as the proposer sees things: for each party
/// as doer and the other as counterpart, for every kind of action in declaration order, one deed
/// per value of each parameter that kind has. A good: every good of the catalogue. An object:
/// every object in view (the good, if the kind has one too, left open). A person: the
/// counterpart. A room: the proposer's room. Quantities and lengths are left open. The uniform
/// generator of spec section 9: no kind, good or object is treated differently.
pub fn deeds(obs: &Observation, with: AgentId, cat: &Catalogue) -> Vec<(AgentId, Deed)> {
    let mut out = Vec::new();
    for (doer, other) in [(obs.agent, with), (with, obs.agent)] {
        for kind in ActionKind::ALL {
            let (good, object, room, person) = parameters(kind);
            let base = Deed { room: if room { obs.room } else { None }, toward: person.then_some(other), ..Deed::of(kind) };
            if object {
                out.extend(obs.objects.iter().map(|v| (doer, Deed { object: Some(v.id), ..base })));
            } else if good {
                out.extend((0..cat.goods.len()).map(|g| (doer, Deed { good: Some(GoodId(g as u16)), ..base })));
            } else {
                out.push((doer, base));
            }
        }
    }
    out
}

/// Whether these terms can be proposed by `from` to `with` now: 1 to `max_terms` of them; two
/// different living agents in one room; every term by one of the two; every ID exists; every
/// deadline and period at least a minute; no refrain and no condition while those are switched off.
pub fn valid(w: &World, from: AgentId, with: AgentId, terms: &[Term]) -> bool {
    let s = &w.settings;
    if terms.is_empty() || terms.len() > s.max_terms || !w.together(from, with) {
        return false;
    }
    let deed_ok = |d: &Deed| {
        d.good.is_none_or(|g| g.index() < w.catalogue.goods.len())
            && d.object.is_none_or(|o| o.index() < w.objects.len())
            && d.room.is_none_or(|r| r.index() < w.station.rooms.len())
            && d.toward.is_none_or(|p| p.index() < w.agents.len())
            && d.qty <= MOST
    };
    terms.iter().all(|t| {
        let duty_ok = match &t.duty {
            Duty::Perform(d) | Duty::Permit(d) => deed_ok(d),
            Duty::Refrain(d) => s.terms_refrain && deed_ok(d),
        };
        let schedule_ok = match &t.schedule {
            Schedule::Once { within } => *within >= 1,
            Schedule::Every { period } => *period >= 1,
            Schedule::When { term } => s.terms_conditional && (*term as usize) < terms.len(),
            Schedule::On { deed } => s.terms_conditional && deed_ok(deed),
        };
        (t.by == from || t.by == with) && duty_ok && schedule_ok
    })
}

impl Agreement {
    pub fn other(&self, a: AgentId) -> Option<AgentId> {
        self.parties.iter().copied().find(|p| *p != a)
    }

    /// Whether the term's measure is met in its current period.
    fn met(&self, t: usize) -> bool {
        let Duty::Perform(deed) = &self.terms[t].duty else { return false };
        let p = &self.progress[t];
        if deed.qty > Qty::ZERO {
            p.qty >= deed.qty
        } else if deed.minutes > 0 {
            p.minutes >= deed.minutes
        } else {
            p.count >= 1
        }
    }

    /// When the term's current period ends; none for a term that is never settled.
    fn falls_due(&self, t: usize) -> Option<Minutes> {
        if !matches!(self.terms[t].duty, Duty::Perform(_)) {
            return None;
        }
        match self.terms[t].schedule {
            Schedule::Once { within } => (!self.progress[t].settled).then(|| Minutes(self.made.0.saturating_add(within as u64))),
            Schedule::Every { period } => Some(Minutes(self.made.0.saturating_add((self.progress[t].period.saturating_add(1)).saturating_mul(period as u64)))),
            Schedule::When { .. } | Schedule::On { .. } => None,
        }
    }

    /// What `a` still owes under it now.
    pub fn due(&self, a: AgentId) -> Vec<Due> {
        let mut out = Vec::new();
        for (t, term) in self.terms.iter().enumerate() {
            let (Duty::Perform(deed), Some(by)) = (&term.duty, self.falls_due(t)) else { continue };
            if term.by != a || self.met(t) {
                continue;
            }
            let p = &self.progress[t];
            out.push(Due { term: t as u16, deed: *deed, qty_left: deed.qty.saturating_sub(p.qty), minutes_left: deed.minutes.saturating_sub(p.minutes), by });
        }
        out
    }
}

impl World {
    /// Records proposed terms as a draft. `days`, if given, is how long the agreement is to run.
    pub fn draft(&mut self, from: AgentId, with: AgentId, terms: Vec<Term>, days: Option<u32>) -> AgreementId {
        let id = AgreementId(self.agreements.len() as u32);
        let progress = vec![Progress::default(); terms.len()];
        let ends = days.map(|d| Minutes(d as u64 * crate::units::DAY));
        self.agreements.push(Agreement { id, parties: vec![from, with], terms, status: Status::Drafted, made: self.now, ends, progress });
        id
    }

    /// Puts a drafted agreement in force from `now`, with these terms.
    pub fn enforce(&mut self, id: AgreementId, terms: Vec<Term>, now: Minutes) {
        let Some(a) = self.agreements.get_mut(id.0 as usize) else { return };
        a.progress = vec![Progress::default(); terms.len()];
        a.terms = terms;
        a.status = Status::InForce;
        a.made = now;
        a.ends = a.ends.map(|length| Minutes(now.0.saturating_add(length.0)));
        if let Err(at) = self.in_force.binary_search(&id) {
            self.in_force.insert(at, id);
        }
    }

    /// An agreement is over, however it came to that.
    pub fn close(&mut self, id: AgreementId) {
        if let Some(a) = self.agreements.get_mut(id.0 as usize) {
            a.status = Status::Over;
        }
        self.in_force.retain(|x| *x != id);
    }

    pub fn agreement(&self, id: AgreementId) -> Option<&Agreement> {
        self.agreements.get(id.0 as usize)
    }

    /// The agent's own agreements in force as it sees them, oldest first: every one under which it
    /// owes something, and besides them the newest, up to `agreements_shown` in all (more, if it
    /// owes under more than that: what one owes does not drop out of sight for being old).
    pub fn agreements_of(&self, a: AgentId) -> Vec<AgreementView> {
        let mine: Vec<(&Agreement, Vec<Due>)> = self.in_force.iter().filter_map(|id| self.agreement(*id)).filter(|x| x.parties.contains(&a)).map(|x| (x, x.due(a))).collect();
        let owing = mine.iter().filter(|(_, due)| !due.is_empty()).count();
        // Of those under which nothing is owed, the newest that still fit.
        let mut others = self.settings.agreements_shown.saturating_sub(owing);
        let mut shown = vec![false; mine.len()];
        for (i, (_, due)) in mine.iter().enumerate().rev() {
            if !due.is_empty() {
                shown[i] = true;
            } else if others > 0 {
                shown[i] = true;
                others -= 1;
            }
        }
        mine.into_iter()
            .zip(shown)
            .filter(|(_, keep)| *keep)
            .filter_map(|((x, due), _)| Some(AgreementView { id: x.id, with: x.other(a)?, terms: x.terms.clone(), made: x.made, ends: x.ends, due }))
            .collect()
    }

    fn new_fact(&mut self) -> FactId {
        let id = FactId(self.next_fact);
        self.next_fact = self.next_fact.wrapping_add(1);
        id
    }
}

/// Credits a finished action to every duty of the actor that it covers. Called for each
/// `Finished`; an action that failed or was cut short counts for nothing.
pub fn book(w: &mut World, actor: AgentId, action: &Action, outcome: &Outcome) {
    if matches!(outcome, Outcome::Failed | Outcome::Cut) || w.in_force.is_empty() {
        return;
    }
    let qty = match outcome {
        Outcome::Got { qty, .. } | Outcome::Left { qty, .. } => *qty,
        _ => Qty::ZERO,
    };
    let minutes = match *action {
        Action::Rest { minutes } | Action::Wait { minutes } | Action::RestAt { minutes, .. } | Action::Observe { minutes } => minutes,
        _ => crate::action::duration(w, action).0.min(u32::MAX as u64) as u32,
    };
    let mut credited: Vec<(usize, usize)> = Vec::new();
    for id in &w.in_force {
        let Some(a) = w.agreements.get(id.0 as usize) else { continue };
        if !a.parties.contains(&actor) {
            continue;
        }
        for (t, term) in a.terms.iter().enumerate() {
            if let Duty::Perform(deed) = &term.duty
                && term.by == actor
                && !a.progress[t].settled
                && deed.covers(actor, action, w)
            {
                credited.push((id.0 as usize, t));
            }
        }
    }
    for (a, t) in credited {
        let p = &mut w.agreements[a].progress[t];
        p.qty = p.qty.saturating_add(qty);
        p.minutes = p.minutes.saturating_add(minutes);
        p.count = p.count.saturating_add(1);
    }
}

/// Settles what has fallen due by `now`. Called at every infrastructure tick, before the machines.
/// A term due once is kept as soon as its measure is met and broken once its time is up; a
/// repeating term is kept or broken at the end of each period. An agreement is over when a party
/// is dead, when its time is up, when everything due once is settled and nothing repeats, or when
/// a term was broken `lapse_after_breaks` periods running. The event's agent is the term's `by`.
pub fn settle(w: &mut World, now: Minutes) -> Vec<(AgentId, EventKind)> {
    let mut events = Vec::new();
    for id in w.in_force.clone() {
        let Some(mut a) = w.agreement(id).cloned() else { continue };
        let first = a.parties.first().copied().unwrap_or(AgentId(0));
        let dead = a.parties.iter().any(|p| !w.agents.get(p.index()).is_some_and(|x| x.alive));
        if dead || a.ends.is_some_and(|end| now >= end) {
            w.close(id);
            events.push((first, EventKind::Ended { agreement: id, by: None }));
            continue;
        }
        let mut told: Vec<(AgentId, What)> = Vec::new();
        let mut lapsed = false;
        for t in 0..a.terms.len() {
            let term = a.terms[t];
            let Duty::Perform(deed) = term.duty else { continue };
            // A duty that names a thing that no longer works cannot be met.
            let works = deed.object.is_none_or(|o| w.objects.get(o.index()).is_some_and(|x| x.condition > 0.0));
            let mut verdicts: Vec<bool> = Vec::new();
            match term.schedule {
                Schedule::Once { .. } => {
                    if let Some(by) = a.falls_due(t) {
                        if a.met(t) && works {
                            verdicts.push(true);
                        } else if now >= by {
                            verdicts.push(false);
                        }
                        a.progress[t].settled = !verdicts.is_empty();
                    }
                }
                Schedule::Every { .. } => {
                    while a.falls_due(t).is_some_and(|by| now >= by) && !lapsed {
                        let kept = a.met(t) && works;
                        verdicts.push(kept);
                        let p = &mut a.progress[t];
                        *p = Progress { period: p.period + 1, broken_running: if kept { 0 } else { p.broken_running + 1 }, ..Progress::default() };
                        lapsed = p.broken_running >= w.settings.lapse_after_breaks.max(1);
                    }
                }
                Schedule::When { .. } | Schedule::On { .. } => {}
            }
            for kept in verdicts {
                let (event, what) = if kept {
                    (EventKind::Kept { agreement: id, term: t as u16 }, What::Kept { agreement: id, by: term.by, term: t as u16 })
                } else {
                    (EventKind::Broke { agreement: id, term: t as u16 }, What::Broke { agreement: id, by: term.by, term: t as u16 })
                };
                events.push((term.by, event));
                // The other party knows what it did or did not receive, and nothing else.
                if let Some(other) = a.other(term.by).filter(|other| deed.toward == Some(*other)) {
                    told.push((other, what));
                }
            }
        }
        let all_once = a.terms.iter().all(|t| matches!((t.duty, t.schedule), (Duty::Perform(_), Schedule::Once { .. })));
        let done = all_once && a.progress.iter().all(|p| p.settled);
        w.agreements[id.0 as usize] = a;
        for (who, what) in told {
            let fact = Fact { id: w.new_fact(), at: now, source: FactSource::Own, detail: true, what };
            w.learn(who, fact);
        }
        if lapsed || done {
            w.close(id);
            events.push((first, EventKind::Ended { agreement: id, by: None }));
        }
    }
    events
}
