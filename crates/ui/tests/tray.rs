//! The tray icon end to end: the real `jackstay-ui` on Xvfb, docked in a stand-in for the panel's
//! tray, with xdotool playing the user's clicks (docs/ui.md, "The tray").

mod support;

use std::time::{Duration, Instant};

use jackstay_proto::control::Request;
use support::*;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux,
    EventMask, ImageFormat, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Where the panel is, and the size of the icon in it.
const AT: (i16, i16) = (600, 20);
const SIDE: u16 = 24;

/// A panel's tray (XEMBED), as Xfce's: owns the tray selection, says so, and gives each window
/// that asks a place. Dropped, it is gone as a panel that restarts is.
struct Panel {
    x: RustConnection,
    root: u32,
    window: u32,
}

impl Panel {
    fn start(x: &Xvfb) -> Self {
        Self::start_with(x, None)
    }

    /// With the colour it wants for its icons, if it names one.
    fn start_with(x: &Xvfb, ink: Option<[u8; 3]>) -> Self {
        let (conn, screen) = ok(RustConnection::connect(Some(&x.display)));
        let screen = conn.setup().roots[screen].clone();
        let window = ok(conn.generate_id());
        let look = CreateWindowAux::new()
            .override_redirect(1)
            .background_pixel(screen.white_pixel)
            .event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        let class = WindowClass::INPUT_OUTPUT;
        let (left, top) = AT;
        ok(ok(conn.create_window(
            screen.root_depth,
            window,
            screen.root,
            left,
            top,
            SIDE,
            SIDE,
            0,
            class,
            screen.root_visual,
            &look,
        ))
        .check());
        ok(conn.map_window(window));
        let panel = Panel { x: conn, root: screen.root, window };
        if let Some(ink) = ink {
            panel.name_colour(ink);
        }
        let selection = panel.atom("_NET_SYSTEM_TRAY_S0");
        ok(panel.x.set_selection_owner(window, selection, 0u32));
        let news = [0, selection, window, 0, 0];
        let news = ClientMessageEvent::new(32, panel.root, panel.atom("MANAGER"), news);
        ok(panel.x.send_event(false, panel.root, EventMask::STRUCTURE_NOTIFY, news));
        ok(panel.x.sync());
        panel
    }

    fn atom(&self, name: &str) -> u32 {
        ok(ok(self.x.intern_atom(false, name.as_bytes())).reply()).atom
    }

    /// Says which colour icons are to have, as Xfce's panel does: red, green and blue in 16 bits,
    /// for the foreground, errors, warnings and success.
    fn name_colour(&self, ink: [u8; 3]) {
        let ink = ink.map(|part| u32::from(part) * 257);
        let all = [ink; 4].concat();
        let name = self.atom("_NET_SYSTEM_TRAY_COLORS");
        let (replace, kind) = (PropMode::REPLACE, AtomEnum::CARDINAL);
        ok(ok(self.x.change_property32(replace, self.window, name, kind, &all)).check());
    }

    /// Waits for an icon to ask for a place, and gives it the whole panel.
    fn dock(&self) -> u32 {
        let opcode = self.atom("_NET_SYSTEM_TRAY_OPCODE");
        let deadline = Instant::now() + Duration::from_secs(10);
        let icon = loop {
            if let Some(Event::ClientMessage(e)) = ok(self.x.poll_for_event())
                && e.type_ == opcode
            {
                let [_, what, icon, ..] = e.data.as_data32();
                assert_eq!(what, 0, "a request to dock");
                break icon;
            }
            assert!(Instant::now() < deadline, "no icon asked for a place");
            std::thread::sleep(Duration::from_millis(5));
        };
        ok(ok(self.x.reparent_window(icon, self.window, 0, 0)).check());
        let size = ConfigureWindowAux::new().width(u32::from(SIDE)).height(u32::from(SIDE));
        ok(self.x.configure_window(icon, &size));
        ok(ok(self.x.map_window(icon)).check());
        icon
    }

    /// Asks the focused window to close, as a window manager's button does.
    fn close_focused(&self) {
        let window = ok(ok(self.x.get_input_focus()).reply()).focus;
        let close = [self.atom("WM_DELETE_WINDOW"), 0, 0, 0, 0];
        let close = ClientMessageEvent::new(32, window, self.atom("WM_PROTOCOLS"), close);
        ok(ok(self.x.send_event(false, window, EventMask::NO_EVENT, close)).check());
    }

    /// The different colours the icon shows: blue, green, red and a byte that says nothing.
    fn pixels(&self, icon: u32) -> Vec<[u8; 4]> {
        let image = self.x.get_image(ImageFormat::Z_PIXMAP, icon, 0, 0, SIDE, SIDE, !0);
        let image = ok(ok(image).reply());
        let mut pixels = image.data.as_chunks::<4>().0.to_vec();
        pixels.sort_unstable();
        pixels.dedup();
        pixels
    }

    /// How many different colours the icon shows.
    fn colours(&self, icon: u32) -> usize {
        self.pixels(icon).len()
    }

    /// Whether the icon is drawn in `ink` alone, on the panel's white. Each part of `ink` is 0 or
    /// 255: where it is 255 the mix with white is too, and the others are as light as each other.
    fn is_drawn_in(&self, icon: u32, ink: [u8; 3]) -> bool {
        let pixels = self.pixels(icon);
        let mixed = |&[b, g, r, _]: &[u8; 4]| {
            let parts = [r, g, b].into_iter().zip(ink);
            let (full, others): (Vec<_>, Vec<_>) = parts.partition(|(_, ink)| *ink == 255);
            full.iter().all(|(part, _)| *part == 255)
                && others.iter().all(|(part, _)| *part == others[0].0)
        };
        let [red, green, blue] = ink;
        pixels.iter().all(mixed) && pixels.iter().any(|p| p[..3] == [blue, green, red])
    }
}

struct Tray {
    ui: Ui,
    panel: Panel,
}

fn tray(name: &str) -> Tray {
    let ui = start(name);
    let panel = Panel::start(&ui.x);
    let icon = panel.dock();
    eventually("the icon drawn", || panel.colours(icon) > 3);
    Tray { ui, panel }
}

impl Tray {
    fn click(&self, button: &str) {
        let middle = |at: i16| (at + 12).to_string();
        self.ui.x.xdotool(&["mousemove", &middle(AT.0), &middle(AT.1), "click", button]);
    }

    /// Chooses the menu's item `at` steps down.
    fn choose(&self, at: usize) {
        self.click("3");
        std::thread::sleep(Duration::from_millis(300));
        self.ui.keys(&vec!["Down"; at]);
        self.ui.keys(&["Return"]);
    }

    fn ask(&self) {
        self.choose(3);
        eventually("the question", || self.ui.shows("Clear history"));
        self.ui.focus("Clear history");
    }
}

#[test]
fn a_click_on_the_icon_opens_the_popup() {
    let t = tray("activate");
    let _daemon = Daemon::start(&t.ui.runtime, history());
    t.click("1");
    eventually("the popup", || t.ui.visible());
    t.ui.keys(&["Escape"]);
    t.ui.closed();
}

#[test]
fn the_menu_shows_history_clears_and_asks_before_clearing_history() {
    let t = tray("menu");
    let daemon = Daemon::start(&t.ui.runtime, history());
    t.choose(1);
    eventually("the popup", || t.ui.visible());
    t.ui.keys(&["Escape"]);
    t.ui.closed();
    t.choose(2);
    eventually("the clear", || daemon.changes() == [Request::Clear]);
    // Asked first; Cancel is the default, and Escape does the same.
    for no in ["Return", "Escape", "alt+c"] {
        t.ask();
        t.ui.keys(&[no]);
        eventually("the question gone", || !t.ui.shows("Clear history"));
    }
    // Closed by the window manager, it can be asked again.
    t.ask();
    t.panel.close_focused();
    eventually("the question gone", || !t.ui.shows("Clear history"));
    assert_eq!(daemon.changes(), [Request::Clear]);
    t.ask();
    t.ui.keys(&["alt+l"]);
    eventually("history cleared", || daemon.changes() == [Request::Clear, Request::ClearHistory]);
    eventually("the question gone", || !t.ui.shows("Clear history"));
    t.choose(4);
    eventually("the settings window", || t.ui.shows("Jackstay settings"));
}

#[test]
fn it_docks_again_when_the_panel_restarts() {
    let t = tray("restart");
    let _daemon = Daemon::start(&t.ui.runtime, history());
    let Tray { ui, panel } = t;
    drop(panel);
    let panel = Panel::start(&ui.x);
    let icon = panel.dock();
    eventually("the icon drawn again", || panel.colours(icon) > 3);
    let t = Tray { ui, panel };
    t.click("1");
    eventually("the popup", || t.ui.visible());
}

/// A panel that names a colour gets the one-colour icon in it, at once and when it changes; one that
/// takes its word back gets the picture in its own colours.
#[test]
fn it_is_drawn_in_the_panels_colour() {
    const BLUE: [u8; 3] = [0, 0, 255];
    const YELLOW: [u8; 3] = [255, 255, 0];
    let ui = start("colour");
    let panel = Panel::start_with(&ui.x, Some(BLUE));
    let icon = panel.dock();
    eventually("the icon in blue", || panel.is_drawn_in(icon, BLUE));
    panel.name_colour(YELLOW);
    eventually("the icon in yellow", || panel.is_drawn_in(icon, YELLOW));
    let name = panel.atom("_NET_SYSTEM_TRAY_COLORS");
    ok(ok(panel.x.delete_property(panel.window, name)).check());
    eventually("the icon in its own colours", || {
        // The clipboard's orange (#e25b1f): far more red than blue, which the one-colour picture
        // has only in a colour like yellow, ruled out below. A third of the range is well under the
        // orange's own 195, for the blending.
        panel.pixels(icon).iter().any(|&[b, _, r, _]| r > b.saturating_add(85))
            && !panel.is_drawn_in(icon, YELLOW)
    });
}

/// `start` waits only for the UI's socket: there is no panel at all here.
#[test]
fn without_a_panel_the_popup_still_works() {
    let ui = start("nopanel");
    let _daemon = Daemon::start(&ui.runtime, history());
    ui.popup();
}
