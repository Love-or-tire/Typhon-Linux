//! The part of the QEMU Machine Protocol the test needs: one command at a time.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};

const CONNECT: Duration = Duration::from_secs(10);
/// A hung QEMU must fail the test, not stop it for ever.
const ANSWER: Duration = Duration::from_secs(30);

pub struct Qmp {
    reader: BufReader<UnixStream>,
}

impl Qmp {
    /// Waits for QEMU to create the socket, then leaves capabilities negotiation.
    pub fn connect(socket: &Path) -> Result<Self> {
        let started = Instant::now();
        let stream = loop {
            match UnixStream::connect(socket) {
                Ok(stream) => break stream,
                Err(error) if started.elapsed() >= CONNECT => {
                    return Err(error).with_context(|| format!("connect to {}", socket.display()));
                }
                Err(_) => sleep(Duration::from_millis(100)),
            }
        };
        Self::start(stream)
    }

    fn start(stream: UnixStream) -> Result<Self> {
        stream.set_read_timeout(Some(ANSWER))?;
        let mut qmp = Self {
            reader: BufReader::new(stream),
        };
        let greeting = qmp.read()?;
        ensure!(
            greeting.get("QMP").is_some(),
            "not a QMP server: {greeting}"
        );
        qmp.execute("qmp_capabilities", json!({}))?;
        Ok(qmp)
    }

    pub fn execute(&mut self, command: &str, arguments: Value) -> Result<Value> {
        let message = json!({"execute": command, "arguments": arguments});
        writeln!(self.reader.get_mut(), "{message}").with_context(|| format!("send {command}"))?;
        loop {
            let mut answer = self
                .read()
                .with_context(|| format!("answer to {command}"))?;
            if let Some(result) = answer.get_mut("return") {
                return Ok(result.take());
            }
            if let Some(error) = answer.get("error") {
                bail!(
                    "{command}: {}",
                    error["desc"].as_str().unwrap_or("unknown error")
                );
            }
            // Anything else is an event.
        }
    }

    fn read(&mut self) -> Result<Value> {
        let mut line = String::new();
        ensure!(
            self.reader.read_line(&mut line)? > 0,
            "QEMU closed the connection"
        );
        serde_json::from_str(&line).with_context(|| format!("not JSON: {line:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays QEMU: sends the greeting, then one scripted block of lines per command.
    fn fake(answers: &'static [&'static str]) -> Result<Qmp> {
        let (client, server) = UnixStream::pair().unwrap();
        std::thread::spawn(move || {
            let mut server = BufReader::new(server);
            writeln!(server.get_mut(), r#"{{"QMP": {{"version": {{}}}}}}"#).unwrap();
            for answer in answers {
                let mut line = String::new();
                server.read_line(&mut line).unwrap();
                writeln!(server.get_mut(), "{answer}").unwrap();
            }
        });
        Qmp::start(client)
    }

    #[test]
    fn skips_events_and_returns_the_answer() {
        let mut qmp = fake(&[
            r#"{"return": {}}"#,
            "{\"event\": \"RESUME\"}\n{\"return\": {\"status\": \"running\"}}",
        ])
        .unwrap();
        let answer = qmp.execute("query-status", json!({})).unwrap();
        assert_eq!(answer["status"], "running");
    }

    #[test]
    fn reports_errors_and_a_closed_socket() {
        let mut qmp = fake(&[
            r#"{"return": {}}"#,
            r#"{"error": {"class": "GenericError", "desc": "no such file"}}"#,
        ])
        .unwrap();
        let error = qmp.execute("screendump", json!({})).unwrap_err();
        assert_eq!(error.to_string(), "screendump: no such file");
        assert!(qmp.execute("quit", json!({})).is_err());
    }
}
