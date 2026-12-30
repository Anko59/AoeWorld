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

fn world(seats: [usize; 2]) -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    for (i, index) in seats.into_iter().enumerate() {
        let mut rules = CivilisationRules::new(i as u16 + 1);
        rules.set_name(SEATS[index].into());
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
        let mut w = world([i, 0]);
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
fn fight(seats: [usize; 2], troops: &[UnitKind]) -> [i32; 2] {
    let mut w = world(seats);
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
    let mut open = 0;
    for troops in LINES {
        for a in 0..4 {
            for b in 0..4 {
                if a == b {
                    continue;
                }
                let [left, right] = fight([a, b], &troops);
                open += i32::from(left + right >= 100);
                let lead = left - right;
                margin[a] += lead;
                margin[b] -= lead;
                points[a] += 1 + lead.signum();
                points[b] += 1 - lead.signum();
            }
        }
    }
    // 18 matches for each type, 36 points at stake. Each type stays within 3 points of
    // half, and within 10 percentage points of even damage in an average match.
    assert!(
        open == 0
            && points.iter().all(|p| (15..=21).contains(p))
            && margin.iter().all(|m| m.abs() <= 18 * 10),
        "{SEATS:?}: {points:?} and {margin:?}, {open} undecided"
    );
}
