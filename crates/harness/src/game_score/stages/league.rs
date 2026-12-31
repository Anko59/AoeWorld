//! Only the score sheet goes to the league. The map, saves and lists stay in the chain cache.
use super::{Result, Stored};
use crate::game_score::tournament::{self, Entry};
use aoe_core::PlayerId;
use aoe_server::{GameResult, HeadlessMatch, HeadlessPlan, SeatReport};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path, time::Instant};

#[derive(Serialize, Deserialize)]
struct Programs {
    seats: Vec<SeatReport>,
    waste: Vec<[u64; 3]>,
    civilisations: Vec<Option<String>>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Sheet {
    engine: String,
    kit: String,
    run: u64,
    place: String,
    map_hash: String,
    // Index zero in these vectors is player 1. Player 0 is the scripted person.
    field: Vec<Entry>,
    // Player ids stay stable across legs. Repeated entries play different cities.
    realm_names: BTreeMap<PlayerId, String>,
    programs: Programs,
    result: Option<GameResult>,
    wall_seconds: f64,
    peak_bytes: u64,
    legs: usize,
}

impl Sheet {
    pub(super) async fn start(
        plan: &HeadlessPlan,
        stored: Option<&Stored>,
        out: &Path,
        place: &str,
        engine: &str,
        kit: &str,
        run: u64,
    ) -> Result<(HeadlessMatch, Self)> {
        let repo = Path::new(".cache/night-ais");
        let dir = out.join("league");
        let count = plan.seats - 1;
        if ![engine, kit]
            .iter()
            .all(|sha| sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("night needs two pinned commits".into());
        }
        let mut sheet = if let Some(checkpoint) = stored {
            let state: Self = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
            if state.engine != engine
                || state.kit != kit
                || state.run != run
                || state.place != place
                || state.map_hash != plan.map_hash
                || state.field.len() != count
                || checkpoint.commit != engine
                || checkpoint.stage != "checkpoint"
                || state.result.as_ref().map(|r| r.ended_at_tick) != Some(checkpoint.tick)
            {
                return Err("night checkpoint differs from its draw".into());
            }
            state
        } else {
            let field = tournament::draw(repo, kit, engine, count, run)?;
            Self {
                engine: engine.into(),
                kit: kit.into(),
                run,
                place: place.into(),
                map_hash: plan.map_hash.clone(),
                field,
                realm_names: BTreeMap::new(),
                wall_seconds: 0.0,
                peak_bytes: 0,
                legs: 0,
                result: None,
                programs: Programs {
                    seats: (1..=count)
                        .map(|p| SeatReport {
                            player: p as u16,
                            ..Default::default()
                        })
                        .collect(),
                    waste: vec![[0; 3]; count],
                    civilisations: vec![None; count],
                },
            }
        };
        let configs: Vec<_> = sheet
            .field
            .iter()
            .map(|e| aoe_ai::Config {
                decision_hz: e.hz,
                ..Default::default()
            })
            .collect();
        let programs = tournament::build(
            repo,
            kit,
            &sheet.field,
            &mut sheet.programs.seats,
            stored.map_or(0, |s| s.tick),
        )?;
        let game = if let Some(result) = &sheet.result {
            let last = result.series.last().ok_or("missing previous census")?;
            let combat = last
                .seats
                .iter()
                .map(|s| [s.features["kills"] as u64, s.features["losses"] as u64])
                .collect();
            let save = fs::read_dir(dir.join("resume"))?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .find(|path| path.extension().is_some_and(|ext| ext == "save"))
                .ok_or("missing night save")?;
            let game = HeadlessMatch::resume_night(plan, &configs, &save, combat).await?;
            if game.seats_now().await.0 != last.tick {
                return Err("night save at wrong tick".into());
            }
            game
        } else {
            HeadlessMatch::start_with_candidates(plan, Some(&configs)).await?
        };
        game.run_seat_programs(&programs).await?;
        if stored.is_none() {
            sheet.realm_names = game.realm_names();
            sheet.sample(&game).await;
        }
        Ok((game, sheet))
    }

    pub(super) async fn sample(&mut self, game: &HeadlessMatch) {
        let mut next = game.league_sample().await;
        if let Some(mut history) = self.result.take() {
            if history.ended_at_tick == next.ended_at_tick {
                self.result = Some(history);
                return;
            }
            history.series.append(&mut next.series);
            next.series = history.series;
            for fall in next.elimination_order {
                if !history
                    .elimination_order
                    .iter()
                    .any(|old| old.player == fall.player)
                {
                    history.elimination_order.push(fall);
                }
            }
            next.elimination_order = history.elimination_order;
        }
        self.result = Some(next);
    }

    pub(super) async fn end(
        &mut self,
        game: &HeadlessMatch,
        out: &Path,
        began: Instant,
        start: u64,
        more: bool,
    ) -> Result<()> {
        self.sample(game).await;
        let reports = game.seat_reports().await;
        if reports.len() != self.field.len() {
            return Err("missing night seats".into());
        }
        let (waste, civilisations) = game
            .gameplay()
            .inspect_scale_world(|world| {
                let name = |p| Some(world.civilisation_rules(p)?.name()?.to_owned());
                let players = || reports.iter().map(|s| PlayerId(s.player));
                (
                    players().map(|p| world.march_waste(p)).collect::<Vec<_>>(),
                    players().map(name).collect(),
                )
            })
            .await;
        self.programs.civilisations = civilisations;
        for ((total, leg), (counts, extra)) in self
            .programs
            .seats
            .iter_mut()
            .zip(reports)
            .zip(self.programs.waste.iter_mut().zip(waste))
        {
            if total.player != leg.player {
                return Err("night seat changed".into());
            }
            total.orders += leg.orders;
            total.cpu_micros += leg.cpu_micros;
            total.decisions += leg.decisions;
            if let Some((tick, reason)) = leg.forfeit {
                total.forfeit.get_or_insert((tick.max(start), reason));
            }
            for (counter, add) in counts.iter_mut().zip(extra) {
                *counter += add;
            }
        }
        let dir = out.join("league");
        fs::create_dir_all(&dir)?;
        let saves = dir.join("resume");
        if saves.exists() {
            fs::remove_dir_all(&saves)?;
        }
        if more {
            game.gameplay()
                .save_moment(&saves, self.realm_names.clone())
                .await
                .map_err(|e| e.to_string())?;
        }
        self.wall_seconds += began.elapsed().as_secs_f64();
        self.legs += 1;
        let peak = fs::read_to_string("/sys/fs/cgroup/memory.peak")?
            .trim()
            .parse::<u64>()?;
        self.peak_bytes = self.peak_bytes.max(peak);
        let tick = self
            .result
            .as_ref()
            .ok_or("no night samples")?
            .ended_at_tick;
        let rate = self.wall_seconds * 600.0 / tick.max(1) as f64;
        let failed = self
            .programs
            .seats
            .iter()
            .filter(|s| s.forfeit.is_some())
            .count();
        eprintln!(
            "night league: {} AI seats, {failed} forfeits, {} legs, {tick} ticks, {:.1} wall seconds, {rate:.2} wall min/game h, {} peak bytes",
            self.field.len(),
            self.legs,
            self.wall_seconds,
            self.peak_bytes
        );
        if failed == self.field.len() {
            return Err("all night programs forfeited".into());
        }
        fs::write(dir.join("result.json"), serde_json::to_vec(self)?)?;
        Ok(())
    }
}

pub(super) fn report(dir: &Path) -> Result<String> {
    let sheet: Sheet = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
    let tick = sheet.result.ok_or("missing night result")?.ended_at_tick;
    let rate = sheet.wall_seconds * 600.0 / tick.max(1) as f64;
    let failed = sheet
        .programs
        .seats
        .iter()
        .filter(|s| s.forfeit.is_some())
        .count();
    Ok(format!(
        "\n{} AI seats from `{}` and the engine above. {failed} forfeits in {} legs. Peak {} MiB. {:.1} wall minutes per game hour through tick {tick}.\n",
        sheet.field.len(),
        sheet.kit,
        sheet.legs,
        sheet.peak_bytes >> 20,
        rate
    ))
}
