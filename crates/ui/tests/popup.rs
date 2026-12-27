//! The popup end to end: the real `jackstay-ui` on a private Xvfb, driven with xdotool as a user
//! would, against a stand-in daemon that records what it is asked (docs/ui.md, "The popup").
mod support;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use jackstay_proto::control::{Kinds, Request, Response, Summary, Thumb, Thumbnail};
use jackstayd::ui_socket;
use support::*;
use x11rb::CURRENT_TIME;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateWindowAux, GrabMode, GrabStatus, ImageFormat, InputFocus, WindowClass,
};
use x11rb::rust_connection::RustConnection;

#[test]
fn enter_pastes_the_selected_entry_and_escape_only_closes() {
    let ui = start("enter");
    let daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
    ui.keys(&["Escape"]);
    ui.closed();
    assert_eq!(daemon.changes(), []);
    ui.popup();
    ui.keys(&["Return"]);
    ui.closed();
    ui.popup();
    ui.keys(&["Down", "Down", "Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Select { id: 14 }, Request::Select { id: 12 }]);
}

#[test]
fn typing_searches_and_enter_pastes_the_first_match() {
    let ui = start("search");
    let daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
    // Enter straight after the last letter, as a quick typist presses it.
    ui.x.xdotool(&["type", "--delay", "40", "PASS"]);
    ui.x.xdotool(&["key", "Return"]);
    ui.closed();
    // Searched again from scratch next time: Enter is the newest.
    ui.popup();
    ui.keys(&["Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Select { id: 13 }, Request::Select { id: 14 }]);
}

#[test]
fn delete_and_pin_keep_the_popup_open_and_list_again() {
    let ui = start("edit");
    let daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
    let listed = daemon.lists();
    ui.keys(&["Down", "ctrl+d"]);
    eventually("listed again", || daemon.lists() > listed);
    assert!(ui.visible());
    std::thread::sleep(Duration::from_millis(200));
    // The next entry is selected in the deleted one's place, and stays so once pinned.
    let listed = daemon.lists();
    ui.keys(&["ctrl+p"]);
    eventually("listed again", || daemon.lists() > listed);
    std::thread::sleep(Duration::from_millis(200));
    ui.keys(&["Return"]);
    ui.closed();
    assert_eq!(
        daemon.changes(),
        [
            Request::Delete { id: 13 },
            Request::Pin { id: 12, pinned: true },
            Request::Select { id: 12 },
        ]
    );
}

#[test]
fn clearing_takes_one_press_and_clearing_history_two() {
    let ui = start("clear");
    let daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
    ui.keys(&["alt+c"]);
    ui.closed();
    ui.popup();
    ui.keys(&["alt+h", "Escape"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Clear], "one press of clear history does nothing");
    ui.popup();
    ui.keys(&["alt+h"]);
    assert!(ui.visible(), "asks first");
    ui.keys(&["alt+h"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Clear, Request::ClearHistory]);
}

#[test]
fn a_click_outside_closes_it() {
    let ui = start("click");
    let _daemon = Daemon::start(&ui.runtime, history());
    ui.x.xdotool(&["mousemove", "400", "300"]);
    ui.popup();
    ui.x.xdotool(&["mousemove", "5", "5", "click", "1"]);
    ui.closed();
}

#[test]
fn without_a_daemon_it_still_opens_to_say_so() {
    let ui = start("nodaemon");
    ui.popup();
    ui.keys(&["Return", "Escape"]);
    ui.closed();
}

#[test]
fn a_second_ui_is_refused() {
    let ui = start("second");
    let status = ok(ui_command(&ui.x, &ui.runtime).status());
    assert_eq!(status.code(), Some(3));
    // The first still answers.
    let _daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
}

#[test]
fn page_and_arrow_keys_move_within_the_list() {
    let ui = start("keys");
    let daemon = Daemon::start(&ui.runtime, history());
    for keys in [
        &["Page_Down", "Return"][..],
        &["Page_Down", "Up", "Return"],
        &["Down", "Down", "Page_Up", "Return"],
        &["Up", "Return"],
    ] {
        ui.popup();
        ui.keys(keys);
        ui.closed();
    }
    assert_eq!(
        daemon.changes(),
        [
            Request::Select { id: 11 },
            Request::Select { id: 12 },
            Request::Select { id: 14 },
            Request::Select { id: 14 },
        ]
    );
}

/// The letters that pin, delete and clear with a modifier are only search text without one.
#[test]
fn plain_letters_only_search() {
    let ui = start("letters");
    let daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
    ui.x.xdotool(&["type", "--delay", "40", "dpchDPCH"]);
    std::thread::sleep(Duration::from_millis(200));
    ui.keys(&["Escape"]);
    ui.closed();
    assert_eq!(daemon.changes(), []);
}

/// A paste the daemon could not make (another application holds the clipboard) opens the popup
/// again to say so, rather than leave the clipboard silently unchanged.
#[test]
fn a_refused_paste_reopens_the_popup() {
    let errors = std::env::temp_dir().join(format!("jackstay-ui-refused-{}", std::process::id()));
    let journal = ok(std::fs::File::create(&errors));
    let ui = start_with("refused", |c| {
        c.stderr(journal);
    });
    let daemon = Daemon::answering(
        &ui.runtime,
        history(),
        Response::Error(jackstay_proto::control::Error::ClaimFailed),
    );
    ui.popup();
    ui.keys(&["Return"]);
    eventually("the paste asked", || !daemon.changes().is_empty());
    eventually("the popup to open again", || ui.visible());
    ui.keys(&["Escape"]);
    ui.closed();
    // In the journal too, for a popup that closed before it was read.
    let said = ok(std::fs::read_to_string(&errors));
    let _ = std::fs::remove_file(&errors);
    assert_eq!(said.trim_end(), jackstay_proto::control::Error::ClaimFailed.explain());
}

/// The history as it is now, not as last listed: it may have been cleared since.
#[test]
fn reopened_after_a_failure_it_lists_the_history_again() {
    let ui = start("stale");
    let no = Response::Error(jackstay_proto::control::Error::ClaimFailed);
    let daemon = Daemon::answering(&ui.runtime, history(), no);
    ui.popup();
    ok(daemon.entries.lock()).remove(0);
    ui.keys(&["Return"]);
    eventually("listed again", || daemon.lists() == 2);
    eventually("the popup to open again", || ui.visible());
    ui.keys(&["Return"]);
    eventually("chosen again", || daemon.changes().len() == 2);
    assert_eq!(daemon.changes(), [Request::Select { id: 14 }, Request::Select { id: 13 }]);
}

/// Enter on a button presses it, but once the selection moves, Enter pastes: never a button
/// pressed in place of the entry highlighted.
#[test]
fn moving_the_selection_takes_the_keyboard_from_a_button() {
    let ui = start("button");
    let daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
    // Past the list, to Clear clipboard.
    ui.keys(&["Tab", "Tab", "Return"]);
    ui.closed();
    ui.popup();
    ui.keys(&["Tab", "Tab", "Down", "Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Clear, Request::Select { id: 13 }]);
}

/// Asked for again before it has opened, it is listed only once.
#[test]
fn asked_twice_it_lists_once() {
    let ui = start("twice");
    let daemon = Daemon::start(&ui.runtime, history());
    let listing = ok(daemon.entries.lock());
    for _ in 0..2 {
        ok(ui_socket::request(&ui.runtime, ui_socket::Ask::Popup, Duration::from_secs(5)));
    }
    std::thread::sleep(Duration::from_millis(200));
    drop(listing);
    eventually("the popup", || ui.visible());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(daemon.lists(), 1);
}

/// Where something else keeps the keyboard, the popup could not be typed in or dismissed: it
/// closes, and opens as ever once the keyboard is free.
#[test]
fn it_closes_if_it_never_gets_the_keyboard() {
    let ui = start("nograb");
    let daemon = Daemon::start(&ui.runtime, history());
    let holder = hold_keyboard(&ui.x);
    ui.popup();
    ui.closed();
    drop(holder);
    ui.popup();
    ui.keys(&["Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Select { id: 14 }]);
}

/// With a failure to tell of, that alone stays to be read, with a button to close it: no history
/// is left in sight, and no click or key changes the clipboard.
#[test]
fn without_the_keyboard_only_the_reason_a_paste_failed_stays() {
    let ui = start("nograb-refused");
    let no = Response::Error(jackstay_proto::control::Error::ClaimFailed);
    let daemon = Daemon::answering(&ui.runtime, vec![image_entry(1)], no);
    daemon.thumbnail(1, vec![Some(solid(40, 20, RED, 10))]);
    ui.x.xdotool(&["mousemove", "400", "300"]);
    ui.popup();
    eventually("the thumbnail", || on_screen(&ui.x, RED) == 40 * 20);
    let listing = ok(daemon.entries.lock());
    ui.keys(&["Return"]);
    ui.closed();
    let holder = hold_keyboard(&ui.x);
    drop(listing);
    eventually("the reason alone", || ui.visible() && place(&ui.x).3 < 200);
    eventually("the history gone", || on_screen(&ui.x, RED) == 0);
    // Without a window manager keys go to the window under the pointer, once nobody holds them.
    drop(holder);
    ui.keys(&["ctrl+p", "ctrl+d", "Return"]);
    std::thread::sleep(Duration::from_millis(200));
    assert!(ui.visible(), "the reason stays");
    // Down the popup, wherever Close is: nothing on the way does anything.
    let (x, y, width, height) = place(&ui.x);
    for y in (y..y + height).step_by(6) {
        if ui.visible() {
            ui.x.xdotool(&[
                "mousemove",
                &(x + width / 2).to_string(),
                &y.to_string(),
                "click",
                "1",
            ]);
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Select { id: 1 }], "only the paste that failed");
}

/// Asked for again, it opens anew, with the keyboard.
#[test]
fn asked_for_again_after_it_lacked_the_keyboard_it_has_it() {
    let ui = start("nograb-again");
    let no = Response::Error(jackstay_proto::control::Error::ClaimFailed);
    let daemon = Daemon::answering(&ui.runtime, history(), no);
    let _focus = take_focus(&ui.x);
    ui.popup();
    let listing = ok(daemon.entries.lock());
    ui.keys(&["Return"]);
    ui.closed();
    let holder = hold_keyboard(&ui.x);
    drop(listing);
    eventually("the popup to open again", || ui.visible());
    // Past the second it tries for.
    std::thread::sleep(Duration::from_millis(1500));
    drop(holder);
    assert!(ui.visible());
    ui.popup();
    eventually("listed again", || daemon.lists() == 3);
    std::thread::sleep(Duration::from_millis(300));
    ui.keys(&["Escape"]);
    ui.closed();
}

/// The unit starts it again on this status (docs/ui.md), unlike on a bad setup's.
#[test]
fn without_a_display_it_says_so_in_its_exit_status() {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_jackstay-ui"));
    command.env_remove("DISPLAY").arg("--runtime-dir").arg(runtime("nodisplay"));
    let output = ok(command.output());
    assert_eq!(output.status.code(), Some(5), "{}", String::from_utf8_lossy(&output.stderr));
}

/// Opened at the pointer, but never past its monitor's edge.
#[test]
fn it_opens_at_the_pointer_within_the_screen() {
    let ui = start("place");
    let _daemon = Daemon::start(&ui.runtime, history());
    for (x, y) in [(100, 120), (1020, 765)] {
        ui.x.xdotool(&["mousemove", &x.to_string(), &y.to_string()]);
        ui.popup();
        let (left, top, width, height) = place(&ui.x);
        assert!(left >= 0 && top >= 0, "{left} {top}");
        assert!(left + width <= 1024 && top + height <= 768, "{left} {top} {width} {height}");
        if x == 100 {
            assert_eq!((left, top), (100, 120), "at the pointer");
        }
        ui.keys(&["Escape"]);
        ui.closed();
    }
}

/// Holds the keyboard for `time`, as a hotkey daemon's grab is still held for a moment after the
/// hotkey fires.
fn grab_keyboard(x: &Xvfb, time: Duration) -> std::thread::JoinHandle<()> {
    let holder = hold_keyboard(x);
    std::thread::spawn(move || {
        std::thread::sleep(time);
        drop(holder);
    })
}

/// Holds the keyboard until the connection is dropped.
fn hold_keyboard(x: &Xvfb) -> RustConnection {
    let (conn, screen) = ok(RustConnection::connect(Some(&x.display)));
    let root = conn.setup().roots[screen].root;
    let grab = ok(conn.grab_keyboard(false, root, CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC));
    assert_eq!(ok(grab.reply()).status, GrabStatus::SUCCESS);
    conn
}

/// Where the popup is: its left, top, width and height.
fn place(x: &Xvfb) -> (i32, i32, i32, i32) {
    let search = ["search", "--onlyvisible", "--name", "Jackstay history"];
    let mut command = x.command("xdotool");
    let out = ok(command.args(search).args(["getwindowgeometry", "--shell"]).output());
    let shell = String::from_utf8_lossy(&out.stdout).into_owned();
    let field = |name: &str| -> i32 {
        let value = shell.lines().find_map(|l| l.strip_prefix(&format!("{name}=")));
        value.and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("no {name} in {shell}"))
    };
    (field("X"), field("Y"), field("WIDTH"), field("HEIGHT"))
}

/// A window with the input focus, as the application a window manager keeps focused would have
/// it, until the connection is dropped.
fn take_focus(x: &Xvfb) -> RustConnection {
    let (conn, screen) = ok(RustConnection::connect(Some(&x.display)));
    let root = conn.setup().roots[screen].root;
    let window = ok(conn.generate_id());
    let unmanaged = CreateWindowAux::new().override_redirect(1);
    let class = WindowClass::INPUT_OUTPUT;
    ok(ok(conn.create_window(0, window, root, 0, 0, 1, 1, 0, class, 0, &unmanaged)).check());
    ok(ok(conn.map_window(window)).check());
    ok(ok(conn.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)).check());
    assert_eq!(ok(ok(conn.get_input_focus()).reply()).focus, window);
    conn
}

/// A hotkey's own grab can still be held as the popup opens: it takes the keyboard once that
/// lets go. Meanwhile another window has the input focus, as the application a window manager
/// keeps focused would, so only the popup's grab brings it the keys typed next.
#[test]
fn it_takes_the_keyboard_once_a_hotkeys_grab_lets_go() {
    let ui = start("grab");
    let daemon = Daemon::start(&ui.runtime, history());
    let holder = grab_keyboard(&ui.x, Duration::from_millis(400));
    ui.x.xdotool(&["mousemove", "500", "400"]);
    ui.popup();
    let focused = take_focus(&ui.x);
    ok(holder.join().map_err(|_| "the grab's thread panicked"));
    std::thread::sleep(Duration::from_millis(150));
    ui.x.xdotool(&["mousemove", "2", "2"]);
    ui.keys(&["Down", "Return"]);
    ui.closed();
    drop(focused);
    assert_eq!(daemon.changes(), [Request::Select { id: 13 }]);
}

/// A delete the daemon refused leaves the popup as it was, search and all, saying why.
#[test]
fn a_refused_delete_keeps_the_search() {
    let ui = start("refused-delete");
    let daemon = Daemon::refusing_deletes(&ui.runtime, history());
    ui.popup();
    ui.x.xdotool(&["type", "--delay", "40", "third"]);
    ui.keys(&["ctrl+d"]);
    eventually("the delete asked", || !daemon.changes().is_empty());
    std::thread::sleep(Duration::from_millis(200));
    ui.keys(&["Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Delete { id: 12 }, Request::Select { id: 12 }]);
}

#[test]
fn the_runtime_directory_defaults_to_xdgs_and_bad_arguments_are_refused() {
    let x = Xvfb::start();
    let xdg = runtime("xdg");
    let mut child = ok(x
        .command(env!("CARGO_BIN_EXE_jackstay-ui"))
        .env("XDG_RUNTIME_DIR", &xdg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn());
    let path = ui_socket::path(&xdg.join("jackstay"));
    eventually("the socket under XDG_RUNTIME_DIR", || path.exists());
    let _ = child.kill();
    let _ = child.wait();
    // Two arguments, but not `--runtime-dir`, naming a directory it could have used.
    let mut bad = ok(x
        .command(env!("CARGO_BIN_EXE_jackstay-ui"))
        .arg("--state-dir")
        .arg(runtime("bad"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn());
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = ok(bad.try_wait()) {
            break status;
        }
        if Instant::now() > deadline {
            let _ = bad.kill();
            panic!("started with bad arguments");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(2));
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

/// A `width` by `height` thumbnail of one colour, of an image `image` times larger.
fn solid(width: u16, height: u16, colour: [u8; 4], image: u32) -> Thumb {
    let rgba = colour.repeat(usize::from(width) * usize::from(height));
    Thumb::Ready(ok(Thumbnail::new(
        width,
        height,
        u32::from(width) * image,
        u32::from(height) * image,
        rgba,
    )))
}

fn image_entry(id: u64) -> Summary {
    Summary {
        kinds: Kinds(Kinds::IMAGE),
        preview: String::new(),
        from_peer: false,
        size: 5000,
        ..entry(id, "", false)
    }
}

/// The screen's pixels, row by row: blue, green, red.
fn pixels(x: &Xvfb) -> Vec<[u8; 3]> {
    let (conn, screen) = ok(RustConnection::connect(Some(&x.display)));
    let root = conn.setup().roots[screen].root;
    let image = ok(ok(conn.get_image(ImageFormat::Z_PIXMAP, root, 0, 0, 1024, 768, !0)).reply());
    // Depth 24 at 32 bits a pixel, least significant byte first: blue, green, red, unused.
    image.data.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect()
}

/// How many pixels on the screen are exactly `colour`.
fn on_screen(x: &Xvfb, colour: [u8; 4]) -> usize {
    let want = [colour[2], colour[1], colour[0]];
    pixels(x).iter().filter(|p| **p == want).count()
}

#[test]
fn image_rows_show_their_thumbnails_as_they_arrive() {
    let ui = start("thumbs");
    let entries =
        vec![entry(14, "some text", true), image_entry(13), image_entry(12), image_entry(11)];
    let daemon = Daemon::start(&ui.runtime, entries);
    daemon.thumbnail(13, vec![Some(solid(40, 20, RED, 10))]);
    // Still being made the first three times it is asked.
    let pending = Some(Thumb::Pending);
    let green = Some(solid(20, 20, GREEN, 1));
    daemon.thumbnail(12, vec![pending.clone(), pending.clone(), pending, green]);
    daemon.thumbnail(11, vec![Some(Thumb::Absent)]);
    ui.popup();
    ui.keys(&["Down", "Down"]);
    eventually("the first thumbnail, unscaled", || on_screen(&ui.x, RED) == 40 * 20);
    eventually("the second, once made", || on_screen(&ui.x, GREEN) == 20 * 20);
    // Filled in where it was: the selection did not move.
    ui.keys(&["Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Select { id: 12 }]);
    let asked = daemon.thumbnails_asked();
    let count = |id| asked.iter().filter(|&&a| a == id).count();
    assert_eq!((count(14), count(13), count(11)), (0, 1, 1), "{asked:?}");
    assert_eq!(count(12), 4, "{asked:?}");
    // Known ones are not asked again.
    ui.popup();
    eventually("shown again", || {
        on_screen(&ui.x, GREEN) == 20 * 20 && on_screen(&ui.x, RED) == 800
    });
    assert_eq!(daemon.thumbnails_asked().len(), asked.len());
    ui.keys(&["Escape"]);
    ui.closed();
}

#[test]
fn a_thumbnail_that_failed_is_asked_again_next_time() {
    let ui = start("th-fail");
    let daemon = Daemon::start(&ui.runtime, vec![image_entry(13)]);
    // The daemon restarting, say: an error the first time.
    daemon.thumbnail(13, vec![None, Some(solid(40, 20, RED, 2))]);
    ui.popup();
    eventually("asked once", || daemon.thumbnails_asked().len() == 1);
    ui.keys(&["Escape"]);
    ui.closed();
    ui.popup();
    eventually("shown the second time", || on_screen(&ui.x, RED) == 40 * 20);
    assert_eq!(daemon.thumbnails_asked(), [13, 13]);
}

#[test]
fn listing_again_does_not_ask_more_often() {
    let ui = start("th-list");
    let daemon = Daemon::start(&ui.runtime, vec![image_entry(13), entry(12, "text", false)]);
    daemon.thumbnail(13, vec![Some(Thumb::Pending)]);
    ui.popup();
    // Each pin lists again, while 13 is still being made.
    for _ in 0..5 {
        ui.keys(&["ctrl+p"]);
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(3));
    ui.keys(&["Escape"]);
    ui.closed();
    // Asked at 0, then after 0.2, 0.4, 0.6, 0.8, 1 and 1 s: 7 in 3.5 s, however often listed.
    let asked = daemon.thumbnails_asked().len();
    assert!((5..=8).contains(&asked), "asked {asked} times");
    // Closed: no longer asked.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(daemon.thumbnails_asked().len() <= asked + 1);
}

/// A UI whose `systemd-run` is a stand-in running `body`, with the configuration `config`; and
/// the directory the stand-in's files are in.
fn with_viewer(name: &str, body: &str, config: Option<&str>) -> (Ui, PathBuf) {
    let root = runtime(&format!("{name}-viewer"));
    stand_in(&root.join("systemd-run"), &body.replace("ROOT", &root.display().to_string()));
    ok(std::fs::create_dir(root.join("jackstay")));
    if let Some(text) = config {
        ok(std::fs::write(root.join("jackstay/config.toml"), text));
    }
    let path = format!("{}:{}", root.display(), std::env::var("PATH").unwrap_or_default());
    let ui = start_with(name, |c| {
        c.env("PATH", &path).env("XDG_CONFIG_HOME", &root);
    });
    (ui, root)
}

/// Records its arguments, one a line, whole before the file has its name.
const RECORDS: &str = "printf '%s\\n' \"$@\" >'ROOT/new'; mv 'ROOT/new' 'ROOT/ran'\n";

fn ran(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join("ran")).ok()
}

/// Clicks the image row whose thumbnail is red, holding Shift only as the button goes down.
fn shift_click_red(ui: &Ui) {
    eventually("the thumbnail", || on_screen(&ui.x, RED) == 40 * 20);
    let (x, y) = first_on_screen(&ui.x, RED);
    ui.x.xdotool(&["mousemove", &(x + 5).to_string(), &(y + 5).to_string()]);
    ui.x.xdotool(&["keydown", "shift", "mousedown", "1", "keyup", "shift", "mouseup", "1"]);
}

fn first_on_screen(x: &Xvfb, colour: [u8; 4]) -> (usize, usize) {
    let at = pixels(x).iter().position(|p| *p == [colour[2], colour[1], colour[0]]);
    let at = at.unwrap_or_else(|| panic!("no such pixel"));
    (at % 1024, at / 1024)
}

fn images(ui: &Ui, select: Response) -> Daemon {
    let entries = vec![entry(14, "some text", true), image_entry(13)];
    let daemon = Daemon::answering(&ui.runtime, entries, select);
    daemon.thumbnail(13, vec![Some(solid(40, 20, RED, 10))]);
    daemon
}

#[test]
fn shift_click_on_an_image_puts_it_on_the_clipboard_and_opens_it() {
    let (ui, root) = with_viewer("view", RECORDS, None);
    let daemon = images(&ui, Response::Ok);
    ui.popup();
    shift_click_red(&ui);
    ui.closed();
    eventually("the viewer", || ran(&root).is_some());
    assert_eq!(daemon.changes(), [Request::Select { id: 13 }]);
    let args = ran(&root).unwrap_or_default();
    // Outside the UI's own service, which would end it when it stops.
    assert!(args.starts_with("--user\n"), "{args}");
    assert!(args.ends_with("--\n/bin/sh\n-c\ncartouche --from-clipboard\n"), "{args}");
    // Its own exit is its own affair: the popup stays closed.
    std::thread::sleep(Duration::from_millis(300));
    assert!(!ui.visible());
    // That of a click let go elsewhere, which chooses nothing, is not remembered for the next.
    ok(std::fs::remove_file(root.join("ran")));
    ui.popup();
    eventually("the thumbnail", || on_screen(&ui.x, RED) == 40 * 20);
    let (x, y) = first_on_screen(&ui.x, RED);
    let (x, y, below) = (x.to_string(), (y + 5).to_string(), (y + 200).to_string());
    ui.x.xdotool(&["mousemove", &x, &y, "keydown", "shift", "mousedown", "1", "keyup", "shift"]);
    ui.x.xdotool(&["mousemove", &x, &below, "mouseup", "1"]);
    std::thread::sleep(Duration::from_millis(200));
    assert!(ui.visible());
    ui.x.xdotool(&["mousemove", &x, &y, "click", "1"]);
    ui.closed();
    eventually("chosen", || daemon.changes().len() == 2);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(ran(&root), None);
    assert_eq!(daemon.changes(), [Request::Select { id: 13 }, Request::Select { id: 13 }]);
}

#[test]
fn shift_enter_opens_the_image_in_the_configured_viewer() {
    let config = "[popup]\nimage_viewer = \"feh $HOME 'a b'\"\n";
    let (ui, root) = with_viewer("view-key", RECORDS, Some(config));
    let daemon = images(&ui, Response::Ok);
    ui.popup();
    ui.keys(&["Down", "shift+Return"]);
    ui.closed();
    eventually("the viewer", || ran(&root).is_some());
    assert!(ran(&root).unwrap_or_default().ends_with("\n-c\nfeh $HOME 'a b'\n"));
    assert_eq!(daemon.changes(), [Request::Select { id: 13 }]);
}

/// A configuration that cannot be used means the defaults here too.
#[test]
fn a_refused_configuration_opens_the_image_in_the_default_viewer() {
    let config = "[popup]\nimage_viewer = \"feh\"\ntypo = 1\n";
    let (ui, root) = with_viewer("view-config", RECORDS, Some(config));
    let _daemon = images(&ui, Response::Ok);
    ui.popup();
    ui.keys(&["Down", "shift+Return"]);
    ui.closed();
    eventually("the viewer", || ran(&root).is_some());
    assert!(ran(&root).unwrap_or_default().ends_with("\n-c\ncartouche --from-clipboard\n"));
}

/// Without Shift, or on an entry that is not an image, choosing is all that happens.
#[test]
fn only_shift_on_an_image_opens_the_viewer() {
    let (ui, root) = with_viewer("view-not", RECORDS, None);
    let daemon = images(&ui, Response::Ok);
    ui.popup();
    ui.keys(&["shift+Return"]);
    ui.closed();
    ui.popup();
    eventually("the thumbnail", || on_screen(&ui.x, RED) == 40 * 20);
    let (x, y) = first_on_screen(&ui.x, RED);
    let (x, y) = ((x + 5).to_string(), (y + 5).to_string());
    ui.x.xdotool(&["mousemove", &x, &y, "click", "1"]);
    ui.closed();
    eventually("both chosen", || daemon.changes().len() == 2);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(daemon.changes(), [Request::Select { id: 14 }, Request::Select { id: 13 }]);
    assert_eq!(ran(&root), None);
}

/// The clipboard does not hold the image, so a viewer would show something else.
#[test]
fn a_refused_paste_opens_no_viewer() {
    let (ui, root) = with_viewer("view-refused", RECORDS, None);
    let refused = Response::Error(jackstay_proto::control::Error::ClaimFailed);
    let daemon = images(&ui, refused);
    ui.popup();
    ui.keys(&["Down", "shift+Return"]);
    eventually("the paste asked", || !daemon.changes().is_empty());
    // It lists again before it opens again, and has closed by then.
    eventually("the list asked again", || daemon.lists() == 2);
    eventually("the popup again, to say why", || ui.visible());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(ran(&root), None);
}

/// Opened again to say why: no such program, or no user manager.
#[test]
fn a_viewer_that_does_not_start_reopens_the_popup() {
    for (name, body) in [
        ("view-missing", "exit 127\n"),
        ("view-no-bus", "echo 'Failed to connect to bus' >&2; exit 1\n"),
    ] {
        let (ui, root) = with_viewer(name, body, None);
        let daemon = images(&ui, Response::Ok);
        ui.popup();
        ui.keys(&["Down", "shift+Return"]);
        // Listed again: the image is the current entry now.
        eventually("the list asked again", || daemon.lists() == 2);
        eventually("the popup to open again", || ui.visible());
        // Shown again, not merely still shown: it can be dismissed once and for all.
        std::thread::sleep(Duration::from_millis(300));
        assert!(ui.visible(), "{name}");
        ui.keys(&["Escape"]);
        ui.closed();
        assert_eq!(ran(&root), None, "{name}");
    }
}

/// A viewer that started and then failed has said so in its own window.
#[test]
fn a_viewer_that_fails_later_does_not_reopen_the_popup() {
    let body = format!("{RECORDS}exit 1\n");
    let (ui, root) = with_viewer("view-fails", &body, None);
    let _daemon = images(&ui, Response::Ok);
    ui.popup();
    ui.keys(&["Down", "shift+Return"]);
    ui.closed();
    eventually("the viewer", || ran(&root).is_some());
    std::thread::sleep(Duration::from_millis(400));
    assert!(!ui.visible());
}

/// The next key acts on the selected entry, so it is in sight, whole, wherever the list made
/// again puts it: here an image, higher than the row that was at the bottom.
#[test]
fn the_entry_selected_after_a_delete_is_in_sight() {
    let ui = start("sight");
    let text = |id: u64| entry(id, &format!("entry {id}"), id == 60);
    let mut entries: Vec<Summary> = (31..=60).rev().map(text).collect();
    entries.push(image_entry(30));
    entries.extend((1..30).rev().map(text));
    let daemon = Daemon::start(&ui.runtime, entries);
    daemon.thumbnail(30, vec![Some(solid(40, 20, RED, 10))]);
    ui.popup();
    // To the last text before the image, from above, so that it is at the bottom.
    ui.keys(&["Page_Down"; 2]);
    ui.keys(&["Down"; 9]);
    assert_eq!(on_screen(&ui.x, RED), 0, "below the last row in sight");
    ui.keys(&["ctrl+d"]);
    eventually("the image in sight", || on_screen(&ui.x, RED) == 40 * 20);
    ui.keys(&["Return"]);
    ui.closed();
    assert_eq!(daemon.changes(), [Request::Delete { id: 31 }, Request::Select { id: 30 }]);
}
