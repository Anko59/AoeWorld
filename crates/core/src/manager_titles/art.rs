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
/// The mounted envoy (`HENVOY`), drawing every civilisation's Ranger.
pub const ENVOY: u16 = 1186;
/// Three mounted heroes shared by region draw the Vassal: Bernard, Kushluk and Tariq.
/// The art pack has room for these, not yet for a hero of each civilisation (#1584).
pub const VASSAL_EUROPE: u16 = 1687;
pub const VASSAL_ASIA: u16 = 702;
pub const VASSAL_SOUTH: u16 = 1036;

/// Every role this module draws, with the DAT unit its civilisation record supplies for a
/// civilisation of `group`. `None` keeps the role's stock pose (a gap).
pub fn unit_for(group: &str, role: &str) -> Option<u16> {
    match role {
        "Governor" | "Captain" | "Pioneer" => Some(KING),
        "Steward" | "Merchant" => Some(MERCHANT),
        "Abbot" => Some(MONK),
        "Ranger" => Some(ENVOY),
        "Vassal" => Some(match group {
            "steppe" | "south_asia" | "southeast_asia" | "east_asia" => VASSAL_ASIA,
            "middle_east" | "africa" => VASSAL_SOUTH,
            _ => VASSAL_EUROPE,
        }),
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
        "Governor" | "Captain" | "Pioneer" => &[KING],
        "Steward" | "Merchant" => &[MERCHANT],
        "Abbot" => &[MONK],
        "Ranger" => &[ENVOY],
        "Vassal" => &[VASSAL_EUROPE, VASSAL_ASIA, VASSAL_SOUTH],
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
        assert!(unit_for("west", "General").is_none());
    }

    #[test]
    fn a_vassal_never_looks_like_a_governor_steward_general_or_ranger() {
        for group in GROUPS {
            let vassal = unit_for(group, "Vassal");
            for role in ["Governor", "Steward", "General", "Ranger", "Abbot"] {
                assert_ne!(vassal, unit_for(group, role), "{group} {role}");
            }
        }
    }
}
