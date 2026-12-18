/// Actor-record tag bit: the unit is trading blows with an enemy right now.
/// It sits above the unit kind (`kind + 1) << 4`), so older readers that mask
/// the kind keep working, and the far view can tell a fight from two armies
/// standing close.
pub(crate) const TRADING_BLOWS: f64 = (1u32 << 20) as f64;

/// An attack order whose target is farther than this is a march, not a blow.
const CONTACT_TILES: f64 = 12.0;

/// A unit trades blows while it attacks something of another player within
/// `CONTACT_TILES` of itself. `target` is the target's owner and position,
/// when it is a known unit or building.
pub(crate) fn trading_blows<P: PartialEq>(
    attacking: bool,
    player: P,
    at: [f64; 2],
    target: Option<(P, [f64; 2])>,
) -> bool {
    attacking
        && target.is_some_and(|(owner, to)| {
            owner != player && (to[0] - at[0]).hypot(to[1] - at[1]) <= CONTACT_TILES
        })
}
