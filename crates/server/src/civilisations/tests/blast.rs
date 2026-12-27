use super::{
    imported::{row, unit},
    *,
};
use aoe_core::{
    CombatStance, DiplomaticStance, EntityId, PlayerId, Seed, TileRect, WorldConfig, WorldPosition,
};
use aoe_simulation::{
    Age, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, UnitKind,
};

const OWNER: PlayerId = PlayerId(0);
const ENEMY: PlayerId = PlayerId(1);
const NATIVE_TECH: u16 = 1401;

fn battle(native_id: u16, stock_kind: Option<UnitKind>, researched: bool) -> (GameWorld, UnitKind) {
    let mut civ = invented(1, "Northlanders", true);
    let tree_unit = if stock_kind == Some(UnitKind::TrebuchetUnpacked) {
        331
    } else {
        native_id
    };
    let mut object = row(90);
    let combat = object.combat.as_mut().unwrap();
    combat.blast.attack_level = 2;
    combat.blast.damage_hundredths = if stock_kind.is_none() { -500 } else { 100 };
    if stock_kind.is_none() {
        combat.projectile = None;
        combat.range_hundredths = 0;
        combat.windup_millis = None;
    } else {
        combat.range_hundredths = 1_600;
    }
    if tree_unit != native_id {
        civ.objects.insert(tree_unit, row(90));
    }
    civ.objects.insert(native_id, object);
    civ.tree.push(unit(tree_unit, "Attacker", 3, None, None));
    civ.tree.push(CivilisationTreeNode {
        id: NATIVE_TECH,
        kind: TreeKind::Tech,
        node_type: Some("UniqueTech".into()),
        ..unit(NATIVE_TECH, "Wider hits", 3, None, None)
    });
    civ.research.insert(
        NATIVE_TECH,
        NativeResearch {
            commands: vec![(4, native_id as i16, -1, 22, 0.5)],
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
    let catalogue = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let rules = &catalogue.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == NATIVE_TECH)
        .expect("blast research is available at the Castle");
    let kind = stock_kind.unwrap_or_else(|| rules.imported_units().next().unwrap().combat.kind);
    let config = WorldConfig::new(72, 72, Seed(19)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    world.set_civilisation_rules(OWNER, rules.clone()).unwrap();
    let stage = StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![
            StagePlayer {
                player: OWNER,
                stockpile: Stockpile::default(),
                age: Age::Castle,
            },
            StagePlayer {
                player: ENEMY,
                stockpile: Stockpile::default(),
                age: Age::Castle,
            },
        ],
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
    (world, kind)
}

fn hp(world: &GameWorld, unit: EntityId) -> u16 {
    world.unit(unit).map_or(0, |row| row.hp)
}

fn hit(native_id: u16, stock_kind: Option<UnitKind>, researched: bool) -> (u16, u16, u16) {
    let (mut world, kind) = battle(native_id, stock_kind, researched);
    let centre = WorldPosition::new(40_000, 40_000);
    let attacker = world
        .spawn_kind(
            OWNER,
            kind,
            WorldPosition::new(
                centre.x - if stock_kind.is_some() { 8_000 } else { 700 },
                centre.y,
            ),
        )
        .unwrap();
    world
        .issue_stance(OWNER, &[attacker], CombatStance::StandGround)
        .unwrap();
    let target = world.spawn_kind(ENEMY, UnitKind::Militia, centre).unwrap();
    let near = world
        .spawn_kind(
            ENEMY,
            UnitKind::Militia,
            WorldPosition::new(centre.x, centre.y + 420),
        )
        .unwrap();
    let far = world
        .spawn_kind(
            ENEMY,
            UnitKind::Militia,
            WorldPosition::new(centre.x, centre.y + 1_600),
        )
        .unwrap();
    let friendly = world
        .spawn_kind(
            OWNER,
            UnitKind::Militia,
            WorldPosition::new(centre.x, centre.y - 420),
        )
        .unwrap();
    world
        .issue_stance(ENEMY, &[target, near, far], CombatStance::NoAttack)
        .unwrap();
    world
        .issue_stance(OWNER, &[friendly], CombatStance::NoAttack)
        .unwrap();
    let initial = hp(&world, target);
    let nearby = hp(&world, near);
    let distant = hp(&world, far);
    let allied = hp(&world, friendly);
    world.issue_attack(OWNER, attacker, target).unwrap();
    for _ in 0..1_200 {
        world.advance();
        if hp(&world, target) < initial {
            return (
                nearby - hp(&world, near),
                distant - hp(&world, far),
                allied - hp(&world, friendly),
            );
        }
    }
    panic!("the attacker never hit its ordered target");
}

#[test]
fn native_blast_research_unpacked_trebuchets_only_damage_nearby_targets_after_research() {
    let kind = Some(UnitKind::TrebuchetUnpacked);
    assert_eq!(hit(42, kind, false), (0, 0, 0));
    let (near, far, _) = hit(42, kind, true);
    assert!(near > 0);
    assert_eq!(far, 0);
}

#[test]
fn native_blast_research_melee_units_deal_flat_trample_to_adjacent_enemies() {
    assert_eq!(hit(2999, None, false), (0, 0, 0));
    assert_eq!(hit(2999, None, true), (5, 0, 0));
}
