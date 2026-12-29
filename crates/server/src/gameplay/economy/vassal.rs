use super::wire_building;

pub(super) fn wire_vassal(v: aoe_simulation::VassalStatus) -> aoe_protocol::VassalReport {
    let jobs = |jobs: aoe_simulation::VassalJobs| aoe_protocol::VassalJobs {
        count: jobs.count,
        recent: jobs.recent.map(|job| {
            job.filter(|job| job.tile.checked().is_ok())
                .map(|job| aoe_protocol::VassalJob {
                    kind: wire_building(job.kind),
                    tile: job.tile,
                })
        }),
    };
    aoe_protocol::VassalReport {
        military: v.military,
        developed: v.developed,
        alert: v.alert,
        next: v.next.map(wire_building),
        wait: v.wait as u8,
        completed: v.completed,
        total: v.total,
        responding: v.responding,
        settings: v.settings.percentages(),
        effects: aoe_protocol::VassalEffects {
            fortifications: v.effects.fortifications,
            ring_radius: v.effects.ring_radius,
            road_tiles_left: v.effects.road_tiles_left,
            surveying_roads: v.effects.surveying_roads,
            builders: v.effects.builders,
            builder_limit: v.effects.builder_limit,
            foundation_limit: v.effects.foundation_limit,
        },
        current: jobs(v.current),
        planned: jobs(v.planned),
        finished: jobs(v.finished),
        squads: v
            .squads
            .map(|squad| [squad.holding, squad.moving, squad.attacking]),
    }
}

pub(super) fn field_heroes(
    world: &aoe_simulation::GameWorld,
    viewer: aoe_core::PlayerId,
) -> Vec<aoe_protocol::FieldHero> {
    let mut heroes: Vec<_> = world
        .abbot_cards(viewer)
        .into_iter()
        .map(|(id, card)| aoe_protocol::FieldHero {
            id,
            card: aoe_protocol::HeroCard::Abbot(wire_abbot(card)),
        })
        .collect();
    heroes.extend(world.ranger_cards(viewer).into_iter().map(|(id, card)| {
        aoe_protocol::FieldHero {
            id,
            card: aoe_protocol::HeroCard::Ranger(wire_ranger(card)),
        }
    }));
    heroes.sort_by_key(|hero| hero.id);
    aoe_protocol::limited_heroes(heroes)
}

fn wire_ranger(r: aoe_simulation::RangerStatus) -> aoe_protocol::RangerStatus {
    use aoe_protocol::RangerIntent as I;
    use aoe_simulation::RangerGoal as G;
    aoe_protocol::RangerStatus {
        spies: r.spies,
        watches: r.watches,
        crew: r.crew,
        sighted: r.sighted,
        last_sighting: r.last_sighting,
        held_by_king: r.held_by_king,
        intent: r.goal.map(|goal| match goal {
            G::Sweep(at) => I::Sweep(at),
            G::Watch(at) => I::Watch(at),
        }),
    }
}

fn wire_abbot(a: aoe_simulation::AbbotStatus) -> aoe_protocol::AbbotStatus {
    use aoe_protocol::AbbotIntent as I;
    use aoe_simulation::AbbotGoal as G;
    aoe_protocol::AbbotStatus {
        crew: a.crew,
        carrying: a.carrying,
        held_by_king: a.held_by_king,
        intent: a.goal.map(|goal| match goal {
            G::Captain(captain) => I::AttachCaptain(captain),
            G::Town(at) => I::AttachTown(at),
            G::Relics => I::CollectRelics,
        }),
    }
}

pub(super) fn wire_governor(g: aoe_simulation::GovernorStatus) -> aoe_protocol::GovernorReport {
    use aoe_protocol::GovernorIntent as I;
    use aoe_simulation::GovernorGoal as G;
    aoe_protocol::GovernorReport {
        province: g.province,
        stewards: g.stewards,
        vassals: g.vassals,
        held_by_king: g.held_by_king,
        capacity: g.capacity,
        towns: g.towns,
        castle: g.castle,
        income: g.income,
        stops: g.stops,
        intent: g.intent.map(|(goal, at)| match goal {
            G::Focus(weights) => I::Focus(weights),
            G::FoundTown { .. } => I::FoundTown(at),
            G::TrainSteward => I::TrainSteward(at),
        }),
    }
}
