//! Twenty soldiers sent by attack order against a town at its last health, its
//! King inside, among the villages of a real start: watched and unwatched.
use super::at;
use crate::{BuildingKind, GameWorld, HumanView, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig};
use std::fmt::Write as _;

const OWNER: PlayerId = PlayerId(0);
const ATTACKER: PlayerId = PlayerId(1);

fn town_under_attack(watched: bool) -> (GameWorld, EntityId, Vec<EntityId>) {
    let config = WorldConfig::new(384, 384, Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    for (player, x) in [(0, 192), (1, 132), (2, 252)] {
        w.initialize_village(PlayerId(player), TileCoord::new(x, 192))
            .unwrap();
    }
    w.set_human_seats(&[PlayerId(3)]);
    let everything = TileRect::from_xywh(0, 0, 384, 384);
    let view = HumanView {
        player: HumanView::SEES_ALL,
        region: everything,
        unit_zoom: true,
    };
    let views = if watched { vec![view] } else { Vec::new() };
    w.set_human_views(&views);
    let town = w
        .player_buildings_of(OWNER, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let door = w.building(town).unwrap().footprint.min;
    // The village starts with its King seated; the court adds a Steward.
    let steward = w
        .spawn_kind(OWNER, UnitKind::Steward, at(door.x - 1, door.y + 1))
        .unwrap();
    w.issue_garrison(OWNER, steward, town).unwrap();
    w.advance();
    let kinds = [UnitKind::ManAtArms, UnitKind::Archer, UnitKind::Knight];
    let mut army = Vec::new();
    for (x, y) in (-10..10).flat_map(|y| (-8..8).map(move |x| (x, y))) {
        if army.len() < 20 {
            let kind = kinds[army.len() % kinds.len()];
            army.extend(w.spawn_kind(ATTACKER, kind, at(166 + x, 201 + y)));
        }
    }
    w.building_mut(town).unwrap().hp = 1;
    w.watch_seat(town);
    (w, town, army)
}

/// Everything about the town and its besiegers, on the one line a failure
/// prints: a CI round is long.
fn report(w: &GameWorld, town: EntityId, army: &[EntityId], second: u32) -> String {
    let Some(site) = w.building(town) else {
        return format!("[{second}s razed]");
    };
    let foot = site.footprint;
    let away = |x: i32, y: i32| {
        (foot.min.x - x)
            .max(x - foot.max.x + 1)
            .max(foot.min.y - y)
            .max(y - foot.max.y + 1)
    };
    let living: Vec<_> = army.iter().filter_map(|&id| w.unit(id)).collect();
    let gaps: Vec<_> = living
        .iter()
        .map(|u| {
            let at = u.position.tile_floor();
            away(at.x, at.y)
        })
        .collect();
    let count = |test: &dyn Fn(&crate::GameUnit) -> bool| living.iter().filter(|u| test(u)).count();
    let mut line = format!(
        "[{second}s owner {} hp {} at {},{}..{},{} occ {:?} {:?} army {} gap {:?}..{:?} \
         ordered {} moving {} held {}",
        site.player.0,
        site.hp,
        foot.min.x,
        foot.min.y,
        foot.max.x,
        foot.max.y,
        w.occupation(town),
        w.diplomacy.conquests.sieges.get(&town),
        living.len(),
        gaps.iter().min(),
        gaps.iter().max(),
        count(&|u| u.attack_target == Some(town)),
        count(&|u| u.moving || u.planning),
        count(&|u| w.is_held(u.id)),
    );
    for u in living.iter().take(4) {
        let at = u.position.tile_floor();
        let _ = write!(
            line,
            " ({} {:?} {},{} {:?} on {:?} held {})",
            u.id.0,
            u.kind,
            at.x,
            at.y,
            u.task,
            u.attack_target,
            w.is_held(u.id)
        );
    }
    for u in w
        .units
        .iter()
        .map(|u| &u.state)
        .filter(|u| u.player == OWNER && u.hp > 0)
    {
        let at = u.position.tile_floor();
        if away(at.x, at.y) <= 14 {
            let _ = write!(
                line,
                " def {} {:?} {:?} on {:?} gap {} hp {}",
                u.id.0,
                u.kind,
                u.task,
                u.attack_target,
                away(at.x, at.y),
                u.hp
            );
        }
    }
    line.push(']');
    line
}

/// The test log cuts long lines.
pub(super) fn wrapped(text: &str) -> String {
    let marks: Vec<_> = text.chars().collect();
    let lines: Vec<String> = marks.chunks(160).map(|c| c.iter().collect()).collect();
    lines.join("\n")
}

#[test]
fn an_attack_order_on_a_ruin_with_its_king_inside_takes_it() {
    for watched in [true, false] {
        let (mut w, town, army) = town_under_attack(watched);
        let goal = at(190, 196);
        let mut pending = Vec::new();
        for &id in &army {
            if w.issue_attack(ATTACKER, id, town).is_err() {
                pending.push(id);
                w.issue_attack_move(id, goal).unwrap();
            }
        }
        let mut seen = String::new();
        for second in 0..240 {
            if second % 5 == 0 {
                pending.retain(|&id| w.issue_attack(ATTACKER, id, town).is_err());
                if second <= 60 || second % 20 == 0 {
                    seen.push_str(&report(&w, town, &army, second));
                }
            }
            for _ in 0..w.config.tick_hz {
                w.advance();
            }
            if w.building(town).is_none_or(|b| b.player != OWNER) {
                seen.push_str(&report(&w, town, &army, second + 1));
                break;
            }
        }
        assert_eq!(
            w.building(town).map(|b| b.player),
            Some(ATTACKER),
            "watched {watched}\n{}",
            wrapped(&seen)
        );
    }
}

/// Off screen an army is played as a battle, its men standing where they
/// joined it. One that joined from beyond reach of the town walks up first.
#[test]
fn an_unwatched_army_across_open_ground_takes_it() {
    let (mut w, town) = super::siege::scene();
    w.set_human_seats(&[PlayerId(3)]);
    w.set_human_views(&[]);
    let low = w.building(town).unwrap().max_hp / 2;
    super::siege::set_hp(&mut w, town, low);
    let mut army = Vec::new();
    for n in 0..8 {
        army.push(w.spawn_militia(ATTACKER, at(100, 117 + n)).unwrap());
    }
    for id in army {
        w.issue_attack_move(id, at(118, 121)).unwrap();
    }
    super::siege::seconds(&mut w, 90);
    assert_eq!(w.building(town).map(|b| b.player), Some(ATTACKER));
}
