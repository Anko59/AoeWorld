//! A headless seat played by a program of its own (`aoe_sdk::program`). The match waits for each
//! answer, so a game repeats exactly. A program that crashes, answers nonsense or takes longer
//! than its limit forfeits: its realm gets no more orders and the game goes on.
use super::{Chunk, Loaded, Observation, Round, Seat, chunk_key};
use crate::GameplayService;
use aoe_core::{DiplomaticStance, PlayerId};
use aoe_protocol::GameplayClientMessage;
use aoe_sdk::program::{Answer, Delivery, Welcome, read_frame, write_frame};
use nix::{
    fcntl::{FcntlArg, OFlag, fcntl},
    poll::{PollFd, PollFlags, PollTimeout, poll},
};
use std::{
    collections::BTreeSet,
    io::{self, Read, Write},
    os::fd::{AsFd, BorrowedFd},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

/// The program that plays one seat.
#[derive(Clone, Debug)]
pub struct SeatProgram {
    /// The command line, sandbox included. The first word is the executable.
    pub command: Vec<String>,
    /// Longest wall time for one answer.
    pub answer_limit: Duration,
    /// The first ancestors of its AI: it makes no pact with a seat that shares one.
    pub families: Vec<String>,
    /// Whether it may make pacts at all.
    pub pacts: bool,
}

impl SeatProgram {
    /// Whether this seat and `other` must stay enemies.
    pub(in crate::gameplay_match::ai_seats) fn barred_from(&self, other: &Self) -> bool {
        !self.pacts || !other.pacts || self.related(other)
    }

    pub(in crate::gameplay_match::ai_seats) fn related(&self, other: &Self) -> bool {
        self.families.iter().any(|f| other.families.contains(f))
    }
}

/// What one seat program did.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SeatReport {
    pub player: u16,
    pub decisions: u64,
    pub orders: u64,
    /// Processor time of the program's main thread: its own count, or ours where it may not read that.
    pub cpu_micros: u64,
    /// When and why the program forfeited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forfeit: Option<(u64, String)>,
}

pub(in crate::gameplay_match::ai_seats) struct Running {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
    limit: Duration,
    /// The realms it can make no pact with.
    barred: BTreeSet<PlayerId>,
    report: SeatReport,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Takes a pact with a `barred` realm out of an order. A stance becomes the hostile one all realms start with, so its
/// verdict still tells whether that realm plays; a message goes to the seat itself, which the game refuses.
pub(super) fn refuse_pact(
    message: &mut GameplayClientMessage,
    own: PlayerId,
    barred: &BTreeSet<PlayerId>,
) {
    match message {
        GameplayClientMessage::DiplomacyOrder { player, stance, .. } if barred.contains(player) => {
            *stance = DiplomaticStance::Enemy;
        }
        // Asking which seats are visible does not change either realm.
        GameplayClientMessage::DealOrder {
            action: aoe_core::DealAction::Seats,
            ..
        } => {}
        GameplayClientMessage::DiplomacyMessageOrder { player, .. }
        | GameplayClientMessage::DealOrder { player, .. }
            if barred.contains(player) =>
        {
            *player = own;
        }
        _ => {}
    }
}

/// One side of a program's pipes, given up at the deadline.
struct Deadline<'a, T> {
    pipe: &'a mut T,
    end: Instant,
}

/// Processor time of another program's main thread as Linux accounts it; zero where that is not readable.
/// A guest's program is confined and cannot read even its own.
pub(super) fn thread_micros(process: u32) -> u64 {
    std::fs::read_to_string(format!("/proc/{process}/schedstat"))
        .ok()
        .and_then(|text| text.split(' ').next()?.parse::<u64>().ok())
        .map_or(0, |nanos| nanos / 1_000)
}

fn wait(pipe: BorrowedFd<'_>, ready: PollFlags, end: Instant) -> io::Result<()> {
    let left = end.saturating_duration_since(Instant::now());
    let timeout = PollTimeout::try_from(left).unwrap_or(PollTimeout::MAX);
    if poll(&mut [PollFd::new(pipe, ready)], timeout)? == 0 {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "answered too late"));
    }
    Ok(())
}

impl Read for Deadline<'_, ChildStdout> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        wait(self.pipe.as_fd(), PollFlags::POLLIN, self.end)?;
        self.pipe.read(buffer)
    }
}

/// The pipe does not block, so a program that never reads its input cannot hold the match.
impl Write for Deadline<'_, ChildStdin> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        wait(self.pipe.as_fd(), PollFlags::POLLOUT, self.end)?;
        match self.pipe.write(buffer) {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                Err(io::ErrorKind::Interrupted.into())
            }
            done => done,
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Running {
    fn start(
        program: &SeatProgram,
        player: u16,
        welcome: &Welcome,
        barred: BTreeSet<PlayerId>,
    ) -> io::Result<Self> {
        let (name, arguments) = program
            .command
            .split_first()
            .ok_or_else(|| io::Error::other("empty seat program"))?;
        let mut child = Command::new(name)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("seat program without pipes"));
        };
        fcntl(&input, FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
        let mut running = Self {
            child,
            input,
            output,
            limit: program.answer_limit,
            barred,
            report: SeatReport {
                player,
                ..SeatReport::default()
            },
        };
        let end = Instant::now() + running.limit;
        let greeted = write_frame(&mut running.input(end), welcome);
        // A program may end before it has read anything. That costs its seat, not the game.
        if let Err(error) = greeted {
            running.forfeit(0, &error);
        }
        Ok(running)
    }

    fn forfeit(&mut self, tick: u64, error: &io::Error) {
        let _ = self.child.kill();
        self.report.forfeit = Some((tick, error.to_string()));
    }

    fn input(&mut self, end: Instant) -> Deadline<'_, ChildStdin> {
        Deadline {
            pipe: &mut self.input,
            end,
        }
    }

    fn exchange(&mut self, delivery: &Delivery) -> io::Result<Answer> {
        let end = Instant::now() + self.limit;
        write_frame(&mut self.input(end), delivery)?;
        let mut output = Deadline {
            pipe: &mut self.output,
            end,
        };
        read_frame(&mut output)?.ok_or_else(|| io::Error::other("the program ended"))
    }
}

impl Seat {
    /// Hands the seat to `program` before its first decision. It makes no pact with the realms in
    /// `barred`; one that a saved game brings along ends here.
    pub(in crate::gameplay_match::ai_seats) async fn run_program(
        &mut self,
        game: &GameplayService,
        program: &SeatProgram,
        barred: BTreeSet<PlayerId>,
    ) -> Result<(), String> {
        let mut world = game.world.write().await;
        for &other in &barred {
            if world.diplomatic_stance(self.player, other) != DiplomaticStance::Enemy {
                // A realm that has surrendered keeps its place.
                let _ = world.set_diplomatic_stance(self.player, other, DiplomaticStance::Enemy);
            }
        }
        let rules = world.civilisation_rules(self.player).cloned();
        drop(world);
        let message = self
            .welcome
            .take()
            .ok_or("this seat already has a program")?;
        let welcome = Welcome { message, rules };
        let running = Running::start(program, self.player.0, &welcome, barred)
            .map_err(|error| format!("seat program {:?}: {error}", program.command.first()))?;
        self.program = Some(Box::new(running));
        Ok(())
    }

    pub(in crate::gameplay_match::ai_seats) fn program_report(&self) -> Option<SeatReport> {
        self.program.as_ref().map(|program| program.report.clone())
    }

    pub(super) fn think_outside(
        &mut self,
        chunks: Vec<Loaded>,
        observation: Option<Observation>,
    ) -> Round {
        let mut round = Round {
            messages: Vec::new(),
            wanted: Vec::new(),
        };
        let mut messages = Vec::new();
        while let Ok(message) = self.receiver.try_recv() {
            messages.push(message);
        }
        let player = self.player;
        let Some(program) = self.program.as_mut().filter(|p| p.report.forfeit.is_none()) else {
            return round;
        };
        if let Some(observation) = &observation {
            self.last_decision = Some(observation.tick.0);
        }
        let delivery = Delivery {
            messages,
            chunks,
            observation,
        };
        match program.exchange(&delivery) {
            Ok(answer) => {
                program.report.decisions += 1;
                program.report.cpu_micros = match answer.cpu_micros {
                    0 => thread_micros(program.child.id()),
                    counted => counted,
                };
                program.report.orders += answer
                    .messages
                    .iter()
                    .filter(|m| !matches!(m, GameplayClientMessage::Subscribe { .. }))
                    .count() as u64;
                round.messages = answer.messages;
                for message in &mut round.messages {
                    refuse_pact(message, player, &program.barred);
                }
                let free = super::CHUNKS_PER_SEAT.saturating_sub(self.chunks.len());
                let wanted: Vec<([u8; 32], Chunk)> = answer.wanted;
                round.wanted = wanted.into_iter().take(free).map(chunk_key).collect();
            }
            Err(error) => {
                program.forfeit(self.last_decision.unwrap_or_default(), &error);
            }
        }
        round
    }
}
