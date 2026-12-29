use super::*;
use aoe_map::RegionReachability::{Connected, Unknown, Unreachable};

#[test]
fn the_whole_key_must_match_even_when_every_query_uses_one_slot() {
    let memo = RegionAnswers(vec![Mutex::new(None)].into_boxed_slice());
    let a = TileCoord::new(1, 2);
    let b = TileCoord::new(3, 4);
    let p = PlayerId(1);
    let key = (p, 0, a, b);
    for other in [
        (PlayerId(2), 0, a, b),
        (p, 1, a, b),
        (p, 0, b, a),
        (p, 0, a, a),
        (p, 0, b, b),
    ] {
        assert_eq!(memo.get(key, || Ok(Unknown)).unwrap(), Unknown);
        assert_eq!(memo.get(key, || panic!("same question")).unwrap(), Unknown);
        assert_eq!(memo.get(other, || Ok(Unreachable)).unwrap(), Unreachable);
    }
    assert_eq!(memo.get(key, || Ok(Connected)).unwrap(), Connected);
}

#[test]
fn an_error_is_retried_and_a_new_pass_starts_empty() {
    let key = (PlayerId(1), 0, TileCoord::new(1, 2), TileCoord::new(3, 4));
    let memo = RegionAnswers::default();
    assert!(
        memo.get(key, || Err(GameWorldError::InvalidPosition))
            .is_err()
    );
    assert_eq!(memo.get(key, || Ok(Connected)).unwrap(), Connected);
    assert_eq!(
        RegionAnswers::default()
            .get(key, || Ok(Unreachable))
            .unwrap(),
        Unreachable
    );
}
