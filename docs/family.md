# Joining the paranoid family

How Jackstay comes to hold the family's line (paranoid-codecs, Mainsheet, Cartouche): no `unsafe`,
and nothing third-party that is not justified, the default being to build it ourselves. Status:
**accepted 2026-12-23** (owner), red-teamed twice (passes 1 and 2, at the end). Slices 1, 2,
4 (2026-12-25), 3 and 5 (2026-12-26) are built. The counts below are from a7ebe3f; the ledger
(docs/dependencies.md) holds the current ones.

## The owner's decisions (2026-12-21)

- **"No unsafe" is Mainsheet's rule.** None in our crates (`unsafe_code = "forbid"`, as now). One
  counted syscall module is allowed only where a process must link no third-party code at all;
  no Jackstay process is there yet. Dependencies that carry `unsafe` are listed, reviewed, and the
  gate compares the list with what is linked.
- **The link stack stays, justified:** quinn, quinn-proto, rustls, ring (C and assembly), tokio,
  and what they bring. Hand-written cryptography risks timing leaks no gate sees, and the link is
  the most-tested part of the product. Revisit after the UI.
- **The UI moves from GTK to paranoid-ui** (owner, 2026-12-23): the family's own X11 toolkit
  (github.com/odclcslkrpb5k/paranoid-ui, MIT, no `unsafe` in any of its crates), owned by the
  "Paranoid UI toolkit" session, to which questions and feature requests go. Its milestone M4 was
  written for Jackstay from our code of 2026-12-21 (number fields, grids, a ready list, popup
  windows opened by a key from anywhere, an XEMBED tray icon); this session had not reviewed it.
- **A decoder is replaced only by one at least as good.** Jackstay keeps its decoders until
  paranoid-codecs offers one that meets Jackstay's needs; an inferior decoder is not accepted, and
  every shortfall found is reported to the owner, for the codecs (it improves the family).
- **Kept as the family keeps them:** `x11rb` (its `unsafe` libxcb binding behind a feature that is
  off) and the `rustix` it brings, as Mainsheet's dependency review lists them.

## Where it stands (measured 2026-12-21, at a7ebe3f)

Our crates: no `unsafe`; all twelve product crates `forbid` it, which the gate enforces. The
three programs link 115 third-party crates, 87 with the word `unsafe` in their source (about
36,800 uses, counted with `grep -w` over each crate's `src`). By what brings them (the groups
overlap):

| Area | Crates | With `unsafe` | Plan |
|---|---|---|---|
| UI: GTK 3 and its family | 35 | 27 | Slice 5, done |
| Link: quinn, rustls, ring, tokio | 39 | 31 | stays (owner) |
| Thumbnails: `image`, its decoders, `seccompiler`, `libc` | 28 | 19 | Slice 4 |
| X11: `x11rb`, `rustix`, `linux-raw-sys` | 14 | 9 | stays (family) |
| Config and signals: `toml`, `signal-hook` | 9 | 9 | Slice 3; `signal-hook` stays |
| Hashing: `sha2` | 8 | 4 | Slice 2 |

## Slices

Each is its own commit, gated, shipped on the owner's word.

1. **The ledger, as a gate (Engineer, TC-7).** A step, after cargo-deny (so prove-checks' plants
   that add dev-dependencies still fail at cargo-deny), compares the third-party crates in the
   graph with `docs/dependencies.md`:
   - **Scope:** the shipped graph (the three programs, the build's target, normal and build
     edges) is reviewed in full; dev-dependencies and the three fuzz lockfiles are listed in
     their own tables, without the `unsafe` review, since nothing shipped links them.
   - Every crate in scope has a row, transitive ones included, and no row names a crate not in
     the graph.
   - **Rows are keyed by name and version.** Each shipped crate's row records whether its source
     has `unsafe` (and how many sites the scan found), whether it has a build script, and whether
     it builds native code (C, assembly). A version change fails the gate until its row is
     reviewed again: Mainsheet's lists are by name only, so a listed crate could gain `unsafe` in a
     new version unseen.
   - **The scan's limits, stated:** a text scan of every `.rs` file in the crate's folder, with
     comments and string literals stripped, plus the presence of `build.rs`, `.c`, `.S` or
     `.asm`. It cannot see code generated at build time and `include!`d, nor which features or
     cfgs compile the `unsafe` it finds; those stay claims in the row, made by review.
   - Plants: a crate added without a row; a listed crate at a new version; an `unsafe` crate
     whose row says none; a review taken away; a row for a crate no longer in the graph.
   - **Built (2026-12-23):** `tools/ledger` (Perl, with the JSON module of Perl's core packages:
     `cargo metadata` for each package's files, `cargo tree` for the graphs), the gate step
     "dependency ledger" after cargo-deny, five plants. 129 shipped crates, 92 with `unsafe`,
     build-time or native code, each reviewed at a first, by-category depth (where the sites are,
     what they are for, the features that compile them where it matters); 8 crates only for tests
     and fuzzing.
   - `signal-hook`'s row records why it stays: rustix 1.1.6 has no `signalfd` (its
     `not_implemented.rs`), and its signal-mask calls are `unsafe` behind the experimental
     `runtime` feature, so there is no path to SIGTERM without `unsafe` of ours.
2. **SHA-256 of our own (Eliminate `sha2` and 5 crates: `digest`, `block-buffer`,
   `crypto-common`, `hybrid-array`, `typenum`; `cpufeatures` and `cfg-if` stay through `rand` and
   `ring`).** History blobs are named by it and entries are identified across machines by it.
   - **Secrecy:** the bytes hashed are clipboard contents, passwords included. SHA-256 has no
     branch and no table lookup that depends on the data, so a straightforward implementation is
     constant time; "no branch or index on data" is a review item and a comment in the code.
   - **Correctness:** NIST's FIPS 180-4 short and long message vectors, an input past 512 MiB for
     the bit-length counter, and a property test against `sha2` kept as a dev-dependency. Its own
     crate, under the decoder lints, mutation-tested as a whole.
   - **Speed:** `sha2` uses the SHA-NI instructions; measure ours on the 64 MiB per-target limit
     and on a whole history load at start, and say whether it is acceptable.
   - **Rollout:** a wrong hash would fail every blob's check at start, and a mismatch drops the
     entry (docs/daemon.md, "Storage"), pinned or not, on all three machines. Before it ships, a
     test binary hashes every existing blob on athena, xiphos and flapper and compares with its
     name (run by the owner). A correct hash is byte-identical to the old, so peers on the older
     build need nothing.
   - `crates/store/fuzz/Cargo.lock` and `docs/dependencies.md`'s rejection of "a hand-written
     SHA-256" are rewritten with it. `ring` keeps its own SHA-256 for the link.
   - **As built** (`crates/sha256`): the vectors are FIPS 180-4's examples (0, 3, 56 and 112
     bytes, and a million letters in uneven pieces); in place of NIST's longer files, every length
     to 300 bytes and 513 MiB against `sha2`. All 52 mutants caught. No fuzz target: it decodes
     nothing, and the property test compares it with `sha2` on any bytes.
   - **Speed, measured on athena** (Xeon E-2186G, which has no SHA-NI; release build): 64 MiB in
     0.21 s against `sha2`'s 0.26 s, and a thousand 200-byte blobs in 1 ms, as `sha2`. So a
     history at its 512 MiB limit takes 1.7 s to check after start, on the store thread, where
     nothing waits for it.
   - **Checked by the owner on every stored blob** (2026-12-25, `examples/check-blobs.rs`), all
     matching: athena 195 blobs, 29 MB (ours 102 ms, `sha2` 116 ms); flapper 193, 30 MB (120 ms,
     130 ms); xiphos 195, 35 MB (93 ms, 18 ms). Ours is five times slower on xiphos, most likely
     for want of SHA-NI, which needs `unsafe`: about 0.18 s for 64 MiB against 0.035 s, near what
     athena takes with either. Accepted by the owner.
3. **`config.toml` read by our own parser.** The gain is narrower than it looks: no
   third-party parser reads a user's file at run time. `toml`, `toml_parser`, `winnow` and the rest
   stay in the build graph through GTK's build scripts (`system-deps`, `proc-macro-crate`).
   - **What it reads:** every form `toml` accepts for the value types our keys use (integers with
     `_`, hex, octal and binary; basic and literal strings with every escape; booleans; tables,
     dotted keys, inline tables; comments; CRLF; a BOM), so no file that works today is refused.
     Arrays of tables and dates are refused by name, line and column; no key uses them.
   - **Two-sided differential test** against `toml` as a dev-dependency: what ours accepts, `toml`
     reads the same; what `toml` refuses (duplicate keys and tables among them), ours refuses.
     Property tests, a fuzz target, decoder lints.
   - **The real files:** the owner's `config.toml` from athena, xiphos and flapper go into the
     test corpus first, and what the settings window writes (`\uXXXX` escapes, UTF-8 peer names)
     is generated in the tests.
   - **A refused file starts the daemon with the defaults** (owner, 2026-12-26), with a warning in
     the settings window and the reason in the journal; until then it stopped the daemon with
     status 2. The defaults must not cost saved history, which they would have trimmed to 100
     entries: docs/daemon.md, "Configuration".
   - **As built** (`crates/toml`): refused by name are arrays, decimals, dates and times, and
     tables nested past 80. `toml` stays as its test oracle. A mistake is reported with its line,
     column and reason, where before it was "not valid TOML". Every mutant is caught or stops the
     tests by looping, but one that changes nothing (`|` for `^` on a digit just shifted in). The corpus has files like athena's
     and one with every key, written by hand; xiphos's and flapper's own are still to be asked for.
4. **Thumbnails from paranoid-codecs (Substitute).** Built 2026-12-25: PNG, JPEG, GIF, WebP and
   BMP, all five, so `image` and the 20 crates it brought leave the programs (9 of the 21 with
   `unsafe`, 1,073 uses); it stays as a dev-dependency, to make the tests' images. The rule was a
   decoder at least as good, measured first. Measured on athena at codecs commit `d8d6697a`,
   against `image` 0.25.10 as we shipped it:
   - **Pixels, at full size:** 524 files (PngSuite, BMP Suite, libwebp's test files, and generated
     ones of every kind: 16-bit, palette, interlaced and animated PNGs; baseline, progressive,
     grey and CMYK JPEGs), 442 identical in every pixel. The rest: 16-bit PNGs, odd BMP bit depths
     and ImageMagick's CMYK by 1 of 255; BMPs whose run-length coding skips pixels; a GIF frame
     that reaches past its screen, which now grows, as in browsers. All 16 images at 4K and 8K, and
     the 5 made by Chrome and Firefox, identical. LibreOffice's image exports were not tried (the
     container's has none).
   - **What is accepted:** nothing lost in those files, and 36 gained (2 of PngSuite, 17 of BMP
     Suite, 17 damaged ones, now shown in part). Of the 1,260 images in our fuzz corpus, 226 gained
     and 40 lost, each of the 40 a corrupt file the fuzzer made. One more now accepted is no gain:
     Synergy's malformed bitmap (a 108-byte header, its pixels at 54, so pixels where the colour
     masks should be) was refused and is now shown in false colours. Only Synergy makes it; for
     the codecs' owner.
   - **Time and memory, in the confined helper** (`image` → codecs): 8K PNG photo 0.39 → 0.37 s,
     8K screenshot 0.20 → 0.19 s, 8K JPEG 0.28 → 0.05 s and 108 → 9 MB, 8K progressive JPEG
     0.36 → 0.17 s, 8K WebP 1.06 → 0.56 s, 8K BMP 0.26 → 0.16 s; the slowest against `image`, a 4K
     lossless WebP, 0.12 → 0.14 s. Colour images of the largest size accepted (67 to 89
     megapixels) took at most 1.8 s and 636 MB, of 5 s and 1 GiB. Not the most possible: a PNG
     interlaced at 16 bits a channel is held at that depth too, about 805 MB by arithmetic, and one
     that passed 1 GiB would be refused, not shown.
   - **System calls once confined,** under strace, every format: `read`, `brk`, `mmap`, `mremap`,
     `munmap`, `exit_group`, and the helper's `write`. The filter keeps its list: the others on it
     are the allocator's, a panic's and a signal's, and reach nothing outside the process.
   - **Ours, and tested as such** (`crates/thumbnail`): the format told by its first bytes, the
     limits, a GIF's frame on its screen, CMYK to RGB, grey to RGBA, and the scaler, which a property
     test holds equal to an average computed independently. `thumbnail_exact`, before it, was up to 12
     levels off on a screenshot and let the colour under transparent pixels show.
   - **A JPEG is decoded at the smallest scale that covers four times the thumbnail,** by
     `Scale::covering`. At one time the error reached 27.8 levels; at four, 15.8 at most and 1.0 on
     average (`image`: 12.3 and 1.2), for a sixth of a full decode's time.
   - **The pin** is one full commit, moved by reading the codecs' diff. The gate checks that every
     lockfile holds it in full, and that `paranoid-jpeg`'s `threads` is off: the filter kills
     `clone`. A plant proves each.
5. **The UI on paranoid-ui (Eliminate GTK's 35 crates).** `jackstay-ui` is rewritten on the
   toolkit, behind the same control socket, so the daemon and the protocol do not change.
   - **What it brings instead** (its docs/dependencies.md, read 2026-12-23 at `4841b94`):
     `x11rb` and `rustix` (already ours), `skrifa`, `read-fonts` and `font-types` (fonts, `unsafe`
     forbidden in both), `bytemuck`, `yoke`, `smallvec`, `once_cell`, `foldhash`,
     `stable_deref_trait`, `zerofrom`, `unicode-segmentation`, `unicode-linebreak`, and the family's
     codecs (PNG, JPEG, GIF, SVG and their parts). Each gets a ledger row (slice 1); the pin is one
     full commit, moved by reading the diff.
   - **Every behaviour of docs/ui.md kept, checked one by one** against a rewrite with the
     toolkit's display-less `Ui` tests (events in, messages and pixels out) and the existing Xvfb
     tests:
     - the popup: at the pointer inside the monitor's work area (`Window::popup`), 520 wide with a
       list 420 tall whatever it holds; the keyboard and pointer taken, tried again while the
       hotkey's own grab lasts; typing filters; Up, Down, Page Up and Page Down, Enter, Esc,
       Ctrl+P, Ctrl+D; Alt+C and Alt+H (`letter`); a click on a row chooses, a click outside
       closes; Shift with a click or Enter also opens an image (added 2026-12-25); the current entry bold; thumbnails left of the title (`ListRow::picture`, from the
       daemon's RGBA); the two-press Clear history; open and empty, saying why, without the daemon;
     - the tray: a click opens the popup at the pointer; the menu's items as today; the icon from
       `data/icons`. XEMBED instead of today's StatusNotifierItem, so the menu is drawn by the
       toolkit, not the panel;
     - the settings window: the limits as number fields, the hotkey recorded from a key press with
       the rule that it needs Ctrl, Alt or Super unless a function key, starting at login; saving
       on a thread as now;
     - the confirming dialog for Clear history from the tray.
   - **Gaps found on reading, and the toolkit's answers** (its docs/jackstay.md at `551caf7`,
     2026-12-23):
     - there already: the current entry bold (`ListRow::bold`); one size whatever the list holds
       (`ui.add_view(root, list, Size::new(500, 420))`, so "Clear 100 entries? Press again" must fit
       from the start); every popup key reaches `on_key` while the search field has the keyboard
       (no `on_submit` on it, case-blind compare); `letter` works in a popup, after which
       `ui.focus(search)` gives the keyboard back; `List::driven` for the selection's look; a popup
       opened from a `Proxy` grabs, retrying every 25 ms for a second; thumbnails through
       `Image::new` (not premultiplied) with `picture_room(Size::new(128, 64))` and
       `set_picture`; `Entry::number` for the limits; `Dialog::default_button("Cancel")` for the
       tray's Clear history;
     - **not there: recording a hotkey.** Keys reach widgets by meaning, after layout and Shift; a
       capturing field with GTK's accelerator strings (`<Primary><Alt>v`, shown `Ctrl+Alt+V`)
       belongs in the toolkit, which sees the key itself. Proposed there, waiting on the owner.
       Slice 5 waits for it; Jackstay keeps its own rule of which combinations are allowed;
     - **XEMBED on Xfce 4.20's panel: works** (athena, xfce4-panel 4.20.7, 2026-12-23, the
       toolkit's gallery at `551caf7` with `--tray`, the owner's leave). The icon in the tray's grid
       with clear corners; tip below it; left click opens a popup at the pointer below the panel;
       right click opens the menu below the icon; Quit removes it without a gap; after
       `xfce4-panel -r` it comes back by itself. The panel adds the program's name to
       `known-legacy-items` (its hide/show list), as for clipman: a Jackstay on XEMBED appears
       there too. Tried on athena only: xiphos and flapper at rollout.
     - **The hotkey field: on the toolkit's main at `b879f57`** (2026-12-23). `Button::hotkey`
       records the next named key (Tab, Print and media keys included; Escape alone ends it), and
       `Hotkey` parses, writes and labels GTK's names (`<Primary><Alt>v`, shown "Ctrl+Alt+V"), with
       `<Control>`, `<Ctrl>` and `<Primary>` equal under `==`. Which combinations are allowed and
       whether one is taken stay ours.
   - **More GTK than the capture field** (pass 2): `key_label` (`accelerator_parse`,
     `accelerator_get_label`), `same_keys` (`<Primary>` against `<Control>` in Xfce's bindings) and
     `hotkey_modifiers` (gdk keyvals and masks) in settings.rs, and `tests/desktop.rs`. All three
     map onto the toolkit's `Hotkey` (`parse`, `label`, `==`, `held`, `is_function_key`); the rule
     and its tests stay ours.
   - **Behaviour the first checklist left out** (pass 2), each kept or its loss agreed with the
     owner: the hint line; "No history" and "No match" (`List::empty_text`); a paste or clear that
     failed after closing reopens the popup to say why; the error line wraps inside the one size
     rather than widening it; the first row selected after each filter (`set_rows` keeps the row
     number, so `select(0)`); the title becoming "Image W×H" when a thumbnail arrives (a row
     update, not only `set_picture`); the placeholder until then (the theme's `image-x-generic`
     today; the toolkit's own icons or ours); the thumbnail cache, its retry schedule and its
     worker; the tray's tip "Clipboard history: click to show" and its menu's separators;
     `gtk::init` failing exits 5, and the toolkit's equivalent must too.
   - **Where the toolkit differs, to settle with its session or the owner:** a grab it cannot get
     closes the popup (GTK's stays open), which matters while jackstayd holds the keyboard for
     input sharing; a window the program opens closes the popup (the settings window reopening
     after a failed save); no shaping or bidirectional text, so Arabic, Hebrew and Indic previews
     show wrong (to "Changes the owner will see").
   - **Clipboard characters on disk** (pass 2, confirmed in its `fonts.rs` and `remembered.rs`):
     the toolkit remembers, in `~/.cache/paranoid-ui/fonts`, each character that needed a fallback
     font, by its code point. Previews of clipboard text would leave their non-Latin characters
     there, past Clear history, against docs/ui.md ("clearing is how to get rid of it"). Reported
     to its session as a flaw (AD-7), and fixed there (2026-12-23, `ce9853d`; build on that or later): it now remembers every font
     fontconfig would use, depending on the fonts installed and nothing shown, with a test that
     two programs showing different text write the same file. Slice 5 builds on that commit or
     later. A gallery built before it was run on athena (the tray test) and left
     `~/.cache/paranoid-ui/fonts`, 686 bytes of the gallery's own characters.
   - **Pins and sources** (pass 2): paranoid-ui pins the codecs (`076f786` at `551caf7`), and two
     revs of one git repository are two sources, so two copies of every codec. Jackstay pins the
     codecs at the toolkit's rev, in lock step, and a gate check refuses two revs; whichever of
     slices 4 and 5 lands second takes the other's rev. `allow-git` for paranoid-ui too;
     `tools/third-party` and the ledger read git crates through `cargo metadata`; the family's
     git crates get ledger rows like any other.
   - **New licences:** `Unicode-3.0` for `yoke`, `yoke-derive`, `zerofrom`, `zerofrom-derive`, and
     `Zlib` for `foldhash`, each a named exception in `deny.toml`, as the toolkit allows them.
   - **What it brings, from the lockfiles, not its docs:** besides the crates above, the proc
     macros `bytemuck_derive`, `yoke-derive`, `zerofrom-derive`, `synstructure`; `x11rb-protocol`,
     `bitflags`; 11 paranoid-codecs crates, `paranoid-xml` among them; `font-types` (4 lines of
     `unsafe`). Versions the toolkit was tested with that differ from ours (`smallvec`,
     `cpufeatures`, `syn`) are settled in one lockfile at the switch.
   - **Retired or rewritten:** the icon-cache handling in `install.sh` and its README note (an
     XEMBED icon is a picture we hand over, not a theme name); `tests/tray.rs` and
     `tray_menu.rs` (gdbus and StatusNotifierItem), replaced with a stand-in XEMBED tray manager
     under Xvfb; the settings tests' 250 ms waits for GTK's mnemonics; libgtk stays in the
     container only for the conformance tests' applications. With GTK gone, `toml` leaves the
     build graph too (slice 3's note).
   - **Measured on athena before the switch, against the GTK build, with pass criteria:** with
     100 entries holding thumbnails, CJK text and emoji, medians of at least 20 runs each: from
     the hotkey (`xdotool key`) to the popup mapped and drawn, not slower than GTK; memory at rest
     and with the popup open, and wake-ups at rest over a minute, not higher. The tray: back after
     `xfce4-panel -r`, and present when the panel starts after the UI at login, on all three
     machines.
   - **Rollout and fixes:** one release switches all three machines; the previous release stays
     installable (`GBK_VERSION=<hash>`), the rollback. A toolkit flaw that breaks the popup is
     reported to its session and fixed there (AD-7); until then Jackstay stays on, or goes back to,
     the last GTK release.
   - **Scale:** the toolkit has no output scale yet: text follows the font settings, while bevels,
     scrollbars and spacing are fixed pixels. Athena's screens are 5120×2880; the owner judges
     there whether they are too small, and a request goes to the toolkit if so.
   - **Done 2026-12-26.** The binary links the C library, `libm` and `libgcc`; it linked some 70
     libraries. Against the GTK build, on athena in the dev container under Xvfb (which keeps the
     owner's screen out of it, and leaves out the window manager and the hotkey daemon, alike for
     both), with the host's fonts, 100 entries, a fifth of them thumbnails, two fifths CJK and
     emoji, 40 openings after the first, two rounds:

     | | GTK 3 | paranoid-ui |
     |---|---|---|
     | Asked to text drawn, median | 87 and 79 ms | 4.8 and 4.4 ms |
     | the slowest | 145 ms | 21 ms |
     | the first opening | 233 and 85 ms | 32 and 17 ms |
     | Memory (PSS) at rest / open | 55-58 / 68 MB | 9 / 13 MB |
     | Wake-ups, 10 s open / 20 s closed | 42-48 / 0 | 1 / 0 |

     The criteria above are met. The tray on a real panel was tried with the toolkit's gallery
     only (above); Jackstay's own icon runs against a stand-in panel, and on the three machines at
     rollout.
   - **Not as planned:** the icon files, `install.sh`'s icon-cache handling and the README's note
     stay while a GTK release is the published one or the rollback: `install.sh` is fetched from
     `main` whatever release it installs. They go once no release worth going back to needs them.
   - **Changes the owner will see:** the toolkit's CLASSIC look instead of the desktop's GTK
     theme; the tray menu drawn by Jackstay; no input methods, no accessibility interface, and no
     shaping or bidirectional text (the toolkit's known gaps). The popup closes if it cannot get the
     keyboard within a second (only the reason stays, if something failed), and when another Jackstay window opens.

**Order and cost.** 1, then 2 and 3 in either order, then 4 and 5, which wait on the codecs and
the toolkit respectively and may take longest.
Each adds tests; slices 2 and 3 add a mutation run and a fuzz target each, which CI's fuzz job
grows by (to be measured with slice 2).

## Not in these slices

- The link without its stack (owner, above).
- The thumbnail helper with no third-party code (its own system calls, its own seccomp filter,
  like Mainsheet's render helper): possible since slice 4, as every format it decodes comes from
  paranoid-codecs.
- `seccompiler` and `libc` stay with the helper until then, in the ledger.

## Red team

### Pass 1, 2026-12-21 (a reviewer briefed separately, read-only)

| # | Finding | Resolution |
|---|---|---|
| 1 | Lists by crate name, as Mainsheet's, miss new `unsafe` in a new version | Rows keyed by name and version, with the scan's count; a plant for it |
| 2 | Replacing `toml` removes nothing from the build graph: GTK's build scripts bring it | Slice 3's gain restated: no third-party parser of a user's file at run time |
| 3 | A config the new parser refuses stops the daemon, unrestarted | Every form `toml` accepts for our types; two-sided differential; the owner's real files; defaults-on-refusal is the owner's call (decided 2026-12-26: the defaults) |
| 4 | SHA-256's input is secret (clipboard), not public; 5 crates go, not 7; a wrong hash drops history everywhere; SHA-NI speed | Constant time from the algorithm, a review item; counts corrected; existing blobs checked on all three machines first; speed measured |
| 5 | Equal pixels impossible; flat 1/8 too small; GIF placement, CMYK and grey are ours to write; threads killed by seccomp; `image` keeps 5 crates | Tolerance; `Scale::covering`; that code tested as ours; `threads` off, gate-checked; strace again; counts corrected |
| 6 | A git source breaks `deny.toml`, `tools/third-party` and a fuzz lockfile | Part of slice 4 |
| 7 | No safe path for signals in rustix 1.1.6 | `signal-hook` stays, its row says why; slice 5 removed |
| 8 | A text scan misses generated and native code, and flags comments | Limits stated; native-code column; comments and strings stripped |
| 9 | Scope of dev and fuzz graphs unclear; the step's place against prove-checks' plants | Shipped graph reviewed; dev and fuzz listed; the step after cargo-deny |
| 10 | Twelve crates, not thirteen; rejected-alternative rows to rewrite; no order or CI cost | Corrected; rows rewritten in slices 2 and 3; order and cost added |

### Pass 2, 2026-12-23 (a reviewer briefed separately, read-only; slice 5 mostly)

| # | Finding | Resolution |
|---|---|---|
| 1 | The hotkey field is not on the toolkit's main; settings.rs uses GTK's accelerator functions beyond the field | "Not on main"; a GTK-free parser, labeller and comparer, placement to confirm |
| 2 | The codecs pinned twice (Jackstay and the toolkit) make two copies; slices 4 and 5 conflict | Lock-step pin at the toolkit's rev; a gate check; the later slice takes the earlier's rev |
| 3 | Git-source tooling covered one repository | `allow-git`, notices and ledger for paranoid-ui too |
| 4 | New licences unlisted | Unicode-3.0 and Zlib exceptions, named |
| 5 | Its dependency list incomplete | Taken from the lockfiles |
| 6 | Fallback-font memory writes clipboard characters to `~/.cache` | Confirmed; reported to the toolkit; fixed in `ce9853d`, which slice 5 needs or later |
| 7 | Eleven behaviours missing from the checklist; two toolkit differences; no shaping | Listed, each kept or agreed; differences to settle |
| 8 | Tests, installer code and container packages to retire or rewrite | Listed |
| 9 | Measurements without method or thresholds; tray tried on athena only | Method, sample count, thresholds; all three machines |
| 10 | No rollback; who fixes a toolkit flaw | `GBK_VERSION` to the last GTK release; fixed in the toolkit (AD-7) |
