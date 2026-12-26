//! `jackstay-ui`: the desktop side of Jackstay (docs/ui.md). It holds no history; everything it
//! shows comes from `jackstayd` over the control socket.

pub mod app;
pub mod desktop;
pub mod form;
pub mod listen;
pub mod model;
pub mod popup;
pub mod settings;
pub mod tray;
pub mod viewer;
pub mod worker;

/// Writes a line to the journal, where systemd sends standard error.
pub fn log(line: &str) {
    use std::io::Write as _;
    // With nowhere to say it, there is nothing else to do.
    let _ = writeln!(std::io::stderr(), "{line}");
}
