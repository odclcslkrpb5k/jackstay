//! `jackstay-ui`: the history popup, shown when `jackstay popup` asks, the tray icon, and the
//! settings window (docs/ui.md).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use jackstay_ui::app::{Jackstay, Message};
use jackstay_ui::desktop::Places;
use jackstay_ui::listen::{self, ListenError};
use jackstay_ui::worker::{self, Done};
use jackstay_ui::{log, settings, tray};
use paranoid_ui::{Options, Program, RunError, UiError};

/// Exit statuses, as the daemon's: 1 failed, 2 bad setup, 3 another UI running, 5 no display.
const FAILED: i32 = 1;
const BAD_SETUP: i32 = 2;
const RUNNING: i32 = 3;
const NO_DISPLAY: i32 = 5;

fn exit(status: i32, why: &str) -> ! {
    log(why);
    std::process::exit(status)
}

/// The runtime directory: `--runtime-dir DIR`, else `$XDG_RUNTIME_DIR/jackstay`.
fn runtime(args: &[OsString]) -> Result<PathBuf, String> {
    match args {
        [] => std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("jackstay"))
            .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_owned()),
        [flag, dir] if flag == "--runtime-dir" => Ok(PathBuf::from(dir)),
        _ => Err("usage: jackstay-ui [--runtime-dir DIR]".to_owned()),
    }
}

/// Where the settings live: from the environment, with `jackstay` beside this program, as
/// `tools/install` puts it.
fn places() -> Result<Places, String> {
    let exe = std::env::current_exe().map_err(|e| format!("own path: {}", e.kind()))?;
    let bin = exe.parent().ok_or("own path has no directory")?;
    Places::from_env(&|name| std::env::var_os(name), bin)
        .ok_or_else(|| "neither XDG_CONFIG_HOME nor HOME is set".to_owned())
}

/// Everything beside the windows, once there is a display: the UI's socket, and the threads that
/// ask the daemon and read the settings. All of them send the program messages.
fn start(program: &mut Program<Message>, runtime: &Path) -> Result<Jackstay, UiError> {
    let listener = match listen::bind(runtime) {
        Ok(l) => l,
        Err(ListenError::Running) => exit(RUNNING, "another jackstay-ui is running"),
        Err(ListenError::Io(e)) => exit(BAD_SETUP, &format!("ui socket: {e}")),
    };
    let places = places().unwrap_or_else(|why| exit(BAD_SETUP, &why));
    // Each send fails only once the program has ended, and its threads with it.
    let worker = || {
        let proxy = program.proxy();
        let deliver = move |done: Done| drop(proxy.send(Message::Done(done)));
        worker::spawn(runtime.join("control"), deliver)
            .unwrap_or_else(|e| exit(BAD_SETUP, &format!("worker: {e}")))
    };
    let (jobs, thumbnail_jobs) = (worker(), worker());
    let proxy = program.proxy();
    let deliver = move |finished| drop(proxy.send(Message::Finished(finished)));
    let tasks = settings::spawn(places.clone(), deliver)
        .unwrap_or_else(|e| exit(BAD_SETUP, &format!("settings thread: {e}")));
    let app = Jackstay::new(program, places, jobs, thumbnail_jobs, tasks)?;
    let proxy = program.proxy();
    if let Err(e) = listener.serve(move |ask| drop(proxy.send(Message::Ask(ask)))) {
        exit(BAD_SETUP, &format!("ui socket: {e}"));
    }
    Ok(app)
}

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args == ["--version"] {
        println!("jackstay-ui {}", jackstayd::BUILD);
        return;
    }
    let runtime = runtime(&args).unwrap_or_else(|why| exit(BAD_SETUP, &why));
    let mut options = Options::new("jackstay-ui");
    options.icon = tray::icon(48);
    match paranoid_ui::run(options, |program| start(program, &runtime)) {
        Ok(()) => {}
        // None at the start, or lost since.
        Err(RunError::Window(why)) => exit(NO_DISPLAY, &format!("no display: {why}")),
        Err(why @ RunError::Fonts(_)) => exit(BAD_SETUP, &why.to_string()),
        Err(why) => exit(FAILED, &why.to_string()),
    }
}
