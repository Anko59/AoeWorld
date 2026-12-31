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

/// What stands around the town, for the report of a failure.
fn report(w: &GameWorld, town: EntityId, army: &[EntityId], second: u32) -> String {
    let Some(site) = w.building(town) else {
        return format!("{second}s: town razed\n");
    };
    let near = |x: i32, y: i32| {
        let (min, max) = (site.footprint.min, site.footprint.max);
        let dx = x - x.clamp(min.x, max.x - 1);
        let dy = y - y.clamp(min.y, max.y - 1);
        dx * dx + dy * dy <= 100
    };
    let mut line = format!(
        "{second}s: owner {} hp {} occupation {:?}",
        site.player.0,
        site.hp,
        w.occupation(town)
    );
    let living: Vec<_> = army.iter().filter_map(|&id| w.unit(id)).collect();
    let close = living
        .iter()
        .filter(|u| near(u.position.tile_floor().x, u.position.tile_floor().y))
        .count();
    let ordered = living
        .iter()
        .filter(|u| u.attack_target == Some(town))
        .count();
    let _ = write!(
        line,
        " army {} near {close} ordered {ordered} defenders",
        living.len()
    );
    for u in w.units() {
        let tile = u.position.tile_floor();
        if u.player == OWNER && near(tile.x, tile.y) && w.soldier(&u) {
            let _ = write!(line, " {:?}", u.kind);
        }
    }
    line.push('\n');
    line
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
                seen.push_str(&report(&w, town, &army, second));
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
            "watched {watched}\n{seen}"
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
