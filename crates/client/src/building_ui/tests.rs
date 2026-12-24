use super::*;
use aoe_core::TileCoord;
use aoe_protocol::BuildingKind as B;
use aoe_protocol::Stockpile;

fn build_enabled(kind: B, stock: Stockpile, completed: u32, age: aoe_protocol::Age) -> bool {
    availability::stock_build_enabled(kind, stock, completed, age, 0, 1)
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn gate_art_uses_authoritative_state_without_any_resident_unit_input() {
    assert_eq!(gate_sprite_slot(true, 1000), Some(42));
    assert_eq!(gate_sprite_slot(false, 1000), None);
    assert_eq!(gate_sprite_slot(true, 500), None);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn unchanged_gate_art_needs_no_recomputation_and_hidden_gates_are_skipped() {
    let mut cache = GateArt::default();
    assert_eq!(
        cache.observe(aoe_core::EntityId(7), true, 1000, true),
        Some(42)
    );
    assert_eq!(cache.updates(), 1);
    for _ in 0..1000 {
        assert_eq!(
            cache.observe(aoe_core::EntityId(7), true, 1000, true),
            Some(42)
        );
    }
    assert_eq!(cache.updates(), 1);
    assert_eq!(
        cache.observe(aoe_core::EntityId(8), false, 1000, false),
        None
    );
    assert_eq!(cache.updates(), 1);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn feudal_menu_gates_and_art_follow_the_owning_players_age() {
    use aoe_protocol::Age;
    let stock = Stockpile {
        wood: 1000,
        stone: 1000,
        ..Stockpile::default()
    };
    for kind in [
        B::ArcheryRange,
        B::Stable,
        B::Blacksmith,
        B::Market,
        B::WatchTower,
    ] {
        assert!(!build_enabled(kind, stock, u32::MAX, Age::Dark));
        assert!(build_enabled(kind, stock, u32::MAX, Age::Feudal));
    }
    assert!(!build_enabled(B::Castle, stock, u32::MAX, Age::Feudal));
    assert!(build_enabled(B::Castle, stock, u32::MAX, Age::Castle));
    for kind in [B::TownCenter, B::House, B::Mill, B::Barracks, B::Dock] {
        assert_ne!(
            age_sprite_slot(kind, 1000, false, Age::Dark),
            age_sprite_slot(kind, 1000, false, Age::Feudal)
        );
        assert_eq!(
            age_sprite_slot(kind, 500, false, Age::Dark),
            age_sprite_slot(kind, 500, false, Age::Feudal)
        );
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn menu_uses_costs_and_completed_mill_requirement() {
    let stock = Stockpile {
        wood: 100,
        stone: 4,
        ..Stockpile::default()
    };
    assert!(build_enabled(B::House, stock, 0, aoe_protocol::Age::Dark));
    assert!(!build_enabled(
        B::Barracks,
        stock,
        0,
        aoe_protocol::Age::Dark
    ));
    assert!(!build_enabled(
        B::Outpost,
        stock,
        0,
        aoe_protocol::Age::Dark
    ));
    assert!(!build_enabled(B::Farm, stock, 0, aoe_protocol::Age::Dark));
    assert!(build_enabled(
        B::Farm,
        stock,
        1 << B::Mill as u8,
        aoe_protocol::Age::Dark
    ));
    assert!(!build_enabled(
        B::TownCenter,
        stock,
        0,
        aoe_protocol::Age::Dark
    ));
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn preview_checks_every_footprint_tile_and_map_bounds() {
    let origin = TileCoord::new(3, 4);
    let mut visited = Vec::new();
    assert!(footprint_valid(
        footprint(B::House, origin, false),
        [8, 8],
        |tile| {
            visited.push(tile);
            true
        }
    ));
    assert_eq!(visited.len(), 4);
    for blocked in visited {
        assert!(!footprint_valid(
            footprint(B::House, origin, false),
            [8, 8],
            |tile| tile != blocked
        ));
    }
    assert!(!footprint_valid(
        footprint(B::Farm, TileCoord::new(6, 6), false),
        [8, 8],
        |_| true
    ));
    assert!(!footprint_valid(
        footprint(B::House, TileCoord::new(-1, 0), false),
        [8, 8],
        |_| true
    ));
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn a_turned_gate_checks_its_own_tiles() {
    let origin = TileCoord::new(3, 4);
    let rect = footprint(B::StoneGate, origin, true);
    assert_eq!((rect.width(), rect.height()), (1, 4));
    assert!(footprint_valid(rect, [4, 8], |tile| tile.x == 3));
    assert!(!footprint_valid(
        footprint(B::StoneGate, origin, false),
        [8, 8],
        |tile| tile.x == 3
    ));
    assert!(replaces(B::PalisadeGate, B::StoneWall));
    assert!(replaces(B::StoneWall, B::PalisadeWall));
    assert!(!replaces(B::StoneWall, B::StoneGate));
    assert!(!replaces(B::House, B::PalisadeWall));
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn art_selection_distinguishes_every_kind_and_construction_stage() {
    for rule in aoe_simulation::BUILDING_RULES {
        let kind = B::ALL[rule.kind as usize];
        if kind == B::Wonder {
            // One DE architecture for every age: standing, foundation, rubble.
            for age in [aoe_protocol::Age::Dark, aoe_protocol::Age::Imperial] {
                assert_eq!(age_sprite_slot(kind, 1000, false, age), 88);
            }
            assert_eq!(sprite_slot(kind, 999, false), 90);
            assert_eq!(sprite_slot(kind, 1000, true), 89);
            continue;
        }
        if kind == B::Road {
            assert_eq!(
                sprite_slot(kind, 1000, false),
                9,
                "road preview uses a one-tile foundation; standing roads paint ground"
            );
            assert_eq!(
                age_sprite_slot(kind, 1000, false, aoe_protocol::Age::Imperial),
                9
            );
            continue;
        }
        if matches!(kind, B::StoneWall | B::StoneGate) {
            continue; // covered by the stone art slot test
        }
        if kind == B::Bridge {
            assert_eq!(sprite_slot(kind, 1000, false), 66);
            assert_eq!(sprite_slot(kind, 0, false), 9);
            assert_eq!(sprite_slot(kind, 999, false), 9);
            // Collapsed bridge decks emit no rubble; this slot is never drawn.
            assert_eq!(sprite_slot(kind, 1000, true), 20);
            continue;
        }
        if matches!(kind, B::GuardTower | B::Keep) {
            continue; // The DE tower line is covered below.
        }
        if kind == B::FishTrap {
            use aoe_protocol::Age;
            use aoe_rendering::SceneUnitKind;
            for age in [Age::Dark, Age::Feudal, Age::Castle, Age::Imperial] {
                for (progress, rubble, art) in [
                    (1000, false, SceneUnitKind::FishTrap),
                    (0, false, SceneUnitKind::ConstructionFishTrap),
                    (999, false, SceneUnitKind::ConstructionFishTrap),
                    (1000, true, SceneUnitKind::RubbleFishTrap),
                ] {
                    let slot = age_sprite_slot(kind, progress, rubble, age);
                    assert_eq!(SceneUnitKind::building(slot as u8), art);
                    assert_eq!(art.building_id(), Some(199));
                }
            }
            continue;
        }
        if kind == B::Dock {
            assert_eq!(sprite_slot(kind, 1000, false), 23);
            assert_eq!(sprite_slot(kind, 0, false), 24);
            assert_eq!(sprite_slot(kind, 999, false), 24);
            assert_eq!(sprite_slot(kind, 1000, true), 25);
            continue;
        }
        // Combined catalog retains four Castle buildings before six bridge pieces.
        if let Some((_, ready, rubble, foundation)) = [
            (B::Castle, 45, 49, 12),
            (B::Monastery, 46, 50, 11),
            (B::University, 47, 51, 12),
            (B::SiegeWorkshop, 48, 52, 12),
        ]
        .into_iter()
        .find(|(entry, _, _, _)| *entry == kind)
        {
            assert_eq!(sprite_slot(kind, 1000, false), ready);
            assert_eq!(sprite_slot(kind, 0, false), foundation);
            assert_eq!(sprite_slot(kind, 999, false), foundation);
            assert_eq!(sprite_slot(kind, 1000, true), rubble);
            continue;
        }
        assert_eq!(
            sprite_slot(kind, 1000, false),
            if rule.kind as usize <= 8 {
                rule.kind as usize
            } else {
                16 + rule.kind as usize
            }
        );
        assert_eq!(
            sprite_slot(kind, 0, false),
            if kind == B::PalisadeGate {
                43
            } else {
                9 + rule.kind.rules().side as usize - 1
            }
        );
        assert_eq!(
            sprite_slot(kind, 999, false),
            if kind == B::PalisadeGate {
                43
            } else {
                9 + rule.kind.rules().side as usize - 1
            }
        );
        assert_eq!(
            sprite_slot(kind, 1000, true),
            if rule.kind as usize <= 8 {
                13 + rule.kind as usize
            } else {
                22 + rule.kind as usize
            }
        );
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn walls_include_both_endpoints_across_the_old_segment_cap() {
    assert_eq!(
        wall_tiles(TileCoord::new(0, 0), TileCoord::new(2, 2)).unwrap(),
        vec![
            TileCoord::new(0, 0),
            TileCoord::new(1, 1),
            TileCoord::new(2, 2)
        ]
    );
    assert_eq!(
        wall_tiles(TileCoord::new(0, 0), TileCoord::new(1069, 0))
            .unwrap()
            .len(),
        1070
    );
    assert!(wall_tiles(TileCoord::new(0, 0), TileCoord::new(i32::MAX, 0)).is_none());
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn palisade_frames_follow_the_projected_line_and_junctions() {
    let at = TileCoord::new(4, 4);
    for (x, y, frame) in [(1, 0, 1), (0, 1, 0), (1, 1, 4), (1, -1, 3)] {
        let next = TileCoord::new(4 + x, 4 + y);
        let last = TileCoord::new(4 - x, 4 - y);
        assert_eq!(wall_frame(at, |t| t == next || t == last), frame);
        assert_eq!(
            wall_frame(at, |t| t == next),
            2,
            "a wall ends in its corner post"
        );
    }
    assert_eq!(
        wall_frame(at, |t| t == TileCoord::new(5, 4)
            || t == TileCoord::new(4, 5)),
        2
    );
    assert_eq!(wall_frame(at, |_| false), 2);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn market_panel_enables_only_affordable_trades_at_a_completed_owned_market() {
    use aoe_protocol::MarketPrices;
    let prices = MarketPrices {
        wood: 100,
        food: 103,
        stone: 90,
    };
    let have = Stockpile {
        food: 99,
        wood: 100,
        gold: 130,
        stone: 500,
    };
    // Buy costs price plus 30%: wood 130 is affordable, food 133 and stone 117
    // (90 * 1.3) are judged against 130 gold: only food is not. Sell pays
    // price minus 30%: 70, 72 (103 * 0.7 floored) and 63.
    assert_eq!(
        market_panel(true, prices, have, 0),
        [
            100.0, 103.0, 90.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 130.0, 133.0, 117.0, 70.0, 72.0, 63.0
        ]
    );
    // Not a completed owned Market: prices and amounts stay visible, every
    // button is off.
    assert_eq!(
        market_panel(false, prices, have, 0),
        [
            100.0, 103.0, 90.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 130.0, 133.0, 117.0, 70.0, 72.0, 63.0
        ]
    );
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn town_center_menu_requires_castle_age_and_full_wood_and_stone_cost() {
    let stock = Stockpile {
        wood: 275,
        stone: 100,
        ..Default::default()
    };
    for age in [aoe_protocol::Age::Dark, aoe_protocol::Age::Feudal] {
        assert!(!build_enabled(B::TownCenter, stock, 0, age));
    }
    assert!(build_enabled(
        B::TownCenter,
        stock,
        0,
        aoe_protocol::Age::Castle
    ));
    assert!(!build_enabled(
        B::TownCenter,
        Stockpile { stone: 99, ..stock },
        0,
        aoe_protocol::Age::Castle
    ));
    assert!(!build_enabled(
        B::TownCenter,
        Stockpile { wood: 274, ..stock },
        0,
        aoe_protocol::Age::Castle
    ));
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn bridge_caps_follow_the_native_axis_even_when_the_raster_slopes_backwards() {
    use aoe_rendering::SceneUnitKind as K;
    for (end, first, last) in [
        (TileCoord::new(32, 17), K::BridgeBTop, K::BridgeBBottom),
        (TileCoord::new(31, 17), K::BridgeABottom, K::BridgeATop),
        (TileCoord::new(31, 23), K::BridgeATop, K::BridgeABottom),
    ] {
        let from = TileCoord::new(29, 20);
        for (a, b) in [(from, end), (end, from)] {
            let tiles = aoe_core::raster_bridge_line(a, b).unwrap();
            assert_eq!(bridge_piece(&tiles, 0), first);
            assert_eq!(bridge_piece(&tiles, tiles.len() - 1), last);
        }
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn stone_walls_and_gates_use_their_own_de_art_slots() {
    use aoe_rendering::SceneUnitKind as Art;
    for (kind, standing, rubble, building) in
        [(B::StoneWall, 71, 20, 9), (B::StoneGate, 72, 37, 43)]
    {
        assert_eq!(sprite_slot(kind, 1000, false), standing);
        assert_eq!(sprite_slot(kind, 1000, true), rubble);
        assert_eq!(sprite_slot(kind, 400, false), building);
        for age in [
            aoe_protocol::Age::Dark,
            aoe_protocol::Age::Feudal,
            aoe_protocol::Age::Castle,
        ] {
            assert_eq!(age_sprite_slot(kind, 1000, false, age), standing);
        }
    }
    assert_eq!(
        gate_kind(B::StoneGate, true, 1000),
        Some(Art::OpenStoneGate)
    );
    assert_eq!(
        gate_kind(B::PalisadeGate, true, 1000),
        Some(Art::OpenPalisadeGate)
    );
    assert_eq!(gate_kind(B::StoneGate, false, 1000), None);
    assert_eq!(gate_kind(B::StoneWall, true, 1000), None);
    assert!(B::StoneWall.is_wall() && B::StoneGate.is_gate() && !B::Bridge.is_wall());
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn tower_tiers_use_their_native_de_building_recipes() {
    use aoe_protocol::Age;
    use aoe_rendering::SceneUnitKind as Art;
    for (kind, dat_id, stats, standing, rubble) in [
        (
            B::WatchTower,
            79,
            [5.0, 1.0, 7.0],
            Art::WatchTower,
            Art::RubbleWatchTower,
        ),
        (
            B::GuardTower,
            234,
            [7.0, 2.0, 8.0],
            Art::GuardTower,
            Art::RubbleGuardTower,
        ),
        (B::Keep, 235, [8.0, 3.0, 9.0], Art::Keep, Art::RubbleKeep),
    ] {
        assert_eq!(tower_base_defence(kind), Some(stats));
        for age in [Age::Castle, Age::Imperial] {
            assert_eq!(
                Art::building(age_sprite_slot(kind, 1000, false, age) as u8),
                standing
            );
        }
        assert_eq!(Art::building(sprite_slot(kind, 1000, true) as u8), rubble);
        assert_eq!(standing.building_id(), Some(dat_id));
        assert_eq!(rubble.building_id(), Some(dat_id));
        assert_eq!(Art::foundation(dat_id as i16).building_id(), Some(dat_id));
    }
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn a_diffusion_discount_prices_research_the_way_the_server_does() {
    let price = aoe_simulation::Stockpile {
        food: 0,
        wood: 0,
        gold: 50,
        stone: 0,
    };
    // The server reports six percent per nearby player who has Loom: five of ten.
    let discounts = [aoe_protocol::ResearchDiscount {
        tech: aoe_protocol::Tech::Loom,
        percent: 30,
    }];
    let shown = availability::discounted(price, &discounts, aoe_protocol::Tech::Loom as u8);
    assert_eq!(shown.gold, 35);
    assert_eq!(
        shown,
        aoe_simulation::diffused_price(price, 30),
        "the HUD and the order use one formula"
    );
    // Another technology, or none at all, keeps the civilisation price.
    assert_eq!(
        availability::discounted(price, &discounts, aoe_protocol::Tech::TownWatch as u8),
        price
    );
}
