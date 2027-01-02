//! Hands the games to processes of their own (`watch.rs`) and sees to it that a mind which ends
//! one of them loses only its own games.
use crate::{BoxError, arena::Who, watch::Order};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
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
    /// Games at the same time.
    threads: usize,
    idle: Mutex<Vec<Worker>>,
    /// Minds that ended a process. They lose every game from that kind of scene on.
    out: BTreeSet<Who>,
    /// Games that a mind ended, each of which may have cost all the patience there is.
    pub ended: AtomicUsize,
}

/// A game counts the minds that fell in those at least this far before it, whether or not it
/// knows of later ones. So nobody's speed matters, and a mind ends at most this many games of a
/// kind before it is out of all of them. No more games than this run at the same time.
pub(crate) const AHEAD: usize = 8;

/// The games of one pass. They start in their order.
struct Turns {
    next: usize,
    /// The minds that each finished game found.
    found: Vec<Option<BTreeSet<Who>>>,
    /// The minds of all games that count for the next one, and how many games those are.
    out: BTreeSet<Who>,
    counted: usize,
    failed: Option<BoxError>,
}

/// The minds that were out of a game, and what came of it.
type Settled<R> = (BTreeSet<Who>, R);

impl<C: Fn() -> Result<Command, BoxError> + Sync> Workers<C> {
    pub fn new(threads: usize, command: C) -> Self {
        Self {
            command,
            threads,
            idle: Mutex::default(),
            out: BTreeSet::new(),
            ended: AtomicUsize::new(0),
        }
    }

    pub fn out(&self) -> &BTreeSet<Who> {
        &self.out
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
            if !game.minds().contains(&who) || out.contains(&who) {
                let (game, who) = (game.name(), who.name());
                return Err(format!("{game}: {who} ended its process").into());
            }
            return Ok(Err(who));
        }
    }

    /// One game to its end, which is without the minds in `out` and without those it finds.
    fn settle<G: Game, R: DeserializeOwned>(
        &self,
        game: &G,
        out: &BTreeSet<Who>,
    ) -> Result<Settled<R>, BoxError> {
        let mut out = &game.minds() & out;
        loop {
            match self.attempt(game, &out)? {
                Ok(row) => return Ok((out, row)),
                Err(who) => {
                    eprintln!("{}: {} ended its process", game.name(), who.name());
                    self.ended.fetch_add(1, Ordering::Relaxed);
                    out.insert(who);
                }
            }
        }
    }

    /// The next game of `turns` and the minds out of it, or nothing once there is none.
    fn turn(&self, turns: &Mutex<Turns>, moved: &Condvar) -> Option<(usize, BTreeSet<Who>)> {
        let mut turns = hold(turns);
        loop {
            let at = turns.next;
            if turns.failed.is_some() || at == turns.found.len() {
                return None;
            }
            while turns.counted + AHEAD <= at {
                let Some(found) = turns.found[turns.counted].clone() else {
                    break;
                };
                turns.out.extend(found);
                turns.counted += 1;
            }
            if turns.counted + AHEAD > at {
                turns.next += 1;
                return Some((at, turns.out.clone()));
            }
            turns = moved.wait(turns).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Plays `games` once each. What a game comes to, and who is out after all of them, depends
    /// on their order alone.
    fn pass<G: Game, R: DeserializeOwned + Send>(
        &mut self,
        games: &[&G],
    ) -> Result<Vec<Settled<R>>, BoxError> {
        let turns = Mutex::new(Turns {
            next: 0,
            found: vec![None; games.len()],
            out: self.out.clone(),
            counted: 0,
            failed: None,
        });
        let moved = Condvar::new();
        let settled: Mutex<Vec<_>> = Mutex::new(games.iter().map(|_| None).collect());
        let this = &*self;
        let work = || {
            while let Some((at, known)) = this.turn(&turns, &moved) {
                let result = this.settle(games[at], &known);
                let mut turns = hold(&turns);
                match result {
                    Ok((out, row)) => {
                        turns.found[at] = Some(&out - &known);
                        hold(&settled)[at] = Some((out, row));
                    }
                    Err(error) => turns.failed = Some(error),
                }
                moved.notify_all();
            }
        };
        thread::scope(|scope| {
            for _ in 0..self.threads.min(games.len()) {
                scope.spawn(work);
            }
        });
        let turns = turns.into_inner().unwrap_or_else(PoisonError::into_inner);
        if let Some(error) = turns.failed {
            return Err(error);
        }
        self.out.extend(turns.found.into_iter().flatten().flatten());
        let settled = settled.into_inner();
        let settled = settled.unwrap_or_else(PoisonError::into_inner);
        Ok(settled.into_iter().flatten().collect())
    }

    /// All games of one kind of scene, in their order. A mind that ends a process loses all of
    /// them, those before as well.
    pub fn kind<G: Game, R: DeserializeOwned + Send>(
        &mut self,
        games: &[G],
    ) -> Result<Vec<R>, BoxError> {
        let mut settled = self.pass(&games.iter().collect::<Vec<_>>())?;
        loop {
            let old = |at: &usize| settled[*at].0 != &games[*at].minds() & &self.out;
            let again: Vec<usize> = (0..games.len()).filter(old).collect();
            if again.is_empty() {
                return Ok(settled.into_iter().map(|(_, row)| row).collect());
            }
            let due: Vec<_> = again.iter().map(|&at| &games[at]).collect();
            for (at, row) in again.into_iter().zip(self.pass(&due)?) {
                settled[at] = row;
            }
        }
    }
}
