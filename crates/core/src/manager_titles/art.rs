//! Which DE unit's civilisation record draws each manager role (#1977). Only the commanders'
//! type and DAT unit ids live here: the DAT's own per-civilisation graphic sets (a king, a
//! monk and a merchant of each region), its mounted envoy and its heroes. No art is invented;
//! a role without a row keeps the stock pose it has today.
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
const ARARIBOIA: u16 = 2641;
const ARARIBOIA_BOW: u16 = 2642;
const ARISTAGORAS: u16 = 2310;
const ARISTIDES: u16 = 2313;
const ARTAPHERNES: u16 = 2308;
const ATAULF: u16 = 453;
const ATTILA: u16 = 777;
const BAYINNAUNG: u16 = 1165;
const BERNARD: u16 = 1687;
const BOHEMOND: u16 = 1681;
const BRASIDAS: u16 = 2317;
const CAO_CAO: u16 = 1954;
const CLEITUS: u16 = 2401;
const CUMAN_CHIEF: u16 = 1268;
const CUNHAMBEBE: u16 = 2643;
const CUSI: u16 = 749;
const DAFYDD: u16 = 1685;
const DAGNAJAN: u16 = 1106;
const DATIS: u16 = 2309;
const DRACULA: u16 = 193;
const EINAR: u16 = 2727;
const GAJAH: u16 = 1157;
const GALVARINO: u16 = 2638;
const GIDAJAN: u16 = 1109;
const GILBERT: u16 = 1671;
const GUACOLDA: u16 = 2639;
const GUAN_YU: u16 = 2034;
const GUGLIELMO: u16 = 1072;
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
const LE_LOI: u16 = 1178;
const LIU_BEI: u16 = 1966;
const LLYWELYN: u16 = 1683;
const LUU: u16 = 1182;
const LYSANDER: u16 = 2318;
const OSMAN: u16 = 943;
const PACAL: u16 = 1069;
const PACANCHIQUE: u16 = 2640;
const PACHACUTI: u16 = 1074;
const PALADIN: u16 = 632;
const PERDICCAS: u16 = 2403;
const PHILIP: u16 = 1675;
const PRITHVIRAJ: u16 = 437;
const QUTLUGH: u16 = 1769;
const RAJENDRA: u16 = 1764;
const ROBIN_HOOD: u16 = 200;
const ROGER: u16 = 1679;
const SAVAR: u16 = 932;
const SUBOTAI: u16 = 698;
const SUMANGURU: u16 = 1080;
const SUNDA: u16 = 1160;
const SUNDJATA: u16 = 1035;
const SUN_CE: u16 = 2040;
const SUN_JIAN: u16 = 1978;
const SU_DING: u16 = 1073;
const TAMAR: u16 = 1822;
const TARIQ: u16 = 1036;
const THEMISTOCLES: u16 = 2315;
const THOROS: u16 = 1821;
const TOSTIG: u16 = 2724;
const ULF: u16 = 2722;
const ULRICH: u16 = 1727;
const VYTAUTAS: u16 = 1281;
const WALLACE: u16 = 432;
const YODIT: u16 = 1066;
const ZHANG_FEI: u16 = 2038;
const ZHOU_YU: u16 = 2044;
const ZIZKA: u16 = 1713;

/// The soldier a Captain fights as. Command still belongs to the officer role.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptainType {
    Infantry,
    Cavalry,
    Archer,
    CavalryArcher,
}

use CaptainType::*;

impl CaptainType {
    /// What the screens say under the Captain's title and on his Castle button.
    pub const fn leads(self) -> &'static str {
        match self {
            Infantry => "Leads on foot, hand to hand",
            Cavalry => "Leads mounted, hand to hand",
            Archer => "Leads on foot, ranged",
            CavalryArcher => "Leads mounted, ranged",
        }
    }

    /// The DAT armour and counter class of a Captain of this type.
    pub const fn dat_class(self) -> i16 {
        match self {
            Infantry => 6,
            Cavalry => 12,
            Archer => 0,
            CavalryArcher => 36,
        }
    }
}

/// The Captain's type and DE hero share one row, so the portrait, the field figure and
/// the combat profile always follow the same seat.
pub fn captain(civ: &str) -> Option<(CaptainType, u16)> {
    let (_, class, heroes) = heroes(civ)?;
    Some((*class, heroes[0]))
}

/// The stock army officer fights mounted. Civilisation games override the
/// menu portrait and field figure together through unit_for.
pub fn stock_general_portrait() -> Option<i16> {
    HEROES
        .iter()
        .find(|row| row.1 == Cavalry)
        .and_then(|row| unit_for(row.0, "General"))
        .and_then(|id| i16::try_from(id).ok())
}

type Heroes = (&'static str, CaptainType, [u16; 3]);

/// Each civilisation's Captain type, then its Captain, Vassal and Admiral, sorted by name.
/// The Captain is a hero who fights as that type; a civilisation's own where the DAT has
/// one that fits, else one of another people.
#[rustfmt::skip]
const HEROES: &[Heroes] = &[
    ("Achaemenids", CavalryArcher, [ARTAPHERNES, DATIS, ARISTAGORAS]),
    ("Armenians", Infantry, [GIDAJAN, TAMAR, SAVAR]),
    ("Athenians", Infantry, [THEMISTOCLES, ARISTIDES, PERDICCAS]),
    ("Aztecs", Infantry, [PACHACUTI, PACANCHIQUE, CUNHAMBEBE]),
    ("Bengalis", CavalryArcher, [PRITHVIRAJ, ARAIYAN, QUTLUGH]),
    ("Berbers", CavalryArcher, [TARIQ, SUNDJATA, SUMANGURU]),
    ("Bohemians", Cavalry, [ZIZKA, ULRICH, JOGAILA]),
    ("Britons", Archer, [ROBIN_HOOD, PALADIN, GILBERT]),
    ("Bulgarians", Cavalry, [IVAYLO, KONSTANTIN, DRACULA]),
    ("Burgundians", Cavalry, [PHILIP, JOHN_THE_FEARLESS, PALADIN]),
    ("Burmese", Infantry, [LE_LOI, LE_LAI, SUNDA]),
    ("Byzantines", Cavalry, [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Celts", Infantry, [WALLACE, LLYWELYN, DAFYDD]),
    ("Chinese", Archer, [SU_DING, LE_LAI, SUN_CE]),
    ("Cumans", CavalryArcher, [KOTYAN, CUMAN_CHIEF, KHAN]),
    ("Danes", Infantry, [HARALD, TOSTIG, ULF]),
    ("Dravidians", Infantry, [GAJAH, ARAIYAN, PRITHVIRAJ]),
    ("Ethiopians", Archer, [EINAR, DAGNAJAN, GIDAJAN]),
    ("Franks", Cavalry, [JOAN, BERNARD, PALADIN]),
    ("Georgians", Cavalry, [THOROS, TAMAR, SAVAR]),
    ("Goths", Infantry, [ATAULF, ALARIC, ULRICH]),
    ("Gurjaras", Cavalry, [RAJENDRA, ARAIYAN, QUTLUGH]),
    ("Hindustanis", CavalryArcher, [QUTLUGH, PRITHVIRAJ, ARAIYAN]),
    ("Huns", CavalryArcher, [KHAN, ATTILA, SUBOTAI]),
    ("Inca", Infantry, [PACHACUTI, CUSI, CUNHAMBEBE]),
    ("Italians", Archer, [GUGLIELMO, GILBERT, BERNARD]),
    ("Japanese", Infantry, [LE_LOI, SUN_CE, SUN_JIAN]),
    ("Jurchens", CavalryArcher, [KHAN, SUBOTAI, KUSHLUK]),
    ("Khitans", CavalryArcher, [KHAN, KUSHLUK, SUBOTAI]),
    ("Khmer", Cavalry, [LE_LAI, SUN_CE, BAYINNAUNG]),
    ("Koreans", Archer, [SU_DING, SUN_CE, SUN_JIAN]),
    ("Lithuanians", Cavalry, [ALGIRDAS, KESTUTIS, VYTAUTAS]),
    ("Macedonians", Cavalry, [ALEXANDER, PERDICCAS, CLEITUS]),
    ("Magyars", CavalryArcher, [KOTYAN, DRACULA, PALADIN]),
    ("Malay", Infantry, [GAJAH, SUNDA, LE_LAI]),
    ("Malians", Infantry, [YODIT, SUMANGURU, SUNDJATA]),
    ("Mapuche", Cavalry, [LAUTARO, GALVARINO, GUACOLDA]),
    ("Maya", Archer, [PACAL, PACANCHIQUE, CUNHAMBEBE]),
    ("Mongols", CavalryArcher, [KHAN, SUBOTAI, KUSHLUK]),
    ("Muisca", Archer, [PACAL, PACHACUTI, CUNHAMBEBE]),
    ("Persians", Cavalry, [ISMAIL, SAVAR, OSMAN]),
    ("Poles", Cavalry, [JOGAILA, JADWIGA, ULRICH]),
    ("Portuguese", Cavalry, [PALADIN, GILBERT, BERNARD]),
    ("Puru", Cavalry, [RAJENDRA, PRITHVIRAJ, ARAIYAN]),
    ("Romans", Infantry, [ARISTIDES, PERDICCAS, CLEITUS]),
    ("Saracens", CavalryArcher, [OSMAN, ISMAIL, TARIQ]),
    ("Saxons", Infantry, [LLYWELYN, PALADIN, GILBERT]),
    ("Shu", Infantry, [ZHANG_FEI, GUAN_YU, LIU_BEI]),
    ("Sicilians", Infantry, [DAFYDD, ROGER, BOHEMOND]),
    ("Slavs", Infantry, [ULF, DRACULA, PALADIN]),
    ("Spanish", Cavalry, [PALADIN, GILBERT, BERNARD]),
    ("Spartans", Infantry, [LYSANDER, BRASIDAS, CLEITUS]),
    ("Tatars", CavalryArcher, [KHAN, SUBOTAI, KUSHLUK]),
    ("Teutons", Infantry, [WALLACE, JOGAILA, KESTUTIS]),
    ("Thracians", Infantry, [BRASIDAS, PERDICCAS, CLEITUS]),
    ("Tupi", Archer, [ARARIBOIA_BOW, ARARIBOIA, PACHACUTI]),
    ("Turks", CavalryArcher, [OSMAN, ISMAIL, TARIQ]),
    ("Varangians", Infantry, [HARALD, HALLDOR, ULF]),
    ("Vietnamese", Archer, [LUU, LE_LAI, SUN_CE]),
    ("Vikings", Infantry, [HARALD, ULF, HALLDOR]),
    ("Wei", Cavalry, [CAO_CAO, LE_LAI, LE_LOI]),
    ("Wu", Archer, [ZHOU_YU, SUN_CE, SUN_JIAN]),
];

fn heroes(civ: &str) -> Option<&'static Heroes> {
    let at = HEROES.binary_search_by_key(&civ, |row| row.0).ok()?;
    Some(&HEROES[at])
}

/// Every role this module draws, with the DAT unit its civilisation record supplies for
/// `civ`. `None` keeps the role's stock pose.
pub fn unit_for(civ: &str, role: &str) -> Option<u16> {
    match role {
        "King" | "Governor" | "Pioneer" => Some(KING),
        "Steward" | "Merchant" => Some(MERCHANT),
        "Abbot" => Some(MONK),
        "Ranger" => Some(ENVOY),
        // Draw a different hero of the same arm from the installed roster.
        // Skip the other local officers as well as the Captain himself.
        "General" => {
            let at = HEROES.binary_search_by_key(&civ, |row| row.0).ok()?;
            let (_, arm, local) = HEROES[at];
            HEROES[at + 1..]
                .iter()
                .chain(&HEROES[..at])
                .find(|row| row.1 == arm && !local.contains(&row.2[0]))
                .map(|row| row.2[0])
        }
        "Captain" => heroes(civ).map(|own| own.2[0]),
        "Vassal" => heroes(civ).map(|own| own.2[1]),
        "Admiral" => heroes(civ).map(|own| own.2[2]),
        _ => None,
    }
}
