//! The program Shift+click opens an image entry in (docs/ui.md, "Opening an image"): a command
//! that shows what is on the clipboard, run once the daemon has put the entry there.

use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use jackstayd::config::{self, Config};

/// The most characters of a command shown in a message.
const SHOWN_CHARS: usize = 40;

/// The command to run: `popup.image_viewer` from the configuration at `path`, read each time, so
/// a change needs no restart.
///
/// # Errors
/// Why the file could not be used. Not taken as the default, which might not be what it asks for.
pub fn command(path: &Path) -> Result<String, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default().image_viewer),
        Err(e) => return Err(format!("{} is unreadable: {}", path.display(), e.kind())),
    };
    match config::parse(&text) {
        Ok(c) => Ok(c.image_viewer),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Runs `command` in a shell and waits until it ends, however long its window stays open.
///
/// It runs as a unit of its own, not as a child: `jackstay-ui.service` stopping or restarting (an
/// update) would end every process in it, the viewer and its window too. `ExitType=cgroup` keeps
/// one that goes into the background.
///
/// # Errors
/// Why it did not start, as far as [`problem`] can tell.
pub fn run(command: &str) -> Result<(), String> {
    let out = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--wait", "--expand-environment=no"])
        .args(["--property=ExitType=cgroup", "--description=Jackstay's image viewer"])
        .args(["--", "/bin/sh", "-c", command])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("systemd-run: {}", e.kind()))?;
    problem(command, out.status.code(), &String::from_utf8_lossy(&out.stderr)).map_or(Ok(()), Err)
}

/// Why `command` did not start, from how `systemd-run` ended and what it said (the viewer's own
/// errors go to the journal). `None` if it started, or if the shell's status does not say.
#[must_use]
pub fn problem(command: &str, status: Option<i32>, said: &str) -> Option<String> {
    // The start of it: a command may be long, and the popup is not.
    let start: String = command.trim().chars().take(SHOWN_CHARS).collect();
    let more = if start.len() < command.trim().len() { "…" } else { "" };
    let line = said.lines().next().unwrap_or_default().trim();
    match status {
        Some(0) => None,
        Some(126) => Some(format!("cannot run {start}{more}")),
        Some(127) => Some(format!("program not found: {start}{more}")),
        _ if line.is_empty() => None,
        _ => Some(format!("systemd-run: {line}")),
    }
}
