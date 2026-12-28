use super::{Command, DevCommand};
use crate::{
    agents, ai_games, architecture, assets, coverage, dev, e2e, format_commands, fuzz, game_map,
    game_score, gates, hooks, jobs, ledger, native, perf, perf_comment, perf_hardware,
    perf_pressure, perf_scale, perf_size, perf_soak, perf_stress, policy, process, release,
    release_promotion, release_publish, repo_policy, review, ship, timeline, wasm_test,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) fn run(
    command: Command,
    gate: &str,
    slots: &jobs::JobEnv,
) -> Result<(), Box<dyn std::error::Error>> {
    let admitted = match &command {
        Command::Job { gate, .. } => gate.as_str(),
        Command::Preflight {
            part: native::part::PreflightPart::Checks | native::part::PreflightPart::Light,
        } => "preflight-checks",
        _ => gate,
    };
    crate::disk::precheck::before_command(admitted, slots.ci)?;
    // The agent hook takes no slot: a broken registry must not stop it judging edits.
    let _slot = match command {
        Command::Agents(_) | Command::Job { .. } => None,
        _ => Some(jobs::guard::guard(admitted, slots)?),
    };
    match command {
        Command::Assets { command } => assets::run(command)?,
        Command::FishingScenario => {
            let hash = e2e::landscape::fishing::prepare(
                Path::new("."),
                Path::new(".cache/fishing/map-packages"),
            )?;
            println!("{hash}");
        }
        Command::DiskPrecheck => (),
        Command::CleanStale { apply } => crate::disk::stale::run(apply)?,
        Command::Doctor => {
            for tool in ["git", "cargo", "rustc"] {
                process::run(tool, &["--version"], Duration::from_secs(10))?;
            }
        }
        Command::SdkPython { action } => crate::sdk_python::run(action)?,
        Command::Recover => process::suspend::containers::recover()?,
        Command::Dev { command } => match command {
            DevCommand::Start => dev::start()?,
            DevCommand::Down => dev::down()?,
            DevCommand::Status => dev::status()?,
            DevCommand::Logs => dev::logs()?,
        },
        Command::StructureCheck => policy::structure(Path::new("."))?,
        Command::ArchitectureCheck => architecture::check(Path::new("."))?,
        Command::DocsCheck => gates::docs_gate(Path::new("."))?,
        Command::CheckFixtures { report } => crate::fixtures::run(report)?,
        Command::GatesDocs => gates::docs_generate(Path::new("."))?,
        Command::GameMap(options) => game_map::run(options)?,
        Command::BenchmarkPool(options) => game_score::pool::make(options)?,
        Command::BenchmarkStages(options) => game_score::stages::run(options)?,
        Command::BenchmarkStageFromSave(options) => game_score::stages::save::run(options)?,
        Command::BenchmarkSpread(options) => game_score::stages::spread::run(options)?,
        Command::BenchmarkNightlyPlan => game_score::stages::nightly::run_plan()?,
        Command::BenchmarkNightlyFetch {
            place,
            package_hash,
            out,
        } => game_score::stages::nightly::run_fetch(&place, &package_hash, &out)?,
        Command::BenchmarkNightlySummary { directory } => {
            game_score::stages::nightly::run_summary(&directory)?
        }
        Command::BenchmarkReferenceData { place, freeze } => {
            game_score::stages::reference::data(&place, freeze)?
        }
        Command::BenchmarkReference(options) => game_score::stages::reference::run(options)?,
        Command::NightArt { out } => game_score::stages::art::run(&out)?,
        Command::NightMoments {
            directory,
            packages,
        } => game_score::stages::notes::moments::run(&directory, &packages)?,
        Command::BenchmarkReferencePost => game_score::stages::reference::post()?,
        Command::BenchmarkPoolCheck => game_score::pool::check(&std::env::current_dir()?)?,
        Command::ScopeCheck { revision } => {
            gates::scopes::inspect(Path::new("."), revision.as_deref())?
        }
        Command::CoverageCheck { file } => {
            coverage::check(&file.unwrap_or_else(|| PathBuf::from("reports/coverage/native.lcov")))?
        }
        Command::Impact { base, paths } => gates::impact(base.as_deref(), paths)?,
        Command::CiSelect => gates::ci_select()?,
        Command::CiReport => crate::ci_report::run(Path::new("."))?,
        Command::PlanningSetup => crate::planning::setup_command(Path::new("."))?,
        Command::Take => crate::planning::take::command(Path::new("."))?,
        Command::Experiment => crate::planning::experiment::command(Path::new("."))?,
        Command::Report => crate::planning::experiment::report::command(Path::new("."))?,
        Command::Plan => crate::planning::plan::create_command(Path::new("."))?,
        Command::PlanReview => crate::planning::plan::review::command(Path::new("."))?,
        Command::PlanCheck => crate::planning::plan::success_command(Path::new("."))?,
        Command::Revert => crate::lanes::start::run(Path::new("."))?,
        Command::BumpSweep => crate::lanes::sweep(Path::new("."))?,
        Command::Site { command } => crate::site::run(Path::new("."), command)?,
        Command::CiExplain { base } => gates::ci_explain(&base)?,
        Command::CiCheck => gates::ci_check()?,
        Command::CiDispatchStatus => gates::dispatch_status::run()?,
        Command::Fmt => format_commands(false)?,
        Command::FmtCheck => format_commands(true)?,
        Command::Lint => native::lint()?,
        Command::Deny => native::deny()?,
        Command::TestUnit => native::test_unit(native::affected::requested())?,
        Command::TestSourceQualification => native::test_source_qualification()?,
        Command::TestExhaustive => native::test_exhaustive()?,
        Command::Timeline => timeline::run(Path::new("."))?,
        Command::Lease { target, minutes } => {
            let common = crate::ship::git::git(
                Path::new("."),
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )?;
            let by = std::env::var("AOE_COORDINATOR").unwrap_or_else(|_| "main session".into());
            let path = crate::agents::grant_lease(Path::new(&common), &target, minutes, &by)?;
            println!(
                "lease: launched sessions may run `make {target}` for {minutes} min ({})",
                path.display()
            );
        }
        Command::CoverageFilter => println!("{}", crate::native::tiers::coverage()),
        Command::Job { gate, argv } => std::process::exit(jobs::run_here(&gate, &argv, slots)?),
        Command::TestWasm => wasm_test::run()?,
        Command::TestWasmFocused => wasm_test::run_selected()?,
        Command::TestE2e => e2e::run()?,
        Command::E2eRepeat => e2e::run_repeat()?,
        Command::E2eDurations(options) => e2e::shard::regenerate(&options)?,
        Command::E2eEvidence => e2e::evidence::combine(Path::new("reports/e2e"))?,
        Command::ClientFrameBench(options) => e2e::client_frame::run(options)?,
        Command::TestCreatorSource => e2e::run_source()?,
        Command::TestGeographicMatrix => e2e::run_matrix()?,
        Command::TestGeographicVisuals => e2e::run_visuals()?,
        Command::FuzzSmoke => fuzz::run(fuzz::Mode::Smoke)?,
        Command::FuzzNightly => fuzz::run(fuzz::Mode::Nightly)?,
        Command::PerfSmoke => perf::run("smoke")?,
        Command::PerfLateGame {
            check,
            no_work_sleep,
        } => perf::late_game(check, !no_work_sleep)?,
        Command::PerfBundle => perf::run("bundle")?,
        Command::MatchTelemetry { path } => crate::match_telemetry::run(&path)?,
        Command::PerfFull => perf::run("full")?,
        Command::PerfPressure => perf_pressure::run()?,
        Command::PerfStress => perf_stress::run()?,
        Command::PerfScale(options) => perf_scale::run(options)?,
        Command::PerfGroups(options) => perf_scale::groups::run(options)?,
        Command::PerfStageCounters(options) => perf_scale::stages::run(options)?,
        Command::ScaleMatch(options) => perf_scale::scale_match::run(options)?,
        Command::SaveReplay(options) => perf_scale::save_replay::run(options)?,
        Command::Measure => perf_scale::measure::run()?,
        #[cfg(any(test, feature = "save-upgrade"))]
        Command::SaveUpgrade(options) => crate::save_upgrade::run(options)?,
        Command::Roadmap => crate::planning::roadmap::command(Path::new("."))?,
        Command::QualityMetrics(options) => crate::quality_metrics::run(options)?,
        Command::MatchBench(options) => perf_scale::match_bench::run(options)?,
        Command::GameScore(options) => game_score::run(options)?,
        Command::Fidelity(options) => game_score::fidelity::run(options)?,
        Command::AiGames(options) => ai_games::run(*options)?,
        Command::AiSeat {
            entry: Some(id), ..
        } => game_score::tournament::play(&id)?,
        Command::AiSeat {
            config,
            entry: None,
        } => ai_games::play_seat(config.as_deref())?,
        Command::BalanceMatch(options) => game_score::balance::run(options)?,
        Command::GameScorePr(options) => game_score::pr::run(options)?,
        Command::GameScoreCi(options) => game_score::pr::ci::run(options)?,
        Command::GameScoreJoin(options) => game_score::pr::ci::join::run(options)?,
        Command::GameScoreSpread(options) => game_score::pr::spread::run(options)?,
        Command::PerfSoak10 => perf_soak::run(600, "soak-10")?,
        Command::PerfSoak30 => perf_soak::run(1_800, "soak-30")?,
        Command::PerfSoakGame(options) => perf_soak::game::run(options)?,
        Command::PerfBaselinePropose => perf_size::propose()?,
        Command::PerfWasmSizeCheck => perf_size::check()?,
        Command::PerfComment => perf_comment::run()?,
        Command::PerfHardwareCheck {
            environment,
            samples,
            baseline,
        } => perf_hardware::check(&environment, &samples, &baseline)?,
        Command::PreCommit => gates::scopes::pre_commit(Path::new("."))?,
        Command::Preflight { part } => {
            if part.runs_checks() {
                gates::scopes::static_checks(Path::new("."))?;
            }
            if part.runs_light() {
                gates::scopes::static_checks_without_compilers(Path::new("."))?;
            }
            if part.runs_unit() {
                // CI: the select job's manifest names the crates and says whether to smoke.
                let scope = gates::select::scope_from_env(native::affected::real_env)?;
                {
                    let _slot = jobs::guard::guard("test-unit", slots)?;
                    match &scope {
                        Some(scope) => native::test_unit_selection(Some(scope.selection.clone()))?,
                        None => native::test_unit(native::affected::preflight_base())?,
                    }
                }
                if scope.as_ref().is_none_or(|scope| scope.perf_smoke) {
                    run(Command::PerfSmoke, "perf-smoke", slots)?;
                }
            }
        }
        Command::HooksInstall => hooks::install(Path::new("."))?,
        Command::HooksCheck => hooks::check(Path::new("."))?,
        Command::Agents(command) => agents::execute(command, slots)?,
        Command::Ship(command) => ship::execute(command, slots)?,
        Command::Ledger(command) => ledger::execute(command)?,
        Command::Review(command) => review::execute(command, slots)?,
        Command::ReleaseBuild => release::build()?,
        Command::ReleasePublish => release_publish::publish()?,
        Command::ReleaseSourceCheck => release_promotion::source()?,
        Command::ReleaseMainSourceCheck => release_promotion::main_source()?,
        Command::ReleaseVerifyPublished => release_promotion::verify()?,
        Command::ReleaseRehearsePublished => release_promotion::rehearse()?,
        Command::ReleaseSmokePublished => release_promotion::smoke()?,
        Command::ReleaseVerify { manifest } => {
            let manifest = manifest
                .or_else(|| std::env::var_os("AOE_RELEASE_MANIFEST").map(PathBuf::from))
                .ok_or("release manifest required")?;
            release::verify(&manifest)?;
        }
        Command::ReleaseRehearse {
            candidate,
            previous,
        } => {
            let candidate = candidate
                .or_else(|| std::env::var_os("AOE_RELEASE_CANDIDATE").map(PathBuf::from))
                .ok_or("release candidate required")?;
            let previous = previous
                .or_else(|| std::env::var_os("AOE_RELEASE_PREVIOUS").map(PathBuf::from))
                .ok_or("previous release required")?;
            release::rehearse(&candidate, &previous)?;
        }
        Command::RepoPolicyCheck => repo_policy::check()?,
        Command::SourceCountryProbe(args) => e2e::country_probe(&args)?,
        Command::SourceQualify {
            package_directory,
            content_hash,
            geographic_package_directory,
            geographic_content_hash,
            scale_512_package_directory,
            scale_512_content_hash,
            scale_16384_package_directory,
            scale_16384_content_hash,
            scale_262144_package_directory,
            scale_262144_content_hash,
            scale_only,
            max_ticks,
        } => {
            let scale_packages = [
                (
                    512,
                    scale_512_package_directory,
                    scale_512_content_hash,
                ),
                (
                    16_384,
                    scale_16384_package_directory,
                    scale_16384_content_hash,
                ),
                (
                    262_144,
                    scale_262144_package_directory,
                    scale_262144_content_hash,
                ),
            ]
            .into_iter()
            .filter_map(|(tiles_per_side, directory, content_hash)| {
                match (directory, content_hash) {
                    (Some(directory), Some(content_hash)) => Some(Ok(
                        aoe_server::SourceScalePackageReference {
                            tiles_per_side,
                            directory,
                            content_hash,
                        },
                    )),
                    (None, None) => None,
                    _ => Some(Err(format!(
                        "scale {tiles_per_side} package directory and content hash must be supplied together"
                    ))),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
            if scale_only {
                if geographic_package_directory.is_some() || geographic_content_hash.is_some() {
                    return Err(
                        "--scale-only cannot be combined with geographic route inputs".into(),
                    );
                }
                let mut references = scale_packages;
                references.push(aoe_server::SourceScalePackageReference {
                    tiles_per_side: 50_000,
                    directory: package_directory,
                    content_hash,
                });
                let evidence = aoe_server::run_source_scale_qualification(&references)?;
                println!("{}", serde_json::to_string_pretty(&evidence)?);
                return Ok(());
            }
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let report = runtime.block_on(
                aoe_server::run_source_qualification_with_geographic_reference(
                    &package_directory,
                    &content_hash,
                    geographic_package_directory.as_deref(),
                    geographic_content_hash.as_deref(),
                    &scale_packages,
                    max_ticks,
                    |progress| {
                        eprintln!(
                            "source qualification: tick={} leg={} moved_m={:.1}",
                            progress.tick, progress.leg, progress.moved_meters
                        );
                    },
                ),
            )?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
    }
    Ok(())
}
