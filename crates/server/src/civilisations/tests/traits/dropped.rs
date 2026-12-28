//! No bonus and no technology effect disappears in the import unnamed.
use super::*;
use crate::civilisations::{Dropped, KNOWN, Kind, Side, Source, What, unlisted};

const ANIMAL: i16 = CAMEL as i16;
const CASTLE: i16 = 82;
const HOUSE: i16 = 70;
/// No attribute of the game data has this number.
const INVENTED: i16 = 999;

fn civilisation() -> Civilisation {
    let mut civ = invented(1, "Northlanders", true);
    civ.objects.insert(CAMEL, row(30));
    civ.tree.push(unit(CAMEL, "Camel", 3, None, None));
    for (id, name) in [(CASTLE as u16, "Castle"), (HOUSE as u16, "House")] {
        civ.objects.insert(
            id,
            NativeObject {
                unit_class: 3,
                ..row(100)
            },
        );
        civ.tree.push(CivilisationTreeNode {
            kind: TreeKind::Building,
            node_type: Some("Building".into()),
            ..unit(id, name, 1, None, None)
        });
    }
    civ
}

fn researching(commands: Vec<NativeEffectCommand>) -> Civilisation {
    let mut civ = civilisation();
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Tech,
        node_type: Some("UniqueTech".into()),
        ..unit(MAGHREBI, "Desert Riders", 3, None, None)
    });
    civ.research.insert(
        MAGHREBI,
        NativeResearch {
            commands,
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 1,
                button: 6,
            }],
            prerequisites: vec![102],
            required_count: 1,
        },
    );
    civ
}

fn dropped_with(civ: Civilisation, waiting: &[crate::civilisations::WaitingBonus]) -> Vec<Dropped> {
    CivilisationPack {
        dat_blake3: "a".repeat(64),
        civilisations: vec![civ],
    }
    .dropped_effects(waiting)
    .unwrap()
}

fn dropped(civ: Civilisation) -> Vec<Dropped> {
    dropped_with(civ, &[])
}

fn own(source: Source, what: What) -> Option<Kind> {
    Some(Kind {
        source,
        side: Side::Own,
        what,
    })
}

#[test]
fn a_dropped_bonus_is_named_and_an_applied_one_is_not() {
    let mut civ = civilisation();
    let lost = (4, ANIMAL, -1, INVENTED, 5.0);
    civ.passive = vec![
        (4, ANIMAL, -1, 0, 10.0),
        lost,
        (5, ANIMAL, -1, INVENTED, 1.0),
    ];
    assert_eq!(
        dropped(civ),
        [Dropped {
            civilisation: "Northlanders".into(),
            technology: None,
            command: lost,
            kind: own(Source::Start, What::UnitAttribute(INVENTED)),
        }]
    );
}

/// #3028: this bonus was lost without a word until the transports took it up.
#[test]
fn the_repaired_transport_bonus_is_no_longer_named() {
    const TRANSPORT: u16 = 545;
    let mut civ = civilisation();
    civ.objects.insert(
        TRANSPORT,
        NativeObject {
            unit_class: 20,
            garrison: 20,
            ..row(70)
        },
    );
    civ.tree
        .push(unit(TRANSPORT, "Transport Ship", 2, None, None));
    civ.passive = vec![(5, TRANSPORT as i16, -1, 2, 2.0), (4, ANIMAL, -1, 2, 5.0)];
    let rows = dropped(civ);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].command.1, ANIMAL);
}

#[test]
fn age_and_team_bonuses_are_looked_at_too() {
    let mut civ = civilisation();
    civ.age_passive[1] = vec![(4, ANIMAL, -1, 0, 10.0), (4, HOUSE, -1, INVENTED, 5.0)];
    civ.team = vec![(4, ANIMAL, -1, 9, 3842.0), (14, ANIMAL, -1, INVENTED, 5.0)];
    let kinds: Vec<_> = dropped(civ).into_iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            Some(Kind {
                source: Source::Team,
                side: Side::Allies,
                what: What::UnitAttribute(INVENTED),
            }),
            own(Source::Age, What::BuildingAttribute(INVENTED)),
        ]
    );
}

#[test]
fn an_offered_technology_names_only_the_effects_it_loses() {
    let lost = (4, ANIMAL, -1, INVENTED, 5.0);
    let rows = dropped(researching(vec![(4, ANIMAL, -1, 109, 15.0), lost]));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].technology, Some(MAGHREBI));
    assert_eq!(rows[0].command, lost);
}

#[test]
fn a_technology_without_a_card_names_all_its_effects() {
    let rows = dropped(researching(vec![
        (4, ANIMAL, -1, INVENTED, 5.0),
        (1, 998, 1, -1, 5.0),
    ]));
    let kinds: Vec<_> = rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            own(Source::Technology, What::UnitAttribute(INVENTED)),
            own(Source::Technology, What::Resource(998)),
        ]
    );
}

#[test]
fn two_commands_that_say_the_same_are_both_applied() {
    let mut civ = civilisation();
    civ.passive = vec![(0, ANIMAL, -1, 0, 70.0), (0, ANIMAL, -1, 0, 70.0)];
    assert_eq!(dropped(civ), []);
}

#[test]
fn a_command_for_an_object_nobody_has_is_named_without_a_kind() {
    let mut civ = civilisation();
    civ.passive = vec![(4, 2998, -1, 0, 10.0)];
    let rows = dropped(civ);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, None);
    assert!(unlisted(&rows).is_empty());
}

#[test]
fn what_the_tree_already_says_is_not_a_loss() {
    let mut civ = civilisation();
    civ.passive = vec![(2, ANIMAL, 1, -1, 0.0), (102, -1, -1, -1, 4000.0)];
    assert_eq!(dropped(civ), []);
}

#[test]
fn a_bonus_that_waits_for_an_unknown_event_is_named() {
    let waiting = [(1, 812, vec![(1, 0, 1, -1, 100.0)])];
    let rows = dropped_with(civilisation(), &waiting);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].technology, Some(812));
    assert_eq!(rows[0].kind, own(Source::Waiting, What::Resource(0)));
}

/// The DAT's order: operation, technology, subcommand 12, unused, state.
const fn grant(op: u8, technology: i16) -> NativeEffectCommand {
    (op, technology, 12, -1, 2.0)
}

#[test]
fn a_granted_hidden_technology_is_a_loss_except_from_the_start() {
    let mut civ = civilisation();
    // The importer looks at this one itself.
    civ.passive = vec![grant(8, 812)];
    civ.team = vec![grant(18, 812)];
    civ.age_passive[0] = vec![grant(8, 812)];
    let kinds: Vec<_> = dropped(civ).into_iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            Some(Kind {
                source: Source::Team,
                side: Side::Allies,
                what: What::Operation(8),
            }),
            own(Source::Age, What::Operation(8)),
        ]
    );
}

#[test]
fn a_change_of_a_technology_the_tree_refuses_acts_on_nothing() {
    let mut civ = civilisation();
    civ.tree[0].available = false;
    civ.age_passive[0] = vec![(8, 22, 0, -1, 4.0)];
    let rows = dropped(civ);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, None);
}

/// Such a technology has no card of its own in the tree.
#[test]
fn the_technology_behind_a_unit_exists_like_any_other() {
    const UPGRADE: u16 = 1402;
    let mut civ = researching(vec![
        (4, ANIMAL, -1, 109, 15.0),
        (102, -1, -1, -1, f32::from(UPGRADE)),
    ]);
    let camel = civ.tree.iter_mut().find(|node| node.id == CAMEL).unwrap();
    camel.trigger_tech = Some(UPGRADE);
    civ.age_passive[2] = vec![(103, UPGRADE as i16, 0, -1, 0.0)];
    let kinds: Vec<_> = dropped(civ).into_iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            own(Source::Age, What::Operation(103)),
            own(Source::Technology, What::Operation(102)),
        ]
    );
}

#[test]
fn the_records_of_one_building_or_villager_are_one_thing() {
    const TOWN_CENTER: i16 = 109;
    const CASTLE_AGE_CENTER: i16 = 141;
    let mut civ = civilisation();
    civ.objects.insert(TOWN_CENTER as u16, row(100));
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Building,
        node_type: Some("Building".into()),
        ..unit(TOWN_CENTER as u16, "Town Center", 1, None, None)
    });
    let alone = (4, CASTLE_AGE_CENTER, -1, INVENTED, 5.0);
    civ.age_passive[1] = vec![alone];
    let lost = own(Source::Age, What::BuildingAttribute(INVENTED));
    // For the main record as well: one loss, named once.
    civ.age_passive[2] = vec![
        (4, TOWN_CENTER, -1, INVENTED, 6.0),
        (4, CASTLE_AGE_CENTER, -1, INVENTED, 6.0),
        (4, 83, -1, INVENTED, 7.0),
        (4, 118, -1, INVENTED, 7.0),
    ];
    let rows = dropped(civ);
    let objects: Vec<_> = rows.iter().map(|row| row.command.1).collect();
    assert_eq!(objects, [CASTLE_AGE_CENTER, TOWN_CENTER, 83]);
    assert_eq!(rows[0].kind, lost);
    assert_eq!(rows[1].kind, lost);
}

/// Fails when an effect on the list has been repaired: delete its entry then.
#[test]
fn every_listed_kind_is_really_dropped() {
    for entry in KNOWN {
        assert!(!entry.reason.is_empty());
        assert_eq!(entry.side, Side::Own, "no example for another side yet");
        let command = match entry.what {
            What::UnitAttribute(id) => (4, ANIMAL, -1, id, 4.0),
            What::BuildingAttribute(id) => (4, CASTLE, -1, id, 4.0),
            What::Resource(id) => (1, id, 1, -1, 4.0),
            What::Operation(3) => (3, HOUSE, CASTLE, -1, 0.0),
            What::Operation(102) => (102, -1, -1, -1, 22.0),
            What::Operation(op @ (8 | 101 | 103)) => (op, 22, 0, -1, 4.0),
            What::Operation(op) => (op, ANIMAL, CASTLE, 1, 4.0),
        };
        for &source in entry.sources {
            let mut civ = civilisation();
            let mut waiting = Vec::new();
            match source {
                Source::Start => civ.passive = vec![command],
                Source::Age => civ.age_passive[0] = vec![command],
                Source::Team => civ.team = vec![command],
                // With an effect the game has, so that it gets its card.
                Source::Technology => {
                    civ = researching(vec![(4, ANIMAL, -1, 109, 15.0), command]);
                }
                Source::Waiting => waiting.push((civ.id, 812, vec![command])),
            }
            let rows = dropped_with(civ, &waiting);
            let found = rows
                .iter()
                .any(|row| row.kind.is_some_and(|kind| entry.covers(kind)));
            assert!(found, "{:?} is applied now: {rows:?}", entry.what);
        }
    }
}

#[test]
fn a_kind_without_a_reason_is_unlisted() {
    let listed = (4, ANIMAL, -1, 110, 5.0);
    let rows = dropped(researching(vec![listed, (4, ANIMAL, -1, INVENTED, 5.0)]));
    let kind = own(Source::Technology, What::UnitAttribute(INVENTED)).unwrap();
    assert_eq!(unlisted(&rows).into_iter().collect::<Vec<_>>(), [(kind, 1)]);
}

/// The same question to the real game data. Skipped without it, as in CI. Its
/// message holds numbers only, so that it can be passed on.
#[test]
fn every_effect_the_real_catalogue_loses_has_a_reason() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/civilisations.json");
    if !path.is_file() {
        eprintln!("local civilisation catalogue not present: skipped");
        return;
    }
    let pack: CivilisationPack = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let rows = pack.dropped_effects(&[]).unwrap();
    let missing: Vec<_> = unlisted(&rows)
        .into_iter()
        .map(|(kind, count)| format!("{kind} ({count} times)"))
        .collect();
    let unused: Vec<_> = KNOWN
        .iter()
        // The pack does not hold the waiting bonuses: only the import sees them.
        .filter(|entry| entry.sources != [Source::Waiting])
        .filter(|entry| {
            !rows
                .iter()
                .any(|row| row.kind.is_some_and(|kind| entry.covers(kind)))
        })
        .map(|entry| format!("{:?}", entry.what))
        .collect();
    assert!(
        missing.is_empty() && unused.is_empty(),
        "This message holds numbers only and may be passed on. Of what `make \
         assets-de-civilisations` prints, pass on only the last lines, which begin with \
         `Not on the reasoned list`: the others name private game data.\n\
         without a reason:\n{}\nlisted, but nothing loses it:\n{}",
        missing.join("\n"),
        unused.join("\n")
    );
}
