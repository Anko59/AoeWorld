//! Small host launcher, compiled independently of the workspace dependency graph.
#[allow(dead_code)]
mod cpu;
#[allow(dead_code)]
mod lock;
mod long;
mod observer;
mod policy;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--load-status"] {
        return load_status().unwrap_or_else(|error| {
            eprintln!("load status: {error}");
            std::process::exit(1)
        });
    }
    if args
        .first()
        .is_some_and(|arg| arg == "--long" || arg == "--locked")
    {
        let locked = args.remove(0) == "--locked";
        std::process::exit(long::run(&args, locked).unwrap_or_else(|error| {
            eprintln!("long job: {error}");
            lock::exit_code(error.as_ref())
        }));
    }
    if args.first().is_some_and(|arg| arg == "--build-locked") {
        let error = cpu::locked(&args[1..]).err();
        eprintln!(
            "build slot: {}",
            error.map_or_else(String::new, |e| e.to_string())
        );
        std::process::exit(1);
    }
    // Make's long-job probe refuses before any launcher runs; it records here.
    if let [mode, goals, reason] = args.as_slice()
        && mode == "--long-refused"
    {
        let recorded = ledger_dir().and_then(|dir| {
            let me = holder(format!("`make {goals}`"))?;
            cpu::ledger(&dir, "long", "refused", &me, &[("reason", reason.clone())]);
            Ok(())
        });
        std::process::exit(i32::from(recorded.is_err()));
    }
    if args.first().is_some_and(|arg| arg == "--run") {
        args.remove(0);
        std::process::exit(run(&args).unwrap_or_else(|error| {
            eprintln!("resource admission: {error}");
            76
        }));
    }
    if args.first().is_some_and(|arg| arg == "--container") {
        args.remove(0);
        std::process::exit(observer::container(&args).unwrap_or_else(|error| {
            eprintln!("resource observer: {error}");
            1
        }));
    }
    eprintln!("resource runner: expected --run or --container followed by a command");
    std::process::exit(1);
}

fn run(args: &[String]) -> std::io::Result<i32> {
    let (program, args) = args
        .split_first()
        .ok_or_else(|| std::io::Error::other("resource run: missing command"))?;
    policy::check()?;
    let build = program == "docker" && args.first().is_some_and(|arg| arg == "run");
    let code = if build {
        match run_build(program, args) {
            Ok(code) => code,
            Err(error) if error.is::<lock::Busy>() => {
                eprintln!("build pool {error}");
                return Ok(75);
            }
            Err(error) => return Err(std::io::Error::other(error.to_string())),
        }
    } else {
        let status = std::process::Command::new(program).args(args).status()?;
        status.code().unwrap_or(137)
    };
    if code == 137 {
        eprintln!(
            "resource: command killed (exit 137); container caps: {}; if a program was killed for memory, a line above says whether this cap or the whole machine was the cause",
            policy::cap_args().join(" ")
        );
    }
    Ok(code)
}

/// Run one `docker run` under a build slot, or under its parent job's slot.
fn run_build(program: &str, args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
    let plain = |args: &[String]| -> std::io::Result<i32> {
        let status = std::process::Command::new(program).args(args).status()?;
        Ok(status.code().unwrap_or(137))
    };
    match cpu::parent()? {
        cpu::Parent::Build(token) => return Ok(plain(&cpu::with_token(args, &token))?),
        cpu::Parent::Long => return Ok(plain(args)?),
        cpu::Parent::None => {}
    }
    let dir = ledger_dir()?;
    let me = holder(describe(args))?;
    let slots = (
        cpu::slot_count(std::env::var(cpu::SLOTS_VAR).ok().as_deref())?,
        lock::slot_count(std::env::var("AOE_LONG_SLOTS").ok().as_deref())?,
    );
    let launcher = std::env::current_exe()?;
    let started = std::time::Instant::now();
    let (mut child, slot) = match cpu::start(&dir, &me, slots, cpu::WAIT, &launcher, program, args)
    {
        Ok(started) => started,
        Err(error) => {
            cpu::ledger(
                &dir,
                "build",
                "refused",
                &me,
                &[("reason", error.to_string())],
            );
            return Err(error);
        }
    };
    cpu::ledger(
        &dir,
        "build",
        "admitted",
        &me,
        &[("slot", slot.to_string())],
    );
    let code = child.wait()?.code().unwrap_or(137);
    let seconds = started.elapsed().as_secs().to_string();
    cpu::ledger(
        &dir,
        "build",
        "finished",
        &me,
        &[("exit", code.to_string()), ("seconds", seconds)],
    );
    Ok(code)
}

/// The shared `aoe-ship` directory: the parent long job's, else this repository's.
fn ledger_dir() -> std::io::Result<std::path::PathBuf> {
    Ok(match std::env::var_os("AOE_LONG_DIR") {
        Some(dir) => std::path::PathBuf::from(dir),
        None => common_dir()?,
    })
}

/// This job's identity in the build pool and the ledger.
fn holder(description: String) -> std::io::Result<cpu::Holder> {
    let worktree = git(&["rev-parse", "--show-toplevel"])
        .or_else(|_| std::env::current_dir().map(|dir| dir.display().to_string()))?;
    Ok(cpu::Holder {
        worktree,
        coordinator: std::env::var(cpu::COORDINATOR_VAR).unwrap_or_default(),
        description,
    })
}

/// The command a container runs: the words after its image, which is the first
/// argument naming an `aoeworld/` image.
fn describe(args: &[String]) -> String {
    let start = args
        .iter()
        .position(|arg| arg.starts_with("aoeworld/"))
        .map_or(0, |i| i + 1);
    let words: Vec<&str> = args[start..]
        .iter()
        .map(String::as_str)
        .filter(|word| !word.contains("resource-runner") && *word != "--container")
        .collect();
    let text = format!("`{}`", words.join(" "));
    match text.char_indices().nth(120) {
        Some((cut, _)) => format!("{}…`", &text[..cut]),
        None => text,
    }
}

fn git(args: &[&str]) -> std::io::Result<String> {
    let output = std::process::Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(String::from_utf8(output.stdout)
        .map_err(std::io::Error::other)?
        .trim()
        .to_owned())
}

fn common_dir() -> std::io::Result<std::path::PathBuf> {
    Ok(std::path::PathBuf::from(git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])?)
    .join("aoe-ship"))
}

fn load_status() -> Result<(), Box<dyn std::error::Error>> {
    let dir = common_dir()?;
    let ship = dir.join("ship.lock");
    if let Some(file) = lock::held_file(&ship)? {
        // The ship lock holds JSON, not the proof and holder pair of a build.
        println!("ship lock: held by {}", std::io::read_to_string(file)?);
    } else {
        println!("ship lock: free");
    }
    cpu::print_status(
        || Ok(cpu::inherited_dir()?.unwrap_or(dir)),
        std::env::var("AOE_LONG_SLOTS").ok().as_deref(),
    )
}
