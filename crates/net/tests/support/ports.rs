//! UDP ports for tests, here and in `jackstayd`'s.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Two ports, the second for pairing, from a range of this process's own, never reused: one handed
/// out may not be bound yet. Every range lies below 32768, where Linux's ephemeral ports begin: a
/// socket bound to port 0 meanwhile once took a port found free here before the test bound it
/// (`AddrInUse`, 2026-11-12, with a range at 48300).
pub fn ports() -> u16 {
    /// More than any one test binary uses.
    const SPAN: u32 = 300;
    /// Above the well-known ports and those of common services.
    const FIRST: u32 = 15_000;
    /// As many ranges as fit below 32768.
    const RANGES: u32 = (32_768 - FIRST) / SPAN;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let base = FIRST + (std::process::id() % RANGES) * SPAN;
    loop {
        let n = NEXT.fetch_add(2, Ordering::Relaxed);
        assert!(n < SPAN, "this process's ports are used up");
        let port = u16::try_from(base + n).unwrap_or_else(|e| panic!("{e}"));
        let taken = taken();
        if !taken.contains(&port) && !taken.contains(&(port + 1)) {
            return port;
        }
    }
}

/// The UDP ports in use, as the kernel lists them. Not found by binding them: a child process that
/// another test's thread is starting has copies of every socket open at that moment until it runs
/// its own program, so a port bound here and let go could still be in use when the test bound it
/// (`AddrInUse`, 2026-12-26). Measured alone that day: 3,110 of 245,102 such second binds failed with
/// four threads starting children, and none of 337,313 with no children.
pub fn taken() -> HashSet<u16> {
    let read = |path| std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let port = |line: &str| {
        // "  12: 0100007F:3E80 00000000:0000 07 ...": the local address and port, in hexadecimal.
        let local = line.split_whitespace().nth(1).and_then(|local| local.rsplit_once(':'));
        let port = local.and_then(|(_, port)| u16::from_str_radix(port, 16).ok());
        port.unwrap_or_else(|| panic!("no port in {line:?}"))
    };
    // Without IPv6 in the kernel there is no second list.
    let six = "/proc/net/udp6";
    let six = if Path::new(six).exists() { read(six) } else { String::new() };
    let lists = [read("/proc/net/udp"), six];
    // The first line of each names the columns.
    lists.iter().flat_map(|list| list.lines().skip(1)).map(port).collect()
}
