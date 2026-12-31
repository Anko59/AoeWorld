use super::*;
use crate::dat::de_civ::{decode_inflated, fixture};

#[test]
fn chemistry_follows_only_unit_replacements_of_the_referenced_effect() {
    let bytes = fixture();
    let mut dat = decode_inflated(&bytes).unwrap();
    dat.effects[0].commands = vec![(3, 5, 6, 0, 0.0)];
    dat.effects[1].commands = vec![
        (3, 5, 7, 0, 0.0),
        (4, 8, 9, 0, 1.0),
        (3, -1, 10, 0, 0.0),
        (3, 11, -1, 0, 0.0),
    ];
    assert!(chemistry(&dat).is_empty());
    dat.techs[0].name = "Chemistry".into();
    assert_eq!(chemistry(&dat), BTreeMap::from([(5, 7)]));
    dat.techs[0].effect = -1;
    assert!(chemistry(&dat).is_empty());
}

#[test]
fn garrison_only_weapons_use_the_secondary_and_never_the_charge() {
    assert_eq!(launcher_projectile([None, Some(7), Some(8)]), Some(7));
    assert_eq!(launcher_projectile([Some(6), Some(7), None]), Some(6));
    assert_eq!(launcher_projectile([Some(0), Some(7), None]), Some(7));
    assert_eq!(launcher_projectile([None, Some(0), Some(8)]), None);
}
