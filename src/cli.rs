use crate::quota::{FetchError, Provider, Quotas, parse};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{ChildStdin, ChildStdout, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REPLY: u64 = 4 * 1024 * 1024;

fn request(source: Provider) -> Command {
    let mut cmd = crate::platform::command(source.cli());
    match source {
        Provider::Codex => cmd.args(["app-server", "--stdio"]),
        Provider::Claude => cmd.args([
            "--safe-mode",
            "--no-session-persistence",
            "--tools",
            "",
            "--output-format",
            "json",
            "-p",
            "/usage",
        ]),
        Provider::Agy => cmd.args(["usage", "--json"]),
    };
    cmd
}

fn rpc(reader: &mut impl BufRead, id: u64) -> Result<Value, FetchError> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader
            .read_line(&mut line)
            .map_err(|_| FetchError::Incomplete)?
            == 0
        {
            return Err(FetchError::Incomplete);
        }
        let msg: Value = serde_json::from_str(&line).map_err(|_| FetchError::Incomplete)?;
        if msg["id"] == id {
            return msg.get("result").cloned().ok_or(FetchError::RequestFailed);
        }
    }
}

fn read_reply(source: Provider, mut input: ChildStdin, output: ChildStdout) -> Quotas {
    let mut reader = BufReader::new(output.take(MAX_REPLY));
    let data = if source == Provider::Codex {
        let init = concat!(
            r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"llm_status_monitor","title":"LLM Status Monitor","version":""#,
            env!("CARGO_PKG_VERSION"),
            r#""}}}"#
        );
        writeln!(input, "{init}").map_err(|_| FetchError::Incomplete)?;
        rpc(&mut reader, 1)?;
        let ready = r#"{"method":"initialized"}"#;
        let query = r#"{"id":2,"method":"account/rateLimits/read"}"#;
        writeln!(input, "{ready}\n{query}").map_err(|_| FetchError::Incomplete)?;
        rpc(&mut reader, 2)?
    } else {
        drop(input);
        serde_json::from_reader(reader).map_err(|_| FetchError::Incomplete)?
    };
    parse(source, &data)
}

// Keep the timeout independent of stdout. A stuck CLI may keep a pipe open
// indefinitely. Each launch has its own process group and no interactive TTY.
pub fn fetch(source: Provider) -> Quotas {
    let dir = tempfile::Builder::new()
        .prefix("quota-")
        .tempdir()
        .map_err(|_| FetchError::NoTempDir)?;
    let mut child = request(source)
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| FetchError::Unavailable)?;
    let (input, output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = tx.send(read_reply(source, input, output));
    });
    let result = rx.recv_timeout(TIMEOUT);
    if result.is_err() {
        crate::platform::stop(&mut child);
        return Err(FetchError::Timeout);
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return result.unwrap(),
            Ok(Some(_)) => return Err(FetchError::RequestFailed),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                crate::platform::stop(&mut child);
                return Err(FetchError::DidNotExit);
            }
        }
    }
}
