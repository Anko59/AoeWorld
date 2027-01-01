use super::super::Economy;
impl Economy {
    pub(crate) fn hash_vassals(&self, h: &mut blake3::Hasher) {
        let m = &self.vassals;
        if m.domains.is_empty()
            && m.recalls.is_empty()
            && m.returns.is_empty()
            && m.manual.is_empty()
        {
            return;
        }
        h.update(b"vassal-defense");
        h.update(&(m.manual.len() as u64).to_le_bytes());
        for id in &m.manual {
            h.update(&id.0.to_le_bytes());
        }
        h.update(&(m.domains.len() as u64).to_le_bytes());
        for (id, d) in &m.domains {
            for n in [id.0, d.castle.0, u32::from(d.player.0)] {
                h.update(&n.to_le_bytes());
            }
            for n in [d.center.x, d.center.y] {
                h.update(&n.to_le_bytes());
            }
            h.update(&[u8::from(d.network_dirty), u8::from(d.census)]);
            h.update(&d.status.settings.percentages());
            h.update(&d.next_work.to_le_bytes());
            if d.inspection != 0 {
                h.update(b"inspection");
                h.update(&d.inspection.to_le_bytes());
            }
            h.update(&(d.members.len() as u64).to_le_bytes());
            for unit in &d.members {
                h.update(&unit.0.to_le_bytes());
            }
            h.update(&(d.cursor as u64).to_le_bytes());
            h.update(&[u8::from(d.reach_scan.is_some())]);
            if let Some((site, end)) = d.reach_scan {
                h.update(&site.0.to_le_bytes());
                h.update(&end.to_le_bytes());
            }
            h.update(&(d.progress.len() as u64).to_le_bytes());
            for site in d.progress.keys() {
                h.update(&site.0.to_le_bytes());
            }
            h.update(&d.planned.to_le_bytes());
            h.update(&[u8::from(d.replan_at.is_some())]);
            if let Some(at) = d.replan_at {
                h.update(&at.to_le_bytes());
            }
            if let Some(job) = &d.pending {
                h.update(&[1]);
                job.hash(h);
            } else {
                h.update(&[0]);
            }
            h.update(&[d.plan_age as u8]);
            h.update(&(d.plan.len() as u64).to_le_bytes());
            for site in &d.plan {
                h.update(&[site.kind as u8, u8::from(site.vertical), site.tier]);
                for t in std::iter::once(site.tile).chain(site.end) {
                    h.update(&t.x.to_le_bytes());
                    h.update(&t.y.to_le_bytes());
                }
            }
            h.update(&(d.paid.len() as u64).to_le_bytes());
            for id in &d.paid {
                h.update(&id.0.to_le_bytes());
            }
            h.update(&[u8::from(d.hot.is_some())]);
            if let Some(t) = d.hot {
                h.update(&t.x.to_le_bytes());
                h.update(&t.y.to_le_bytes());
            }
            if let Some((at, toward)) = d.border {
                h.update(b"crossing");
                for n in [at.x, at.y, toward.x, toward.y] {
                    h.update(&n.to_le_bytes());
                }
            }
            h.update(&(d.refused.len() as u64).to_le_bytes());
            for (tile, until) in &d.refused {
                h.update(&tile.x.to_le_bytes());
                h.update(&tile.y.to_le_bytes());
                h.update(&until.to_le_bytes());
            }
            h.update(&(d.soldiers.len() as u64).to_le_bytes());
            for unit in &d.soldiers {
                h.update(&unit.0.to_le_bytes());
            }
            if d.raid_seen.0 != 0 {
                h.update(b"raid");
                h.update(&d.raid_seen.0.to_le_bytes());
                h.update(&d.raid_seen.1.to_le_bytes());
            }
            if let Some(at) = d.sortie_to {
                h.update(b"sortie");
                h.update(&at.x.to_le_bytes());
                h.update(&at.y.to_le_bytes());
            } else if !d.sortie.is_empty() {
                h.update(b"recall");
            }
            if d.sortie_to.is_some() || !d.sortie.is_empty() {
                h.update(&(d.sortie.len() as u64).to_le_bytes());
                for unit in &d.sortie {
                    h.update(&unit.0.to_le_bytes());
                }
            }
        }
        h.update(&(m.returns.len() as u64).to_le_bytes());
        for (g, goal) in &m.returns {
            h.update(&g.0.to_le_bytes());
            h.update(&goal.x.to_le_bytes());
            h.update(&goal.y.to_le_bytes());
        }
        h.update(&(m.recalls.len() as u64).to_le_bytes());
        for (g, r) in &m.recalls {
            h.update(&g.0.to_le_bytes());
            h.update(&r.vassal.0.to_le_bytes());
            h.update(&[u8::from(r.solo)]);
            for p in [r.destination, Some(r.position), r.movement, Some(r.called)] {
                h.update(&[u8::from(p.is_some())]);
                if let Some(p) = p {
                    h.update(&p.x.to_le_bytes());
                    h.update(&p.y.to_le_bytes());
                }
            }
        }
    }
}
