use super::*;

#[test]
fn worldcover_trust_on_first_use_is_not_a_checksum_match() {
    let policy = ExpectedChecksum::Sha256OnFirstAcquisition;
    let sha256 = [0x5a; 32];
    let sha1 = [0x11; 20];
    let md5 = [0x22; 16];
    assert!(!policy.matches(&sha256, &sha1, &md5));
    let name = "ESA_WorldCover_10m_2021_v200_N48E000_Map.tif";
    let source = KnownSource {
        id: format!("worldcover-2021-v200:{name}"),
        provider: Provider::EsaWorldCover,
        release: "ESA WorldCover 2021 v200".to_owned(),
        url: format!("{WORLD_COVER_BASE_URL}/{name}"),
        bytes: 1,
        expected_checksum: policy,
        native_resolution: "10 meters".to_owned(),
        crs: "EPSG:4326".to_owned(),
        vertical_datum: "not applicable".to_owned(),
        license_reference: "CC BY 4.0".to_owned(),
    };
    assert!(source.accepts_acquired_bytes(&sha256, &sha1, &md5));
    let mut redirected = source.clone();
    redirected.url = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/other.tif".to_owned();
    assert!(!redirected.has_valid_acquisition_policy());
    assert!(!redirected.accepts_acquired_bytes(&sha256, &sha1, &md5));
    let mut non_worldcover = source;
    non_worldcover.provider = Provider::HydroSheds;
    assert!(!non_worldcover.has_valid_acquisition_policy());
    assert!(!non_worldcover.accepts_acquired_bytes(&sha256, &sha1, &md5));
}
