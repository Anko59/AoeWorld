use super::*;

fn clash() -> Game {
    let mut world = plain();
    let from = stand(&mut world, PlayerId(0), TileCoord::new(136, 128), 8);
    let to = stand(&mut world, PlayerId(1), TileCoord::new(140, 128), 8);
    let mut source = game(&world, NO_MAP);
    let attacker = source
        .world
        .units
        .iter_mut()
        .find(|r| r.unit.id == from[0])
        .unwrap();
    attacker.unit.attack_target = Some(to[0]);
    source
}

#[test]
fn the_actual_target_must_be_higher_and_the_game_public() {
    let mut source = clash();
    let hill = |p: TileCoord| Some(i16::from(p.x > 130));
    assert_eq!(source.fronts(Kind::Uphill, hill).len(), 1);
    assert!(source.fronts(Kind::Uphill, |_| Some(0)).is_empty());
    assert!(
        source
            .fronts(Kind::Uphill, |p| hill(p).map(|h| -h))
            .is_empty()
    );
    source.public = false;
    assert!(source.fronts(Kind::Uphill, hill).is_empty());
    source.public = true;
    source.people.push(PlayerId(9));
    assert!(source.fronts(Kind::Uphill, hill).is_empty());
}

fn play_field(source: &Game, kind: Kind) -> [Run; 2] {
    let moments = source.moments(kind, 1, 1);
    assert_eq!(moments.len(), 1);
    let scenario = SCENARIOS.iter().position(|s| s.kind == kind).unwrap();
    [true, false].map(|watched| {
        play::play(
            plain(),
            &moments[0],
            Job {
                scenario,
                moment: 0,
                nudge: 0,
                watched,
            },
        )
        .unwrap()
    })
}

#[test]
fn real_reserves_receive_the_same_summons() {
    let mut source = clash();
    assert!(source.found(Kind::Reinforced).is_empty());
    for r in source
        .world
        .units
        .iter_mut()
        .filter(|r| r.unit.player == PlayerId(0))
        .rev()
        .take(4)
    {
        r.unit.position.x -= 30 * aoe_core::FIXED_SUBUNITS_PER_TILE;
        r.unit.previous_position = r.unit.position;
    }
    for run in play_field(&source, Kind::Reinforced) {
        assert_eq!(run.figures["called"], 4.0);
        assert!(run.figures["joined"] > 0.0);
        assert!(run.figures["arrival"] > 0.0);
    }
}

#[test]
fn a_field_army_needs_both_siege_and_its_own_healer() {
    let mut source = clash();
    let men: Vec<_> = source
        .world
        .units
        .iter()
        .enumerate()
        .filter(|(_, r)| r.unit.player == PlayerId(0))
        .map(|(i, _)| i)
        .collect();
    source.world.units[men[1]].unit.kind = UnitKind::Onager;
    assert!(source.found(Kind::Combined).is_empty());
    source.world.units[men[2]].unit.kind = UnitKind::Monk;
    for run in play_field(&source, Kind::Combined) {
        assert_eq!(run.units, 16);
        assert!(run.figures.contains_key("monks"));
        assert!(run.figures.contains_key("recovered"));
    }
}

#[test]
fn trade_keeps_both_docks_and_cogs_in_either_direction() {
    use aoe_simulation::{DiplomaticStance, TradeRecord};
    let mut world = plain();
    let a = world
        .place_town_center(PlayerId(0), TileCoord::new(70, 80))
        .unwrap();
    let b = world
        .place_town_center(PlayerId(1), TileCoord::new(230, 80))
        .unwrap();
    world
        .set_diplomatic_stance(PlayerId(0), PlayerId(1), DiplomaticStance::Ally)
        .unwrap();
    let ships = stand(&mut world, PlayerId(0), TileCoord::new(158, 132), 2);
    let mut source = game(&world, NO_MAP);
    for building in &mut source.world.buildings {
        building.kind = BuildingKind::Dock
    }
    for r in &mut source.world.units {
        r.unit.kind = UnitKind::TradeCog
    }
    assert!(source.sea_routes().is_empty());
    source.world.trades = vec![
        TradeRecord {
            unit: ships[0],
            from: a,
            to: Some(b),
            visited: true,
        },
        TradeRecord {
            unit: ships[1],
            from: b,
            to: Some(a),
            visited: true,
        },
    ];
    let cuts = source.moments(Kind::Trade, 4, 0);
    assert_eq!(cuts.len(), 1);
    assert_eq!(cuts[0].start.buildings.len(), 2);
    assert_eq!(cuts[0].cast, Cast::Trade(PlayerId(0), ships));
    source.world.buildings.pop();
    assert!(source.sea_routes().is_empty());
}
