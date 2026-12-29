use aoe_server::{AppState, Config, app, nodelay};

fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    large_pages::ask();
    serve();
}

#[tokio::main]
async fn serve() {
    if let Err(error) = run().await {
        eprintln!("{}", error.to_string().replace(['\r', '\n'], " "));
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let config = Config::from_env()?;
    Config::start_council();
    if let Some(profile) = Config::sampling_profile_from_env()? {
        #[cfg(feature = "sampling-profiler")]
        aoe_server::start_sampling_profile(profile);
        #[cfg(not(feature = "sampling-profiler"))]
        tracing::warn!(
            ?profile,
            "AOE_SAMPLING_PROFILE needs --features sampling-profiler"
        );
    }
    let build = std::env::var("AOE_BUILD_SHA")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| option_env!("AOE_BUILD_SHA").unwrap_or("local").to_owned());
    let state = AppState::at_boot(&config, build).await?;
    if let Some(folder) = Config::film_moment_from_env() {
        state
            .film_moment(&folder)
            .await
            .map_err(|e| e.to_string())?;
    } else if let Some(folder) = Config::watched_game_from_env() {
        state.play_recorded_game(&folder, 0, false).await?;
        tracing::info!(folder = %folder.display(), "playing a recorded game");
    }
    if let Some(file) = Config::preset_maps_from_env()? {
        let count = state.prepare_preset_maps(&file).await?;
        tracing::info!(count, file = %file.display(), "preparing preset maps");
    }
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(address = %config.bind, scenario = config.scenario.name, "AoeWorld listening");
    if !Config::arena_from_env() {
        tokio::spawn(state.clone().run_ticks());
        tokio::spawn(state.clone().run_match_telemetry());
    }
    axum::serve(nodelay(listener), app(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(signal) => signal,
                Err(error) => {
                    tracing::error!(%error, "cannot listen for shutdown signals");
                    return;
                }
            };
        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                if let Err(error) = result {
                    tracing::error!(%error, "cannot listen for interrupt signal");
                }
            }
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "cannot listen for interrupt signal");
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod large_pages {
    //! Large memory pages for the server's heap. A big match is bound by memory:
    //! most steps of the tick read a record no cache holds, and with 4 KiB pages
    //! more than half of those reads walk the page table first. glibc asks the
    //! kernel for 2 MiB pages only when told to before it starts, so the process
    //! starts itself again with the setting.
    //!
    //! It also hands every thread a heap of its own, up to eight for each core,
    //! and what one heap frees no other can use. One heap for each core keeps
    //! less than half as much free and costs a tick nothing (docs/performance.md).
    use std::os::unix::process::CommandExt;

    const VARIABLE: &str = "GLIBC_TUNABLES";

    fn setting() -> String {
        let heaps = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        format!("glibc.malloc.hugetlb=1:glibc.malloc.arena_max={heaps}")
    }

    /// Call first in `main`, before any thread: it may replace the process by
    /// itself. A `GLIBC_TUNABLES` set by the operator is left alone.
    pub(crate) fn ask() {
        if std::env::var_os(VARIABLE).is_none() {
            let error = start_again();
            eprintln!("large memory pages are off: {error}");
        }
    }

    /// Returns only when the process could not be replaced.
    fn start_again() -> std::io::Error {
        let program = match std::env::current_exe() {
            Ok(program) => program,
            Err(error) => return error,
        };
        let mut arguments = std::env::args_os();
        let mut again = std::process::Command::new(program);
        if let Some(name) = arguments.next() {
            again.arg0(name);
        }
        again.args(arguments).env(VARIABLE, setting()).exec()
    }
}
