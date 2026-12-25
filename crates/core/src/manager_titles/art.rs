//! Which DE unit's civilisation record draws each manager role (#1977). Only DAT unit ids
//! live here: the DAT's own per-civilisation graphic sets (a king, a monk and a merchant of
//! each region), its mounted envoy and its heroes. No art is invented; a role without a row
//! keeps the stock pose it has today.
//!
//! The civilisation names are those of `web/interface/hierarchy/titles.js`.

/// The King (`KINGX`): the DAT draws it in the civilisation's region (west, asia, orie,
/// nors, ceas, seas, afri, ande, meso, antiquity).
const KING: u16 = 434;
/// The Monk (`MONKX`): west, medi, slav, orie, asia, indi, ceas, nors, afri, ande, meso.
const MONK: u16 = 125;
/// The Merchant (`MERCHANT`): west, asia, orie, afri, meso, antiquity.
const MERCHANT: u16 = 1572;
/// The mounted envoy (`HENVOY`), drawing every civilisation's Ranger.
const ENVOY: u16 = 1186;

// The heroes, by the name the table below uses.
const ALARIC: u16 = 223;
const ALEXANDER: u16 = 2398;
const ALGIRDAS: u16 = 1725;
const ARAIYAN: u16 = 1766;
const ATTILA: u16 = 777;
const BAYINNAUNG: u16 = 1165;
const BERNARD: u16 = 1687;
const BOHEMOND: u16 = 1681;
const CAO_CAO: u16 = 1954;
const CLEITUS: u16 = 2401;
const CUMAN_CHIEF: u16 = 1268;
const CUNHAMBEBE: u16 = 2643;
const DRACULA: u16 = 193;
const GILBERT: u16 = 1671;
const GUAN_YU: u16 = 2034;
const HALLDOR: u16 = 2723;
const HARALD: u16 = 2721;
const ISMAIL: u16 = 1815;
const IVAYLO: u16 = 1265;
const JADWIGA: u16 = 1715;
const JOAN: u16 = 629;
const JOGAILA: u16 = 1718;
const JOHN_THE_FEARLESS: u16 = 1673;
const KESTUTIS: u16 = 1721;
const KHAN: u16 = 1275;
const KONSTANTIN: u16 = 1266;
const KOTYAN: u16 = 1267;
const KUSHLUK: u16 = 702;
const LAUTARO: u16 = 2637;
const LE_LAI: u16 = 1180;
const LONGSHANKS: u16 = 1669;
const OSMAN: u16 = 943;
const PACANCHIQUE: u16 = 2640;
const PACHACUTI: u16 = 1074;
const PALADIN: u16 = 632;
const PERDICCAS: u16 = 2403;
const PHILIP: u16 = 1675;
const PRITHVIRAJ: u16 = 437;
const QUTLUGH: u16 = 1769;
const RAJENDRA: u16 = 1764;
const ROBERT: u16 = 1677;
const ROGER: u16 = 1679;
const SAVAR: u16 = 932;
const SUBOTAI: u16 = 698;
const SUMANGURU: u16 = 1080;
const SUNDA: u16 = 1160;
const SUNDJATA: u16 = 1035;
const SUN_CE: u16 = 2040;
const SUN_JIAN: u16 = 1978;
const SUN_QUAN: u16 = 2042;
const TAMAR: u16 = 1822;
const TARIQ: u16 = 1036;
const THOROS: u16 = 1821;
const TOSTIG: u16 = 2724;
const ULF: u16 = 2722;
const ULRICH: u16 = 1727;
const YODIT: u16 = 1066;
const ZHANG_FEI: u16 = 2038;
const ZIZKA: u16 = 1713;

/// Each civilisation's General, Vassal and Captain, sorted by name: a civilisation's own
/// hero where the DAT has one, else one of its region's.
#[rustfmt::skip]
const HEROES: &[(&str, [u16; 3])] = &[
    ("Achaemenids", [OSMAN, ISMAIL, TARIQ]),
    ("Armenians", [THOROS, TAMAR, SAVAR]),
    ("Athenians", [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Aztecs", [PACHACUTI, PACANCHIQUE, CUNHAMBEBE]),
    ("Bengalis", [PRITHVIRAJ, ARAIYAN, QUTLUGH]),
    ("Berbers", [TARIQ, SUNDJATA, SUMANGURU]),
    ("Bohemians", [ZIZKA, ULRICH, JOGAILA]),
    ("Britons", [LONGSHANKS, PALADIN, GILBERT]),
    ("Bulgarians", [IVAYLO, KONSTANTIN, DRACULA]),
    ("Burgundians", [PHILIP, JOHN_THE_FEARLESS, PALADIN]),
    ("Burmese", [BAYINNAUNG, LE_LAI, SUNDA]),
    ("Byzantines", [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Celts", [PALADIN, GILBERT, BERNARD]),
    ("Chinese", [CAO_CAO, LE_LAI, SUN_CE]),
    ("Cumans", [KOTYAN, CUMAN_CHIEF, KHAN]),
    ("Danes", [HARALD, TOSTIG, ULF]),
    ("Dravidians", [RAJENDRA, ARAIYAN, PRITHVIRAJ]),
    ("Ethiopians", [YODIT, SUNDJATA, SUMANGURU]),
    ("Franks", [JOAN, PALADIN, GILBERT]),
    ("Georgians", [TAMAR, THOROS, SAVAR]),
    ("Goths", [ALARIC, ULRICH, JOGAILA]),
    ("Gurjaras", [PRITHVIRAJ, ARAIYAN, QUTLUGH]),
    ("Hindustanis", [QUTLUGH, PRITHVIRAJ, ARAIYAN]),
    ("Huns", [ATTILA, KHAN, SUBOTAI]),
    ("Inca", [PACHACUTI, PACANCHIQUE, CUNHAMBEBE]),
    ("Italians", [PALADIN, GILBERT, BERNARD]),
    ("Japanese", [LE_LAI, SUN_CE, SUN_JIAN]),
    ("Jurchens", [KHAN, SUBOTAI, KUSHLUK]),
    ("Khitans", [KUSHLUK, KHAN, SUBOTAI]),
    ("Khmer", [LE_LAI, SUN_CE, BAYINNAUNG]),
    ("Koreans", [LE_LAI, SUN_CE, SUN_JIAN]),
    ("Lithuanians", [ALGIRDAS, KESTUTIS, ULRICH]),
    ("Macedonians", [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Magyars", [IVAYLO, DRACULA, KONSTANTIN]),
    ("Malay", [SUNDA, LE_LAI, BAYINNAUNG]),
    ("Malians", [SUNDJATA, SUMANGURU, YODIT]),
    ("Mapuche", [LAUTARO, PACHACUTI, PACANCHIQUE]),
    ("Maya", [PACHACUTI, PACANCHIQUE, CUNHAMBEBE]),
    ("Mongols", [KHAN, SUBOTAI, KUSHLUK]),
    ("Muisca", [PACANCHIQUE, PACHACUTI, CUNHAMBEBE]),
    ("Persians", [ISMAIL, OSMAN, TARIQ]),
    ("Poles", [JADWIGA, JOGAILA, ULRICH]),
    ("Portuguese", [PALADIN, GILBERT, BERNARD]),
    ("Puru", [PRITHVIRAJ, ARAIYAN, QUTLUGH]),
    ("Romans", [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Saracens", [OSMAN, ISMAIL, TARIQ]),
    ("Saxons", [PALADIN, GILBERT, BERNARD]),
    ("Shu", [GUAN_YU, ZHANG_FEI, LE_LAI]),
    ("Sicilians", [ROBERT, ROGER, BOHEMOND]),
    ("Slavs", [IVAYLO, DRACULA, KONSTANTIN]),
    ("Spanish", [PALADIN, GILBERT, BERNARD]),
    ("Spartans", [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Tatars", [KHAN, SUBOTAI, KUSHLUK]),
    ("Teutons", [ULRICH, JOGAILA, KESTUTIS]),
    ("Thracians", [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Tupi", [CUNHAMBEBE, PACHACUTI, PACANCHIQUE]),
    ("Turks", [OSMAN, ISMAIL, TARIQ]),
    ("Varangians", [ULF, TOSTIG, HALLDOR]),
    ("Vietnamese", [LE_LAI, SUN_CE, BAYINNAUNG]),
    ("Vikings", [TOSTIG, ULF, HALLDOR]),
    ("Wei", [CAO_CAO, LE_LAI, SUN_CE]),
    ("Wu", [SUN_QUAN, SUN_CE, SUN_JIAN]),
];

fn heroes(civ: &str) -> Option<[u16; 3]> {
    let at = HEROES.binary_search_by_key(&civ, |row| row.0).ok()?;
    Some(HEROES[at].1)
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
        "Vassal" => heroes(civ).map(|own| own[1]),
        "Captain" => heroes(civ).map(|own| own[2]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_one_sorted_row_for_every_civilisation() {
        assert!(HEROES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        let table = HEROES.iter().map(|row| row.0);
        assert!(table.eq(crate::CIV_TITLES.iter().map(|row| row.0)));
    }

    #[test]
    fn general_vassal_and_captain_are_three_different_figures() {
        for (civ, [general, vassal, captain]) in HEROES {
            assert!(general != vassal, "{civ}");
            assert!(general != captain, "{civ}");
            assert!(vassal != captain, "{civ}");
        }
    }

    #[test]
    fn the_americas_get_no_hero_from_elsewhere() {
        for civ in ["Aztecs", "Inca", "Mapuche", "Maya", "Muisca", "Tupi"] {
            for hero in heroes(civ).unwrap() {
                assert!(
                    [PACHACUTI, PACANCHIQUE, CUNHAMBEBE, LAUTARO].contains(&hero),
                    "{civ}: {hero}"
                );
            }
        }
    }

    #[test]
    fn an_unknown_civilisation_keeps_the_stock_heroes() {
        assert!(unit_for("Nowhere", "General").is_none());
        assert!(unit_for("Britons", "Spymaster").is_none());
    }
}
