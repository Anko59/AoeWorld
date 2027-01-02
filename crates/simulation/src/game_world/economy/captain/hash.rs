use super::super::Economy;
impl Economy {
    pub(crate) fn hash_captains(&self, h: &mut blake3::Hasher) {
        let m = &self.captains;
        if !m.vacancies.is_empty() {
            h.update(b"captain-vacancies");
            h.update(&(m.vacancies.len() as u64).to_le_bytes());
            for (id, army) in &m.vacancies {
                h.update(&id.0.to_le_bytes());
                h.update(&army.player.0.to_le_bytes());
                h.update(&army.mix);
                for officer in [army.castle, army.replacement] {
                    h.update(&officer.map_or(u32::MAX, |id| id.0).to_le_bytes());
                }
                h.update(&[army.companies.len() as u8]);
                for (arm, members) in &army.companies {
                    h.update(&[*arm as u8, members.len() as u8]);
                    for member in members {
                        h.update(&member.0.to_le_bytes());
                    }
                }
            }
        }
        if !m.appearance_changes.is_empty() {
            h.update(b"sergeant-changes");
            h.update(&(m.appearance_changes.len() as u64).to_le_bytes());
            for id in &m.appearance_changes {
                h.update(&id.0.to_le_bytes());
            }
        }
        if !m.manual.is_empty() {
            h.update(b"captain-manual");
            h.update(&(m.manual.len() as u64).to_le_bytes());
            for (id, ordered) in &m.manual {
                h.update(&id.0.to_le_bytes());
                h.update(&ordered.to_le_bytes());
            }
        }
        if !m.stances.is_empty() {
            h.update(b"player-stances");
            h.update(&(m.stances.len() as u64).to_le_bytes());
            for id in &m.stances {
                h.update(&id.0.to_le_bytes());
            }
        }
        if m.armies.is_empty() && m.recruits.is_empty() {
            return;
        }
        h.update(b"captain");
        h.update(&(m.armies.len() as u64).to_le_bytes());
        for (id, a) in &m.armies {
            h.update(&id.0.to_le_bytes());
            h.update(&a.castle.map_or(u32::MAX, |id| id.0).to_le_bytes());
            h.update(&a.home.x.to_le_bytes());
            h.update(&a.home.y.to_le_bytes());
            h.update(&[a.state as u8, u8::from(a.solo), u8::from(a.training)]);
            h.update(&a.mix);
            for n in [a.scan.0, a.scan.1] {
                h.update(&(n as u64).to_le_bytes());
            }
            for &n in &a.production_scan {
                h.update(&(n as u64).to_le_bytes());
            }
            for p in [a.destination, a.routed] {
                h.update(&[u8::from(p.is_some())]);
                if let Some(p) = p {
                    h.update(&p.x.to_le_bytes());
                    h.update(&p.y.to_le_bytes());
                }
            }
            h.update(&[u8::from(a.layout.is_some())]);
            if let Some((goal, heading)) = a.layout {
                for point in [goal, heading] {
                    h.update(&point.x.to_le_bytes());
                    h.update(&point.y.to_le_bytes());
                }
            }
            h.update(&[u8::from(a.commander_march.is_some())]);
            if let Some((to, leg)) = a.commander_march {
                for p in [to, leg] {
                    h.update(&p.x.to_le_bytes());
                    h.update(&p.y.to_le_bytes());
                }
            }
            if let Some(attack_move) = a.owner_march {
                h.update(b"owner-march");
                h.update(&[u8::from(attack_move)]);
                h.update(&(a.waypoints.len() as u64).to_le_bytes());
                for &(at, attack_move) in &a.waypoints {
                    h.update(&at.x.to_le_bytes());
                    h.update(&at.y.to_le_bytes());
                    h.update(&[u8::from(attack_move)]);
                }
            }
            if let Some(crossing) = a.crossing {
                h.update(b"crossing");
                h.update(&[crossing as u8]);
                h.update(&a.crossing_after.to_le_bytes());
                h.update(&a.bridge.map_or(0, |id| id.0).to_le_bytes());
            } else if let Some(site) = a.bridge {
                h.update(b"paid bridge");
                h.update(&site.0.to_le_bytes());
            }
            if let Some((to, attack_move)) = a.order {
                h.update(b"captain-order");
                h.update(&to.x.to_le_bytes());
                h.update(&to.y.to_le_bytes());
                h.update(&[u8::from(attack_move)]);
            }
            if a.strayed > 0 {
                h.update(b"strayed");
                h.update(&[a.strayed]);
            }
            h.update(&(a.companies.len() as u64).to_le_bytes());
            for company in &a.companies {
                h.update(&[company.arm as u8, u8::from(company.final_leg)]);
                h.update(&(company.members.len() as u64).to_le_bytes());
                h.update(&[u8::from(company.march.is_some())]);
                if let Some((to, leg)) = company.march {
                    h.update(&to.x.to_le_bytes());
                    h.update(&to.y.to_le_bytes());
                    h.update(&leg.x.to_le_bytes());
                    h.update(&leg.y.to_le_bytes());
                }
                if let Some((to, attack_move)) = company.order {
                    h.update(b"own-order");
                    h.update(&to.x.to_le_bytes());
                    h.update(&to.y.to_le_bytes());
                    h.update(&[u8::from(attack_move)]);
                }
                if company.formation != Default::default() || company.reform {
                    h.update(b"posture");
                    h.update(&[company.formation as u8, u8::from(company.reform)]);
                }
                for member in &company.members {
                    h.update(&member.0.to_le_bytes());
                }
            }
            h.update(&(a.members.len() as u64).to_le_bytes());
            for id in &a.members {
                h.update(&id.0.to_le_bytes());
            }
        }
        h.update(&(m.recruits.len() as u64).to_le_bytes());
        // hash_production already covers the full-width kind at the front.
        for (building, g) in &m.recruits {
            h.update(&building.0.to_le_bytes());
            h.update(&g.0.to_le_bytes());
        }
        // The controller map is derived from member sets. Work is telemetry.
    }
}
