use super::*;

fn tile(x: i32) -> TileCoord {
    TileCoord::new(x, 8)
}

#[test]
fn report_feed_keeps_owned_changes_and_dated_incidents() {
    let mut offices = Offices::default();
    let player = PlayerId(0);
    let enemy = PlayerId(1);
    offices.set_feed_players(&[player]);
    let first = OfficeId::new(EntityId(2), OfficeRank::Prefect);
    let second = OfficeId::new(EntityId(3), OfficeRank::General);
    let hidden = OfficeId::new(EntityId(4), OfficeRank::Prefect);
    for (id, owner) in [(first, player), (second, player), (hidden, enemy)] {
        offices.found(id, owner, Territory::site(tile(2)), Some(id.anchor), 2);
    }
    let staff = OfficeReport {
        tick: 10,
        strength: 10,
        working: 8,
        ..Default::default()
    };
    offices.report(first, staff.clone());
    offices.report(hidden, staff.clone());
    offices.report(first, OfficeReport { tick: 11, ..staff });
    let mut danger = OfficeReport {
        tick: 12,
        threat: Some(OfficeThreat {
            at: tile(19),
            seen: 12,
        }),
        ..Default::default()
    };
    danger.set_alert(Some(OfficeAlert::Attacked));
    offices.report(second, danger);
    assert!(offices.feed(enemy, 0).is_empty());
    let reports = offices.feed(player, 0);
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].office, Some(FeedOffice(first)));
    assert_eq!(reports[0].tick, 10);
    assert_eq!(reports[1].office, Some(FeedOffice(second)));
    assert_eq!(reports[1].at, tile(19));
    assert_eq!(reports[1].alert, Some(OfficeAlert::Attacked));
    assert_eq!(offices.feed(player, reports[0].sequence), reports[1..]);
    assert_eq!(offices.latest(player, first).unwrap().tick, 11);
    assert!(offices.latest(player, hidden).is_none());
}

#[test]
fn busy_ranks_cannot_evict_other_ranks_or_attack_alerts() {
    let mut offices = Offices::default();
    let player = PlayerId(0);
    offices.set_feed_players(&[player]);
    let town = OfficeId::new(EntityId(2), OfficeRank::Prefect);
    let navy = OfficeId::new(EntityId(3), OfficeRank::Captain);
    offices.found(town, player, Territory::site(tile(2)), Some(town.anchor), 2);
    offices.found(navy, player, Territory::site(tile(3)), Some(navy.anchor), 2);
    offices.report(navy, OfficeReport::default());
    offices.feed_attack(player, 1, tile(9), true);
    for n in 2..200 {
        offices.report(
            town,
            OfficeReport {
                tick: u64::from(n),
                strength: n,
                ..Default::default()
            },
        );
    }
    let reports = offices.feed(player, 0);
    assert_eq!(reports.len(), REPORTS_PER_RANK + 2);
    assert_eq!(reports[0].office, Some(FeedOffice(navy)));
    assert_eq!(reports[1].alert, Some(OfficeAlert::Attacked));
    assert_eq!(reports[1].news, ReportNews::SettlementAttacked);
    assert_eq!(reports.last().unwrap().tick, 199);
    offices.set_feed_players(&[]);
    assert!(offices.feed(player, 0).is_empty());
}

#[test]
fn restored_report_feeds_seed_latest_reports_for_each_human_only() {
    let mut offices = Offices::default();
    let humans: Vec<_> = (0..100).map(PlayerId).collect();
    for player in humans.iter().copied().chain([PlayerId(100)]) {
        let id = OfficeId::new(EntityId(u32::from(player.0)), OfficeRank::Outrider);
        offices.found(id, player, Territory::site(tile(3)), Some(id.anchor), 2);
        offices.report(
            id,
            OfficeReport {
                tick: 40,
                strength: 1,
                ..Default::default()
            },
        );
    }
    let mut restored = Offices::restore(offices.snapshot()).unwrap();
    restored.set_feed_players(&humans);
    restored.set_feed_players(&humans);
    for player in humans {
        let entries = restored.feed(player, 0);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].office.unwrap().0.anchor,
            EntityId(u32::from(player.0))
        );
        assert_eq!(entries[0].tick, 40);
    }
    assert!(restored.feed(PlayerId(100), 0).is_empty());
}

#[test]
fn the_province_office_reports_staffing_loss_and_succession_at_its_seat() {
    let mut offices = Offices::default();
    let player = PlayerId(0);
    offices.set_feed_players(&[player]);
    let province = 19;
    let id = OfficeId::steward(player, economy::District::Province(province));
    offices.found(
        id,
        player,
        Territory {
            seat: tile(3),
            province: Some(province),
        },
        Some(EntityId(2)),
        2,
    );
    offices.report(id, OfficeReport::default());

    offices.vacate(id);
    let mut vacancy = OfficeReport {
        tick: 1,
        ..Default::default()
    };
    vacancy.set_alert(Some(OfficeAlert::HolderLost));
    offices.report(id, vacancy.clone());
    offices.report(id, vacancy);
    offices.appoint(id, EntityId(4));
    offices.report(
        id,
        OfficeReport {
            tick: 2,
            ..Default::default()
        },
    );

    let reports = offices.feed(player, 0);
    assert_eq!(
        reports.iter().map(|report| report.news).collect::<Vec<_>>(),
        [
            ReportNews::ProvinceOfficeStaffed,
            ReportNews::ProvinceOfficeVacant,
            ReportNews::ProvinceOfficeStaffed
        ]
    );
    assert!(reports.iter().all(|report| report.at == tile(3)));
}
