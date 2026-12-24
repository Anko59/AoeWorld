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
/// `HENVOY`, the mounted envoy: the Ranger.
pub const ENVOY: u16 = 1186;

/// The heroes who draw one civilisation's General, Captain and Vassal. An id stands
/// for one of the three roles only, so a client can tell the role from the id.
type Heroes = [u16; 3];

/// A region's heroes, for a civilisation with none of its own. Mesoamerica has no
/// hero in the DAT and borrows the Andes'.
fn region_heroes(group: &str) -> Option<Heroes> {
    Some(match group {
        "west" => [632, 1671, 1687],            // paladin, Gilbert, Bernard
        "central" => [1727, 1718, 1721],        // Ulrich, Jogaila, Kestutis
        "nordic" => [2724, 2722, 2723],         // Tostig, Ulf, Halldor
        "slavic" => [1265, 1266, 193],          // Ivaylo, Konstantin, Vlad
        "caucasus" => [1822, 1821, 932],        // Tamar, Thoros, savar
        "mediterranean" => [2398, 2403, 2401],  // Alexander, Perdiccas, Cleitus
        "middle_east" => [943, 1815, 1036],     // Osman, Ismail, Tariq
        "steppe" => [1275, 698, 702],           // khan, Subotai, Kushluk
        "south_asia" => [437, 1766, 1769],      // Prithviraj, Araiyan, Qutlugh
        "southeast_asia" => [1180, 1165, 1160], // Le Lai, Bayinnaung, Sunda
        "east_asia" => [1180, 2040, 1978],      // Asian cavalry, Sun Ce, Sun Jian
        "africa" => [1035, 1080, 1066],         // Sundjata, Sumanguru, Yodit
        "mesoamerica" | "south_america" => [1074, 2640, 2643], // Pachacuti, Pacanchique, Cunhambebe
        _ => return None,
    })
}

/// A civilisation's own heroes where the DAT has them, else its region's.
fn heroes(civ: &str) -> Option<Heroes> {
    let mut own = region_heroes(super::civilisation_group(civ)?)?;
    match civ {
        "Britons" => own[0] = 1669,                  // Edward Longshanks
        "Franks" => own[0] = 629,                    // Joan
        "Burgundians" => own = [1675, 1673, own[2]], // Philip, John
        "Sicilians" => own = [1677, 1679, 1681],     // Robert, Roger, Bohemond
        "Goths" => own[0] = 223,                     // Alaric
        "Poles" => own[0] = 1715,                    // Jadwiga
        "Bohemians" => own[0] = 1713,                // Zizka
        "Lithuanians" => own[0] = 1725,              // Algirdas
        "Danes" => own[0] = 2721,                    // Harald
        "Huns" => own[0] = 777,                      // Attila
        "Cumans" => own = [1267, own[1], 1268],      // Kotyan, the Cuman chief
        "Dravidians" => own[0] = 1764,               // Rajendra
        "Chinese" | "Wei" => own[0] = 1954,          // Cao Cao
        "Shu" => own = [2034, 2038, own[2]],         // Guan Yu, Zhang Fei
        "Wu" => own[0] = 2042,                       // Sun Quan
        "Berbers" => own[2] = 1036,                  // Tariq
        "Mapuche" => own[0] = 2637,                  // Lautaro
        _ => {}
    }
    Some(own)
}

/// Every role this module draws, with the DAT unit its civilisation record supplies for
/// `civ`. `None` keeps the role's stock pose.
pub fn unit_for(civ: &str, role: &str) -> Option<u16> {
    match role {
        "Governor" | "Pioneer" => Some(KING),
        "Steward" | "Merchant" => Some(MERCHANT),
        "Abbot" => Some(MONK),
        "Ranger" => Some(ENVOY),
        "General" => heroes(civ).map(|own| own[0]),
        "Captain" => heroes(civ).map(|own| own[1]),
        "Vassal" => heroes(civ).map(|own| own[2]),
        _ => None,
    }
}

/// Every unit `unit_for` can name for `role`: the client takes the first one the
/// owner's civilisation has art for.
pub fn candidates(role: &str) -> &'static [u16] {
    match role {
        "Governor" | "Pioneer" => &[KING],
        "Steward" | "Merchant" => &[MERCHANT],
        "Abbot" => &[MONK],
        "Ranger" => &[ENVOY],
        "General" => &[
            632, 1669, 629, 1675, 1677, 1727, 223, 1715, 1713, 1725, 2724, 2721, 1265, 1822, 2398,
            943, 1275, 777, 1267, 437, 1764, 1180, 1954, 2034, 2042, 1035, 1074, 2637,
        ],
        "Captain" => &[
            1671, 1673, 1679, 1718, 2722, 1266, 1821, 2403, 1815, 698, 1766, 1165, 2040, 2038,
            1080, 2640,
        ],
        "Vassal" => &[
            1687, 1681, 1721, 2723, 193, 932, 2401, 1036, 702, 1268, 1769, 1160, 1978, 1066, 2643,
        ],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_civilisation_gets_a_figure_of_its_own_for_each_role_it_can_train() {
        for (civ, _, _) in crate::CIV_TITLES {
            let mut seen = Vec::new();
            for role in [
                "Steward", "Governor", "Vassal", "General", "Abbot", "Ranger",
            ] {
                let unit = unit_for(civ, role).unwrap();
                assert!(candidates(role).contains(&unit), "{civ} {role}");
                assert!(!seen.contains(&unit), "{civ} {role}");
                seen.push(unit);
            }
        }
    }

    #[test]
    fn a_hero_stands_for_one_role_only() {
        let roles = ["General", "Captain", "Vassal"];
        for (at, role) in roles.iter().enumerate() {
            for other in &roles[at + 1..] {
                assert!(
                    candidates(role)
                        .iter()
                        .all(|id| !candidates(other).contains(id)),
                    "{role} {other}"
                );
            }
        }
    }

    #[test]
    fn an_unknown_civilisation_keeps_the_stock_heroes() {
        assert!(unit_for("Nowhere", "General").is_none());
        assert!(candidates("Spy").is_empty());
    }
}
