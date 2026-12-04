use super::*;
use aoe_core::Seed;
use std::collections::BTreeSet;

#[derive(Debug)]
struct StaticLeg {
    blocked_edges: BTreeSet<((i32, i32), (i32, i32))>,
}

impl StaticLeg {
    fn open() -> Self {
        Self {
            blocked_edges: BTreeSet::new(),
        }
    }

    fn block(&mut self, from: (i32, i32), to: (i32, i32)) {
        self.blocked_edges.insert((from, to));
        self.blocked_edges.insert((to, from));
    }
}

impl FixedLegQuery for StaticLeg {
    fn passable(&self, _tile: TileCoord) -> Result<bool, EnvironmentPageError> {
        Ok(true)
    }

    fn crossable(&self, from: TileCoord, to: TileCoord) -> Result<bool, EnvironmentPageError> {
        Ok(!self
            .blocked_edges
            .contains(&((from.x, from.y), (to.x, to.y))))
    }
}

#[test]
fn preferred_fixed_leg_is_start_to_start_plus_two_east() {
    let query = StaticLeg::open();
    let start = TileCoord::new(10, 10);
    let route = plan_fixed_repeated_route_with(&query, start).expect("open preferred leg");

    assert_eq!(route.start, start);
    assert_eq!(route.alternate, TileCoord::new(12, 10));
    assert_eq!(route.offset, (2, 0));
    assert_eq!(route.leg_length_tiles, 2);
    assert_eq!(route.leg_length_meters, 4.0);
    assert_eq!(route.spatial_extent_tiles(), [2, 0]);
}

#[test]
fn deterministic_fallback_selects_south_when_preferred_east_leg_is_blocked() {
    let mut query = StaticLeg::open();
    query.block((10, 10), (11, 10));
    query.block((11, 10), (12, 10));
    let start = TileCoord::new(10, 10);

    let first = plan_fixed_repeated_route_with(&query, start).expect("fallback leg");
    let second = plan_fixed_repeated_route_with(&query, start).expect("fallback leg");

    assert_eq!(first, second);
    assert_eq!(first.offset, (0, 2));
    assert_eq!(first.alternate, TileCoord::new(10, 12));
}

#[test]
fn max_tick_bound_fails_closed_before_movement() {
    let route = plan_fixed_repeated_route_with(&StaticLeg::open(), TileCoord::new(10, 10))
        .expect("preferred leg");
    let mut config = WorldConfig::new(64, 64, Seed(4)).expect("config");
    config.move_speed_subunits_per_tick = 1;
    config.move_speed_subunits_per_tick_denominator = 1;
    let required = route.expected_ticks(config).expect("bounded arithmetic");
    assert_eq!(required, 51_200_000);

    let error = route
        .ensure_tick_bound(config, required - 1)
        .expect_err("tick bound must fail closed");
    assert!(matches!(
        error,
        SourceQualificationError::FixedRouteTickBound {
            required: 51_200_000,
            maximum
        } if maximum == required - 1
    ));
}
