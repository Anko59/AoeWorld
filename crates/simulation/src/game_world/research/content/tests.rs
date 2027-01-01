use super::*;

#[test]
fn browser_content_rejects_truncated_extra_and_invalid_records() {
    let data = browser_content().to_vec();
    for end in 0..data.len() {
        assert!(
            BrowserContent::decode(&data[..end]).is_err(),
            "prefix {end}"
        );
    }
    let mut extra = data.clone();
    extra.push(0);
    assert!(BrowserContent::decode(&extra).is_err());
    for index in [0, 1, 2, 3, 4] {
        let mut bad = data.clone();
        bad[index] = -1;
        assert!(BrowserContent::decode(&bad).is_err(), "header {index}");
    }
    for index in [9, 10] {
        let mut bad = data.clone();
        bad[index] = 1_000_000;
        assert!(
            BrowserContent::decode(&bad).is_err(),
            "unbounded footprint {index}"
        );
    }
}

#[test]
fn the_startup_catalogue_describes_every_public_card() {
    let tips = browser_research_tooltips();
    let cards = crate::civilisation::Catalogue(None).technologies();
    assert_eq!(tips.len(), crate::Tech::ALL.len() + 1);
    for (tech, description) in cards.map(|row| row.tech).zip(tips) {
        assert!(
            !description.trim().is_empty() && description.encode_utf16().count() <= 400,
            "{tech:?}"
        );
    }
}

#[test]
fn unit_prerequisites_accept_imported_codes_and_reject_unknown_codes() {
    let mut data =
        crate::browser_content_for(Some(crate::civilisation::CivilisationRules::public()));
    let first = 4 + data[1] as usize * BUILDING_WORDS + data[2] as usize * TECH_WORDS;
    data[first + 17] = crate::Tech::CODE_COUNT as i32;
    let decoded = BrowserContent::decode(&data).unwrap();
    assert_eq!(
        decoded.units[0].requires_tech,
        Some((crate::Tech::CODE_COUNT - 1) as u8)
    );
    data[first + 17] += 1;
    assert!(BrowserContent::decode(&data).is_err());
}

#[test]
fn compressed_startup_uses_the_same_validated_records_as_the_sdk() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let startup = browser_content();
    let json = serde_json::to_vec(&startup).unwrap();
    let (magic, buildings, techs, units, size, body): (i32, i32, i32, i32, i32, String) =
        serde_json::from_slice(&json).unwrap();
    let mut words = vec![magic, buildings, techs, units, size];
    words.extend(STANDARD.decode(body).unwrap().into_iter().map(i32::from));
    let decoded = BrowserContent::decode(&words).unwrap();
    let direct = BrowserContent::decode(&startup).unwrap();
    assert_eq!(decoded.techs.len(), direct.techs.len());
    assert_eq!(decoded.units.len(), direct.units.len());
    assert_eq!(decoded.buildings.len(), direct.buildings.len());
    words[5] ^= 1;
    assert!(BrowserContent::decode(&words).is_err());
    words.pop();
    assert!(BrowserContent::decode(&words).is_err());
}
