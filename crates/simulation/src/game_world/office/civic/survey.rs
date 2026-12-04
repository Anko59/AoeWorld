use super::*;
use aoe_core::TileRect;
use aoe_map::ResourceKind;

const SIGHTING_SECONDS: u64 = 120;

impl GameWorld {
    /// The ruler's map carries only observations made by its own watches.
    pub fn civic_intelligence(&self, player: PlayerId, area: TileRect) -> IntelReport {
        let offices = &self.economy.offices;
        let headquarters = OfficeId::realm(player, OfficeRank::Spymaster);
        let reports = offices
            .children(headquarters)
            .flat_map(|captain| std::iter::once(captain).chain(offices.children(captain)));
        let sea = self
            .player_buildings_of(player, BuildingKind::Dock)
            .flat_map(|dock| offices.children(OfficeId::new(dock.id, OfficeRank::Admiral)))
            .flat_map(|flotilla| offices.children(flotilla));
        self.collect_intelligence(reports.chain(sea), area)
    }

    pub(super) fn civic_local_intelligence(&self, player: PlayerId, at: TileCoord) -> IntelReport {
        let area = TileRect::from_xywh(at.x - 48, at.y - 48, 97, 97)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        self.collect_intelligence(
            self.civic_watch_offices(player, at).into_iter().flatten(),
            area,
        )
    }

    pub(crate) fn civic_fresh_threat(
        &self,
        player: PlayerId,
        at: TileCoord,
    ) -> Option<OfficeThreat> {
        let oldest = self
            .tick
            .0
            .saturating_sub(u64::from(self.config.tick_hz) * 30);
        self.civic_watch_offices(player, at)?
            .into_iter()
            .filter_map(|id| self.office(id)?.last_report.as_ref()?.intelligence())
            .flat_map(|survey| survey.contacts.iter())
            .filter(|contact| contact.seen >= oldest && distance(contact.at, at) < 32 * 32)
            .min_by_key(|contact| {
                (
                    distance(contact.at, at),
                    std::cmp::Reverse(contact.seen),
                    contact.at,
                )
            })
            .map(|contact| OfficeThreat {
                at: contact.at,
                seen: contact.seen,
            })
    }

    fn civic_watch_offices(&self, player: PlayerId, at: TileCoord) -> Option<[OfficeId; 2]> {
        let head = self
            .office(OfficeId::realm(player, OfficeRank::Spymaster))?
            .holder?;
        let territory = self.office_territory(at);
        Some(
            [OfficeRank::RangerCaptain, OfficeRank::Outrider]
                .map(|rank| OfficeId::civic_branch(head, player, rank, territory)),
        )
    }

    fn collect_intelligence(
        &self,
        offices: impl IntoIterator<Item = OfficeId>,
        area: TileRect,
    ) -> IntelReport {
        let oldest = self
            .tick
            .0
            .saturating_sub(u64::from(self.config.tick_hz) * SIGHTING_SECONDS);
        let mut report = IntelReport::default();
        for id in offices {
            if let Some(survey) = self
                .office(id)
                .and_then(|office| office.last_report.as_ref())
                .and_then(OfficeReport::intelligence)
            {
                report.extend_region(survey, area, oldest);
            }
        }
        report.combine_sightings();
        report
    }

    pub(super) fn survey_intelligence(
        &self,
        office: &Office,
        at: TileCoord,
        radius: u8,
        report: &mut OfficeReport,
    ) {
        let radius = i32::from(radius);
        let area =
            TileRect::from_xywh(at.x - radius, at.y - radius, radius * 2 + 1, radius * 2 + 1)
                .clamp(self.config.width_tiles, self.config.height_tiles);
        let player = office.player;
        let saw = |tile| {
            distance(at, tile) <= (radius as u64).pow(2)
                && self.visibility(player, tile) == TileVisibility::Visible
        };
        let now = self.tick.0;
        let mut fresh = IntelReport::default();
        let mut groups = BTreeMap::<_, IntelContact>::new();
        self.visit_units_in_rect(area, |unit| {
            let tile = unit.position.tile_floor();
            if unit.hp == 0 || !self.is_enemy(player, unit.player) || !saw(tile) {
                return;
            }
            let kind = if unit.kind.is_naval() {
                IntelContactKind::Fleet
            } else if crate::game_world::combat::acquisition::autonomous_kind(unit.kind) {
                IntelContactKind::Army
            } else {
                return;
            };
            let contact = IntelContact {
                kind,
                player: unit.player,
                at: tile,
                size: 0,
                seen: now,
            };
            let group = groups.entry(contact.key()).or_insert(contact);
            group.at = group.at.min(tile);
            group.size = group.size.saturating_add(1);
        });
        fresh.contacts.extend(groups.into_values());
        if self.enemy_buildings_near(area, player) {
            let mut observed = BTreeSet::new();
            for y in area.min.y..area.max.y {
                for x in area.min.x..area.max.x {
                    let tile = TileCoord::new(x, y);
                    if !saw(tile) {
                        continue;
                    }
                    let Some(site) = self
                        .building_at_tile(tile)
                        .and_then(|id| self.economy.buildings.get(&id))
                        .filter(|site| {
                            site.kind == BuildingKind::TownCenter
                                && site.hp > 0
                                && self.is_enemy(player, site.player)
                        })
                    else {
                        continue;
                    };
                    if observed.insert(site.id) {
                        fresh.contacts.push(IntelContact {
                            kind: IntelContactKind::Town,
                            player: site.player,
                            at: site.footprint.min,
                            size: 1,
                            seen: now,
                        });
                    }
                }
            }
        }
        if let Some(threat) = fresh
            .contacts
            .iter()
            .min_by_key(|contact| (distance(at, contact.at), contact.at))
        {
            report.threat = Some(OfficeThreat {
                at: threat.at,
                seen: now,
            });
        }
        for (id, position) in self.ground_relics_in(area) {
            let tile = position.tile_floor();
            if saw(tile) {
                fresh.discoveries.push(IntelDiscovery {
                    kind: IntelDiscoveryKind::Relic(id),
                    at: tile,
                    seen: now,
                });
            }
        }
        for kind in [
            ResourceKind::Food,
            ResourceKind::Wood,
            ResourceKind::Stone,
            ResourceKind::Gold,
        ] {
            if let Some(node) =
                self.nearest_resource_matching(at, kind, radius, None, |node| saw(node.tile))
            {
                fresh.discoveries.push(IntelDiscovery {
                    kind: IntelDiscoveryKind::Resource(kind),
                    at: node.tile,
                    seen: now,
                });
            }
        }
        if let Some(site) = self.survey_settlement(office, at, saw) {
            fresh.discoveries.push(IntelDiscovery {
                kind: IntelDiscoveryKind::Settlement,
                at: site,
                seen: now,
            });
        }

        let oldest = now.saturating_sub(u64::from(self.config.tick_hz) * SIGHTING_SECONDS);
        if let Some(old) = office
            .last_report
            .as_ref()
            .and_then(OfficeReport::intelligence)
        {
            fresh.contacts.extend(
                old.contacts
                    .iter()
                    .copied()
                    .filter(|old| old.seen >= oldest && !saw(old.at)),
            );
            fresh.discoveries.extend(
                old.discoveries
                    .iter()
                    .copied()
                    .filter(|old| old.seen >= oldest && !saw(old.at)),
            );
        }
        fresh.combine_sightings();
        report.set_intelligence(fresh);
    }

    fn survey_settlement(
        &self,
        office: &Office,
        at: TileCoord,
        seen: impl Fn(TileCoord) -> bool,
    ) -> Option<TileCoord> {
        let [w, h] = self.building_footprint(office.player, BuildingKind::TownCenter);
        [(0, 0), (3, 0), (0, 3), (-3, 0), (0, -3)]
            .into_iter()
            .map(|(x, y)| TileCoord::new(at.x + x - w / 2, at.y + y - h / 2))
            .find(|&site| {
                let area = TileRect::from_xywh(site.x, site.y, w, h);
                area.valid(self.config.width_tiles, self.config.height_tiles)
                    && (area.min.y..area.max.y).all(|y| {
                        (area.min.x..area.max.x).all(|x| {
                            let tile = TileCoord::new(x, y);
                            self.economy
                                .provinces
                                .contains(office.territory.province, tile)
                                && seen(tile)
                        })
                    })
                    && self
                        .validate_building_placement(office.player, BuildingKind::TownCenter, site)
                        .is_ok()
            })
    }
}
