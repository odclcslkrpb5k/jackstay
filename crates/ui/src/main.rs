//! `jackstay-ui`: the history popup, shown when `jackstay popup` asks, the tray icon, and the
//! settings window (docs/ui.md).

use std::cell::RefCell;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use jackstay_ui::desktop::Places;
use jackstay_ui::listen::{self, ListenError};
use jackstay_ui::popup::Popup;
use jackstay_ui::settings::{self, Settings};
use jackstay_ui::tray::{self, Action};
use jackstay_ui::viewer;
use jackstay_ui::worker::{self, Done, Job};
use jackstayd::ui_socket::Ask;

/// Exit statuses, as the daemon's: 2 bad setup, 3 another UI running, 5 no display.
const BAD_SETUP: i32 = 2;
const RUNNING: i32 = 3;
const NO_DISPLAY: i32 = 5;

thread_local! {
    /// The popup, for work handed to the GTK thread from the others.
    static POPUP: RefCell<Option<Rc<Popup>>> = const { RefCell::new(None) };
    /// The settings window, likewise.
    static SETTINGS: RefCell<Option<Rc<Settings>>> = const { RefCell::new(None) };
}

fn log(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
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

/// Runs `f` with the popup, on the GTK thread.
fn on_popup(f: impl FnOnce(&Popup) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        POPUP.with(|p| {
            if let Some(popup) = p.borrow().as_ref() {
                f(popup);
            }
        });
    });
}

/// Runs `f` with the settings window, on the GTK thread.
fn on_settings(f: impl FnOnce(&Settings) + Send + 'static) {
    glib::MainContext::default().invoke(move || {
        SETTINGS.with(|s| {
            if let Some(settings) = s.borrow().as_ref() {
                f(settings);
            }
        });
    });
}

/// Where the settings live: from the environment, with `jackstay` beside this program, as
/// `tools/install` puts it.
fn places() -> Result<Places, String> {
    let exe = std::env::current_exe().map_err(|e| format!("own path: {}", e.kind()))?;
    let bin = exe.parent().ok_or("own path has no directory")?;
    Places::from_env(&|name| std::env::var_os(name), bin)
        .ok_or_else(|| "neither XDG_CONFIG_HOME nor HOME is set".to_owned())
}

/// Starts the image viewer, on a thread of its own that lasts as long as the viewer does; the
/// popup says why if it did not start.
fn view(places: &Places) {
    let config = places.config.clone();
    let started = std::thread::Builder::new().name("viewer".to_owned()).spawn(move || {
        // Read each time, so a change needs no restart.
        let (config, _) = jackstayd::config::read(&config);
        if let Err(why) = viewer::run(&config.image_viewer) {
            on_popup(move |p| p.viewer_failed(&why));
        }
    });
    if let Err(e) = started {
        let why = e.to_string();
        on_popup(move |p| p.viewer_failed(&why));
    }
}

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args == ["--version"] {
        println!("jackstay-ui {}", jackstayd::BUILD);
        return;
    }
    let runtime = match runtime(&args) {
        Ok(r) => r,
        Err(why) => {
            log(&why);
            std::process::exit(BAD_SETUP);
        }
    };
    if gtk::init().is_err() {
        log("no display");
        std::process::exit(NO_DISPLAY);
    }
    let listener = match listen::bind(&runtime) {
        Ok(l) => l,
        Err(ListenError::Running) => {
            log("another jackstay-ui is running");
            std::process::exit(RUNNING);
        }
        Err(ListenError::Io(e)) => {
            log(&format!("ui socket: {e}"));
            std::process::exit(BAD_SETUP);
        }
    };
    let places = match places() {
        Ok(p) => p,
        Err(why) => {
            log(&why);
            std::process::exit(BAD_SETUP);
        }
    };
    let viewer_places = places.clone();
    let jobs = match worker::spawn(runtime.join("control"), move |done| {
        // Only now is the entry on the clipboard, where the viewer looks for it.
        if matches!(done, Done::Did(Job::View(_))) {
            view(&viewer_places);
        }
        on_popup(move |p| p.done(done));
    }) {
        Ok(j) => j,
        Err(e) => {
            log(&format!("worker: {e}"));
            std::process::exit(BAD_SETUP);
        }
    };
    let thumbnail_jobs =
        match worker::spawn(runtime.join("control"), |done| on_popup(move |p| p.done(done))) {
            Ok(j) => j,
            Err(e) => {
                log(&format!("worker: {e}"));
                std::process::exit(BAD_SETUP);
            }
        };
    let tasks = match settings::spawn(places.clone(), |f| on_settings(move |s| s.finished(f))) {
        Ok(t) => t,
        Err(e) => {
            log(&format!("settings thread: {e}"));
            std::process::exit(BAD_SETUP);
        }
    };
    let popup = Popup::new(jobs, thumbnail_jobs);
    let settings = Settings::new(places, tasks);
    let (tray_popup, tray_settings) = (Rc::clone(&popup), Rc::clone(&settings));
    POPUP.with(|p| *p.borrow_mut() = Some(popup));
    SETTINGS.with(|s| *s.borrow_mut() = Some(settings));
    // Without a session bus there is no tray; the popup still works from its hotkey.
    if let Err(e) = tray::start(move |action| match action {
        Action::ShowHistory => tray_popup.request(),
        Action::ClearClipboard => tray_popup.clear(),
        Action::ClearHistory => tray_popup.confirm_clear_history(),
        Action::Settings => tray_settings.request(),
    }) {
        log(&format!("no tray icon: {e}"));
    }
    if let Err(e) = listener.serve(|ask| match ask {
        Ask::Popup => on_popup(Popup::request),
        Ask::Settings => on_settings(Settings::request),
    }) {
        log(&format!("ui socket: {e}"));
        std::process::exit(BAD_SETUP);
    }
    gtk::main();
}
