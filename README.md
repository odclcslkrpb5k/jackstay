<p align="center"><img src="data/icons/jackstay.svg" width="128" alt="Jackstay icon: a clipboard hanging from a line between two posts"></p>

# Jackstay

Keyboard, mouse, and clipboard sharing across machines, plus clipboard management — for Xubuntu / Xfce4 on X11.

Jackstay is intended to replace both [Synergy](https://symless.com/synergy) and
[xfce4-clipman-plugin](https://docs.xfce.org/panel-plugins/xfce4-clipman-plugin).

## Goals

- **Flawless clipboard sharing and management** — CLIPBOARD and PRIMARY selections, multiple targets/MIME types, history
- **Real-time input sharing** — low-latency keyboard and mouse forwarding between hosts
- **Stability** — no dropped connections, stuck keys, or lost clipboard contents

## Platform

- Xubuntu / Xfce4
- X11

## Status

Early development. Working now: the clipboard manager (`jackstayd`), its history popup, tray
icon and settings window (`jackstay-ui`) and the `jackstay` command: CLIPBOARD copies kept after
their application quits and restored after a restart, a searchable history at the pointer or from
the tray, clearing, pinning, and xfce4-clipman's history imported; paired machines linked, the
keyboard and mouse shared between them, and the clipboard shared.
See [the plan](docs/plan.md), [the daemon](docs/daemon.md), [the desktop side](docs/ui.md),
[input sharing](docs/input.md) and [clipboard sharing](docs/sharing.md).

## Install

On Xubuntu 26.04 (x86_64), the latest release, into your home directory, no root needed:

```sh
curl -fsSL https://raw.githubusercontent.com/odclcslkrpb5k/jackstay/main/install.sh \
  | bash -s -- --replace-clipman --start
```

- Copies `jackstayd`, `jackstay`, `jackstay-ui` and `jackstay-session` to `~/.local/bin`; their
  systemd user units to `~/.config/systemd/user`; an autostart entry to `~/.config/autostart`.
  Nothing outside your home directory is touched. Running it again upgrades, restarting a
  running daemon. The download is checked against the release's `SHA256SUMS`, and each program
  must run and say it is the release's build before anything is copied. An icon cache that
  another program's install left in `~/.local/share/icons/hicolor` is made again, or the tray
  would find no icon.
- It also adds `export XFSETTINGSD_NO_CLIPBOARD=1` to `~/.xsessionrc`, in a block marked
  `jackstay`: Xfce's settings daemon otherwise runs a clipboard manager of its own, which Jackstay
  cannot run beside. That takes effect at the next login; for this session, run
  `XFSETTINGSD_NO_CLIPBOARD=1 xfsettingsd --replace --daemon` (the install says so when needed).
  `--uninstall` removes the block.
- `--replace-clipman` stops xfce4-clipman and turns off its autostart, as clipman's own Quit
  does. Two clipboard managers fight, so `jackstayd` refuses to run beside clipman. If clipman
  is in the panel as a plugin, remove it there too (Panel Preferences, Items).
- The history popup is bound to Super+H in Xfce's keyboard shortcuts, unless a key is bound to it
  already or Super+H belongs to something else (the install then says so). `--hotkey KEYS` binds
  KEYS instead (Xfce's notation, such as `'<Primary><Alt>h'`); `--no-hotkey` binds none, to bind
  one yourself to `~/.local/bin/jackstay popup`.
- `--start` starts it now; otherwise it starts at the next login.
- `GBK_VERSION=<hash>` before `bash` installs that release instead of the latest (releases are
  named by their commit); `GBK_ANY_OS=1` tries another system than Ubuntu 26.04.
- `jackstay --version` says which build is installed.

Machines that share input or the clipboard must run the same link protocol, so install the same
release (or build) on each.

### Building from source

Needs Docker (the build runs in the development container) and Xubuntu 26.04 or another system
whose glibc is at least the container's (2.43). `tools/install` takes the same options, builds,
and installs the build with `install.sh`:

```sh
tools/install --replace-clipman --start
```

On its first start Jackstay imports clipman's saved history behind its own. clipman's files are
left in place until `jackstay import-clipman --remove`.

## Use

```sh
jackstay list            # the newest 20 entries; --all for every one
jackstay select ID       # put an entry back on the clipboard
jackstay pin ID          # keep it through clears and limits (unpin ID to undo)
jackstay delete ID
jackstay clear           # clear the clipboard and delete what was on it, unless pinned
jackstay clear-history   # delete every unpinned entry and clear the clipboard
jackstay status          # the history, the link, input and clipboard sharing
jackstay popup           # the history at the pointer: type to search, Enter to paste,
                         # Shift+click to open an image in Cartouche (docs/ui.md: another viewer)
jackstay settings        # limits, the popup's hotkey, starting at login (also in the tray's menu)
jackstay pair HOST       # pair with another machine (run it there too, naming this one)
jackstay peers           # paired machines and the link's state; jackstay unpair NAME to forget one
```

Nothing copied is filtered or hidden: a copied password is kept like anything else, and
`jackstay clear` is how to get rid of it. The settings window writes
`~/.config/jackstay/config.toml` ([keys](docs/daemon.md#configuration)), which can also be edited
by hand; the journal is `journalctl --user -u jackstayd`.

### Clipboard sharing

A copy on one paired machine becomes the clipboard on the other at once, and joins its history;
`jackstay list` and the popup say which machine it came from. Large copies (images) follow in the
background, and a paste of one still on its way waits up to 3 s for it.

- **Every copy, passwords included, is kept on the disk of every machine paired with the one it
  was copied on.** Nothing is passed on: with A paired to both B and C, but B and C not paired,
  B's copies reach A and never C, and C's never B. Deleting an entry
  (`jackstay delete`) deletes it on every machine that may hold it, pinned or not, including one
  that was away, when it next connects. `jackstay clear` clears the clipboard everywhere and deletes its entry
  everywhere, unless it is pinned here. `jackstay clear-history` empties the history on this
  machine only (and the clipboard everywhere).
- A password manager that clears the clipboard clears it everywhere; history keeps the entry, as
  on one machine.
- Another tool that copies the clipboard's owner (CopyQ, a VM's clipboard agent) causes no loop;
  if more than 10 copies a second are made anyway, sharing stops sending copies for 10 s and
  `jackstay status` says so.
- Unpairing keeps the other machine's entries in history.
- Going back to a Jackstay from before clipboard sharing loses the history: the older version
  cannot read the newer history file, moves it aside and starts empty.

## Uninstall

```sh
curl -fsSL https://raw.githubusercontent.com/odclcslkrpb5k/jackstay/main/install.sh | bash -s -- --uninstall
```

(or `tools/install --uninstall` in a checkout). Stops `jackstayd` and removes what the install
added. The history stays in `~/.local/state/jackstay`; delete that directory to remove it.
Running `xfce4-clipman` turns its autostart back on.

## Development

The only requirement is Docker. `./dev <command>` runs a command in the pinned development
container (Ubuntu 26.04, Rust 1.99.1), for example `./dev cargo build`. `./check` is the one gate,
the same one CI runs; `./dev tools/prove-checks` shows each of its checks catching a planted bug.
`./dev tools/third-party` writes `THIRD-PARTY-NOTICES.md` when the dependencies change (the gate
fails while it is out of date). `./dev tools/ledger --write` rewrites the dependency ledger in
`docs/dependencies.md`; a new crate or version needs its row reviewed before the gate passes. `tools/publish` releases a commit the gate passed and that is on
`main`.

## License

[MIT](LICENSE). Releases before 2026-12-21 were published under GPL-3.0-or-later.
