//! What the popup says when the image viewer does not start (docs/ui.md, "Opening an image").

use std::path::Path;

use jackstay_ui::viewer::{command, problem};

#[test]
fn only_a_viewer_that_did_not_start_is_a_problem() {
    let say = |status, said: &str| problem("cartouche --from-clipboard", status, said);
    assert_eq!(say(Some(0), ""), None);
    assert_eq!(say(Some(0), "a warning\n"), None);
    assert_eq!(say(Some(1), ""), None, "started, then failed");
    assert_eq!(say(None, ""), None, "systemd-run killed");
    let missing = "program not found: cartouche --from-clipboard";
    assert_eq!(say(Some(127), "").as_deref(), Some(missing));
    let refused = "cannot run cartouche --from-clipboard";
    assert_eq!(say(Some(126), "").as_deref(), Some(refused));
    let bus = "systemd-run: Failed to connect to bus";
    assert_eq!(say(Some(1), "Failed to connect to bus\nmore\n").as_deref(), Some(bus));
}

#[test]
fn a_long_command_is_cut_in_the_message() {
    let forty = "é".repeat(40);
    assert_eq!(problem(&forty, Some(126), ""), Some(format!("cannot run {forty}")));
    assert_eq!(problem(&format!("{forty}x"), Some(126), ""), Some(format!("cannot run {forty}…")));
}

#[test]
fn the_command_is_the_files_or_the_default_and_a_bad_file_is_named() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("viewer-{}.toml", std::process::id()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(command(&path).as_deref(), Ok("cartouche --from-clipboard"));
    assert!(std::fs::write(&path, "[popup]\nimage_viewer = \"feh -\"\n").is_ok());
    assert_eq!(command(&path).as_deref(), Ok("feh -"));
    assert!(std::fs::write(&path, "image_viewer = \"feh -\"\n").is_ok());
    let why = format!("{}: unknown configuration key image_viewer", path.display());
    assert_eq!(command(&path), Err(why));
    let _ = std::fs::remove_file(&path);
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"));
    assert!(command(directory).is_err_and(|e| e.contains("is unreadable")));
}
