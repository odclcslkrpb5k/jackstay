# Dependencies

Every dependency is a review finding until it is justified here (TC-7). Versions are exact (`=`)
and `Cargo.lock` is committed; builds run `--locked`.

| Crate | Version | Used by | Why | Alternatives rejected |
|---|---|---|---|---|
| `libfuzzer-sys` | 0.4.13 | the fuzz crates only (`crates/*/fuzz`) | libFuzzer for cargo-fuzz (TS-16); its bundled libFuzzer is NCSA, allowed for this crate alone in `deny.toml` | `afl` (needs an instrumenting toolchain outside cargo); `honggfuzz` (less maintained bindings) |
| `x11rb` | 0.14.0 | `jackstay-x11-clip`; `jackstay-x11-input`; `jackstayd` (tests: who owns a selection; the input tests' mouse and keyboard, feature `xtest`; the cursor shown, `xfixes`; the screen saver's state, `screensaver`); `jackstay-ui` (tests: the screen's pixels, a stand-in panel for the tray, another program's grab and focus) | The X protocol in pure Rust (`RustConnection`, no libxcb): the clipboard path has no C (plan §4.3). Features `xfixes` and `res` (X-Resource, for an owner's process), and for input `xinput`, `xtest`, `randr`, `xkb` and `dpms` (to wake a secondary's displays): code generated into the same crate, no new ones | `xcb` crate (FFI to libxcb); `x11` (Xlib FFI) |
| `rustix` | 1.1.6 | `jackstay-x11-clip`, `jackstayd`, `jackstay-thumbnail`, `jackstay-net` | `poll` for the daemon's loop, `flock` for the instance lock, `SO_PEERCRED` on the control socket, `O_NOFOLLOW`, `getuid`, `memfd_create` for an image handed to the thumbnail helper, and the helper's confinement (`setrlimit`, `no_new_privs`, not dumpable; feature `thread`), and the link's boot and monotonic clocks, whose drift shows a resume from suspend (feature `time`); already in the tree through `x11rb`, at the same version. 1.1.6 for RUSTSEC-2026-0486 (2026-11-12: unsound xattr functions, which nothing here calls) | `libc` (unsafe FFI in our code); `mio` (more than a poll) |
| `toml` | 1.1.8 | tests only (`jackstay-toml`) | What our `config.toml` parser is checked against, both ways: what ours reads, `toml` reads the same, and what `toml` refuses, ours refuses (docs/family.md, slice 3). Features `std`, `parse`, `serde` | the TOML project's test suite alone (fixed cases; the fuzz target compares any input) |
| `quinn` | 0.11.12 | `jackstay-net` | QUIC for the link (plan §4.3, docs/link.md): one UDP port, a stream per purpose with priorities, keep-alive and idle timeout, stateless reset, address validation (`retry`). Features `runtime-tokio` and `rustls-ring` only. With `quinn-udp`, `bytes`, `slab`, `lru-slab`, `rustc-hash`, `tinyvec`, `thiserror`, `tracing`, `rand` and its parts, `getrandom` | TCP with TLS (one stream: a clipboard transfer would hold up keypresses); `s2n-quic` (aws-lc, larger); `quiche` (C++ BoringSSL) |
| `quinn-proto` | 0.11.19 | `jackstay-net` | quinn's protocol core, named directly for `HashedConnectionIdGenerator::from_key`: connection IDs derived from the identity, so a restarted daemon recognises and resets its old sessions; already in the graph through `quinn` | quinn's random default (a restarted peer waits out the idle timeout) |
| `rustls` | 0.23.46 | `jackstay-net` | TLS 1.3 for QUIC, with RFC 7250 raw public keys on both ends and a verifier of our own (measured in `spikes/link-probe`). Features `ring`, `std`; no TLS 1.2, no aws-lc. Brings `rustls-pki-types`, `rustls-webpki` (ISC), `untrusted` (ISC), `subtle` (BSD-3-Clause), `zeroize`, `once_cell` | OpenSSL bindings (C, and no raw public keys in the Rust bindings); aws-lc-rs as provider (a CMake build of a large C library) |
| `ring` | 0.17.14 | `jackstay-net` | The TLS provider; also Ed25519 key generation, HKDF for the derived keys, SHA-256 for pairing, and randomness. ISC and Apache-2.0, allowed for this crate alone in `deny.toml`. C and assembly, built by the container's compiler: the one C dependency the link brings, used by most of the Rust TLS ecosystem | aws-lc-rs (larger C, CMake); RustCrypto for each primitive (several crates, and rustls's provider for it is third-party) |
| `tokio` | 1.54.1 | `jackstay-net` | quinn's runtime: one current-thread runtime on the link thread. Features `rt`, `net`, `time`, `sync`, `macros`; brings `mio`, `socket2`, `pin-project-lite`, `tokio-macros` | `async-std`/`smol` runtimes (quinn supports them less closely); hand-driving `quinn-proto` (a runtime of our own) |
| `socket2` | 0.6.5 | `jackstay-net` | The link's UDP socket with `IPV6_V6ONLY` off, so one socket serves IPv4 and IPv6 whatever `net.ipv6.bindv6only` says (quinn's server constructor leaves it to the sysctl); already in the graph through `quinn-udp` and `tokio` | `rustix` sockets (no `UdpSocket` conversion for quinn) |
| `signal-hook` | 0.4.5 | `jackstayd` | Turns `SIGTERM`/`SIGINT` into a byte on a pipe the loop polls, so stopping needs no `unsafe` of ours; no default features; brings `signal-hook-registry` and `libc` | `rustix` signals (installing a handler is `unsafe`); `ctrlc` (SIGINT only, a thread) |
| `paranoid-ui` | 0.1.0, git `7bfaf8d1` | `jackstay-ui` | The family's own X11 toolkit (github.com/odclcslkrpb5k/paranoid-ui, MIT), for the popup, tray icon and settings (docs/family.md, slice 5). In Rust on `x11rb`, no `unsafe`, no C library. Four crates of its own come with it (`-base`, `-image`, `-text`, `-x11`), the family's `paranoid-svg`, `-xml`, `-vector`, `-font` and `-unicode` at our own codecs' commit, which the gate checks, the family's `paranoid-dbus` (on `rustix` alone, no `unsafe`; the toolkit's file dialog lists, mounts and unlocks drives with it, and Jackstay never opens that dialog), and from outside: `skrifa`, `read-fonts` and `font-types` (the installed fonts' outlines) with `bytemuck`, `yoke`, `zerofrom`, `stable_deref_trait`, `smallvec`, `once_cell` and `foldhash`; `unicode-segmentation` and `unicode-linebreak` | `gtk` 0.19.0 (gtk3-rs), used until 2026-12-26 (GTK 3 and some 70 C libraries at run time, 35 crates, 27 of them with `unsafe`, one maintainer); GTK 4 (its X11 backend is deprecated); egui, iced, slint (no tray, larger graphs) |
| `paranoid-png`, `paranoid-jpeg`, `paranoid-gif`, `paranoid-webp`, `paranoid-bmp`, `paranoid-pixels` | 0.1.0, git `25079f94` | `jackstay-thumbnail` | The family's own codecs (github.com/odclcslkrpb5k/paranoid-codecs, MIT): they decode clipboard images for thumbnails (docs/daemon.md, "Thumbnails"), only in the confined helper. No `unsafe`, no panics, no dependency outside their repository; `paranoid-inflate` and `paranoid-lzw` come with them. Every format measured against `image` before the change (docs/family.md, slice 4). `paranoid-jpeg` without its `threads` feature, which the helper's filter would kill; one full commit for all, moved by reading the diff; the gate checks both | `image` 0.25.10, used until 2026-12-25 (21 crates, 9 of them with `unsafe`); gdk-pixbuf (C, its loaders a long CVE history, and plan §4.3 rules it out); a decoder per format by hand (these are those) |
| `image` | 0.25.10 | tests only (`jackstay-thumbnail`, `jackstayd`) | Makes the images the tests decode and copy, so what encodes them is not what is tested. No default features; `png`, `jpeg`, `webp`, `gif`, `bmp` | images as files (many, and each opaque); the family's codecs (PNG's and JPEG's encoders would test themselves) |
| `seccompiler` | 0.5.0 | `jackstay-thumbnail` | Builds and installs the thumbnail helper's seccomp filter (docs/daemon.md, "Thumbnails"): an allowlist of system calls with argument checks, so a decoder exploit cannot reach files, processes or sockets. rust-vmm's, used by Firecracker; no default features (no JSON frontend); brings only `libc`. Its `unsafe` (the `seccomp` call) stays in it, so ours stays forbidden | `libseccomp` (C, FFI); Landlock (filesystem only: signals and descriptors stay open, and needs a 6.x ABI for the rest); writing the BPF by hand (`unsafe` in our code) |
| `libc` | 0.2.191 | `jackstay-thumbnail` | System call numbers for the seccomp allowlist (`SYS_*`); already in the tree through `signal-hook` and `seccompiler`, at the same version | hard-coded numbers (wrong on another architecture, unreviewable) |
| `proptest` | 1.12.0 | tests only | Property tests for every decoder (TS-16): round trips, prefixes, arbitrary bytes | `quickcheck` (no shrinking strategies as composable); hand-rolled generators |
| `sha2` | 0.11.1 | tests only (`jackstay-sha256`) | What our SHA-256 is checked against: a property test, every length to 300 bytes, an input past 512 MiB, and `examples/check-blobs.rs`, which hashes a machine's stored blobs with both. RustCrypto, no default features | the published vectors alone (few lengths, no splits); `ring` (C and assembly, for a test) |

Spikes under `spikes/` have their own lockfiles and are not part of the product. Each fuzz crate
(`crates/*/fuzz`) has its own lockfile, and the gate builds each and checks it with cargo-deny.

## The ledger

Every third-party crate in the graph, by name and version, checked by the gate (`tools/ledger`,
docs/family.md slice 1). The shipped table holds what `jackstayd`, `jackstay` and `jackstay-ui` are
built with (normal and build dependencies and proc macros); its middle columns are measured, and
`./dev tools/ledger --write` rewrites them, keeping each review whose crate and version are
unchanged. A crate with `unsafe`, code run at build time, or native code needs a review: what that
code is for, and the features that turn it on or off where they matter. A new version is a new row
with an empty review, so moving a pin fails the gate until someone reads the new version.

The `unsafe` column counts the word in every `.rs` file of the package but its tests, benches and
examples, with comments, strings and character literals removed. It cannot see code generated at
build time and `include!`d, nor which features or cfgs compile what it counts: those are the
review's to say. "Native code" is C or assembly files in the package, or a native library it
declares it links (`links`).

The other table lists the crates only the tests (dev-dependencies) and the fuzz crates' lockfiles
bring in, without the review, since nothing shipped links them.

### Shipped

<!-- ledger:shipped begin -->
| Crate | Version | `unsafe` | At build time | Native code | Review |
|---|---|---|---|---|---|
| `bitflags` | 2.13.2 | 2 | — | — | 2 sites in optional impls for other crates (bytemuck and the like), whose features are off. |
| `bytemuck` | 1.25.2 | 332 | — | — | Casts between plain-data types and bytes, checked for size and alignment: mostly `unsafe impl` lines for the primitive types, and the casts they allow. Through skrifa, for font tables: jackstay-ui, reading installed fonts only, never clipboard bytes. |
| `bytemuck_derive` | 1.12.1 | 7 | proc macro | — | Derives bytemuck's traits, with compile-time checks that the type qualifies; writes `unsafe impl` lines into font-types. Runs on source code only. |
| `bytes` | 1.12.1 | 138 | — | — | Reference-counted buffer internals (raw pointers, vtables), for quinn. The link. |
| `cc` | 1.10.0 | 34 | — | builds C or assembly | Build tool: runs the C compiler for ring's C and assembly. Its own `.c` file is a probe it preprocesses to tell compilers apart; its sites are job tokens and pipes. Build time only. |
| `cfg-if` | 1.0.5 | 0 | — | — | — |
| `cfg_aliases` | 0.2.2 | 0 | — | — | — |
| `chacha20` | 0.10.2 | 66 | — | — | SIMD backends (SSE2, AVX2, AVX-512) chosen at run time with cpufeatures: the generator of `rand`, which quinn-proto takes with its default features. The link. |
| `cpufeatures` | 0.3.1 | 11 | — | — | `cpuid` through `core::arch`, no libc on x86-64: chacha20's choice of backend. |
| `errno` | 0.3.14 | 12 | — | — | Reads errno through libc; the other platforms' code is compiled out. Through signal-hook's tree. |
| `find-msvc-tools` | 0.1.15 | 55 | — | — | Windows COM and registry code, compiled out on Linux. Build time, through cc. |
| `foldhash` | 0.2.0 | 10 | — | — | An 8-byte unaligned read within a length checked before it, and a global seed set once behind an atomic. read-fonts' hash; jackstay-ui only. |
| `font-types` | 0.12.7 | 4 | — | — | 2 `unsafe impl` lines and 1 pointer cast that view a font table's big-endian numbers in place, over a length checked first; the rest trait bounds. jackstay-ui only. |
| `gethostname` | 1.1.0 | 2 | — | — | 2 sites: Windows API calls, compiled out on Linux (rustix there). For X authority, through x11rb. |
| `getrandom` | 0.2.17 | 56 | — | — | The getrandom system call through libc, and RDRAND; through ring. The link. |
| `getrandom` | 0.4.3 | 109 | build script | — | The getrandom system call through rustix-style raw calls or libc, and RDRAND; its build script sets cfgs. Through rand. The link. |
| `libc` | 0.2.191 | 799 | build script | — | FFI declarations of the C library, most for other platforms; its build script sets cfgs. Brought by signal-hook, seccompiler, mio, socket2, quinn-udp and getrandom; the thumbnail helper reads its `SYS_*` numbers. |
| `linux-raw-sys` | 0.12.1 | 6930 | — | — | Generated Linux kernel types and constants (unions, raw pointers in structs); no code to run. Through rustix. |
| `lru-slab` | 0.1.3 | 2 | — | — | 2 unchecked indexings, for quinn. The link. |
| `mio` | 1.2.4 | 153 | — | — | epoll, eventfd and pipes through libc, for tokio; its Windows code (most of the count) is compiled out on Linux. The link. |
| `once_cell` | 1.21.4 | 47 | — | — | One-time initialisation with atomics and `UnsafeCell`; through rustls and others. |
| `paranoid-bmp` | 0.1.0 | 0 | — | — | — |
| `paranoid-dbus` | 0.1.0 | 0 | — | — | — |
| `paranoid-font` | 0.1.0 | 0 | — | — | — |
| `paranoid-gif` | 0.1.0 | 0 | — | — | — |
| `paranoid-inflate` | 0.1.0 | 0 | — | — | — |
| `paranoid-jpeg` | 0.1.0 | 0 | — | — | — |
| `paranoid-lzw` | 0.1.0 | 0 | — | — | — |
| `paranoid-pixels` | 0.1.0 | 0 | — | — | — |
| `paranoid-png` | 0.1.0 | 0 | — | — | — |
| `paranoid-svg` | 0.1.0 | 0 | — | — | — |
| `paranoid-ui` | 0.1.0 | 0 | — | — | — |
| `paranoid-ui-base` | 0.1.0 | 0 | — | — | — |
| `paranoid-ui-image` | 0.1.0 | 0 | — | — | — |
| `paranoid-ui-text` | 0.1.0 | 0 | — | — | — |
| `paranoid-ui-x11` | 0.1.0 | 0 | — | — | — |
| `paranoid-unicode` | 0.1.0 | 0 | — | — | — |
| `paranoid-vector` | 0.1.0 | 0 | — | — | — |
| `paranoid-webp` | 0.1.0 | 0 | — | — | — |
| `paranoid-xml` | 0.1.0 | 0 | — | — | — |
| `pin-project-lite` | 0.2.19 | 12 | — | — | Pin projections in the code its macros expand; tokio and futures. |
| `proc-macro2` | 1.0.107 | 6 | build script | — | 6 sites, none FFI; its build script probes the compiler. Build time: every proc macro. |
| `quinn` | 0.11.12 | 5 | build script | — | Its 5 sites are in `src/tests.rs`, compiled only for its own tests (`#[cfg(test)]`); its build script sets cfgs. The link (owner: kept). |
| `quinn-proto` | 0.11.19 | 5 | — | — | 2 sites in the send buffer and varint code, 1 in an attribute-free spot of `lib.rs`; QUIC's state machine. The link (owner: kept). |
| `quinn-udp` | 0.5.16 | 69 | build script | — | `sendmsg`/`recvmsg` with control messages (GSO, ECN, packet info) through libc; its Windows code is compiled out; its build script sets cfgs. The link. |
| `quote` | 1.0.47 | 0 | build script | — | No `unsafe` counted; its build script probes the compiler. Build time: every proc macro. |
| `rand` | 0.10.3 | 16 | — | — | Thread-local generator and a few unchecked conversions; quinn-proto's randomness besides ring's. The link. |
| `rand_core` | 0.10.1 | 0 | — | — | — |
| `rand_pcg` | 0.10.2 | 0 | — | — | — |
| `read-fonts` | 0.47.0 | 0 | — | — | — |
| `ring` | 0.17.14 | 228 | build script | builds C or assembly, links `ring_core_0_17_14_` | C and assembly from BoringSSL for the cryptographic primitives, compiled by its build script with `cc`; the Rust side calls them (`links` names its own symbols' prefix). The link's crypto and the pairing's; owner: kept, the one C dependency. |
| `rustc-hash` | 2.1.3 | 0 | — | — | — |
| `rustix` | 1.1.6 | 1605 | build script | — | Raw system calls: inline assembly in its `linux_raw` backend (the `libc` backend is compiled out on Linux), pointer arguments; its build script picks the backend from Cargo's target variables. Reviewed upstream and kept by the family (Mainsheet's ledger lists it). Ours: poll, flock, SO_PEERCRED, memfd, rlimits, prctl, clocks; x11rb's socket; and `paranoid-dbus`'s, which Jackstay never opens. |
| `rustls` | 0.23.46 | 0 | build script | — | No `unsafe` counted (it forbids it); its build script only sets cfgs. TLS 1.3 for the link (owner: kept). |
| `rustls-pki-types` | 1.15.1 | 1 | — | — | One unchecked string conversion for a server name already checked as ASCII. The link. |
| `rustls-webpki` | 0.103.16 | 0 | — | — | — |
| `seccompiler` | 0.5.0 | 4 | — | — | The `seccomp` system call that installs the thumbnail helper's filter (2 sites), and 2 in its condition encoding. Stays with the helper until it links no third-party code (docs/family.md). |
| `shlex` | 2.0.1 | 6 | — | — | Unchecked UTF-8 in its quoting. Build time, through cc. |
| `signal-hook` | 0.4.5 | 43 | build script | builds C or assembly | Registers SIGTERM and SIGINT and writes to a pipe from the handler (`low_level/pipe.rs`). Its build script compiles `extract.c` only with the feature `extended-siginfo-raw`, which is off (it has no features on); the C file is otherwise unused. Stays: rustix 1.1.6 has no safe path to signals (docs/family.md). |
| `signal-hook-registry` | 1.4.8 | 35 | — | — | Installs the process's signal handlers (`sigaction`) and a half-lock to run them. Through signal-hook. |
| `skrifa` | 0.50.0 | 0 | — | — | — |
| `slab` | 0.4.12 | 6 | — | — | Unchecked indexing in its storage, for quinn and tokio. The link. |
| `smallvec` | 1.16.4 | 80 | — | — | Inline-buffer vector internals (raw pointers, `MaybeUninit`); through read-fonts, jackstay-ui only. |
| `socket2` | 0.6.5 | 230 | — | — | Socket options and conversions through libc (the link's dual-stack UDP socket); its Windows code is compiled out. |
| `stable_deref_trait` | 1.2.1 | 25 | — | — | A marker trait and its `unsafe impl` lines for the standard containers; no code of its own runs. Through yoke. |
| `subtle` | 2.6.1 | 2 | — | — | An optimisation barrier (`read_volatile`) for constant-time choices in rustls. The link. |
| `syn` | 3.0.9 | 77 | — | — | Unchecked buffer cursors in its token parser. Build time: every proc macro. |
| `synstructure` | 0.14.0 | 4 | — | — | None of its own: the sites are the word, in the code it writes and parses for others. Runs at build time, inside yoke-derive and zerofrom-derive. |
| `thiserror` | 2.0.21 | 0 | build script | — | No `unsafe` counted; its build script probes rustc's version. Error derives for quinn. |
| `thiserror-impl` | 2.0.21 | 0 | proc macro | — | Proc macro behind `thiserror`; one site, in generated code. Build time; the link. |
| `tinyvec` | 1.13.3 | 0 | — | — | — |
| `tokio` | 1.54.1 | 1066 | — | — | The link's runtime (owner: kept): intrusive lists, task and timer cells, I/O registration. One current-thread runtime on the link thread; features `rt`, `net`, `time`, `sync`, `macros`. |
| `tokio-macros` | 2.7.2 | 0 | proc macro | — | Proc macro: tokio's `#[tokio::main]`-style attributes; no `unsafe` counted. Build time; the link. |
| `tracing` | 0.1.44 | 7 | — | — | Dispatcher plumbing for quinn's log events; Jackstay installs no subscriber, so they go nowhere. The link. |
| `tracing-core` | 0.1.36 | 28 | — | — | Global dispatcher and spin locks behind `tracing`. The link. |
| `unicode-ident` | 1.0.27 | 2 | — | — | 2 sites of unchecked table indexing. Build time, through proc-macro2. |
| `unicode-linebreak` | 0.1.5 | 0 | — | — | — |
| `unicode-segmentation` | 1.14.0 | 0 | — | — | — |
| `untrusted` | 0.9.0 | 0 | — | — | — |
| `x11rb` | 0.14.0 | 66 | — | — | Its sites are the libxcb binding (`xcb_ffi`), compiled only with `allow-unsafe-code`, which is off: Jackstay uses `RustConnection`, safe, over rustix's socket. Kept by the family. |
| `x11rb-protocol` | 0.14.0 | 0 | — | — | — |
| `yoke` | 0.8.4 | 90 | — | — | Keeps a parsed value beside the bytes it borrows from, with the lifetime erased (`transmute` in `Yokeable::make`), sound while the bytes do not move (stable_deref_trait). ICU4X's; through read-fonts, jackstay-ui only. |
| `yoke-derive` | 0.8.4 | 11 | proc macro | — | Derives `Yokeable`, whose `unsafe` lifetime casts it writes for the caller's types. Runs on source code only. |
| `zerofrom` | 0.1.8 | 0 | — | — | — |
| `zerofrom-derive` | 0.1.8 | 0 | proc macro | — | Derives `ZeroFrom`; writes no `unsafe`. Runs on source code only. |
| `zeroize` | 1.9.1 | 17 | — | — | Volatile writes and a compiler fence that wipe secrets (rustls's keys); x86 intrinsics. The link. |
<!-- ledger:shipped end -->

### Tests and fuzzing only

<!-- ledger:other begin -->
| Crate | Version | Where |
|---|---|---|
| `adler2` | 2.0.1 | tests |
| `arbitrary` | 1.5.0 | fuzz (proto), fuzz (store), fuzz (thumbnail), fuzz (toml) |
| `autocfg` | 1.5.1 | tests |
| `block-buffer` | 0.12.1 | tests |
| `byteorder-lite` | 0.1.0 | tests |
| `color_quant` | 1.1.0 | tests |
| `core_detect` | 1.0.0 | tests |
| `crc32fast` | 1.5.3 | tests |
| `crypto-common` | 0.2.2 | tests |
| `digest` | 0.11.3 | tests |
| `fdeflate` | 0.3.7 | tests |
| `flate2` | 1.1.10 | tests |
| `gif` | 0.14.2 | tests |
| `hybrid-array` | 0.4.15 | tests |
| `image` | 0.25.10 | tests |
| `image-webp` | 0.2.4 | tests |
| `jobserver` | 0.1.35 | fuzz (proto), fuzz (store), fuzz (thumbnail), fuzz (toml) |
| `libfuzzer-sys` | 0.4.13 | fuzz (proto), fuzz (store), fuzz (thumbnail), fuzz (toml) |
| `miniz_oxide` | 0.8.9 | tests |
| `miniz_oxide` | 0.9.1 | tests |
| `moxcms` | 0.8.1 | tests |
| `num-traits` | 0.2.19 | tests |
| `png` | 0.18.1 | tests |
| `proptest` | 1.12.0 | tests |
| `pxfm` | 0.1.30 | tests |
| `quick-error` | 2.0.1 | tests |
| `rand_xorshift` | 0.5.0 | tests |
| `regex-syntax` | 0.8.11 | tests |
| `serde_core` | 1.0.230 | fuzz (toml), tests |
| `serde_spanned` | 1.1.2 | fuzz (toml), tests |
| `sha2` | 0.11.1 | tests |
| `simd-adler32` | 0.3.10 | tests |
| `toml` | 1.1.8+spec-1.1.0 | fuzz (toml), tests |
| `toml_datetime` | 1.1.2+spec-1.1.0 | fuzz (toml), tests |
| `toml_parser` | 1.1.5+spec-1.1.0 | fuzz (toml), tests |
| `typenum` | 1.20.1 | tests |
| `unarray` | 0.1.4 | tests |
| `weezl` | 0.1.12 | tests |
| `winnow` | 1.0.4 | fuzz (toml), tests |
| `zune-core` | 0.5.3 | tests |
| `zune-jpeg` | 0.5.15 | tests |
<!-- ledger:other end -->

## Tools in the image

Built from source with `cargo install --locked` at exact versions (Dockerfile):

| Tool | Version | Why |
|---|---|---|
| Rust | 1.99.1 (rustup 1.29.2, checksum-pinned) | toolchain; `rust-toolchain.toml` |
| cargo-deny | 0.20.2 | advisories, licenses, sources, bans |
| cargo-mutants | 27.1.0 | mutation testing of checkers and regression tests (TS-5) |
| cargo-fuzz | 0.13.2 | fuzzing every decoder, on nightly-2026-10-15 only |

The matrix's applications (docs/conformance.md, "Application tier"), at the owner's versions. They
are tools the tests run, never linked or shipped; the image that holds them is built locally and
in CI and not published.

| Application | Version | From | License |
|---|---|---|---|
| Firefox | 156.0 | Mozilla's release tarball, checksum-pinned (Ubuntu's `firefox` package is a snap stub) | MPL-2.0 |
| Chrome for Testing | 155.0.8059.39 | Google's Chrome for Testing build, checksum-pinned (Ubuntu's Chromium is a snap) | BSD-3-Clause and others (Chromium's) |
| VS Code | 1.137.0 | Microsoft's tarball, checksum-pinned: the Electron application the owner uses | Microsoft's product license (use, not redistribution) |
| LibreOffice Writer | 26.2.6.3 | the apt snapshot, with its GTK 3 plugin and `python3-uno` | MPL-2.0 |
| xfce4-terminal | 1.1.5 | the apt snapshot | GPL-2.0-or-later |
| xfsettingsd (xfce4-settings) | 4.20.1, with libxfce4ui 4.20.2 | the apt snapshot: its clipboard manager, which jackstayd cannot run beside (`tests/xfsettingsd.rs`) | GPL-2.0-or-later |
