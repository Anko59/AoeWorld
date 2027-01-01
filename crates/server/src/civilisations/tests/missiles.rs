//! DAT attribute 102 (total missiles), as researched by Hul'che Javelineers
//! (DAT technology 485): every command adds 1 to the total and to its cap.
use super::{
    imported::{row, unit},
    *,
};

use aoe_core::{
    CombatStance, DiplomaticStance, PlayerId, Seed, TileRect, WorldConfig, WorldPosition,
};
use aoe_simulation::{
    Age, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, UnitKind,
};

const OWNER: PlayerId = PlayerId(0);
const ENEMY: PlayerId = PlayerId(1);
const HULCHE: u16 = 485;
const SKIRMISHER: u16 = 2999;

fn catalogue(commands: Vec<NativeEffectCommand>) -> Catalog {
    let mut civ = with_castle_age(invented(1, "Northlanders", true));
    civ.objects.insert(SKIRMISHER, row(30));
    civ.tree.push(unit(SKIRMISHER, "Javelineer", 3, None, None));
    civ.tree.push(CivilisationTreeNode {
        id: HULCHE,
        kind: TreeKind::Tech,
        node_type: Some("UniqueTech".into()),
        ..unit(HULCHE, "Hul'che Javelineers", 3, None, None)
    });
    civ.research.insert(
        HULCHE,
        NativeResearch {
            commands,
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 1,
                button: 6,
            }],
            prerequisites: vec![102],
            required_count: 1,
        },
    );
    Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap()
}

fn hulche_commands() -> Vec<NativeEffectCommand> {
    vec![
        (4, SKIRMISHER as i16, -1, 102, 1.0),
        (4, SKIRMISHER as i16, -1, 107, 1.0),
    ]
}

/// Health lost by the target at the first impact.
fn first_volley(researched: bool) -> u16 {
    let catalogue = catalogue(hulche_commands());
    let rules = &catalogue.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == HULCHE)
        .unwrap();
    let kind = rules.imported_units().next().unwrap().combat.kind;
    let config = WorldConfig::new(72, 72, Seed(19)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    world.set_civilisation_rules(OWNER, rules.clone()).unwrap();
    let stage = StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: [OWNER, ENEMY]
            .map(|player| StagePlayer {
                player,
                stockpile: Stockpile::default(),
                age: Age::Castle,
            })
            .to_vec(),
        buildings: vec![
            StageBuilding {
                player: OWNER,
                kind: BuildingKind::Castle,
                footprint: TileRect::from_xywh(8, 8, 4, 4),
            },
            StageBuilding {
                player: ENEMY,
                kind: BuildingKind::TownCenter,
                footprint: TileRect::from_xywh(8, 60, 4, 4),
            },
        ],
        units: Vec::new(),
        civilisations: None,
    };
    assert_eq!(world.apply_stage_list(&stage).buildings_placed, 2);
    if researched {
        let castle = world
            .buildings()
            .find(|building| building.player == OWNER)
            .unwrap()
            .id;
        world.issue_research(OWNER, castle, tech).unwrap();
        for _ in 0..config.tick_hz {
            world.advance();
        }
        assert!(world.has_researched(OWNER, tech));
    }
    world
        .set_diplomatic_stance(OWNER, ENEMY, DiplomaticStance::Enemy)
        .unwrap();
    let centre = WorldPosition::new(40_000, 40_000);
    let attacker = world
        .spawn_kind(OWNER, kind, WorldPosition::new(centre.x - 2_000, centre.y))
        .unwrap();
    world
        .issue_stance(OWNER, &[attacker], CombatStance::StandGround)
        .unwrap();
    let target = world.spawn_kind(ENEMY, UnitKind::Militia, centre).unwrap();
    world
        .issue_stance(ENEMY, &[target], CombatStance::NoAttack)
        .unwrap();
    let initial = world.unit(target).unwrap().hp;
    world.issue_attack(OWNER, attacker, target).unwrap();
    for _ in 0..1_200 {
        world.advance();
        let hp = world.unit(target).map_or(0, |unit| unit.hp);
        if hp < initial {
            return initial - hp;
        }
    }
    panic!("the attacker never hit its ordered target");
}

#[test]
fn a_researched_missile_bonus_doubles_the_first_volley() {
    let single = first_volley(false);
    assert!(single > 0);
    assert_eq!(first_volley(true), 2 * single);
}
