//! Hashes every blob of this machine's history and compares it with the name it was stored under,
//! which an earlier release gave it with `sha2`. Reads only; prints counts and times, never names
//! or contents.
//!
//!     check-blobs [DIR]      (default: $XDG_STATE_HOME/jackstay/blobs)

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use jackstay_sha256::Sha256;
use sha2::Digest as _;

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from).or_else(default_dir) else {
        eprintln!("no HOME; give the blobs directory");
        return ExitCode::from(2);
    };
    match check(&dir) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("cannot read {}: {e}", dir.display());
            ExitCode::from(2)
        }
    }
}

fn default_dir() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    let state =
        state.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")));
    Some(state?.join("jackstay/blobs"))
}

/// Returns how many did not match.
fn check(dir: &std::path::Path) -> std::io::Result<u32> {
    let (mut right, mut wrong, mut skipped, mut bytes) = (0u32, 0u32, 0u32, 0usize);
    let (mut ours, mut theirs) = (Duration::ZERO, Duration::ZERO);
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.len() != 64 || !name.bytes().all(|c| c.is_ascii_hexdigit()) {
            skipped += 1;
            continue;
        }
        let contents = match std::fs::read(entry.path()) {
            Ok(contents) => contents,
            // The daemon removes blobs as entries leave the history.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let start = Instant::now();
        let hash = Sha256::digest(&contents);
        ours += start.elapsed();
        let start = Instant::now();
        let other: [u8; 32] = sha2::Sha256::digest(&contents).into();
        theirs += start.elapsed();
        bytes += contents.len();
        let hex = hash.iter().fold(String::new(), |hex, b| hex + &format!("{b:02x}"));
        if hex == name && hash == other {
            right += 1;
        } else {
            wrong += 1;
        }
    }
    println!("{right} blobs match their names, {wrong} do not ({skipped} other files skipped)");
    println!("{bytes} bytes: ours {ours:?}, sha2 {theirs:?}");
    Ok(wrong)
}
