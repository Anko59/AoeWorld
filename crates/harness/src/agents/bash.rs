//! Judges one Bash tool call: every simple command, every write it names and
//! every command it hands to another (`sh -c`, `xargs`, `find -exec`, `$(..)`).
//! The first denial wins and says what to do instead.
use super::{
    args::{self, Spec},
    context::{Access, Context, Verdict},
    paths,
    rules::{dispatch, git, github, tools, variables},
    shell::{self, Item, Join, Simple, Word},
};
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 8;

#[derive(Clone)]
pub(crate) struct State {
    pub(crate) cwd: Option<PathBuf>,
    depth: usize,
}

pub(crate) fn judge(context: &Context, command: &str, cwd: Option<&Path>) -> Verdict {
    line(context, command, cwd.map(Path::to_path_buf), 0)
}

/// Whether the line may change the shell's directory: any `cd`, `pushd` or
/// `popd` word in any simple command or substitution (so `builtin cd`,
/// `command cd` and `time cd` count too); an unparseable line counts as one.
pub(crate) fn changes_directory(text: &str) -> bool {
    let Ok(parsed) = shell::parse(text) else {
        return true;
    };
    parsed
        .substitutions
        .iter()
        .any(|inner| changes_directory(inner))
        || parsed.items.iter().any(|item| match item {
            Item::Command(simple, _) => simple
                .words
                .iter()
                .any(|word| matches!(word.text.as_str(), "cd" | "pushd" | "popd")),
            _ => false,
        })
}

pub(crate) fn line(context: &Context, text: &str, cwd: Option<PathBuf>, depth: usize) -> Verdict {
    let agent = context.role.duty_bound();
    if depth > MAX_DEPTH {
        return if agent {
            Err("commands nested more than 8 deep cannot be judged; write it plainly".into())
        } else {
            Ok(())
        };
    }
    let parsed = match shell::parse(text) {
        Ok(parsed) => parsed,
        Err(error) if agent => {
            return Err(format!(
                "the policy cannot parse this command ({error}); write it plainly"
            ));
        }
        Err(_) => return Ok(()),
    };
    if agent && parsed.continued_line {
        return Err(
            "agents do not continue lines with a backslash-newline; write it plainly".into(),
        );
    }
    if let (Some(reason), true) = (parsed.opaque, agent) {
        return Err(format!("{reason}; write it plainly"));
    }
    let mut items = parsed.items.iter().peekable();
    while let Some(item) = items.next() {
        if agent && matches!((item, items.peek()), (Item::Open, Some(Item::Close))) {
            return Err("agents do not define shell functions; write plain commands".into());
        }
    }
    for substitution in &parsed.substitutions {
        line(context, substitution, cwd.clone(), depth + 1)?;
    }
    let mut state = State { cwd, depth };
    let mut saved = Vec::new();
    for item in &parsed.items {
        match item {
            Item::Open => saved.push(state.cwd.clone()),
            Item::Close => state.cwd = saved.pop().unwrap_or_else(|| state.cwd.clone()),
            Item::Command(simple, join) => simple_command(context, &mut state, simple, *join)?,
        }
    }
    Ok(())
}

fn simple_command(context: &Context, state: &mut State, simple: &Simple, join: Join) -> Verdict {
    let agent = context.role.duty_bound();
    let mut words = strip_keywords(&simple.words);
    let mut assignments: Vec<(&str, Word)> = simple
        .assignments
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    // After a keyword (`then FOO=1 make`) the assignment is still a prefix.
    while let (true, Some((name, value))) = (agent, words.first().and_then(Word::split_assignment))
    {
        assignments.push((name, value));
        words = &words[1..];
    }
    if agent && words.is_empty() && !assignments.is_empty() {
        return Err(
            "agents do not set shell variables that persist; prefix `NAME=value` to the command that needs it".into(),
        );
    }
    for (name, value) in &assignments {
        tools::assignment(context, name, value)?;
        if *name == "CDPATH" {
            state.cwd = None;
        }
    }
    for redirect in simple.redirects.iter().filter(|r| r.write) {
        context.write(state.cwd.as_deref(), &redirect.target, Access::Put)?;
    }
    if words.is_empty() {
        return Ok(());
    }
    dispatch(context, state, words, join)
}

fn strip_keywords(words: &[Word]) -> &[Word] {
    let mut words = words;
    while let Some(first) = words.first() {
        let keyword = first.plain()
            && matches!(
                first.text.as_str(),
                "!" | "{"
                    | "}"
                    | "if"
                    | "then"
                    | "else"
                    | "elif"
                    | "while"
                    | "until"
                    | "do"
                    | "fi"
                    | "done"
                    | "esac"
            );
        if !keyword {
            break;
        }
        words = &words[1..];
    }
    words
}

pub(crate) fn dispatch(
    context: &Context,
    state: &mut State,
    words: &[Word],
    join: Join,
) -> Verdict {
    let agent = context.role.duty_bound();
    let head = &words[0];
    if !head.plain() {
        return if agent {
            Err(format!(
                "the command name `{}` is computed at run time; write it plainly",
                head.text
            ))
        } else {
            Ok(())
        };
    }
    let name = head.text.as_str();
    let base = name.rsplit('/').next().unwrap_or(name);
    if agent && name.contains('/') && !is_system_path(name) {
        return Err(format!(
            "agents do not run scripts or binaries by path (`{name}`); use a Make target or ask the main session"
        ));
    }
    if agent && head.split_assignment().is_some() {
        return Err(format!(
            "`{name}` assigns a variable where a command belongs; prefix `NAME=value` to a plain command"
        ));
    }
    let rest = &words[1..];
    variables::shell_state(context, base, rest)?;
    match base {
        "sudo" | "doas" | "su" | "pkexec" | "run0" => Err(
            "privileged commands are never run by a Claude session; ask the person to run it in their own terminal".into(),
        ),
        // env changes directory in the child, never in the calling shell.
        "env" => env(context, &mut state.clone(), rest, join),
        "nice" | "nohup" | "time" | "timeout" | "stdbuf" | "ionice" | "exec" | "builtin"
        | "command" => wrapped(context, state, base, rest, join),
        "xargs" => xargs(context, state, rest, join),
        "sh" | "bash" | "zsh" | "dash" | "ksh" => shell_wrapper(context, state, base, rest),
        "eval" => line(context, &joined(rest), state.cwd.clone(), state.depth + 1),
        "watch" => {
            let spec = Spec { short: "n", long: &["interval"], stop_at_positional: true };
            let at = args::split(rest, &spec).stop;
            line(context, &joined(&rest[at..]), state.cwd.clone(), state.depth + 1)
        }
        "cd" | "pushd" => {
            change_directory(context, state, rest, join);
            Ok(())
        }
        "popd" => {
            state.cwd = None;
            Ok(())
        }
        "export" | "declare" | "typeset" | "local" | "readonly" => {
            for word in rest.iter().filter(|w| !w.text.starts_with('-')) {
                if let Some((name, value)) = word.text.split_once('=') {
                    let value = word.with_text(value.to_owned());
                    tools::assignment(context, name, &value)?;
                }
            }
            Ok(())
        }
        "case" if agent => Err("agents do not use `case`; write plain commands".into()),
        "git" => git::git(context, state, rest),
        "gh" => github::gh(context, rest),
        "make" | "gmake" => dispatch::make(context, rest),
        "docker" | "podman" | "docker-compose" => dispatch::docker(context, base, rest),
        _ => tools::other(context, state, base, rest),
    }
}

fn is_system_path(name: &str) -> bool {
    ["/usr/bin/", "/bin/", "/usr/local/bin/"]
        .iter()
        .any(|prefix| {
            name.strip_prefix(prefix)
                .is_some_and(|rest| !rest.contains('/'))
        })
}

pub(crate) fn joined(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| shell_quote(&w.text))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

fn change_directory(context: &Context, state: &mut State, rest: &[Word], join: Join) {
    let target = rest
        .iter()
        .find(|w| !matches!(w.text.as_str(), "-L" | "-P" | "-e" | "-@"));
    state.cwd = match (join, target) {
        (Join::Pipe | Join::Background, _) => None,
        (_, None) => context.home.clone(),
        (_, Some(word)) if !word.plain() || word.text == "-" => None,
        (_, Some(word)) => {
            let path = paths::expand_home(&word.text, context.home.as_deref());
            if path.is_absolute() {
                Some(paths::lexical(&path))
            } else {
                state
                    .cwd
                    .as_ref()
                    .map(|cwd| paths::lexical(&cwd.join(path)))
            }
        }
    };
}

fn env(context: &Context, state: &mut State, rest: &[Word], join: Join) -> Verdict {
    let mut index = 0;
    while let Some(word) = rest.get(index) {
        // Expansion can supply an option, or remove a word altogether.
        // Once the child is known its own rules judge computed operands.
        if context.role.is_agent() && !word.plain() {
            return Err("give env literal options and a literal command".into());
        }
        let text = word.text.as_str();
        match text {
            "-i" | "--ignore-environment" | "-0" | "--null" | "-v" | "--debug" => index += 1,
            "-u" | "--unset" => {
                if context.role.is_agent() && !rest.get(index + 1).is_some_and(Word::plain) {
                    return Err("give env a literal variable name to unset".into());
                }
                index += 2;
            }
            "--" => {
                index += 1;
                break;
            }
            "-" => break,
            _ if text == "--chdir" || text.starts_with("--chdir=") || text.starts_with("-C") => {
                if context.role.is_agent() {
                    return Err("agents change directory with `cd`, not `env -C`".into());
                }
                let directory = if matches!(text, "-C" | "--chdir") {
                    index += 1;
                    rest.get(index).ok_or("missing env directory")?.clone()
                } else {
                    word.with_text(text.strip_prefix("--chdir=").unwrap_or(&text[2..]))
                };
                state.cwd = context.resolve(state.cwd.as_deref(), &directory)?;
                if state.cwd.is_none() {
                    return Err("give env a plain directory".into());
                }
                index += 1;
            }
            "-S" | "--split-string" => {
                if context.role.is_agent() {
                    return Err("give env arguments separately".into());
                }
                let inner = rest
                    .get(index + 1)
                    .map(|w| w.text.clone())
                    .unwrap_or_default();
                return line(context, &inner, state.cwd.clone(), state.depth + 1);
            }
            _ if text.starts_with("--unset=") => index += 1,
            // An unparsed cluster such as -iCdir can move relative writes
            // into a protected directory even for a helper without a duty.
            _ if text.starts_with('-') && context.role.is_agent() => {
                return Err(format!("unknown `env` option `{text}`"));
            }
            _ if text.starts_with('-') => index += 1,
            _ => break,
        }
    }
    // GNU env consumes one optional "-" after options, even after "--".
    if rest.get(index).is_some_and(|w| w.plain() && w.text == "-") {
        index += 1;
    }
    // The option terminator does not end env's NAME=value list. GNU env
    // accepts names beyond shell identifiers, so never dispatch one as a tool.
    while let Some(word) = rest.get(index) {
        if context.role.is_agent() && !word.plain() {
            return Err("give env literal assignments and a literal command".into());
        }
        let Some((name, value)) = word.text.split_once('=') else {
            break;
        };
        if context.role.is_agent() && !shell::valid_name(name) {
            return Err("give env a plain variable name".into());
        }
        tools::assignment(context, name, &word.with_text(value))?;
        index += 1;
    }
    match rest.get(index..) {
        Some(inner) if !inner.is_empty() => dispatch(context, state, inner, join),
        _ => Ok(()),
    }
}

fn wrapped(context: &Context, state: &mut State, base: &str, rest: &[Word], join: Join) -> Verdict {
    let spec = match base {
        "timeout" => Spec {
            short: "sk",
            long: &["signal", "kill-after"],
            stop_at_positional: true,
        },
        "nice" => Spec {
            short: "n",
            long: &["adjustment"],
            stop_at_positional: true,
        },
        "stdbuf" => Spec {
            short: "ioe",
            long: &["input", "output", "error"],
            stop_at_positional: true,
        },
        "ionice" => Spec {
            short: "cnpPu",
            long: &["class", "classdata", "pid", "pgid", "uid"],
            stop_at_positional: true,
        },
        "exec" => Spec {
            short: "a",
            long: &[],
            stop_at_positional: true,
        },
        _ => Spec {
            short: "",
            long: &[],
            stop_at_positional: true,
        },
    };
    let parsed = args::split(rest, &spec);
    let mut at = parsed.stop;
    if base == "command" && parsed.has(&["-v", "-V"]) {
        return Ok(());
    }
    if base == "timeout" {
        at += 1;
    }
    match rest.get(at..) {
        Some(inner) if !inner.is_empty() => dispatch(context, state, inner, join),
        _ => Ok(()),
    }
}

fn shell_wrapper(context: &Context, state: &State, base: &str, rest: &[Word]) -> Verdict {
    let agent = context.role.duty_bound();
    let mut index = 0;
    while let Some(word) = rest.get(index) {
        let text = word.text.as_str();
        if text == "-o" || text == "+o" || text == "-O" || text == "+O" {
            index += 2;
            continue;
        }
        if (text.starts_with('-') || text.starts_with('+')) && text.len() > 1 && text != "--" {
            if !text.starts_with("--") && text.contains('c') {
                return match rest.get(index + 1) {
                    Some(command) if command.plain() || !agent => {
                        line(context, &command.text, state.cwd.clone(), state.depth + 1)
                    }
                    Some(_) => Err(format!(
                        "the script given to `{base} -c` is computed at run time; write it plainly"
                    )),
                    None => Err(format!("`{base} -c` without a command")),
                };
            }
            index += 1;
            continue;
        }
        break;
    }
    if agent {
        Err(format!(
            "agents run `{base}` only as `{base} -c '<plain commands>'`; scripts and standard input are opaque"
        ))
    } else {
        Ok(())
    }
}

fn xargs(context: &Context, state: &mut State, rest: &[Word], join: Join) -> Verdict {
    let spec = Spec {
        short: "nLPsdEIaei",
        long: &[
            "max-args",
            "max-lines",
            "max-procs",
            "max-chars",
            "delimiter",
            "eof",
            "replace",
            "arg-file",
            "process-slot-var",
        ],
        stop_at_positional: true,
    };
    let at = args::split(rest, &spec).stop;
    let inner = &rest[at..];
    if inner.is_empty() {
        return Ok(());
    }
    let scripted = !context.role.duty_bound() && tools::interpreter(&inner[0].text);
    if context.role.is_agent() && !scripted && !tools::reads_only(inner) {
        return Err(format!(
            "`xargs {}` hides which paths it changes; name them, or loop over a pattern",
            inner[0].text
        ));
    }
    dispatch(context, state, inner, join)
}
