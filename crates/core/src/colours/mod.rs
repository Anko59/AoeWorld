//! One palette for bodies, contours, minimap dots and the admin panel. Player
//! IDs are zero based.
use crate::PlayerId;

pub const PLAYER_COLOURS: [[u8; 3]; 8] = [
    [65, 145, 245],
    [245, 65, 65],
    [50, 190, 65],
    [245, 220, 40],
    [40, 220, 220],
    [175, 65, 220],
    [160, 160, 160],
    [245, 145, 40],
];

/// The place of a player's colour in the palette of 104. The viewer `local` has
/// the colour they chose; whoever would have it takes the viewer's.
pub fn player_index(player: PlayerId, local: PlayerId, chosen: [u8; 3]) -> u8 {
    let local_slot = usize::from(local.0) % 8;
    let chosen_slot = PLAYER_COLOURS
        .iter()
        .position(|c| *c == chosen)
        .unwrap_or(local_slot);
    let slot = usize::from(player.0) % 8;
    let slot = if slot == local_slot {
        chosen_slot
    } else if slot == chosen_slot {
        local_slot
    } else {
        slot
    };
    ((usize::from(player.0) / 8 % 13) * 8 + slot) as u8
}

/// A player's colour as the viewer `local` sees it.
pub fn player_colour(player: PlayerId, local: PlayerId, chosen: [u8; 3]) -> [u8; 3] {
    palette_colour(player_index(player, local, chosen))
}

/// Eight colours in thirteen shades.
pub fn palette_colour(index: u8) -> [u8; 3] {
    let colour = PLAYER_COLOURS[usize::from(index % 8)];
    let band = usize::from(index / 8);
    colour.map(|c| {
        let c = u32::from(c);
        if band % 2 == 1 {
            ((c * (100 - band.div_ceil(2) as u32 * 9) + 50) / 100) as u8
        } else {
            (c + ((255 - c) * (band as u32 / 2 * 7) + 50) / 100) as u8
        }
    })
}
