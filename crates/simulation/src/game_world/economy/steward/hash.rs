use super::super::Economy;
impl Economy {
    pub(crate) fn hash_steward_manager(&self, h: &mut blake3::Hasher) {
        let m = &self.stewards;
        h.update(&(m.active.len() as u64).to_le_bytes());
        for id in &m.active {
            h.update(&id.0.to_le_bytes());
        }
        h.update(&(m.controlled.len() as u64).to_le_bytes());
        for (worker, (steward, resource)) in &m.controlled {
            h.update(&worker.0.to_le_bytes());
            h.update(&steward.0.to_le_bytes());
            h.update(&[*resource as u8]);
        }
        h.update(&(m.refusal_owners.len() as u64).to_le_bytes());
        for (worker, owner) in &m.refusal_owners {
            h.update(&worker.0.to_le_bytes());
            h.update(&owner.0.to_le_bytes());
        }
        h.update(&(m.relocated.len() as u64).to_le_bytes());
        for id in &m.relocated {
            h.update(&id.0.to_le_bytes());
        }
        h.update(&(m.manual.len() as u64).to_le_bytes());
        for id in &m.manual {
            h.update(&id.0.to_le_bytes());
        }
        h.update(&(m.transfers.len() as u64).to_le_bytes());
        for (worker, destination) in m.transfers.iter() {
            h.update(&worker.0.to_le_bytes());
            h.update(&destination.0.to_le_bytes());
        }
        for home in self.steward_homes.values() {
            h.update(&(home.held_jobs.len() as u64).to_le_bytes());
            for (worker, job) in &home.held_jobs {
                use super::super::gathering::WorkTarget;
                h.update(&worker.0.to_le_bytes());
                h.update(&[job.kind as u8]);
                let (kind, id) = match job.target {
                    WorkTarget::Node(id) => (0, id),
                    WorkTarget::Farm(id) => (1, u64::from(id.0)),
                    WorkTarget::Animal(id) => (2, u64::from(id.0)),
                };
                h.update(&[kind]);
                h.update(&id.to_le_bytes());
            }
            home.resources.update_hash(h);
            home.navy.update_hash(h);
            h.update(&[u8::from(home.census_done)]);
            h.update(&(home.members.len() as u64).to_le_bytes());
            for id in &home.members {
                h.update(&id.0.to_le_bytes());
            }
            h.update(&(home.scan_chunk as u64).to_le_bytes());
            h.update(&(home.scan_offset as u64).to_le_bytes());
            let scan = &home.building_scan;
            h.update(b"building-census");
            h.update(&[u8::from(scan.swept)]);
            if let Some(((y, x), id)) = scan.after {
                h.update(&y.to_le_bytes());
                h.update(&x.to_le_bytes());
                h.update(&id.0.to_le_bytes());
            }
            h.update(&(scan.known.len() as u64).to_le_bytes());
            for id in &scan.known {
                h.update(&id.0.to_le_bytes());
            }
            h.update(&(home.site_after as u64).to_le_bytes());
            h.update(&[u8::from(home.farm_after.is_some())]);
            if let Some(site) = home.farm_after {
                h.update(&(site as u64).to_le_bytes());
            }
            h.update(&home.farms_full.unwrap_or(u64::MAX).to_le_bytes());
            h.update(&home.gaps_after.to_le_bytes());
            h.update(&[u8::from(home.repair_after.is_some())]);
            if let Some(farm) = home.repair_after {
                h.update(&farm.0.to_le_bytes());
            }
            h.update(&(home.repair_sites.len() as u64).to_le_bytes());
            for (farm, cursor) in &home.repair_sites {
                h.update(&farm.0.to_le_bytes());
                h.update(&(*cursor as u64).to_le_bytes());
            }
            h.update(&(home.assigned_at.len() as u64).to_le_bytes());
            for (worker, assigned) in &home.assigned_at {
                h.update(&worker.0.to_le_bytes());
                h.update(&assigned.to_le_bytes());
            }
            h.update(&home.rebalance_after.to_le_bytes());
            h.update(&home.visit_by.to_le_bytes());
            h.update(&home.council_at.to_le_bytes());
            h.update(&home.wood_for.unwrap_or(u32::MAX).to_le_bytes());
            if let Some((at, short)) = home.labour {
                h.update(&[1, u8::from(short)]);
                h.update(&at.to_le_bytes());
            } else {
                h.update(&[0]);
            }
            h.update(
                &home
                    .rebalance_cursor
                    .map_or(u32::MAX, |id| id.0)
                    .to_le_bytes(),
            );
            h.update(&home.settings.weights);
            h.update(&[home.settings.cap, u8::from(home.settings.training)]);
            h.update(&home.worker_after.map_or(u32::MAX, |id| id.0).to_le_bytes());
            h.update(&(home.workers.len() as u64).to_le_bytes());
            for id in &home.workers {
                h.update(&id.0.to_le_bytes());
            }
            h.update(&(home.unemployed.len() as u64).to_le_bytes());
            for (id, u) in &home.unemployed {
                h.update(&id.0.to_le_bytes());
                h.update(&[u.tries, u8::from(u.closed_in)]);
                h.update(&u.retry_at.to_le_bytes());
                h.update(&u.offer.to_le_bytes());
                h.update(&u.tried_at.to_le_bytes());
            }
            for (id, stall) in &home.stalls {
                h.update(&id.0.to_le_bytes());
                h.update(&stall.sample.at.x.to_le_bytes());
                h.update(&stall.sample.at.y.to_le_bytes());
                h.update(&[stall.sample.load.map_or(u8::MAX, |load| load.kind as u8)]);
                h.update(
                    &stall
                        .sample
                        .load
                        .map_or(0, |load| load.amount)
                        .to_le_bytes(),
                );
                h.update(&stall.sample.route_work.to_le_bytes());
                if let Some((work, hp)) = stall.sample.construction {
                    h.update(&[1]);
                    h.update(&work.to_le_bytes());
                    h.update(&hp.to_le_bytes());
                } else {
                    h.update(&[0]);
                }
                h.update(&stall.since.to_le_bytes());
                h.update(&[u8::from(stall.stalled)]);
                h.update(&stall.failed_at.unwrap_or(u64::MAX).to_le_bytes());
                h.update(&[stall.strikes]);
                h.update(
                    &stall
                        .avoid_tile
                        .map_or(i64::MIN, |t| {
                            i64::from(t.x) << 32 | i64::from(t.y) & 0xffff_ffff
                        })
                        .to_le_bytes(),
                );
                h.update(&[stall.avoid_kind.map_or(u8::MAX, |k| k as u8)]);
            }
        }
        // `automatic` and `ordering` are transient advance guards. Work counters are read-only
        // telemetry; neither affects admission or decisions on subsequent ticks.
    }
}
