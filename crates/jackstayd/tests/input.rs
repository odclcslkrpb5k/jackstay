//! Input sharing between two daemons through the relay (docs/input.md, "Testing"): A is the
//! primary on athena's layout, B a secondary on xiphos's, each naming the other on both sides as
//! the owner has them. A is driven as a mouse and keyboard drive it (relative `XTest` motion, keys
//! and buttons); what B's X server shows is read directly.

mod support;

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

use jackstay_proto::control::{Error, InputState, InputStatus, Request, Response};
use support::link::{Faults, Machine, Rig};
use support::{Xvfb, ask, ok};
use x11rb::connection::Connection as _;
use x11rb::protocol::screensaver::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// The name each daemon gives itself, which is the other's peer name: both run here.
fn hostname() -> String {
    ok(std::fs::read_to_string("/proc/sys/kernel/hostname")).trim().to_owned()
}

/// An Xvfb whose `RandR` monitors are `monitors` (name, geometry), the first on the screen's
/// output.
fn screen(size: &str, monitors: &[(&str, &str)]) -> Xvfb {
    let x = Xvfb::with_screen(size);
    for (i, (name, geometry)) in monitors.iter().enumerate() {
        let output = if i == 0 { "screen" } else { "none" };
        let status =
            ok(x.command("xrandr").args(["--setmonitor", name, geometry, output]).status());
        assert!(status.success(), "xrandr --setmonitor {name}");
    }
    x
}

/// athena: four 2560×1440 monitors in a 2×2 grid.
fn athena() -> Xvfb {
    screen(
        "5120x2880x24",
        &[
            ("A", "2560/600x1440/340+0+0"),
            ("B", "2560/600x1440/340+2560+0"),
            ("C", "2560/600x1440/340+0+1440"),
            ("D", "2560/600x1440/340+2560+1440"),
        ],
    )
}

/// xiphos: a 1920×1200 monitor above two 3440×1440, with dead zones either side of it.
fn xiphos() -> Xvfb {
    screen(
        "3440x4080x24",
        &[
            ("A", "3440/800x1440/300+0+1200"),
            ("B", "1920/500x1200/300+939+0"),
            ("C", "3440/800x1440/300+0+2640"),
        ],
    )
}

/// One machine's X server, as a mouse and keyboard and as an onlooker.
struct Hands {
    conn: RustConnection,
    root: xproto::Window,
}

impl Hands {
    fn on(x: &Xvfb) -> Hands {
        let (conn, screen) = ok(x11rb::connect(Some(&x.display)));
        let root = conn.setup().roots[screen].root;
        ok(ok(conn.xfixes_query_version(5, 0)).reply());
        Hands { conn, root }
    }

    /// Whether the cursor shown is invisible: every pixel transparent.
    fn cursor_hidden(&self) -> bool {
        let image = ok(ok(self.conn.xfixes_get_cursor_image()).reply());
        image.cursor_image.iter().all(|argb| argb >> 24 == 0)
    }

    /// Whether a window hiding the cursor is mapped: 1×1, input-only, unmanaged.
    fn hider_mapped(&self) -> bool {
        let tree = ok(ok(self.conn.query_tree(self.root)).reply());
        tree.children.iter().any(|&w| {
            let attrs = ok(ok(self.conn.get_window_attributes(w)).reply());
            let geometry = ok(ok(self.conn.get_geometry(w)).reply());
            attrs.map_state == xproto::MapState::VIEWABLE
                && attrs.class == xproto::WindowClass::INPUT_ONLY
                && attrs.override_redirect
                && (geometry.width, geometry.height) == (1, 1)
        })
    }

    /// Whether the screen saver is on.
    fn saver_on(&self) -> bool {
        let info = ok(ok(self.conn.screensaver_query_info(self.root)).reply());
        info.state == u8::from(screensaver::State::ON)
    }

    /// Relative motion, as a mouse makes.
    fn nudge(&self, dx: i16, dy: i16) {
        ok(self.conn.xtest_fake_input(xproto::MOTION_NOTIFY_EVENT, 1, 0, self.root, dx, dy, 0));
        ok(self.conn.sync());
    }

    fn warp(&self, x: i16, y: i16) {
        ok(self.conn.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x, y));
        ok(self.conn.sync());
    }

    fn key(&self, keycode: u8, down: bool) {
        let kind = if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT };
        ok(self.conn.xtest_fake_input(kind, keycode, 0, self.root, 0, 0, 0));
        ok(self.conn.sync());
    }

    fn button(&self, button: u8, down: bool) {
        let kind = if down { xproto::BUTTON_PRESS_EVENT } else { xproto::BUTTON_RELEASE_EVENT };
        ok(self.conn.xtest_fake_input(kind, button, 0, self.root, 0, 0, 0));
        ok(self.conn.sync());
    }

    fn pointer(&self) -> (i32, i32) {
        let p = ok(ok(self.conn.query_pointer(self.root)).reply());
        (i32::from(p.root_x), i32::from(p.root_y))
    }

    fn key_down(&self, keycode: u8) -> bool {
        let keys = ok(ok(self.conn.query_keymap()).reply()).keys;
        keys[usize::from(keycode / 8)] & (1 << (keycode % 8)) != 0
    }
}

fn input(m: &Machine) -> InputStatus {
    match ask(&m.home, Request::Input) {
        Response::Input(i) => i,
        other => panic!("{other:?}"),
    }
}

/// Waits up to `within` for `m`'s input to be in `state`.
#[track_caller]
fn input_in(m: &Machine, state: InputState, within: Duration) {
    let until = Instant::now() + within;
    loop {
        let i = input(m);
        if i.state == state {
            return;
        }
        assert!(Instant::now() < until, "not {state:?} within {within:?}: {i:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits up to `within` for `check`.
#[track_caller]
fn soon(what: &str, within: Duration, mut check: impl FnMut() -> bool) {
    let until = Instant::now() + within;
    while !check() {
        assert!(Instant::now() < until, "{what}: not within {within:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

const SOON: Duration = Duration::from_secs(5);

/// A rival is looked for among every process here: the test that runs one runs alone.
static RIVAL: RwLock<()> = RwLock::new(());

fn no_rival() -> RwLockReadGuard<'static, ()> {
    RIVAL.read().unwrap_or_else(PoisonError::into_inner)
}

/// The owner's two machines, linked, input running on both.
fn owners() -> Rig {
    let name = hostname();
    let sides = format!("left = \"{name}\"\nright = \"{name}\"\n");
    let a = Machine::with(athena(), &format!("[input]\nprimary = true\n{sides}"));
    let b = Machine::with(xiphos(), &format!("[input]\n{sides}"));
    let rig = Rig::of(a, b).link();
    input_in(&rig.a, InputState::Here, SOON);
    input_in(&rig.b, InputState::Secondary, SOON);
    rig
}

/// Moves B's pointer along its row to `x` by nudging A, a step at a time, each waited for (and
/// made again if X dropped it).
fn b_to_x(a: &Hands, b: &Hands, x: i32) {
    for _ in 0..2000 {
        let now = b.pointer().0;
        if now == x {
            return;
        }
        a.nudge(i16::try_from((x - now).clamp(-20, 20)).unwrap_or(0), 0);
        let until = Instant::now() + Duration::from_millis(200);
        while b.pointer().0 == now && Instant::now() < until {
            std::hint::spin_loop();
        }
    }
    panic!("B's pointer never reached x {x}");
}

/// Pushes A's pointer out through its left side at `y` until it is on B.
fn cross_left(rig: &Rig, a: &Hands, y: i16) {
    a.warp(5, y);
    soon("crossed", SOON, || {
        a.nudge(-10, 0);
        input(&rig.a).state == InputState::On
    });
}

#[test]
fn the_pointer_crosses_out_and_back_on_the_owners_layouts() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 2000);
    // B hears the crossing a moment after A makes it.
    input_in(&rig.b, InputState::Driven, SOON);
    // Into xiphos's right side, one to one below its dead zones: 2000 is 3200 there.
    soon("B's pointer at the crossing", SOON, || {
        let (x, y) = b.pointer();
        y == 3200 && (3000..=3439).contains(&x)
    });
    // Back out through xiphos's right side, into athena's left at the same height, a pixel in.
    b_to_x(&a, &b, 3439);
    // One push across, made again only while the pointer is still on B (X may drop a nudge).
    let until = Instant::now() + SOON;
    while input(&rig.a).state != InputState::Here {
        assert!(
            Instant::now() < until,
            "not back: B's pointer at {:?}, B {:?}",
            b.pointer(),
            input(&rig.b)
        );
        a.nudge(5, 0);
        std::thread::sleep(Duration::from_millis(300));
    }
    assert_eq!(a.pointer(), (1, 2000));
    assert_eq!(input(&rig.b).state, InputState::Secondary);
}

#[test]
fn b_wakes_when_driven_and_hides_its_cursor_when_left() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    // B's screen asleep (Xvfb has no DPMS; its screen saver stands for it).
    ok(b.conn.force_screen_saver(xproto::ScreenSaver::ACTIVE));
    ok(b.conn.sync());
    soon("B's screen saver on", SOON, || b.saver_on());
    cross_left(&rig, &a, 2000);
    input_in(&rig.b, InputState::Driven, SOON);
    soon("B's screen awake", SOON, || !b.saver_on());
    assert!(!b.cursor_hidden(), "the cursor shows on B while A drives it");
    assert!(!b.hider_mapped());
    // Back: the cursor at B's edge is hidden.
    b_to_x(&a, &b, 3439);
    let until = Instant::now() + SOON;
    while input(&rig.a).state != InputState::Here {
        assert!(Instant::now() < until, "not back: B {:?}", input(&rig.b));
        a.nudge(5, 0);
        std::thread::sleep(Duration::from_millis(300));
    }
    soon("B's cursor hidden", SOON, || b.cursor_hidden() && b.hider_mapped());
    // B's own pointer moving off the spot shows it again.
    b.warp(1000, 2000);
    soon("B's cursor shown", SOON, || !b.cursor_hidden());
    // And A driving B again takes the hiding window away, wherever it was left.
    assert!(b.hider_mapped(), "a warp is not B's own mouse moving");
    cross_left(&rig, &a, 2000);
    input_in(&rig.b, InputState::Driven, SOON);
    soon("B's cursor shown when driven", SOON, || !b.hider_mapped() && !b.cursor_hidden());
}

#[test]
fn keys_typed_on_a_reach_b_and_a_black_hole_releases_them() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 1000);
    // a, on both machines' keycode 38.
    a.key(38, true);
    soon("a down on B", SOON, || b.key_down(38));
    a.key(38, false);
    soon("a up on B", SOON, || !b.key_down(38));
    a.key(38, true);
    soon("a down on B again", SOON, || b.key_down(38));
    // Silence: B lets go of the key within its 300 ms, and A takes its pointer back.
    rig.relay.set(Faults { blackhole: true, ..Faults::default() });
    let silent = Instant::now();
    soon("a released on B", Duration::from_secs(2), || !b.key_down(38));
    let took = silent.elapsed();
    assert!(took < Duration::from_millis(1000), "released after {took:?}");
    soon("A home", Duration::from_secs(2), || input(&rig.a).state == InputState::Here);
    a.key(38, false);
    // Healed: what was late is dropped, and nothing is pressed again.
    rig.relay.set(Faults::default());
    std::thread::sleep(Duration::from_secs(2));
    assert!(!b.key_down(38));
    assert_eq!(input(&rig.b).state, InputState::Secondary);
}

#[test]
fn no_crossing_with_a_button_held() {
    let _turn = no_rival();
    let rig = owners();
    let a = Hands::on(&rig.a.x);
    a.warp(5, 500);
    a.button(1, true);
    for _ in 0..20 {
        a.nudge(-10, 0);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(input(&rig.a).state, InputState::Here);
    a.button(1, false);
    cross_left(&rig, &a, 500);
}

#[test]
fn the_return_key_and_switch_move_the_pointer() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 700);
    // Scroll Lock (78): home, where it crossed.
    a.key(78, true);
    a.key(78, false);
    input_in(&rig.a, InputState::Here, SOON);
    let (x, y) = a.pointer();
    assert!(x <= 2 && (699..=701).contains(&y), "A's pointer at {x},{y}");
    // `jackstay switch`: to xiphos at the middle of the edge facing athena (its right), and back.
    let ask_a = |r: Request| ask(&rig.a.home, r);
    assert_eq!(
        ask_a(Request::Switch { peer: "nobody".into() }),
        Response::Error(Error::NoSuchPeer)
    );
    assert_eq!(ask_a(Request::Switch { peer: hostname() }), Response::Ok);
    input_in(&rig.a, InputState::On, SOON);
    soon("B's pointer at the middle", SOON, || b.pointer() == (3439, 2640));
    assert_eq!(ask_a(Request::SwitchHome), Response::Ok);
    input_in(&rig.a, InputState::Here, SOON);
    // Not on a secondary.
    assert_eq!(ask(&rig.b.home, Request::SwitchHome), Response::Error(Error::InputOff));
}

/// A program by another name: Synergy's, as far as the process list says; on `display` if one is
/// given, or on none, which every daemon here counts. A shell, looping: `sleep` here is uutils',
/// which under another name exits at once, a zombie whose environment cannot be read.
fn named(name: &str, display: Option<&str>) -> (PathBuf, Child) {
    let dir = std::env::temp_dir().join(format!(
        "jackstay-rival-{}-{}",
        std::process::id(),
        display.unwrap_or("none")
    ));
    ok(std::fs::create_dir_all(&dir));
    let path = dir.join(name);
    // A link, not a copy: a file just written may still be open for writing in a process another
    // thread is starting, and would not run (tests/stand-in).
    ok(std::os::unix::fs::symlink("/bin/bash", &path));
    let mut command = Command::new(&path);
    command.args(["-c", "while :; do sleep 1; done"]).env_remove("DISPLAY");
    if let Some(d) = display {
        command.env("DISPLAY", d);
    }
    (dir, ok(command.spawn()))
}

#[test]
fn input_is_off_while_synergy_runs() {
    let _alone = RIVAL.write().unwrap_or_else(PoisonError::into_inner);
    let (dir, mut synergys) = named("synergys", None);
    let rig = {
        let name = hostname();
        let sides = format!("left = \"{name}\"\nright = \"{name}\"\n");
        let a = Machine::with(athena(), &format!("[input]\nprimary = true\n{sides}"));
        let b = Machine::with(xiphos(), &format!("[input]\n{sides}"));
        Rig::of(a, b).link()
    };
    let off = input(&rig.a);
    assert_eq!((off.state, off.detail.as_str()), (InputState::Off, "synergys is running"));
    let a = Hands::on(&rig.a.x);
    a.warp(5, 500);
    for _ in 0..20 {
        a.nudge(-10, 0);
    }
    assert_eq!(input(&rig.a).state, InputState::Off);
    // Stopping Synergy is enough: input starts within its 10 s check.
    let _ = synergys.kill();
    let _ = synergys.wait();
    input_in(&rig.a, InputState::Here, Duration::from_secs(12));
    cross_left(&rig, &a, 500);
    let _ = std::fs::remove_dir_all(dir);
}

/// The latency gate (docs/input.md, "Latency"): from a motion on A to B's X server showing it,
/// both seen from this process.
#[test]
fn motion_reaches_b_quickly() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 2000);
    // Into the middle of xiphos, away from its edges.
    soon("B's pointer moved in", SOON, || {
        a.nudge(-50, 0);
        b.pointer().0 < 2000
    });
    // Each nudge is timed from when it is made to when B's pointer shows it, all one way, so
    // whatever arrives moves B on. `XTest` input is applied when Xvfb gets to it, and now and then
    // not at all: a nudge that shows nothing within 500 ms is counted, not timed.
    let mut took = Vec::new();
    let mut lost = 0;
    while took.len() < 200 {
        let before = b.pointer().1;
        let sent = Instant::now();
        a.nudge(0, 2);
        loop {
            if b.pointer().1 > before {
                took.push(sent.elapsed());
                break;
            }
            if sent.elapsed() > Duration::from_millis(500) {
                lost += 1;
                assert!(lost <= 10, "{lost} nudges showed nothing: A {:?}", input(&rig.a));
                break;
            }
        }
    }
    took.sort_unstable();
    let (median, p99, worst) = (took[100], took[197], took[199]);
    eprintln!("motion A to B: median {median:?}, p99 {p99:?}, worst {worst:?}, {lost} lost");
    // Loopback through the relay; loose enough for a loaded CI machine.
    assert!(median < Duration::from_millis(20), "median {median:?}");
    assert!(p99 < Duration::from_millis(100), "p99 {p99:?}");
}

#[test]
fn loss_from_b_alone_brings_the_pointer_home_and_leaves_b_ready() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 1500);
    a.key(38, true);
    soon("a down on B", SOON, || b.key_down(38));
    // B still hears A, A hears nothing from B: A comes home and says so; B lets go, and has
    // nothing late to wait for.
    rig.relay.set(Faults { loss_to_a: 1.0, ..Faults::default() });
    soon("A home", Duration::from_secs(2), || input(&rig.a).state == InputState::Here);
    soon("a released on B", Duration::from_secs(2), || !b.key_down(38));
    a.key(38, false);
    rig.relay.set(Faults::default());
    // Heard again both ways: the next crossing types on B at once.
    soon("linked", SOON, || {
        std::thread::sleep(Duration::from_millis(100));
        rig.a.peer().0 == jackstay_proto::control::PeerState::Connected
    });
    cross_left(&rig, &a, 1500);
    a.key(38, true);
    soon("a down on B after", SOON, || b.key_down(38));
    a.key(38, false);
    soon("a up on B after", SOON, || !b.key_down(38));
}

#[test]
fn a_key_held_when_b_is_killed_is_released_when_b_restarts() {
    let _turn = no_rival();
    let mut rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 1500);
    a.key(38, true);
    soon("a down on B", SOON, || b.key_down(38));
    rig.b.signal("-KILL");
    if let Some(mut d) = rig.b.daemon.take() {
        let _ = d.child.wait();
    }
    // Held through XTest, the key outlives the daemon that pressed it...
    std::thread::sleep(Duration::from_millis(300));
    assert!(b.key_down(38));
    // ...until the next start lets it go.
    rig.b.daemon = Some(support::Daemon::start(&rig.b.x, &rig.b.home));
    soon("a released on B", SOON, || !b.key_down(38));
    a.key(38, false);
}

#[test]
fn a_crossing_after_an_idle_spell_stays_crossed() {
    let _turn = no_rival();
    let rig = owners();
    // Idle: each side is heard about once a second, so the last frame may be most of a second old
    // when the pointer crosses.
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(1700));
        assert_eq!(ask(&rig.a.home, Request::Switch { peer: hostname() }), Response::Ok);
        input_in(&rig.a, InputState::On, SOON);
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(input(&rig.a).state, InputState::On, "bounced back");
        assert_eq!(ask(&rig.a.home, Request::SwitchHome), Response::Ok);
        input_in(&rig.a, InputState::Here, SOON);
    }
}

#[test]
fn loss_toward_b_alone_while_idle_leaves_b_ready() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    // B hears nothing for longer than its 3 s; A still hears B's pings, and notices nothing.
    rig.relay.set(Faults { loss_to_b: 1.0, ..Faults::default() });
    std::thread::sleep(Duration::from_secs(4));
    rig.relay.set(Faults::default());
    std::thread::sleep(Duration::from_secs(2));
    cross_left(&rig, &a, 1500);
    a.key(38, true);
    soon("a down on B", SOON, || b.key_down(38));
    a.key(38, false);
    soon("a up on B", SOON, || !b.key_down(38));
}

/// The owner's first crossing: Synergy's successor still ran on xiphos, which therefore took no
/// input, and athena stayed grabbed with nothing driven; once it stopped, keys still did not
/// reach xiphos, which had dropped athena's keymap with the rest.
#[test]
fn a_crossing_b_cannot_take_comes_back_and_its_keys_work_once_it_can() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    // On B's display only: A, and every other test's daemons, pay it no attention.
    let (dir, mut rival) = named("deskflow-core", Some(&rig.b.x.display));
    input_in(&rig.b, InputState::Off, Duration::from_secs(12));
    assert_eq!(input(&rig.a).state, InputState::Here);
    assert_eq!(ask(&rig.a.home, Request::Switch { peer: hostname() }), Response::Ok);
    // Taken back within its 300 ms of no answer, and said why.
    std::thread::sleep(Duration::from_secs(1));
    let back = input(&rig.a);
    let why = format!("{} did not take the last crossing", hostname());
    assert_eq!((back.state, back.detail.as_str()), (InputState::Here, why.as_str()));
    let _ = rival.kill();
    let _ = rival.wait();
    input_in(&rig.b, InputState::Secondary, Duration::from_secs(12));
    cross_left(&rig, &a, 1500);
    a.key(38, true);
    soon("a down on B", SOON, || b.key_down(38));
    a.key(38, false);
    soon("a up on B", SOON, || !b.key_down(38));
    assert_eq!(input(&rig.a).detail, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rival_starting_on_b_mid_crossing_gives_the_pointer_back() {
    let _turn = no_rival();
    let rig = owners();
    let (a, b) = (Hands::on(&rig.a.x), Hands::on(&rig.b.x));
    cross_left(&rig, &a, 1500);
    a.key(38, true);
    soon("a down on B", SOON, || b.key_down(38));
    let (dir, mut rival) = named("synergyc", Some(&rig.b.x.display));
    // B looks every 10 s, lets go of what it holds, and tells A, which still hears it.
    soon("A home", Duration::from_secs(12), || input(&rig.a).state == InputState::Here);
    assert!(!b.key_down(38));
    assert_eq!(input(&rig.b).state, InputState::Off);
    a.key(38, false);
    let _ = rival.kill();
    let _ = rival.wait();
    let _ = std::fs::remove_dir_all(dir);
}
