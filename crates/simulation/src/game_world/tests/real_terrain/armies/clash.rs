//! Two mixed armies meeting in the cramped town: soldiers with an enemy
//! soldier in reach fight it, and nobody razes houses while the defenders
//! stand in the next alley (roadmap 12-03 item 15). Measured per unit and tick.
use super::cramped::{ARMY, Ground, alley_tiles, scene, tile};
use super::*;

#[derive(Debug, Default)]
struct Clash {
    /// Unit-ticks with an enemy soldier in reach, and those spent attacking.
    in_reach: u64,
    attacking: u64,
    /// Soldiers killed, of both armies.
    killed: usize,
    /// Unit-ticks spent attacking a house.
    razing: u64,
    houses_razed: usize,
}

/// Distance in subunits within which a soldier of `kind` can hit: its range
/// plus the contact slack of two bodies.
fn reach(kind: UnitKind) -> i64 {
    let tile = i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
    (i64::from(crate::unit_combat(kind).range) + 1) * tile + tile / 2
}

/// `count` attackers attack-move into `count` defenders standing in the
/// alleys of the town, for `ticks`.
fn clash(count: usize, ticks: u64) -> Clash {
    let mut f = scene(Ground::Cramped, PlayerId(1));
    f.world.set_fog_disabled(true);
    let (ox, oy) = Ground::Cramped.origin();
    let houses = f
        .world
        .buildings()
        .filter(|b| b.player == PlayerId(1))
        .count();
    let defenders = alley_tiles(Ground::Cramped, count)
        .into_iter()
        .enumerate()
        .map(|(n, (x, y))| {
            let kind = ARMY[n % 4];
            f.world.spawn_kind(PlayerId(1), kind, tile(x, y)).unwrap()
        })
        .collect::<Vec<_>>();
    let attackers = (0..count as i32)
        .map(|n| {
            let (x, y) = (ox - 36 + n % 6, oy - 8 + n / 6 * 2);
            let kind = ARMY[n as usize % 4];
            f.world.spawn_kind(PlayerId(0), kind, tile(x, y)).unwrap()
        })
        .collect::<Vec<_>>();
    let goal = tile(ox + 20, oy);
    f.world
        .issue_player_formation_move(
            PlayerId(0),
            &attackers,
            aoe_core::Formation::Line,
            goal,
            false,
            true,
        )
        .unwrap();
    let all = attackers
        .iter()
        .chain(&defenders)
        .copied()
        .collect::<Vec<_>>();
    let mut out = Clash::default();
    for _ in 0..ticks {
        f.world.advance();
        let live = all
            .iter()
            .filter_map(|&id| f.world.unit(id))
            .filter(|u| u.hp > 0)
            .collect::<Vec<_>>();
        for u in &live {
            let range = reach(u.kind).pow(2);
            let near = live.iter().any(|o| {
                let (dx, dy) = (
                    i64::from(u.position.x - o.position.x),
                    i64::from(u.position.y - o.position.y),
                );
                o.player != u.player && dx * dx + dy * dy <= range
            });
            let razing = u
                .attack_target
                .is_some_and(|t| f.world.building(t).is_some());
            out.razing += u64::from(razing);
            if near {
                out.in_reach += 1;
                out.attacking += u64::from(u.task == UnitTask::Attacking);
            }
        }
    }
    out.killed = all
        .iter()
        .filter(|&&id| f.world.unit(id).is_none_or(|u| u.hp == 0))
        .count();
    out.houses_razed = houses
        - f.world
            .buildings()
            .filter(|b| b.player == PlayerId(1))
            .count();
    out
}

/// Before, 40 against 40 killed 14 soldiers in two minutes (80 against 80:
/// 26) while the attackers razed 4 houses and spent most of the fight hacking
/// at them: soldiers that finished a fight picked the nearest house, not the
/// enemy in the next alley. Now 33 and 40 die and no house falls.
#[test]
fn armies_in_a_cramped_town_fight_each_other_not_the_houses() {
    for (count, killed) in [(40, 28), (80, 36)] {
        let c = clash(count, 2_400);
        assert_eq!(c.houses_razed, 0, "{count}: {c:?}");
        assert_eq!(c.razing, 0, "{count}: {c:?}");
        assert!(c.killed >= killed, "{count}: {c:?}");
        // Every soldier with an enemy in reach is on the attack, not idle.
        assert!(c.attacking * 100 >= c.in_reach * 95, "{count}: {c:?}");
    }
}
