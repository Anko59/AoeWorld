//! Explicit mappings for the one-civilisation comparison. Runtime rule keys
//! come directly from the owning tables rather than a second generic catalog.
use super::*;
use aoe_assets::catalog::units::{Pose, SPRITES, projectile_pose};
use aoe_simulation::{
    BUILDING_COMBAT, BUILDING_RULES, BuildingKind, TECH_RULES, Tech as GenericTech, UnitKind,
    native_attack_windup_millis, unit_combat,
};

pub(super) fn franks(dat: &Dat<impl AsRef<[u8]>>, civ: usize) -> Result<Value, Failure> {
    let knight = required_unit(dat, civ, 38)?;
    let castle = required_unit(dat, civ, 82)?;
    let melee = unit_combat(UnitKind::Knight);
    let generic_castle = BUILDING_RULES[BuildingKind::Castle as usize];
    let castle_combat = BUILDING_COMBAT[BuildingKind::Castle as usize];
    let farm_techs = [
        (14, GenericTech::HorseCollar),
        (13, GenericTech::HeavyPlow),
        (12, GenericTech::CropRotation),
    ]
    .into_iter()
    .map(|(id, kind)| {
        let generic = TECH_RULES
            .iter()
            .find(|rule| rule.tech == kind)
            .ok_or("missing generic farm technology")?;
        let native = dat.techs.get(id).ok_or("missing native farm technology")?;
        let tree = effect(dat, dat.civs[civ].tree_effect);
        let tree_commands: Vec<_> = tree
            .into_iter()
            .flat_map(|e| &e.commands)
            .filter(|&&(op, target, ..)| matches!(op, 101 | 103) && target as usize == id)
            .collect();
        Ok(json!({
            "id": id, "de_base": native, "de_frankish_tree_overrides": tree_commands,
            "generic": {
                "tech": format!("{kind:?}"), "cost_food_wood_stone_gold": stock_cost(generic.cost),
                "research_seconds": generic.seconds, "requires": format!("{:?}", generic.requires),
                "effect": format!("{:?}", generic.effect)
            }
        }))
    })
    .collect::<Result<Vec<_>, Failure>>()?;
    let unique_axe_line = [281, 531]
        .into_iter()
        .map(|id| {
            let unit = required_unit(dat, civ, id)?;
            Ok(json!({
                "de": unit, "de_attack_graphic": attack_graphic(dat, &unit),
                "de_projectiles": projectiles(dat, civ, &unit)?,
                "generic": null
            }))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(json!({
        "scope": "DE base rows and explicit tree overrides. Hidden and team effects are listed separately and are unapplied.",
        "knight": {
            "de": knight,
            "de_attack_graphic": attack_graphic(dat, &knight),
            "generic": {
                "hp": melee.hp, "los": melee.los, "speed_hundredths": melee.speed_hundredths,
                "attack": melee.attack, "attack_kind": format!("{:?}", melee.attack_kind),
                "armour_melee_pierce": [i32::from(melee.melee_armour), i32::from(melee.pierce_armour)],
                "attack_period_centiseconds": melee.attack_period_centiseconds,
                "range": melee.range, "min_range": melee.min_range,
                "training": melee.training.map(|t| json!({
                    "cost_food_wood_stone_gold": [t.cost.food, t.cost.wood, t.cost.stone, t.cost.gold], "seconds": t.seconds
                })),
                "attack_art": actor(Pose::KnightAttack),
                "native_attack_windup_ms": native_attack_windup_millis(UnitKind::Knight)
            }
        },
        "castle": {
            "de": castle, "de_projectiles": projectiles(dat, civ, &castle)?,
            "generic": {
                "hp": generic_castle.max_hp, "los": generic_castle.los,
                "construction_seconds": generic_castle.build_seconds,
                "placement_tiles": [generic_castle.side, generic_castle.depth],
                "cost_food_wood_stone_gold": stock_cost(generic_castle.cost),
                "armour_melee_pierce": [i32::from(castle_combat.melee_armour), i32::from(castle_combat.pierce_armour)],
                "attack": castle_combat.attack.map(|a| format!("{a:?}")),
                "trainable": format!("{:?}", generic_castle.trainable)
            }
        },
        "unique_axe_line": unique_axe_line,
        "farm_research": farm_techs
    }))
}

pub(super) fn projectiles(
    dat: &Dat<impl AsRef<[u8]>>,
    civ: usize,
    unit: &Unit,
) -> Result<Vec<Value>, Failure> {
    let ids: BTreeSet<_> = unit
        .combat
        .iter()
        .map(|c| i32::from(c.projectile))
        .chain(
            unit.creatable
                .iter()
                .flat_map(|c| [c.secondary_projectile, c.charge_projectile]),
        )
        .filter_map(|id| usize::try_from(id).ok())
        .filter(|&id| id != 0) // charge projectile uses zero as an absent reference
        .collect();
    ids.into_iter()
        .map(|id| {
            let record = dat.unit(civ, id)?;
            let graphic = record.as_ref().and_then(|u| graphic(dat, u.standing[0]));
            let pose = u16::try_from(id).ok().and_then(projectile_pose);
            Ok(json!({
                "id": id, "record": record, "standing_graphic": graphic,
                "generic_pose": pose.map(|p| format!("{p:?}"))
            }))
        })
        .collect()
}

fn graphic(dat: &Dat<impl AsRef<[u8]>>, id: i16) -> Option<&aoe_assets::dat::de_civ::Graphic> {
    dat.graphics.get(id as usize)?.as_ref()
}

fn attack_graphic(dat: &Dat<impl AsRef<[u8]>>, unit: &Unit) -> Option<Value> {
    let combat = unit.combat.as_ref()?;
    let animation = graphic(dat, combat.attack_graphics[0])?;
    Some(json!({
        "timeline": animation,
        "release_frame": combat.release_frame,
        "seconds_until_release": f32::from(combat.release_frame) * animation.seconds_per_frame
    }))
}

fn actor(pose: Pose) -> Value {
    let source = SPRITES[pose as usize];
    json!({
        "sprite": source.id, "stride": source.stride, "millis_per_phase": source.millis,
        "phases": source.phases, "stored_direction_rows": source.rows(),
        "selected_frames": source.selected_frames()
    })
}

fn stock_cost(cost: aoe_simulation::Stockpile) -> [u32; 4] {
    [cost.food, cost.wood, cost.stone, cost.gold]
}
