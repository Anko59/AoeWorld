//! Where each imported civilisation comes from. Seats without an explicit
//! choice share out the civilisations by the great-circle distance between
//! their starts and the homelands on the real map: each civilisation appears
//! when there are seats enough, and none takes much more than its share.
use aoe_simulation::civilisation::CivilisationRules;

/// Latitude and longitude in degrees of a historical seat of power.
type Anchor = (f64, f64);

/// Every civilisation the DE import yields, by its imported name, with one or
/// a few historical centres. The antiquity (Chronicles) civilisations close it.
pub(crate) const HOMELANDS: &[(&str, &[Anchor])] = &[
    ("Britons", &[(51.51, -0.13), (53.96, -1.08)]), // London, York
    ("Franks", &[(48.86, 2.35), (50.78, 6.08)]),    // Paris, Aachen
    ("Goths", &[(47.0, 29.0)]),                     // Dniester, the Gothic heartland
    ("Teutons", &[(49.45, 11.08), (54.04, 19.03)]), // Nuremberg, Marienburg
    // Kyoto, Kamakura, Dazaifu
    (
        "Japanese",
        &[(35.01, 135.77), (35.32, 139.55), (33.52, 130.52)],
    ),
    // Chang'an, Beijing, Hangzhou, Guangzhou
    (
        "Chinese",
        &[
            (34.27, 108.95),
            (39.90, 116.40),
            (30.27, 120.16),
            (23.13, 113.26),
        ],
    ),
    // Constantinople, Thessaloniki, Trebizond
    (
        "Byzantines",
        &[(41.01, 28.98), (40.64, 22.94), (41.0, 39.72)],
    ),
    // Isfahan, Tabriz, Nishapur
    (
        "Persians",
        &[(32.65, 51.67), (38.08, 46.29), (36.21, 58.80)],
    ),
    // Cairo, Damascus, Baghdad, Mecca
    (
        "Saracens",
        &[
            (30.04, 31.24),
            (33.51, 36.29),
            (33.32, 44.37),
            (21.42, 39.83),
        ],
    ),
    ("Turks", &[(37.87, 32.48), (39.93, 32.86)]), // Konya, Ankara
    // Trondheim, Bergen, Uppsala, Reykjavik
    (
        "Vikings",
        &[
            (63.43, 10.40),
            (60.39, 5.32),
            (59.86, 17.64),
            (64.15, -21.94),
        ],
    ),
    ("Mongols", &[(47.20, 102.82), (48.0, 109.0)]), // Karakorum, the Khentii
    ("Celts", &[(53.35, -6.26), (56.42, -3.45)]),   // Dublin, Scone
    // Burgos, Seville, Valencia
    ("Spanish", &[(42.34, -3.70), (37.39, -5.98), (39.47, -0.38)]),
    ("Aztecs", &[(19.43, -99.13)]),                   // Tenochtitlan
    ("Maya", &[(20.68, -88.57), (17.22, -89.62)]),    // Chichen Itza, Tikal
    ("Huns", &[(46.25, 20.15)]),                      // the Tisza plain
    ("Koreans", &[(37.97, 126.55), (35.86, 129.22)]), // Kaesong, Gyeongju
    // Venice, Genoa, Florence
    ("Italians", &[(45.44, 12.32), (44.41, 8.93), (43.77, 11.25)]),
    ("Hindustanis", &[(28.61, 77.21), (31.55, 74.34)]), // Delhi, Lahore
    ("Inca", &[(-13.53, -71.97), (-0.18, -78.47)]),     // Cusco, Quito
    ("Magyars", &[(47.79, 18.74), (47.19, 18.41)]),     // Esztergom, Szekesfehervar
    ("Slavs", &[(50.45, 30.52), (55.76, 37.62)]),       // Kiev, Moscow
    ("Portuguese", &[(38.72, -9.14), (41.15, -8.61)]),  // Lisbon, Porto
    // Aksum, Lalibela, Gondar
    (
        "Ethiopians",
        &[(14.13, 38.72), (12.03, 39.04), (12.61, 37.47)],
    ),
    // Niani, Timbuktu, Gao
    ("Malians", &[(11.38, -8.38), (16.77, -3.0), (16.27, -0.04)]),
    // Marrakesh, Fez, Kairouan
    ("Berbers", &[(31.63, -8.01), (34.03, -5.0), (35.68, 10.10)]),
    ("Khmer", &[(13.41, 103.87)]), // Angkor
    // Malacca, Palembang, Trowulan
    ("Malay", &[(2.19, 102.25), (-2.99, 104.76), (-7.56, 112.38)]),
    ("Burmese", &[(21.17, 94.86), (17.33, 96.48)]), // Bagan, Pegu
    ("Vietnamese", &[(21.03, 105.85), (16.46, 107.59)]), // Thang Long, Hue
    // Veliko Tarnovo, Pliska, Ohrid
    (
        "Bulgarians",
        &[(43.08, 25.63), (43.37, 27.12), (41.12, 20.80)],
    ),
    // Kazan, Sarai, Bakhchysarai, Samarkand
    (
        "Tatars",
        &[
            (55.79, 49.12),
            (47.27, 47.13),
            (44.75, 33.86),
            (39.65, 66.96),
        ],
    ),
    // The Dnieper, Don and Kazakh steppes
    ("Cumans", &[(47.5, 34.5), (48.0, 40.0), (49.0, 62.0)]),
    ("Lithuanians", &[(54.69, 25.28)]),               // Vilnius
    ("Burgundians", &[(47.32, 5.04), (51.21, 3.22)]), // Dijon, Bruges
    ("Sicilians", &[(38.12, 13.36), (40.85, 14.27)]), // Palermo, Naples
    ("Poles", &[(50.06, 19.94), (52.53, 17.60)]),     // Krakow, Gniezno
    ("Bohemians", &[(50.08, 14.43)]),                 // Prague
    // Thanjavur, Madurai, Kanchipuram
    (
        "Dravidians",
        &[(10.79, 79.14), (9.93, 78.12), (12.83, 79.70)],
    ),
    ("Bengalis", &[(24.87, 88.13), (23.65, 90.60)]), // Gauda, Sonargaon
    ("Gurjaras", &[(23.85, 72.12), (23.18, 75.78)]), // Anhilwara Patan, Ujjain
    ("Romans", &[(41.90, 12.50)]),                   // Rome
    // Ani, Dvin, Sis
    (
        "Armenians",
        &[(40.51, 43.57), (40.0, 44.58), (37.57, 35.80)],
    ),
    ("Georgians", &[(41.72, 44.79), (42.27, 42.70)]), // Tbilisi, Kutaisi
    ("Shu", &[(30.66, 104.07)]),                      // Chengdu
    ("Wu", &[(32.06, 118.80), (30.55, 114.30)]),      // Jianye, Wuchang
    ("Wei", &[(34.62, 112.45), (36.33, 114.37)]),     // Luoyang, Ye
    ("Jurchens", &[(45.50, 126.95)]),                 // Huining
    ("Khitans", &[(43.97, 119.38)]),                  // Shangjing
    ("Muisca", &[(4.71, -74.07), (5.53, -73.36)]),    // Bacata, Hunza
    ("Mapuche", &[(-38.74, -72.60), (-36.83, -73.05)]), // Temuco, Concepcion
    // Rio de Janeiro, Sao Paulo, Salvador
    (
        "Tupi",
        &[(-22.91, -43.17), (-23.55, -46.63), (-12.97, -38.50)],
    ),
    ("Saxons", &[(51.06, -1.31), (52.63, -1.69)]), // Winchester, Tamworth
    ("Varangians", &[(58.52, 31.27), (59.99, 32.30)]), // Novgorod, Staraya Ladoga
    ("Danes", &[(55.64, 12.08), (55.76, 9.42)]),   // Roskilde, Jelling
    // Persepolis, Susa
    ("Achaemenids", &[(29.94, 52.89), (32.19, 48.26)]),
    ("Athenians", &[(37.98, 23.73)]),            // Athens
    ("Spartans", &[(37.08, 22.43)]),             // Sparta
    ("Macedonians", &[(40.76, 22.52)]),          // Pella
    ("Thracians", &[(42.62, 25.40)]),            // Seuthopolis
    ("Puru", &[(32.93, 73.73), (29.97, 76.88)]), // Jhelum, Kurukshetra
];

/// The anchors of the civilisation named `name`, if it has a homeland.
pub(crate) fn homeland(name: &str) -> Option<&'static [Anchor]> {
    HOMELANDS
        .iter()
        .find(|(civ, _)| *civ == name)
        .map(|(_, anchors)| *anchors)
}

fn direction((latitude, longitude): Anchor) -> [f64; 3] {
    let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
    [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
}

/// How near `at`, a unit direction on the Earth sphere, lies to the closest of
/// the anchors: the cosine of the angle between them.
fn closeness(anchors: &[Anchor], at: [f64; 3]) -> f64 {
    anchors
        .iter()
        .map(|anchor| {
            let d = direction(*anchor);
            at[0] * d[0] + at[1] * d[1] + at[2] * d[2]
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// No civilisation takes more seats than this by nearness, unless the match has
/// more seats than the whole roster can fill.
const SEATS_PER_CIVILISATION: usize = 6;

/// Swaps the holders of two `free` seats, or moves one to an empty seat, while
/// that lowers their summed `cost`. The cost grows with the square of a short
/// distance, so many small steps from home are preferred to one long one.
fn trade_places(held: &mut [Option<usize>], free: &[usize], cost: impl Fn(usize, usize) -> f64) {
    let at = |holder: Option<usize>, seat| holder.map_or(0.0, |holder| cost(holder, seat));
    loop {
        let mut traded = false;
        for (index, &a) in free.iter().enumerate() {
            for &b in &free[index + 1..] {
                let now = at(held[a], a) + at(held[b], b);
                if at(held[b], a) + at(held[a], b) < now - 1e-9 {
                    held.swap(a, b);
                    traded = true;
                }
            }
        }
        if !traded {
            return;
        }
    }
}

/// The civilisation of every seat: an explicit choice where the player made
/// one, else a homeland near its start among the match's ruleset.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct SeatCivilisations {
    pub(crate) chosen: Vec<Option<CivilisationRules>>,
    pub(crate) roster: Vec<CivilisationRules>,
}

impl SeatCivilisations {
    /// The civilisation of each seat, in seat order, `places` being where they
    /// start. Explicit choices stand. Then every civilisation still missing
    /// takes the free seat nearest its homeland, closest pair first; they trade
    /// places so that a crowded continent sends nobody far away; and the seats
    /// left go to the nearest homeland that is not full yet. A roster
    /// without any known homeland deals its civilisations in seat order.
    pub(crate) fn shared_out(&self, places: &[[f64; 3]]) -> Vec<Option<CivilisationRules>> {
        let mut seats: Vec<Option<&CivilisationRules>> = (0..places.len())
            .map(|seat| self.chosen.get(seat).and_then(Option::as_ref))
            .collect();
        let homelands: Vec<_> = self
            .roster
            .iter()
            .filter_map(|rules| Some((rules, homeland(rules.name()?)?)))
            .collect();
        let mut taken: Vec<usize> = homelands
            .iter()
            .map(|(rules, _)| {
                let same = |seat: &&Option<&CivilisationRules>| {
                    seat.is_some_and(|chosen| chosen.id() == rules.id())
                };
                seats.iter().filter(same).count()
            })
            .collect();
        let mut pairs = Vec::new();
        for (seat, _) in seats.iter().enumerate().filter(|(_, seat)| seat.is_none()) {
            for (civilisation, (_, anchors)) in homelands.iter().enumerate() {
                pairs.push((closeness(anchors, places[seat]), seat, civilisation));
            }
        }
        // Ties go to the lower seat, then to the earlier civilisation.
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let full = places
            .len()
            .div_ceil(homelands.len().max(1))
            .max(SEATS_PER_CIVILISATION);
        let mut first: Vec<Option<usize>> = vec![None; places.len()];
        for &(_, seat, civilisation) in &pairs {
            if first[seat].is_none() && taken[civilisation] == 0 {
                first[seat] = Some(civilisation);
                taken[civilisation] = 1;
            }
        }
        let free: Vec<usize> = (0..seats.len())
            .filter(|&seat| seats[seat].is_none())
            .collect();
        trade_places(&mut first, &free, |civilisation, seat| {
            1.0 - closeness(homelands[civilisation].1, places[seat])
        });
        for (seat, civilisation) in first.into_iter().enumerate() {
            if let Some(civilisation) = civilisation {
                seats[seat] = Some(homelands[civilisation].0);
            }
        }
        for &(_, seat, civilisation) in &pairs {
            if seats[seat].is_none() && taken[civilisation] < full {
                seats[seat] = Some(homelands[civilisation].0);
                taken[civilisation] += 1;
            }
        }
        let dealt = |seat: usize| self.roster.get(seat % self.roster.len().max(1));
        seats
            .into_iter()
            .enumerate()
            .map(|(seat, rules)| rules.or_else(|| dealt(seat)).cloned())
            .collect()
    }

    /// Every seat gets one of the roster, drawn from the seed: any civilisation on any start.
    pub(crate) fn dealt(mut self, seed: u64) -> Self {
        let count = self.roster.len().max(1) as u64;
        for (seat, chosen) in self.chosen.iter_mut().enumerate() {
            // SplitMix64, so neighbouring seeds and seats draw independently.
            let mut draw = seed
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(seat as u64)
                .wrapping_mul(0xBF58_476D_1CE4_E5B9);
            draw = (draw ^ (draw >> 30)).wrapping_mul(0x94D0_49BB_1331_11EB);
            draw ^= draw >> 31;
            *chosen = self.roster.get((draw % count) as usize).cloned();
        }
        self
    }
}
