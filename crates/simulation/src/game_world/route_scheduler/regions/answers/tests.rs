use super::*;
use RegionReachability::{Connected, Straight, Unknown, Unreachable};

#[test]
fn ordinary_pass_shares_only_the_exact_player_body_and_directed_endpoints() {
    let a = TileCoord::new(0, 0);
    let b = TileCoord::new(1, 0);
    let c = TileCoord::new(1, 1);
    let player = PlayerId(3);
    let key = (player, LandBucket::Small, a, b);
    let memo = RegionAnswers::for_searches(4);
    assert!(memo.slots.get().is_none());
    assert_eq!(memo.get(key, || Ok(Straight)).unwrap(), Straight);
    assert_eq!(
        memo.get(key, || panic!("repeated query")).unwrap(),
        Straight
    );
    for other in [
        (PlayerId(4), LandBucket::Small, a, b),
        (player, LandBucket::Large, a, b),
        (player, LandBucket::Small, b, a),
        (player, LandBucket::Small, a, c),
        (player, LandBucket::Small, c, b),
    ] {
        assert_eq!(memo.get(other, || Ok(Unknown)).unwrap(), Unknown);
        assert_eq!(memo.get(key, || Ok(Straight)).unwrap(), Straight);
    }
    let fresh = RegionAnswers::for_searches(4);
    assert_eq!(fresh.get(key, || Ok(Unreachable)).unwrap(), Unreachable);
}

#[test]
fn a_collision_or_a_failed_read_leaves_the_next_search_free_to_answer() {
    let memo = RegionAnswers::for_searches(0);
    assert_eq!(memo.capacity, 1);
    let a = TileCoord::new(1, 2);
    let b = TileCoord::new(6, 8);
    let key = (PlayerId(1), LandBucket::Small, a, b);
    let other = (PlayerId(2), LandBucket::Small, a, b);
    assert!(
        memo.get(key, || Err(GameWorldError::InvalidPosition))
            .is_err()
    );
    assert_eq!(memo.get(key, || Ok(Connected)).unwrap(), Connected);
    assert_eq!(memo.get(other, || Ok(Unreachable)).unwrap(), Unreachable);
    assert_eq!(memo.get(key, || Ok(Connected)).unwrap(), Connected);
}
