//! A bot that runs as another process and talks the stdio protocol (see `docs/bot-protocol.md`).

use crate::bot::{Bot, BotContext};
use mtg_core::decision::Decision;
use mtg_core::protocol::{ClientMessage, ServerMessage};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// How long a bot may take to answer one decision.
pub const DEFAULT_DECISION_TIMEOUT: Duration = Duration::from_secs(60);

/// A bot played by a child process.
///
/// The process gets one `hello` line, then one `seatView` line for every decision, and answers each
/// with one `decision` line.
/// When the game ends, the bot sees the end of its input.
/// A crash, a timeout or a bad line makes every later decision refused, and the engine plays a
/// legal decision for the seat instead.
pub struct ExternalBot {
    command: String,
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    timeout: Duration,
    said_hello: bool,
    dead: bool,
}

/// A decision that the engine always refuses, so the runner replaces it with a legal one.
fn refused_decision() -> Decision {
    Decision::ChooseFace {
        choice_index: usize::MAX,
    }
}

/// Decisions that edit the table instead of playing the game.
fn is_sandbox(decision: &Decision) -> bool {
    matches!(
        decision,
        Decision::CreateTokens { .. }
            | Decision::MoveObjects { .. }
            | Decision::SetLife { .. }
            | Decision::StartRecording
            | Decision::StopRecording
            | Decision::RepeatRecorded { .. }
    )
}

/// A command line run by the system shell.
fn shell_command(command: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        // The outer quotes are removed by `cmd`, so quoted paths inside keep working.
        c.arg("/S").arg("/C").raw_arg(format!("\"{command}\""));
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(command);
        c
    }
}

impl ExternalBot {
    /// Starts `command` through the system shell.
    pub fn spawn(command: &str) -> std::io::Result<Self> {
        let mut process = shell_command(command);
        let mut child = process
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?;
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            command: command.to_string(),
            child,
            stdin,
            lines,
            timeout: DEFAULT_DECISION_TIMEOUT,
            said_hello: false,
            dead: false,
        })
    }

    /// Sets how long the process may take to answer one decision.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn send(&mut self, message: &ServerMessage) -> bool {
        let Some(stdin) = self.stdin.as_mut() else {
            return false;
        };
        let Ok(text) = serde_json::to_string(message) else {
            return false;
        };
        writeln!(stdin, "{text}")
            .and_then(|()| stdin.flush())
            .is_ok()
    }

    fn kill(&mut self) {
        self.dead = true;
        self.stdin = None;
        let _ = self.child.kill();
    }

    fn ask(&mut self, ctx: &BotContext<'_>) -> Option<Decision> {
        if !self.said_hello {
            self.said_hello = true;
            let hello = ServerMessage::hello(Some(ctx.seat()), ctx.view().players.len());
            if !self.send(&hello) {
                return None;
            }
        }
        let message = ServerMessage::SeatView {
            view: ctx.view().clone(),
            decision_request: Some(ctx.request().clone()),
        };
        if !self.send(&message) {
            return None;
        }
        let line = loop {
            match self.lines.recv_timeout(self.timeout) {
                Ok(line) if line.trim().is_empty() => {}
                Ok(line) => break line,
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            }
        };
        match serde_json::from_str::<ClientMessage>(&line) {
            Ok(ClientMessage::Decision { decision, .. }) if !is_sandbox(&decision) => {
                Some(decision)
            }
            _ => None,
        }
    }
}

impl Bot for ExternalBot {
    fn name(&self) -> String {
        format!("stdio:{}", self.command)
    }

    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Decision {
        if self.dead {
            return refused_decision();
        }
        match self.ask(ctx) {
            Some(decision) => decision,
            None => {
                // A bad line leaves the line protocol out of step, so the process is done for.
                self.kill();
                refused_decision()
            }
        }
    }
}

impl Drop for ExternalBot {
    fn drop(&mut self) {
        // Closing the input tells a well behaved bot that the game is over.
        self.stdin = None;
        let deadline = std::time::Instant::now() + Duration::from_millis(500);
        while std::time::Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(_)) | Err(_) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
