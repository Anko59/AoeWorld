use super::{BoxError, Game};
use crate::process::{Cancellation, CaptureExit, capture_command_retaining_stdout};
use std::{io, process::Command, time::Duration};

// A child can print continuously without growing its own address space.
// Stop it before its output exhausts the parent.
#[derive(Default)]
struct Output(Vec<u8>);

impl io::Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.0.len() + buf.len() > 64 * 1024 * 1024 {
            return Err(io::Error::other("game output exceeded 64 MiB"));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(serde::Deserialize)]
struct Header<'a> {
    game: usize,
    outcome: &'a str,
}

impl Game {
    pub(super) fn supervise(&self, wall: Duration) -> String {
        self.launch(wall)
            .unwrap_or_else(|error| self.failed(error.to_string()))
    }

    fn launch(&self, wall: Duration) -> Result<String, BoxError> {
        // A large field of configs can exceed the OS argument limit.
        let request = tempfile::NamedTempFile::new()?;
        serde_json::to_writer(request.as_file(), self)?;
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(not(test))]
        command.arg("ai-game-child").arg(request.path());
        #[cfg(test)]
        command
            .args(["--exact", "ai_games::tests::game_child", "--nocapture"])
            .env("AOE_GAME_REQUEST", request.path());
        let mut output = Output::default();
        let captured =
            capture_command_retaining_stdout(command, wall, &Cancellation::default(), &mut output);
        match captured.exit {
            CaptureExit::Success => {
                let text = std::str::from_utf8(&output.0)?;
                #[cfg(test)]
                let text = text
                    .lines()
                    .find(|line| line.starts_with('{'))
                    .ok_or("missing child line")?;
                let row: Header = serde_json::from_str(text)?;
                if row.game != self.game || row.outcome.is_empty() || text.trim().contains('\n') {
                    return Err("invalid child record".into());
                }
                Ok(text.trim().to_owned())
            }
            CaptureExit::Deadline => Err("hang: wall time exceeded".into()),
            CaptureExit::Failed(code) => Err(format!("child crash (exit {code:?})").into()),
            other => Err(format!("child supervision: {other:?}").into()),
        }
    }
}
