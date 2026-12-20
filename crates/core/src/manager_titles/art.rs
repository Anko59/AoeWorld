//! Which DE unit's civilisation record draws each manager role (#1977). Only DAT unit ids
//! live here: the DAT's own per-civilisation graphic sets (a king, a monk and a merchant of
//! each region) and its generic hero cavalry. No art is invented; a role without a row keeps
//! the stock pose it has today.
//!
//! The groups are the cultural groups of `web/interface/hierarchy/titles.js`.

/// The King (`KINGX`): the DAT draws it in the civilisation's region (west, asia, orie,
/// nors, ceas, seas, afri, ande, meso, antiquity).
pub const KING: u16 = 434;
/// The Monk (`MONKX`): west, medi, slav, orie, asia, indi, ceas, nors, afri, ande, meso.
pub const MONK: u16 = 125;
/// The Merchant (`MERCHANT`): west, asia, orie, afri, meso, antiquity.
pub const MERCHANT: u16 = 1572;
/// `HLELAI`, drawn with the generic Asian hero cavalry.
pub const HERO_ASIAN: u16 = 1180;
/// `HSUNDJATA`, drawn with the generic African hero cavalry.
pub const HERO_AFRICAN: u16 = 1035;

/// Every role this module draws, with the DAT unit its civilisation record supplies for a
/// civilisation of `group`. `None` keeps the role's stock pose (a gap).
pub fn unit_for(group: &str, role: &str) -> Option<u16> {
    match role {
        "Steward" | "Governor" | "Vassal" | "Captain" | "Pioneer" => Some(KING),
        "Abbot" => Some(MONK),
        "Merchant" => Some(MERCHANT),
        "General" => match group {
            "east_asia" | "southeast_asia" => Some(HERO_ASIAN),
            "africa" => Some(HERO_AFRICAN),
            _ => None,
        },
        _ => None,
    }
}

/// Every unit `unit_for` can name for `role`: the client takes the first one the
/// owner's civilisation has art for.
pub fn candidates(role: &str) -> &'static [u16] {
    match role {
        "Steward" | "Governor" | "Vassal" | "Captain" | "Pioneer" => &[KING],
        "Abbot" => &[MONK],
        "Merchant" => &[MERCHANT],
        "General" => &[HERO_ASIAN, HERO_AFRICAN],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLES: [&str; 9] = [
        "Steward", "Governor", "Vassal", "General", "Captain", "Abbot", "Ranger", "Merchant",
        "Pioneer",
    ];
    const GROUPS: [&str; 14] = [
        "west",
        "central",
        "nordic",
        "slavic",
        "caucasus",
        "mediterranean",
        "middle_east",
        "steppe",
        "south_asia",
        "southeast_asia",
        "east_asia",
        "africa",
        "mesoamerica",
        "south_america",
    ];

    #[test]
    fn every_unit_a_group_gets_is_a_candidate_of_the_role() {
        for role in ROLES {
            for group in GROUPS {
                if let Some(unit) = unit_for(group, role) {
                    assert!(candidates(role).contains(&unit), "{group} {role}");
                }
            }
        }
    }

    #[test]
    fn roles_without_art_keep_their_stock_pose() {
        assert!(unit_for("west", "Ranger").is_none());
        assert!(unit_for("west", "General").is_none());
        assert!(candidates("Ranger").is_empty());
    }
}
