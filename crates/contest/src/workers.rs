//! Hands the games to processes of their own (`watch.rs`) and sees to it that a mind which ends
//! one of them loses only its own games.
use crate::{BoxError, arena::Who, watch::Order};
use rayon::prelude::*;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
};

pub(crate) trait Game: Clone + Serialize + Sync {
    /// The entered minds that play or serve in it.
    fn minds(&self) -> BTreeSet<Who>;
    fn name(&self) -> String;
}

struct Worker {
    process: Child,
    orders: ChildStdin,
    answers: BufReader<ChildStdout>,
}

enum End<R> {
    Row(R),
    /// This mind never ended its answer.
    Stuck(Who),
    /// The process is gone, while this mind thought if it is known.
    Died(Option<Who>),
}

impl Worker {
    fn start(command: &mut Command) -> Result<Self, BoxError> {
        let mut process = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let orders = process.stdin.take().ok_or("no way in")?;
        let answers = BufReader::new(process.stdout.take().ok_or("no way out")?);
        Ok(Self {
            process,
            orders,
            answers,
        })
    }

    fn play<G: Game, R: DeserializeOwned>(&mut self, order: &Order<G>) -> Result<End<R>, BoxError> {
        writeln!(self.orders, "{}", serde_json::to_string(order)?)?;
        let mut asked = None;
        let mut line = String::new();
        loop {
            line.clear();
            if self.answers.read_line(&mut line)? == 0 {
                return Ok(End::Died(asked));
            }
            let (word, what) = line.trim_end().split_once(' ').unwrap_or_default();
            match word {
                "row" => return Ok(End::Row(serde_json::from_str(what)?)),
                "stuck" => return Ok(End::Stuck(serde_json::from_str(what)?)),
                "error" => return Err(serde_json::from_str::<String>(what)?.into()),
                "ask" => asked = Some(serde_json::from_str(what)?),
                "done" => asked = None,
                _ => {}
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Workers<C> {
    /// How to start one.
    command: C,
    idle: Mutex<Vec<Worker>>,
    /// Minds that ended a process. They lose every game from that kind of scene on.
    out: Mutex<BTreeSet<Who>>,
}

impl<C: Fn() -> Result<Command, BoxError> + Sync> Workers<C> {
    pub fn new(command: C) -> Self {
        Self {
            command,
            idle: Mutex::default(),
            out: Mutex::default(),
        }
    }

    pub fn out(&self) -> BTreeSet<Who> {
        hold(&self.out).clone()
    }

    /// One game without the minds in `out`, or the mind that ended its process.
    fn attempt<G: Game, R: DeserializeOwned>(
        &self,
        game: &G,
        out: &BTreeSet<Who>,
    ) -> Result<Result<R, Who>, BoxError> {
        let mut order = Order {
            game: game.clone(),
            out: out.iter().copied().collect(),
            mark: false,
        };
        loop {
            let idle = hold(&self.idle).pop();
            let mut worker = match idle {
                Some(worker) => worker,
                None => Worker::start(&mut (self.command)()?)?,
            };
            let who = match worker.play(&order)? {
                End::Row(row) => {
                    hold(&self.idle).push(worker);
                    return Ok(Ok(row));
                }
                End::Stuck(who) | End::Died(Some(who)) => who,
                // Play it once more and hear who thinks when it dies. Marks cost time, so no
                // other game has them.
                End::Died(None) if !order.mark => {
                    order.mark = true;
                    continue;
                }
                End::Died(None) => {
                    return Err(format!("{}: the game ended its process", game.name()).into());
                }
            };
            if !game.minds().contains(&who) {
                return Err(format!("{}: {who:?} ended its process", game.name()).into());
            }
            return Ok(Err(who));
        }
    }

    /// One game to its end, and the minds that were out of it.
    fn settle<G: Game, R: DeserializeOwned>(
        &self,
        game: &G,
        found: &Mutex<BTreeSet<Who>>,
    ) -> Result<(BTreeSet<Who>, R), BoxError> {
        let minds = game.minds();
        let mut out = &minds & &hold(&self.out);
        loop {
            match self.attempt(game, &out)? {
                Ok(row) => return Ok((out, row)),
                Err(who) => {
                    eprintln!("{}: {who:?} ended its process", game.name());
                    out.insert(who);
                    hold(found).insert(who);
                    // Nobody else has a part in its other games alone, so they need not wait
                    // for it again.
                    if minds.len() == 1 {
                        hold(&self.out).insert(who);
                    }
                }
            }
        }
    }

    /// All games of one kind of scene, in their order. A mind that ends a process loses all of
    /// them. First come the games with a single entered mind: who is out after them does not
    /// depend on which game came first. In the others everybody else plays to the end.
    pub fn kind<G: Game, R: DeserializeOwned + Send>(
        &self,
        games: &[G],
    ) -> Result<Vec<R>, BoxError> {
        let mut rows: Vec<Option<(BTreeSet<Who>, R)>> = games.iter().map(|_| None).collect();
        for alone in [true, false] {
            loop {
                let known = self.out();
                let due = |(game, row): &(&G, &mut Option<(BTreeSet<Who>, R)>)| {
                    let minds = game.minds();
                    match row {
                        Some((out, _)) => *out != &minds & &known,
                        None => (minds.len() < 2) == alone,
                    }
                };
                let open: Vec<_> = games.iter().zip(&mut rows).filter(due).collect();
                if open.is_empty() {
                    break;
                }
                let found = Mutex::default();
                open.into_par_iter().try_for_each(|(game, row)| {
                    *row = Some(self.settle(game, &found)?);
                    Ok::<_, BoxError>(())
                })?;
                hold(&self.out).append(&mut hold(&found));
            }
        }
        Ok(rows.into_iter().flatten().map(|(_, row)| row).collect())
    }
}
