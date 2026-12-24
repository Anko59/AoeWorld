//! Check reachability of groups of firing tiles together.
use super::*;

/// The first candidate (in canonical order) that is open and, when `prove`,
/// reachable. A tile proven unreachable condemns every candidate joined to it
/// by clear steps through the candidate window without another proof, so an
/// islet with dozens of firing tiles costs one proof, not dozens. Occupied
/// tiles can connect a region even when they are unavailable as endpoints.
/// Far approaches may start on incomplete proof and replan as they walk.
/// When every open tile was condemned, `refused` holds one of each such group.
pub(super) fn pick_firing_tile(
    candidates: Vec<(i64, i32, i32, WorldPosition)>,
    (prove, mode): (bool, FiringArea),
    open: impl Fn(TileCoord) -> Result<bool, GameWorldError>,
    linked: impl Fn(TileCoord, TileCoord) -> Result<bool, GameWorldError>,
    can_stop: impl Fn(WorldPosition) -> bool,
    reachable: impl Fn(TileCoord) -> bool,
    refused: &mut Vec<TileCoord>,
) -> Result<Option<WorldPosition>, GameWorldError> {
    // Most candidates succeed on the first terrain proof. The
    // connectivity flood is needed only for a proven rejection.
    let mut usable = None;
    let mut condemned = BTreeSet::new();
    let mut proofs = 0;
    for &(_, y, x, at) in &candidates {
        let tile = TileCoord::new(x, y);
        let clear = match &usable {
            Some(tiles) => BTreeSet::contains(tiles, &tile),
            None => open(tile)?,
        };
        if !clear || condemned.contains(&tile) || !can_stop(at) {
            continue;
        }
        if prove && mode.needs_proof(proofs) {
            proofs += 1;
            if !reachable(tile) {
                let usable = match &mut usable {
                    Some(tiles) => tiles,
                    empty @ None => {
                        let mut tiles = BTreeSet::new();
                        for &(_, ty, tx, _) in &candidates {
                            let spot = TileCoord::new(tx, ty);
                            if open(spot)? {
                                tiles.insert(spot);
                            }
                        }
                        empty.insert(tiles)
                    }
                };
                refused.push(tile);
                let mut pending = vec![tile];
                condemned.insert(tile);
                while let Some(from) = pending.pop() {
                    for (dx, dy) in NEIGHBOURS {
                        let to = TileCoord::new(from.x + dx, from.y + dy);
                        if usable.contains(&to) && !condemned.contains(&to) && linked(from, to)? {
                            condemned.insert(to);
                            pending.push(to);
                        }
                    }
                }
                continue;
            }
        }
        refused.clear();
        return Ok(Some(at));
    }
    // An open tile that is only taken may be free at the next look.
    if usable.is_none_or(|tiles| tiles.len() > condemned.len()) {
        refused.clear();
    }
    Ok(None)
}
