# The desktop side (M2)

`jackstay-ui` (`crates/ui`), in Rust on
[paranoid-ui](https://github.com/odclcslkrpb5k/paranoid-ui), the family's own X11 toolkit
(docs/family.md, slice 5; GTK 3 until 2026-12-26). It holds no history: everything it
shows comes from `jackstayd` over the control socket, and everything it changes goes back the same
way. The settings are the exception: they are files, and Xfce's own shortcuts (below).

## The popup

`jackstay popup` shows the history at the pointer. Bound to a hotkey, it is clipman's
`xfce4-popup-clipman`.

- A popup window (override-redirect) of about 520 pixels wide, kept within the pointer's monitor's
  work area. Its list is 420 pixels tall however few entries it holds, so the popup is the same
  size on every machine and does not grow as the history fills (2026-11-13). It lists the newest
  100 entries, newest first; the one on the clipboard is bold. A row is the start of the entry's
  text on one line, as much as fits, or what it holds when it has no text (Image, Files, Rich text), with its size, "pinned" and where it was copied from. An image
  entry also shows its thumbnail, left of the title; with no text, the title is its image's size
  ("Image 1920×1080"). See "Thumbnails" below.
- The window manager gives a popup window no focus, so it grabs the keyboard and pointer itself.
  A hotkey's own grab can still be held for a moment after it fires, so a refused grab is tried
  again every 25 ms for a second. A popup still without it then closes, since no key would reach
  it. If it says why something failed, that stays, alone with a **Close** button: no history is
  left on a screen another program may have locked, and no click or key in it changes the clipboard. Asking for
  the popup again opens a new one (a click on the tray icon only closes the old one, as with any
  open popup). Opening another Jackstay window (the settings, the tray's question) closes it too.
- Typing filters: every word, in any case, anywhere in the preview or the source. Only the
  preview is searched (the daemon sends the first 200 characters), not text past it.
- Keys: Up, Down, Page Up and Page Down move; Enter puts the selected entry on the clipboard and
  closes; Ctrl+P pins or unpins; Ctrl+D deletes; Esc closes. A click on a row puts it on the
  clipboard; a click outside closes. With Shift, a click or Enter then also opens an image entry
  in a viewer ("Opening an image", below).
- Tab reaches the buttons, and Enter then presses the one it is on. Moving the selection gives the
  keyboard back to the search, so Enter always pastes a selection just moved.
- Opening and typing select the first row. After a pin or a delete the list is made again with the
  same entry selected, or the next one if it was deleted (the one before, if it was the
  last).
- **Clear clipboard** (Alt+C) clears at once and closes. **Clear history** (Alt+H) asks first: the
  button becomes "Clear N entries? Press again", and a second press clears every unpinned entry
  and the clipboard. Closing forgets the first press.
- Nothing is filtered or hidden (plan §3): a copied password shows like anything else, and
  clearing is how to get rid of it.
- If the daemon cannot be reached, the popup opens anyway, empty, saying why. A paste, clear, pin or
  delete that failed is said there too (a closed popup opens again for it), and in the journal
  (`journalctl --user -u jackstay-ui`), until the popup closes or another pin or delete is asked for.
- Fonts are found with fontconfig's `fc-match`, which any desktop with GTK has; without it
  `jackstay-ui` stops, saying so. The toolkit keeps the answers in `~/.cache/paranoid-ui/`: the
  fonts installed, nothing of what was shown.

## Opening an image

Shift+click on an entry that holds an image, or Shift+Enter with it selected, does what the click
does, then starts an image viewer:
[Cartouche](https://github.com/odclcslkrpb5k/cartouche) (`cartouche --from-clipboard`), or the
command in `config.toml`'s `popup.image_viewer`. On any other entry Shift changes nothing.

- The viewer is given nothing: it reads the clipboard itself, like any application a paste goes
  to. So it starts only once the daemon has answered that the entry is on the clipboard, and not
  at all if that was refused.
- The command runs in `/bin/sh`, so one for a viewer that cannot read the clipboard can fetch the
  image first:

  ```toml
  [popup]
  image_viewer = "xclip -selection clipboard -o -t image/png | feh -"
  ```

  The file is read at each use, so a change needs no restart; one that cannot be used means the
  default viewer, as it means every other default. The settings window has no field for it, and
  keeps it when it saves.
- It runs as a systemd unit of its own (`systemd-run --user`), not as a child of `jackstay-ui`:
  that service ends every process in it when it stops, so an update would close the viewer.
  `ExitType=cgroup` keeps a viewer that goes into the background. Its output is in the journal.
- If it does not start (no such program, no user manager), the popup opens again to say why.
  "Program not found" is the shell's status 127, so only the last command of a pipeline is noticed
  missing; any other failure is the viewer's to show, or in the journal.
- Shift counts as the button goes down, so letting it go before the button still opens the viewer.

## Thumbnails

The daemon decodes images, confined (docs/daemon.md, "Thumbnails"); the popup only shows the
pixels it is sent, as they are: the toolkit's image decoders never see clipboard bytes (plan §4.3),
only drawings of our own.

- Once a list arrives, the popup asks for the thumbnail of each image entry it does not know yet,
  top first, through a connection of its own (a second worker), so a paste never waits behind
  them. One still being made is asked again while the popup is open, after 200 ms, then 400, up
  to once a second, at most 60 times an opening, and never twice at once however often the list
  is refreshed. A request that failed (the daemon restarting) is asked again at the next listing.
- An image row has the room of a full thumbnail, 128 by 64 pixels, from the start, with a
  picture of ours until the thumbnail comes, or for good if there is none: nothing moves under
  the pointer when it arrives. It fills in its row where it is: the list is not rebuilt, so the
  selection and the search stay.
- Thumbnails are kept by entry and size, so the next popup shows them at once; one whose entry
  is no longer listed, or whose size changed, is forgotten, and so is one cleared or deleted from
  the popup.

## The tray

An icon in the panel's notification area, docked over XEMBED as clipman's is. A click on it opens
the history popup at the pointer, as clipman's icon opens its history. Its menu, on the other
button, has **Show history**, **Clear clipboard**, **Clear history…**, which asks first in a dialog
whose default is Cancel (the popup's second press cannot work from a menu), and **Settings…**.

- The toolkit docks the icon, waits for a panel while there is none, and docks again after one
  restarts. It draws the menu too, so the menu looks like the popup, not like the panel.
- The icon is `data/icons/jackstay-symbolic.svg` in one colour, the one the panel names for its icons
  (`_NET_SYSTEM_TRAY_COLORS`): dark on a light panel, light on a dark one. For a panel that names
  none it is `jackstay.svg`, in full colour. Both are built into the program and drawn at 48, 32, 22
  and 16 pixels; the smallest that fills the panel's room is used. Nothing is looked up in an icon
  theme, and no session bus is needed.
- Xfce's panel (4.18 and 4.20, from its source) names its colour when it starts and when it is turned,
  not when its theme changes. After a change from a light panel to a dark one, `xfce4-panel -r`
  brings the icon's colour up to date. The panel's "Request symbolic icons" does not reach XEMBED icons.
- The panel lists it by the program's name among its legacy items (Panel Preferences, Status Tray
  Plugin), where it can be hidden.
- Until 2026-12-26 it was a StatusNotifierItem on the session bus, with its icon found by name in
  `~/.local/share/icons`. `install.sh` still installs those files, and refreshes an icon cache that
  would hide them, since `GBK_VERSION` can install a release from before.

## Settings

`jackstay settings`, or the tray's **Settings…**, opens a window with:

- **History:** entries kept, size kept (MiB), pinned entries; **Copying:** largest item kept and
  most kept from one copy (MiB). These are the daemon's `config.toml` keys (docs/daemon.md,
  "Configuration"), each field limited to the range the daemon accepts, and checked with the
  daemon's own parser before saving, so a saved file is never one the daemon refuses. A size given
  in bytes by hand is shown to the nearest MiB and kept exact unless its field changes. The daemon
  reads the file only as it starts, so saving a change restarts it (`systemctl --user --no-block
  restart jackstayd.service`; its history is saved on the way down). The file is replaced whole; a
  symbolic link to it is followed and kept. Lowering a limit drops the oldest entries beyond it;
  lowering the largest item kept drops saved entries bigger than it, as the window says. A
  `config.toml` that cannot be used is shown as the defaults, which the daemon starts with too,
  under a warning at the top of the window that says why and stays until the file is good; saving
  replaces the file. A `config.toml` changed since the window read it is not written over: Save says
  so, and only a second Save changes it.
- **History hotkey:** the popup's binding in Xfce's keyboard shortcuts, the same
  `/commands/custom/KEYS` that `tools/install --hotkey` writes, for `~/.local/bin/jackstay popup`
  (the `jackstay` beside `jackstay-ui`). **Change…** takes the next keys pressed (Esc stops);
  Esc alone stops (Ctrl+Esc and the like can be bound). They need Ctrl, Alt or Super unless they
  are a function key, and keys another command or a window manager action has are refused,
  named (Xfce's defaults too, until it has copied them to its custom bindings). Hyper and Meta, where
  a keyboard layout has them as modifiers of their own, and AltGr cannot be part of a hotkey. Saving binds the
  new keys first, then removes the popup's other bindings; a save that leaves the hotkey alone
  leaves every binding alone. Without `xfconf-query` the hotkey cannot be changed here.
- **Start at login:** `Hidden` in `~/.config/autostart/jackstay.desktop`, as Xfce's Session and
  Startup sets it; `tools/install` keeps it turned off through an upgrade. Without that entry (`tools/install` writes it) this cannot be changed here.

Nothing changes until **Save**; **Cancel** or Esc forgets. A change that could not be made keeps
the window open (opening it again if it was closed meanwhile), saying which; the others are still
made, and Save waits until the settings are read again. The window reads and saves on a thread
of its own, so a slow `xfconf-query` or `systemctl` never stalls the popup.

## Threads

The thread that runs the toolkit never touches a socket. A worker thread owns the connection to
`jackstayd` (reconnecting once if the daemon restarted, a 3 s limit on each exchange), another asks
for thumbnails, another reads and saves the settings, and another serves the UI's socket. Each
hands its results over as messages, through the toolkit's `Proxy`, and all state is changed in one
place (`crates/ui/src/app.rs`). A stalled daemon leaves the popup waiting for its list, never
frozen.

## The UI's socket

`$XDG_RUNTIME_DIR/jackstay/ui`, beside the control socket, in the same 0700 directory. `jackstay
popup` connects, writes `popup\n` (`jackstay settings` writes `settings\n`), and reads `ok\n` once
the UI has taken the request. The UI answers only its own user (`SO_PEERCRED`), and gives a
client 500 ms to send the whole line. One UI runs at a time: it holds `ui.lock` in the runtime
directory, and under that lock removes a socket a previous UI left.

`jackstay popup` and `jackstay settings` exit 0 once asked, and 3 if no UI answers. Run from a
hotkey or a menu nothing shows their stderr, so they also say so as a desktop notification
(`notify-send`, when there is a display).

## Starting and stopping

`jackstay-ui.service`, a systemd user unit beside `jackstayd.service`, started by
`jackstay-session` from XDG autostart. It restarts on failure, except for statuses 0, 2 (bad
setup) and 3 (another UI running); 5 (no display yet) is retried. No core dumps: they would hold
the previews it shows. `tools/install` installs both; `--hotkey KEYS` binds the popup in Xfce's
keyboard shortcuts (`/commands/custom/KEYS` in the `xfce4-keyboard-shortcuts` channel), and
`--uninstall` removes only that binding.

## Tests

`crates/ui/tests/tray.rs` runs the UI against a stand-in for the panel's notification area, which
takes the tray selection and embeds the icon: a click on the icon, each menu item (the dialog's
Cancel default included), a panel restarting, and no panel at all.

`crates/ui/tests/settings.rs` runs the settings window on Xvfb with `xfconf-query` and `systemctl`
stood in for by scripts: a limit saved (and only it, with exact bytes kept) and the daemon
restarted; nothing saved when nothing changed, on Cancel or Esc, or for limits the daemon would
refuse; a refused file warned of and replaced; failures keeping the window open; the hotkey rebound,
refused when taken or without a modifier, and removed; starting at login turned off and on; no
`xfconf-query` or autostart entry. There is no window manager on
that Xvfb, so the tests give the window the focus themselves. `xdotool key F9` adds an Alt
press (the F-keys' Ctrl+Alt level in the keymap), so a bare function key is tested without a
display, in `tests/desktop.rs`, with the shortcut listing, the autostart entry and the fields'
mapping.

`crates/ui/tests/popup.rs` runs the real `jackstay-ui` on Xvfb, driven with xdotool (keys go
through its grab, as a person's do), against a stand-in daemon that records every request: Enter,
moving, searching, Ctrl+D and Ctrl+P keeping the popup open, Alt+C, Alt+H's two presses, a click
outside, no daemon, and a second UI refused. With `systemd-run` stood in for by a script: Shift+click
and Shift+Enter on an image, the configured command, no viewer without Shift, for text or after a
refused paste, and the popup opening again when the viewer does not start (what it then says is in
`crates/ui/tests/viewer.rs`). `crates/ui/tests/model.rs` covers rows and
search without a display.
