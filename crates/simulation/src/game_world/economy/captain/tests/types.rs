//! Only the Captain varies: no civilisation technologies, economy or team bonuses.
use super::*;
use crate::{
    DamageKind,
    civilisation::{Catalogue, CivilisationRules, NativeBrowserContent, NativeDamage},
};
use aoe_core::{CaptainType, Seed, TileCoord, WorldConfig};

/// One civilisation of each type, in the order of `CaptainType`.
const SEATS: [&str; 4] = ["Goths", "Franks", "Britons", "Mongols"];

/// The six soldiers each side brings: foot-heavy, mixed and mounted.
const LINES: [[UnitKind; 6]; 3] = {
    use UnitKind::{Archer, Knight, Militia, Spearman};
    [
        [Militia, Spearman, Militia, Spearman, Militia, Archer],
        [Archer, Knight, Militia, Spearman, Archer, Knight],
        [Knight, Knight, Knight, Knight, Knight, Knight],
    ]
};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Hit points and hundredths of a second per hit tried in place of the type's own.
type Figures = Option<(u16, u32)>;

fn world(seats: [usize; 2], figures: [Figures; 2]) -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    for (i, index) in seats.into_iter().enumerate() {
        let mut rules = CivilisationRules::new(i as u16 + 1);
        rules.set_name(SEATS[index].into());
        if let Some((hp, period)) = figures[i] {
            let mut combat = *rules.unit(UnitKind::Captain).unwrap();
            combat.hp = hp;
            combat.attack_period_centiseconds = period;
            rules.set_unit(combat);
        }
        w.set_civilisation_rules(PlayerId(i as u16), rules).unwrap();
    }
    w
}

#[test]
fn the_same_castle_card_buys_each_civilisations_own_hero() {
    let stock = Catalogue(None).unit(UnitKind::Captain).unwrap();
    let price = stock.combat.training.unwrap();
    assert_eq!(
        (price.cost.food, price.cost.gold, price.seconds),
        (800, 800, 60)
    );
    for &(civ, _, _) in aoe_core::CIV_TITLES {
        let (speciality, hero) = aoe_core::captain(civ).unwrap();
        let mut rules = CivilisationRules::new(1);
        rules.set_name(civ.into());
        let card = Catalogue(Some(&rules)).unit(UnitKind::Captain).unwrap();
        assert_eq!(card.portrait, Some(hero), "{civ}");
        assert_eq!(card.portrait, aoe_core::manager_art_unit(civ, "Captain"));
        assert_eq!(card.name, stock.name, "the civilisation's title stays");
        assert_eq!(card.dat_class, Some(speciality.dat_class()));
        assert_eq!(card.class, aoe_core::UnitClass::Officer);
        assert_eq!(card.combat.training, Some(price));
        assert_eq!(card.sites, stock.sites);
        assert_eq!(card.age, stock.age);
    }
}

#[test]
fn a_restored_captain_takes_the_counters_of_his_own_arm() {
    use CaptainType::*;
    for (i, expected) in [Infantry, Cavalry, Archer, CavalryArcher]
        .into_iter()
        .enumerate()
    {
        assert_eq!(aoe_core::captain(SEATS[i]).unwrap().0, expected);
        let mut w = world([i, 0], [None; 2]);
        let id = w
            .spawn_kind(PlayerId(0), UnitKind::Captain, at(52, 50))
            .unwrap();
        let snapshot = w.snapshot([0; 32]).unwrap();
        let mut restored = GameWorld::new(w.config).unwrap();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        let stats = restored.unit_stats(id).unwrap();
        let bytes = restored
            .native_browser_content(PlayerId(0))
            .unwrap()
            .encode();
        let roster = NativeBrowserContent::decode(&bytes).unwrap();
        let row = roster.unit(PlayerId(0), UnitKind::Captain).unwrap();
        assert_eq!(row.native_id, aoe_core::captain(SEATS[i]).unwrap().1);
        assert_eq!(row.unit_class, expected.dat_class());
        assert_eq!(row.combat, stats);
        let mounted = matches!(expected, Cavalry | CavalryArcher);
        let ranged = matches!(expected, Archer | CavalryArcher);
        assert_eq!(stats.attack_kind == DamageKind::Pierce, ranged);
        assert_eq!(stats.range > 1, ranged);
        assert_eq!(stats.speed_hundredths.unwrap() > 120, mounted);
        assert_eq!(
            restored.melee_attack_positions(&restored.unit(id).unwrap()),
            !ranged
        );
        assert!(!restored.can_auto_scout(PlayerId(0), UnitKind::Captain));
        assert_eq!(
            restored.unit_damage_bonus(UnitKind::Spearman, id),
            if mounted { 15 } else { 0 }
        );
        assert_eq!(
            restored.unit_damage_bonus(UnitKind::EliteSkirmisher, id),
            [0, 0, 4, 6][i]
        );
    }
}

#[test]
fn an_imported_weapon_hits_only_the_captains_actual_armour_classes() {
    // Distinct amounts identify each class. Three tiles leaves time for
    // the arrow to fly before the first melee hit.
    for (civ, bonus) in SEATS.into_iter().zip([10, 20, 40, 20 + 40 + 80]) {
        let mut w = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
        w.set_fog_disabled(true);
        let mut foe = CivilisationRules::new(1);
        foe.set_unit_damage(
            UnitKind::Archer,
            NativeDamage {
                attacks: vec![(3, 4), (1, 10), (8, 20), (15, 40), (28, 80)],
                ..Default::default()
            },
        );
        let mut own = CivilisationRules::new(2);
        own.set_name(civ.into());
        w.set_civilisation_rules(PlayerId(0), foe).unwrap();
        w.set_civilisation_rules(PlayerId(1), own).unwrap();
        let shooter = w
            .spawn_kind(PlayerId(0), UnitKind::Archer, at(22, 20))
            .unwrap();
        let target = w
            .spawn_kind(PlayerId(1), UnitKind::Captain, at(25, 20))
            .unwrap();
        let hp = w.unit(target).unwrap().hp;
        w.issue_attack(PlayerId(0), shooter, target).unwrap();
        for _ in 0..45 {
            w.advance();
            if w.unit(target).unwrap().hp < hp {
                break;
            }
        }
        assert_eq!(hp - w.unit(target).unwrap().hp, bonus, "{civ}");
    }
}

/// Both Captains get the same order to the middle of a plain. Returns the share of
/// its hit points, in percent, that each side has left.
fn fight(seats: [usize; 2], figures: [Figures; 2], troops: &[UnitKind]) -> [i32; 2] {
    let mut w = world(seats, figures);
    let mut armies = [vec![], vec![]];
    for (side, army) in armies.iter_mut().enumerate() {
        let player = PlayerId(side as u16);
        let direction = if side == 0 { -1 } else { 1 };
        let captain = w
            .spawn_kind(player, UnitKind::Captain, at(64 + direction * 12, 64))
            .unwrap();
        army.push(captain);
        for (i, &kind) in troops.iter().enumerate() {
            let position = at(64 + direction * (9 + i as i32 / 5), 62 + i as i32 % 5);
            let id = w.spawn_kind(player, kind, position).unwrap();
            w.claim_captain_unit(captain, w.unit(id).unwrap());
            army.push(id);
        }
        assert_eq!(
            w.captain_status(captain).unwrap().army_size as usize,
            troops.len()
        );
    }
    for (side, army) in armies.iter().enumerate() {
        w.issue_captain_pacify(PlayerId(side as u16), army[0], at(64, 64))
            .unwrap();
    }
    let hp = |w: &GameWorld, army: &[EntityId]| -> i32 {
        army.iter()
            .filter_map(|&id| w.unit(id))
            .map(|u| i32::from(u.hp))
            .sum()
    };
    let initial = armies.each_ref().map(|army| hp(&w, army));
    for _ in 0..80 * w.config().tick_hz {
        w.advance();
        if armies.iter().any(|army| hp(&w, army) == 0) {
            break;
        }
    }
    std::array::from_fn(|i| hp(&w, &armies[i]) * 100 / initial[i])
}

#[test]
fn the_same_mind_on_both_sides_has_no_dominant_captain_type() {
    // Each pairing plays from both ends of each field. A win scores two points and a
    // draw one for each side. The margin in hit points is bounded too.
    let mut points = [0; 4];
    let mut margin = [0; 4];
    for troops in LINES {
        for a in 0..4 {
            for b in 0..4 {
                if a == b {
                    continue;
                }
                let [left, right] = fight([a, b], [None; 2], &troops);
                assert!(
                    left + right < 100,
                    "no decisive contact: {a} {b} {left} {right}"
                );
                let lead = left - right;
                margin[a] += lead;
                margin[b] -= lead;
                points[a] += 1 + lead.signum();
                points[b] += 1 - lead.signum();
            }
        }
    }
    // 18 matches for each type. Stay within one third to two thirds of the available
    // points, and within 15 percentage points of even damage.
    assert!(
        points.iter().all(|p| (12..=24).contains(p)) && margin.iter().all(|m| m.abs() <= 18 * 15),
        "{SEATS:?}: {points:?} and {margin:?}"
    );
}

/// TEMPORARY, removed before review is final: tries six strengths for every type but
/// the stock mounted one and prints the most even combinations. It always fails so
/// that CI shows its table.
#[test]
fn temporary_strength_sweep() {
    const LADDERS: [[(u16, u32); 6]; 4] = [
        [
            (300, 200),
            (330, 195),
            (360, 190),
            (400, 190),
            (440, 180),
            (480, 180),
        ],
        [(350, 180); 6],
        [
            (260, 180),
            (280, 175),
            (310, 165),
            (340, 165),
            (370, 160),
            (400, 150),
        ],
        [
            (265, 180),
            (290, 170),
            (315, 160),
            (345, 160),
            (375, 155),
            (405, 150),
        ],
    ];
    let steps = |kind: usize| if kind == 1 { 1 } else { 6 };
    let mut jobs = Vec::new();
    for a in 0..4 {
        for b in 0..4 {
            for i in 0..steps(a) {
                for j in 0..steps(b) {
                    if a != b {
                        jobs.push([a, b, i, j]);
                    }
                }
            }
        }
    }
    let run = |job: &[usize; 4]| {
        let [a, b, i, j] = *job;
        let figures = [(a, i), (b, j)].map(|(k, v)| (k != 1).then(|| LADDERS[k][v]));
        let mut sum = [0; 3];
        for troops in LINES {
            let [left, right] = fight([a, b], figures, &troops);
            sum[0] += 1 + (left - right).signum();
            sum[1] += left - right;
            sum[2] += i32::from(left + right >= 100);
        }
        ([a, b, i, j], sum)
    };
    let run = &run;
    let results: std::collections::BTreeMap<[usize; 4], [i32; 3]> = std::thread::scope(|scope| {
        let workers: Vec<_> = jobs
            .chunks(jobs.len().div_ceil(4))
            .map(|chunk| scope.spawn(move || chunk.iter().map(run).collect::<Vec<_>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    let mut table = Vec::new();
    for i in 0..6 {
        for k in 0..6 {
            for l in 0..6 {
                let chosen = [i, 0, k, l];
                let (mut points, mut margin, mut open) = ([0; 4], [0; 4], 0);
                for a in 0..4 {
                    for b in 0..4 {
                        if a == b {
                            continue;
                        }
                        let [won, lead, undecided] = results[&[a, b, chosen[a], chosen[b]]];
                        points[a] += won;
                        points[b] += 6 - won;
                        margin[a] += lead;
                        margin[b] -= lead;
                        open += undecided;
                    }
                }
                let off = points.map(|p: i32| (p - 18).abs()).into_iter().max();
                let wide = margin.map(|m: i32| m.abs()).into_iter().max();
                table.push((open, off, wide, chosen, points, margin));
            }
        }
    }
    let current = table.iter().find(|row| row.3 == [2, 0, 2, 2]).copied();
    table.sort_unstable();
    let mut report = format!("open, off, wide, steps, points, margin\ncurrent {current:?}\n");
    for row in table.iter().take(20) {
        report.push_str(&format!("{row:?}\n"));
    }
    // Also the best combination for each step of each tuned type.
    for kind in [0, 2, 3] {
        for step in 0..6 {
            let best = table.iter().find(|row| row.3[kind] == step);
            report.push_str(&format!("type {kind} step {step}: {best:?}\n"));
        }
    }
    panic!("{report}");
}
