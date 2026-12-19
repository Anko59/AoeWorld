use super::{BoxError, Game};
use crate::process::{Cancellation, CaptureExit, capture_command_retaining_stdout};
use std::io::Read;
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

impl Game {
    pub(super) fn supervise(&mut self, wall: Duration) -> String {
        self.launch(wall)
            .unwrap_or_else(|error| self.failed(error.to_string()))
    }

    fn launch(&mut self, wall: Duration) -> Result<String, BoxError> {
        let directory = tempfile::tempdir_in(&self.packages)?;
        self.packages = directory.path().to_owned();
        // Frame the child response independently of arbitrary candidate stdout.
        let mut random = [0; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        let nonce = blake3::Hash::from_bytes(random).to_hex().to_string();
        let request = tempfile::NamedTempFile::new()?;
        serde_json::to_writer(request.as_file(), &(&nonce, &*self))?;
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(not(test))]
        command.arg("ai-game-child").arg(request.path());
        #[cfg(test)]
        command
            .args(["--exact", "ai_games::tests::game_child", "--nocapture"])
            .env("AOE_GAME_REQUEST", request.path())
            .env(
                "AOE_SIM_HZ",
                if self.fault == "fast_rate" {
                    "20"
                } else {
                    "10"
                },
            );
        let mut output = Output::default();
        let captured =
            capture_command_retaining_stdout(command, wall, &Cancellation::default(), &mut output);
        match captured.exit {
            CaptureExit::Success => {
                // Candidate output may be unterminated or not UTF-8; the child
                // starts its record on a fresh line.
                let text = String::from_utf8_lossy(&output.0);
                let mut records = text.lines().filter_map(|line| line.strip_prefix(&nonce));
                let line = records.next().ok_or("missing child record")?;
                if records.next().is_some() {
                    return Err("duplicate child record".into());
                }
                self.validate(line)
            }
            CaptureExit::Deadline => Err("hang: wall time exceeded".into()),
            CaptureExit::Failed(code) => Err(format!("child crash (exit {code:?})").into()),
            other => Err(format!("child supervision: {other:?}").into()),
        }
    }

    fn validate(&self, line: &str) -> Result<String, BoxError> {
        let mut row: serde_json::Value = serde_json::from_str(line)?;
        if row["outcome"] == "failed" {
            return Ok(self.failed(row["reason"].as_str().ok_or("missing reason")?.to_owned()));
        }
        let result: aoe_server::GameResult =
            serde_json::from_value(row.get_mut("result").ok_or("missing result")?.take())?;
        let hash = row["map_hash"]
            .as_str()
            .ok_or("missing map hash")?
            .to_owned();
        blake3::Hash::from_hex(&hash)?;
        if result.schema != 1
            || result.tick_hz == 0
            || result.ended_at_tick > self.ticks
            || (row["outcome"] == "tick_cap" && result.ended_at_tick != self.ticks)
            || result.series.last().map(|sample| sample.tick) != Some(result.ended_at_tick)
            || result
                .series
                .iter()
                .any(|sample| sample.seats.len() != self.configs.len())
        {
            return Err("invalid child result".into());
        }
        // Compare the entire envelope without duplicating a potentially large series.
        row["result"] = serde_json::json!({"condition": result.condition});
        let expected = self.line(Some(hash), Some(row["result"].clone()), None);
        if serde_json::from_str::<serde_json::Value>(&expected)? != row {
            return Err("child record mismatch".into());
        }
        Ok(line.to_owned())
    }
}
