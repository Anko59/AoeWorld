use super::super::{economy::wire_kind, preparation::Request};
use super::*;
use PendingAction as A;
use aoe_protocol::GovernorCommand;

pub(super) fn hold(action: &A, held: &mut std::collections::BTreeSet<EntityId>) {
    let ids = match action {
        A::Each(actions) => {
            for a in actions {
                hold(a, held);
            }
            return;
        }
        A::Governor {
            governor_id,
            command: GovernorCommand::Release,
        } => {
            held.remove(governor_id);
            return;
        }
        A::Governor { governor_id, .. } => std::slice::from_ref(governor_id),
        A::Abbot {
            abbot_id,
            command: aoe_protocol::AbbotCommand::Release,
        } => {
            held.remove(abbot_id);
            return;
        }
        A::Ranger {
            ranger_id,
            command: aoe_protocol::RangerCommand::Release,
        } => {
            held.remove(ranger_id);
            return;
        }
        A::Abbot { abbot_id, .. } => std::slice::from_ref(abbot_id),
        A::Ranger { ranger_id, .. } => std::slice::from_ref(ranger_id),
        A::MoveSelection(m) => &m.unit_ids[..],
        A::Formation { unit_ids, .. }
        | A::StopSelection(unit_ids)
        | A::AttackSelection {
            entity_ids: unit_ids,
            ..
        }
        | A::PatrolSelection(unit_ids, _) => unit_ids,
        A::Move { entity_id, .. }
        | A::Attack { entity_id, .. }
        | A::Stop { entity_id }
        | A::GeneralMoveAlone { entity_id, .. }
        | A::GeneralTraining { entity_id, .. }
        | A::GeneralMix { entity_id, .. }
        | A::Patrol(entity_id, _) => std::slice::from_ref(entity_id),
        _ => return,
    };
    for &id in ids {
        held.insert(id);
    }
}

struct Plan {
    actor: EntityId,
    action: A,
    cost: [u32; 4],
}
fn price(s: aoe_simulation::Stockpile) -> [u32; 4] {
    [s.food, s.wood, s.gold, s.stone]
}

fn plan(
    w: &GameWorld,
    p: PlayerId,
    role: &str,
    c: &Call,
    places: &[view::Place],
) -> Result<Plan, &'static str> {
    let named = |name: &str| places.iter().find(|r| r.name == name);
    let at = || {
        named(&c.place)
            .map(|r| r.at)
            .or_else(|| {
                w.hierarchy_alerts(p)?
                    .iter()
                    .find(|a| format!("Report {}", a.id) == c.place)
                    .map(|a| a.place.tile)
            })
            .ok_or("unknown destination")
    };
    let actor = || {
        named(&c.actor)
            .map(|r| r.id)
            .ok_or("unknown officer or building")
    };
    let mut cost = [0; 4];
    let (id, action) = match (role, c.tool.as_str()) {
        ("Marshal", "march" | "attack" | "defend" | "retreat" | "siege" | "hold")
        | ("Chancellor", "send_pioneer") => {
            let id = actor()?;
            let kind = if role == "Marshal" {
                U::General
            } else {
                U::Pioneer
            };
            if !w.unit(id).is_some_and(|u| u.player == p && u.kind == kind) {
                return Err("wrong officer");
            }
            if c.tool == "hold" {
                (id, A::Stop { entity_id: id })
            } else {
                let destination =
                    WorldPosition::from_tile_center(at()?).map_err(|_| "invalid destination")?;
                (
                    id,
                    A::Move {
                        entity_id: id,
                        destination,
                        queued: false,
                        attack_move: matches!(c.tool.as_str(), "attack" | "defend" | "siege"),
                    },
                )
            }
        }
        ("Marshal", "recruit" | "raise_general") => {
            let id = actor()?;
            let kind = if c.tool == "raise_general" {
                U::General
            } else {
                match c.item.as_str() {
                    "Militia" => U::Militia,
                    "Archer" => U::Archer,
                    _ => return Err("choose Militia or Archer"),
                }
            };
            let s = w
                .player_unit_training(p, kind)
                .ok_or("training unavailable")?
                .cost;
            cost = [s.food, s.wood, s.gold, s.stone];
            (
                id,
                A::Train {
                    building_id: id,
                    kind: wire_kind(kind),
                },
            )
        }
        ("Chancellor", "governor_focus" | "found_town") => {
            let id = actor()?;
            w.governor_card(id).ok_or("Governor not seated")?;
            let command = if c.tool == "found_town" {
                cost = price(B::TownCenter.rules().cost);
                GovernorCommand::FoundTown { near: at()? }
            } else {
                GovernorCommand::Focus { weights: c.weights }
            };
            (
                id,
                A::Governor {
                    governor_id: id,
                    command,
                },
            )
        }
        ("Spymaster", "outpost")
        | ("HighChaplain", "monastery")
        | ("Chancellor", "build" | "fortify" | "road") => {
            let kind = match (c.tool.as_str(), c.item.as_str()) {
                ("outpost", _) => B::Outpost,
                ("monastery", _) => B::Monastery,
                ("fortify", _) => B::PalisadeWall,
                ("road", _) => B::Road,
                ("build", "House") => B::House,
                ("build", "Farm") => B::Farm,
                _ => return Err("choose House or Farm"),
            };
            let origin = at()?;
            let id = w
                .player_units(p)
                .filter(|u| {
                    u.kind == U::Villager && u.task == aoe_simulation::UnitTask::Idle && u.hp > 0
                })
                .min_by_key(|u| {
                    let a = u.position.tile_floor();
                    a.x.abs_diff(origin.x)
                        .saturating_add(a.y.abs_diff(origin.y))
                })
                .ok_or("no idle builder")?
                .id;
            cost = price(kind.rules().cost);
            (
                id,
                A::Build {
                    builder_ids: vec![id],
                    kind: aoe_protocol::BuildingKind::CODES[kind as usize],
                    origin,
                    queued: false,
                },
            )
        }
        ("Chancellor", "research") if c.item == "Wheelbarrow" => {
            let id = actor()?;
            let tech = aoe_simulation::Tech::Wheelbarrow;
            let researched = w.player_economy(p).ok_or("no treasury")?.researched;
            let profile = w.civilisation_rules(p);
            let baseline = aoe_simulation::civilisation::Catalogue(profile)
                .technology(tech)
                .ok_or("unknown technology")?
                .cost;
            let need = profile.map_or(baseline, |rules| {
                rules.prices().research_price(tech, researched, baseline)
            });
            cost = price(aoe_simulation::diffused_price(
                need,
                w.research_diffusion_percent(p, tech),
            ));
            (
                id,
                A::Research {
                    building_id: id,
                    tech: aoe_protocol::Tech::Wheelbarrow,
                },
            )
        }
        _ => {
            let (actor, action, cost) = roles::resolve(w, p, role, c, places)?;
            return Ok(Plan {
                actor,
                action,
                cost,
            });
        }
    };
    Ok(Plan {
        actor: id,
        action,
        cost,
    })
}

fn within(share: u8, spent: [u32; 4], cost: [u32; 4], stock: [u32; 4]) -> bool {
    (0..4).all(|i| {
        cost[i] == 0
            || (u64::from(spent[i]) + u64::from(cost[i])) * 100
                <= u64::from(stock[i]) * u64::from(share)
    })
}

impl Seat {
    pub(super) fn dispatch(
        &mut self,
        game: &GameplayService,
        w: &GameWorld,
        p: PlayerId,
        role: &str,
        held: &std::collections::BTreeSet<EntityId>,
        pending: &mut Vec<IntakeOrder>,
    ) {
        let now = w.tick().0;
        if now >= self.reset {
            self.reset = now + 60 * u64::from(w.config().tick_hz);
            self.spent = [0; 4];
        }
        for order in &mut self.orders {
            if order.status == "held by the King" && !held.contains(&order.actor) {
                order.status = "queued".into();
            }
        }
        let mut work: Vec<_> = self
            .orders
            .iter_mut()
            .filter(|o| o.status == "queued")
            .collect();
        if work.is_empty() {
            return;
        }
        work.sort_by_key(|o| std::cmp::Reverse(o.call.priority));
        let places = view::roster(w, p);
        for o in work {
            // A held order discards its prepared command. Resolve its link again
            // with the same roster used to replan when released.
            let replan = o.pending.is_none() || o.call.tool == "market";
            let named = |name: &str| places.iter().find(|r| r.name == name).map(|r| r.at);
            if replan {
                o.target = named(&o.call.place)
                    .or_else(|| {
                        w.hierarchy_alerts(p)?
                            .iter()
                            .find(|a| format!("Report {}", a.id) == o.call.place)
                            .map(|a| a.place.tile)
                    })
                    .or_else(|| named(&o.call.actor));
            }
            if o.call.deadline.is_some_and(|t| t < now) {
                o.status = "refused: deadline passed".into();
                continue;
            }
            // An approval may arrive after stocks and prices changed. Recheck
            // the threshold and current debit before submitting a market trade.
            if replan {
                let plan = match plan(w, p, role, &o.call, &places) {
                    Ok(plan) => plan,
                    Err(why) => {
                        o.status = refusal(why, &o.call, &places, w, p);
                        continue;
                    }
                };
                // Two trades of the same commodity cannot share a quote. Leave
                // the later one queued until the first verdict updates stock and price.
                if let A::MarketTrade { resource, .. } = &plan.action
                    && pending.iter().any(|entry| {
                        entry.player == p
                            && matches!(
                                match &entry.command.action { A::CouncilPurchase(a) => a.as_ref(), a => a },
                                A::MarketTrade {resource:prior,..} if prior==resource
                            )
                    })
                {
                    continue;
                }
                o.actor = plan.actor;
                o.cost = plan.cost;
                let prepared = if let Some(r) = Request::new(w, &plan.action) {
                    if r.owner != p {
                        o.status = "refused: wrong owner".into();
                        continue;
                    }
                    let Ok(flags) = game.preparation.prepare(r.generator, &r.tiles) else {
                        o.status = "refused: terrain busy".into();
                        continue;
                    };
                    flags
                } else {
                    Vec::new()
                };
                o.pending = Some(QueuedCommand {
                    sequence: o.id,
                    action: plan.action,
                    prepared,
                });
            }
            if held.contains(&o.actor) {
                o.status = "held by the King".into();
                o.pending = None;
                continue;
            }
            if !o.approved
                && (o.call.tool == "tribute"
                    || !within(self.share, self.spent, o.cost, view::funds(w, p)))
            {
                o.status = "asks".into();
                continue;
            }
            if !o.pending.as_ref().is_some_and(QueuedCommand::ready) {
                continue;
            }
            let Some(mut command) = o.pending.take() else {
                continue;
            };
            for (s, c) in self.spent.iter_mut().zip(o.cost) {
                *s = s.saturating_add(c);
            }
            // The King personally authorizes a request. Automatic purchases
            // recheck live money at execution, including on replay.
            if !o.approved
                && matches!(
                    &command.action,
                    A::Governor {
                        command: GovernorCommand::FoundTown { .. },
                        ..
                    } | A::Train { .. }
                        | A::MarketTrade { .. }
                        | A::Build { .. }
                        | A::Research { .. }
                )
            {
                command.action = A::CouncilPurchase(Box::new(command.action));
            }
            o.status = "applying".into();
            pending.push(IntakeOrder {
                session_id: u64::MAX - 1,
                player: p,
                issuer: aoe_simulation::OrderIssuer::Player,
                command: command.into_pending(),
            });
        }
    }
}

pub(super) fn still_held(w: &GameWorld, p: PlayerId, id: EntityId) -> bool {
    if let Some(card) = w.ranger_status(id) {
        return card.held_by_king;
    }
    if let Some(card) = w.abbot_status(id) {
        return card.held_by_king;
    }
    if let Some(card) = w.governor_card(id) {
        return card.held_by_king;
    }
    w.unit(id).is_some_and(|u| {
        u.player == p
            && u.hp > 0
            && (u.moving
                || u.planning
                || u.attack_target.is_some()
                || u.task != aoe_simulation::UnitTask::Idle
                || w.general_status(id)
                    .is_some_and(|s| s.state != aoe_simulation::GeneralState::Idle))
    })
}

fn refusal(why: &str, c: &Call, places: &[view::Place], w: &GameWorld, p: PlayerId) -> String {
    let name = match why {
        "unknown destination" => &c.place,
        "unknown officer or building" => &c.actor,
        _ => return format!("refused: {why}"),
    };
    let reports: Vec<_> = w
        .hierarchy_alerts(p)
        .into_iter()
        .flat_map(|alerts| alerts.iter())
        .filter(|_| why == "unknown destination")
        .map(|a| format!("Report {}", a.id))
        .collect();
    let mut ranked: Vec<_> = places
        .iter()
        .map(|r| r.name.as_str())
        .chain(reports.iter().map(String::as_str))
        .map(|candidate| (distance(name, candidate), candidate))
        .collect();
    ranked.sort_unstable();
    let best = ranked.first().map(|r| r.0);
    ranked.retain(|r| Some(r.0) == best);
    let suggestions = ranked
        .into_iter()
        .map(|(_, n)| n)
        .collect::<Vec<_>>()
        .join(", ");
    if suggestions.is_empty() {
        format!("refused: {why}, no known places")
    } else {
        format!("refused: {why}. Try {suggestions}")
    }
}

// Compare against the short, server-generated name. A very long invalid input
// cannot make the correction table grow with the size of the model response.
fn distance(input: &str, known: &str) -> usize {
    let input = &input.as_bytes()[..input.len().min(128)];
    let mut row: Vec<_> = (0..=known.len()).collect();
    for (i, a) in input.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, b) in known.as_bytes().iter().enumerate() {
            let prev = row[j + 1];
            row[j + 1] = (diag + usize::from(!a.eq_ignore_ascii_case(b))).min(1 + prev.min(row[j]));
            diag = prev;
        }
    }
    row[known.len()]
}
