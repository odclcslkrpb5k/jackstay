# Dependencies

Every dependency is a review finding until it is justified here (TC-7). Versions are exact (`=`)
and `Cargo.lock` is committed; builds run `--locked`.

| Crate | Version | Used by | Why | Alternatives rejected |
|---|---|---|---|---|
| `libfuzzer-sys` | 0.4.13 | the fuzz crates only (`crates/*/fuzz`) | libFuzzer for cargo-fuzz (TS-16); its bundled libFuzzer is NCSA, allowed for this crate alone in `deny.toml` | `afl` (needs an instrumenting toolchain outside cargo); `honggfuzz` (less maintained bindings) |
| `x11rb` | 0.14.0 | `jackstay-x11-clip`; `jackstay-x11-input`; `jackstayd` (tests: who owns a selection; the input tests' mouse and keyboard, feature `xtest`; the cursor shown, `xfixes`; the screen saver's state, `screensaver`); `jackstay-ui` (tests: the screen's pixels) | The X protocol in pure Rust (`RustConnection`, no libxcb): the clipboard path has no C (plan §4.3). Features `xfixes` and `res` (X-Resource, for an owner's process), and for input `xinput`, `xtest`, `randr`, `xkb` and `dpms` (to wake a secondary's displays): code generated into the same crate, no new ones | `xcb` crate (FFI to libxcb); `x11` (Xlib FFI) |
| `rustix` | 1.1.6 | `jackstay-x11-clip`, `jackstayd`, `jackstay-thumbnail`, `jackstay-net` | `poll` for the daemon's loop, `flock` for the instance lock, `SO_PEERCRED` on the control socket, `O_NOFOLLOW`, `getuid`, `memfd_create` for an image handed to the thumbnail helper, and the helper's confinement (`setrlimit`, `no_new_privs`, not dumpable; feature `thread`), and the link's boot and monotonic clocks, whose drift shows a resume from suspend (feature `time`); already in the tree through `x11rb`, at the same version. 1.1.6 for RUSTSEC-2026-0486 (2026-11-12: unsound xattr functions, which nothing here calls) | `libc` (unsafe FFI in our code); `mio` (more than a poll) |
| `sha2` | 0.11.1 | `jackstay-store`, `jackstay-clip` | Names each history blob by the SHA-256 of its bytes, so equal content is stored once and a blob can be checked against its name (docs/daemon.md, "Storage"); and names each entry across machines by a digest of its targets' hashes (docs/sharing.md, "Shape"). RustCrypto, pure Rust, no default features; brings `digest`, `block-buffer`, `crypto-common`, `hybrid-array`, `typenum`, `cpufeatures` (`cpuid` through `core::arch`, no libc on x86-64) and `cfg-if`, all RustCrypto's or long-standing | `ring` (C and assembly; it arrived later with the link's TLS, but the store needs only a hash); a hand-written SHA-256 (unreviewed crypto); a non-cryptographic hash (a chosen collision would let one copy's blob stand for another's) |
| `toml` | 1.1.8 | `jackstayd` | Reads `config.toml` into a table; features `std`, `parse`, `serde` (for `serde_core`'s traits, no derive macros); brings `toml_parser`, `winnow`, `toml_datetime`, `serde_spanned`, `serde_core` | `serde` with derive (proc macros in the build for five keys); a hand-written parser (a second TOML dialect for users to learn) |
| `quinn` | 0.11.12 | `jackstay-net` | QUIC for the link (plan §4.3, docs/link.md): one UDP port, a stream per purpose with priorities, keep-alive and idle timeout, stateless reset, address validation (`retry`). Features `runtime-tokio` and `rustls-ring` only. With `quinn-udp`, `bytes`, `slab`, `lru-slab`, `rustc-hash`, `tinyvec`, `thiserror`, `tracing`, `rand` and its parts, `getrandom` | TCP with TLS (one stream: a clipboard transfer would hold up keypresses); `s2n-quic` (aws-lc, larger); `quiche` (C++ BoringSSL) |
| `quinn-proto` | 0.11.19 | `jackstay-net` | quinn's protocol core, named directly for `HashedConnectionIdGenerator::from_key`: connection IDs derived from the identity, so a restarted daemon recognises and resets its old sessions; already in the graph through `quinn` | quinn's random default (a restarted peer waits out the idle timeout) |
| `rustls` | 0.23.46 | `jackstay-net` | TLS 1.3 for QUIC, with RFC 7250 raw public keys on both ends and a verifier of our own (measured in `spikes/link-probe`). Features `ring`, `std`; no TLS 1.2, no aws-lc. Brings `rustls-pki-types`, `rustls-webpki` (ISC), `untrusted` (ISC), `subtle` (BSD-3-Clause), `zeroize`, `once_cell` | OpenSSL bindings (C, and no raw public keys in the Rust bindings); aws-lc-rs as provider (a CMake build of a large C library) |
| `ring` | 0.17.14 | `jackstay-net` | The TLS provider; also Ed25519 key generation, HKDF for the derived keys, SHA-256 for pairing, and randomness. ISC and Apache-2.0, allowed for this crate alone in `deny.toml`. C and assembly, built by the container's compiler: the one C dependency the link brings, used by most of the Rust TLS ecosystem | aws-lc-rs (larger C, CMake); RustCrypto for each primitive (several crates, and rustls's provider for it is third-party) |
| `tokio` | 1.54.1 | `jackstay-net` | quinn's runtime: one current-thread runtime on the link thread. Features `rt`, `net`, `time`, `sync`, `macros`; brings `mio`, `socket2`, `pin-project-lite`, `tokio-macros` | `async-std`/`smol` runtimes (quinn supports them less closely); hand-driving `quinn-proto` (a runtime of our own) |
| `socket2` | 0.6.5 | `jackstay-net` | The link's UDP socket with `IPV6_V6ONLY` off, so one socket serves IPv4 and IPv6 whatever `net.ipv6.bindv6only` says (quinn's server constructor leaves it to the sysctl); already in the graph through `quinn-udp` and `tokio` | `rustix` sockets (no `UdpSocket` conversion for quinn) |
| `signal-hook` | 0.4.5 | `jackstayd` | Turns `SIGTERM`/`SIGINT` into a byte on a pipe the loop polls, so stopping needs no `unsafe` of ours; no default features; brings `signal-hook-registry` and `libc` | `rustix` signals (installing a handler is `unsafe`); `ctrlc` (SIGINT only, a thread) |
| `gtk` | 0.19.0 | `jackstay-ui` | GTK 3, Xfce's toolkit, for the popup, tray menu and settings (plan §4.3, owner's choice of gtk3-rs). Feature `v3_24`. Brings the gtk-rs family at 0.22 (`glib`, `gio`, `gdk`, `gdk-pixbuf`, `cairo-rs`, `pango`, `atk`, their `-sys` crates and macros), `futures-*` through `glib`'s defaults, and at build time `system-deps` (with `toml`, `cfg-expr`, `target-lexicon`, `version-compare`, `heck`), `proc-macro-crate`, `syn` and `rustc_version`. `unicode-ident` and `target-lexicon` are allowed their licenses in `deny.toml`, build-time only. Single maintainer since its 2024 revival (plan §4.3): pinned, and the UI can be rewritten in C + GTK 3 behind the same socket without touching the daemon | C + GTK 3 (two languages, the protocol's types written twice); GTK 4 (its X11 backend is deprecated; Xfce is GTK 3); egui, iced, slint (foreign on Xfce, no tray) |
| `image` | 0.25.10 | `jackstay-thumbnail`; `jackstayd` (tests: images to copy) | Decodes clipboard images for thumbnails (docs/daemon.md, "Thumbnails"), in pure Rust, only in the confined helper. No default features (no `rayon`, no AVIF's C, no EXR, TIFF or the other formats); features `png`, `jpeg`, `webp`, `gif`, `bmp`, which bring `png` (with `fdeflate`, `flate2`, `miniz_oxide` in two versions, `crc32fast`, `adler2`, `simd-adler32`), `zune-jpeg` and `zune-core`, `image-webp`, `gif` with `weezl` and `color_quant`, `moxcms` and `pxfm` (colour management), `bytemuck`, `byteorder-lite`, `num-traits`, `quick-error`. Its decoders hold `unsafe` (SIMD, `bytemuck`): that is why they run only in a process that has confined itself first, and why the daemon trusts nothing back but a checked encoding | gdk-pixbuf (C, its loaders a long CVE history, and plan §4.3 rules it out); `zune-image` (younger, less used); a decoder per format by hand |
| `seccompiler` | 0.5.0 | `jackstay-thumbnail` | Builds and installs the thumbnail helper's seccomp filter (docs/daemon.md, "Thumbnails"): an allowlist of system calls with argument checks, so a decoder exploit cannot reach files, processes or sockets. rust-vmm's, used by Firecracker; no default features (no JSON frontend); brings only `libc`. Its `unsafe` (the `seccomp` call) stays in it, so ours stays forbidden | `libseccomp` (C, FFI); Landlock (filesystem only: signals and descriptors stay open, and needs a 6.x ABI for the rest); writing the BPF by hand (`unsafe` in our code) |
| `libc` | 0.2.191 | `jackstay-thumbnail` | System call numbers for the seccomp allowlist (`SYS_*`); already in the tree through `signal-hook` and `seccompiler`, at the same version | hard-coded numbers (wrong on another architecture, unreviewable) |
| `proptest` | 1.12.0 | tests only | Property tests for every decoder (TS-16): round trips, prefixes, arbitrary bytes | `quickcheck` (no shrinking strategies as composable); hand-rolled generators |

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
| `adler2` | 2.0.1 | 0 | — | — | â |
| `atk` | 0.19.0 | 524 | — | — | Bindings to ATK (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `atk-sys` | 0.19.0 | 198 | build script | links `atk-1.0` | FFI declarations for ATK; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `autocfg` | 1.5.1 | 0 | — | — | â |
| `bitflags` | 2.13.2 | 2 | — | — | 2 sites in optional impls for other crates (bytemuck and the like), whose features are off. |
| `block-buffer` | 0.12.1 | 21 | — | — | Block buffering with unchecked conversions, for sha2. Slice 2. |
| `bytemuck` | 1.25.2 | 332 | — | — | Casts between plain-data types, for image's buffers. Only in the confined helper; slice 4. |
| `byteorder-lite` | 0.1.0 | 0 | — | — | â |
| `bytes` | 1.12.1 | 138 | — | — | Reference-counted buffer internals (raw pointers, vtables), for quinn. The link. |
| `cairo-rs` | 0.22.9 | 592 | — | — | Bindings to cairo (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `cairo-sys-rs` | 0.22.9 | 9 | build script | — | FFI declarations for cairo; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `cc` | 1.10.0 | 34 | — | builds C or assembly | Build tool: runs the C compiler for ring's C and assembly. Its own `.c` file is a probe it preprocesses to tell compilers apart; its sites are job tokens and pipes. Build time only. |
| `cfg-expr` | 0.20.10 | 0 | — | — | â |
| `cfg-if` | 1.0.5 | 0 | — | — | â |
| `cfg_aliases` | 0.2.2 | 0 | — | — | â |
| `chacha20` | 0.10.2 | 66 | — | — | SIMD backends (SSE2, AVX2, AVX-512) chosen at run time with cpufeatures: the generator of `rand`, which quinn-proto takes with its default features. The link. |
| `color_quant` | 1.1.0 | 0 | — | — | â |
| `cpufeatures` | 0.3.1 | 11 | — | — | `cpuid` through `core::arch`, no libc on x86-64: sha2's and chacha20's choice of backend. |
| `crc32fast` | 1.5.3 | 15 | build script | — | PCLMULQDQ SIMD chosen at run time; its build script probes rustc's version. PNG's checksums in the confined helper; slice 4. |
| `crypto-common` | 0.2.2 | 0 | — | — | â |
| `digest` | 0.11.3 | 0 | — | — | â |
| `equivalent` | 1.0.3 | 0 | — | — | â |
| `errno` | 0.3.14 | 12 | — | — | Reads errno through libc; the other platforms' code is compiled out. Through signal-hook's tree. |
| `fdeflate` | 0.3.7 | 0 | — | — | â |
| `field-offset` | 0.3.6 | 18 | build script | — | Field offsets by pointer arithmetic, for gtk-rs subclassing; its build script probes rustc's version. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `find-msvc-tools` | 0.1.15 | 55 | — | — | Windows COM and registry code, compiled out on Linux. Build time, through cc. |
| `flate2` | 1.1.10 | 36 | — | — | Its sites are in the zlib C backend (`ffi/c.rs`), compiled only with a C-zlib feature, off: png takes its `rust_backend` (miniz_oxide); and buffer handling in `mem.rs`. Only in the confined helper; slice 4. |
| `futures-channel` | 0.3.34 | 22 | — | — | Lock-free queue internals. Brought by glib's defaults; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `futures-core` | 0.3.34 | 5 | — | — | Atomic waker internals. Brought by glib's defaults; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `futures-executor` | 0.3.34 | 9 | — | — | Unpark mutex of its executor. Brought by glib's defaults; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `futures-io` | 0.3.34 | 0 | — | — | â |
| `futures-macro` | 0.3.34 | 2 | proc macro | — | Proc macro: `select!` and `join!`, one site each in generated code. Build time, through glib; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `futures-task` | 0.3.34 | 64 | — | — | Type-erased futures and wakers (vtables). Brought by glib's defaults; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `futures-util` | 0.3.34 | 136 | — | — | Locks, pinning and unordered-stream internals. Brought by glib's defaults; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gdk` | 0.19.0 | 1034 | — | — | Bindings to GDK 3 (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gdk-pixbuf` | 0.22.0 | 196 | — | — | Bindings to gdk-pixbuf (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) Jackstay hands it no image bytes from the clipboard (docs/ui.md). |
| `gdk-pixbuf-sys` | 0.22.9 | 33 | build script | — | FFI declarations for gdk-pixbuf; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gdk-sys` | 0.19.0 | 43 | build script | links `gdk-3` | FFI declarations for GDK 3; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gethostname` | 1.1.0 | 2 | — | — | 2 sites: Windows API calls, compiled out on Linux (rustix there). For X authority, through x11rb. |
| `getrandom` | 0.2.17 | 56 | — | — | The getrandom system call through libc, and RDRAND; through ring. The link. |
| `getrandom` | 0.4.3 | 109 | build script | — | The getrandom system call through rustix-style raw calls or libc, and RDRAND; its build script sets cfgs. Through rand. The link. |
| `gif` | 0.14.2 | 0 | — | — | â |
| `gio` | 0.22.10 | 3902 | — | — | Bindings to GIO (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) Also the tray's D-Bus. |
| `gio-sys` | 0.22.9 | 773 | build script | — | FFI declarations for GIO; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `glib` | 0.22.10 | 2833 | — | — | Bindings to GLib and GObject (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) `translate.rs` and `object.rs` hold most: conversions across the C boundary. |
| `glib-macros` | 0.22.9 | 72 | proc macro | — | Proc macro: gtk-rs derives (boxed, enums, properties); the `unsafe` is in code it generates for GObject. Build time; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `glib-sys` | 0.22.9 | 122 | build script | — | FFI declarations for GLib; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gobject-sys` | 0.22.9 | 81 | build script | — | FFI declarations for GObject; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gtk` | 0.19.0 | 9875 | build script | — | Bindings to GTK 3 (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) Its build script only checks the GTK version feature. |
| `gtk-sys` | 0.19.0 | 1370 | build script | links `gtk-3` | FFI declarations for GTK 3; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `gtk3-macros` | 0.19.0 | 1 | proc macro | — | Proc macro: GTK composite templates; one site in generated code. Build time; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `hashbrown` | 0.17.1 | 454 | — | — | Raw hash table internals (SIMD group probing), behind indexmap. |
| `heck` | 0.5.0 | 0 | — | — | â |
| `hybrid-array` | 0.4.15 | 37 | — | — | Array transmutes for type-level sizes, for sha2. Slice 2. |
| `image` | 0.25.10 | 6 | — | — | A few unchecked buffer views. Only in the confined thumbnail helper (docs/daemon.md, "Thumbnails"); slice 4. |
| `image-webp` | 0.2.4 | 0 | — | — | â |
| `indexmap` | 2.14.2 | 12 | — | — | Unchecked slice views of its entries, for toml (and gtk-rs's build-time tooling). |
| `libc` | 0.2.191 | 799 | build script | — | FFI declarations of the C library, most for other platforms; its build script sets cfgs. Brought by signal-hook, seccompiler, mio, socket2, quinn-udp and getrandom; the thumbnail helper reads its `SYS_*` numbers. |
| `linux-raw-sys` | 0.12.1 | 6930 | — | — | Generated Linux kernel types and constants (unions, raw pointers in structs); no code to run. Through rustix. |
| `lru-slab` | 0.1.3 | 2 | — | — | 2 unchecked indexings, for quinn. The link. |
| `memchr` | 2.8.3 | 333 | — | — | SIMD (SSE2, AVX2) byte searches chosen at run time; through winnow and others. |
| `memoffset` | 0.9.1 | 6 | build script | — | Field offsets by pointer arithmetic (through field-offset); its build script probes rustc's version. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `miniz_oxide` | 0.8.9 | 0 | — | — | â |
| `miniz_oxide` | 0.9.1 | 0 | — | — | â |
| `mio` | 1.2.4 | 153 | — | — | epoll, eventfd and pipes through libc, for tokio; its Windows code (most of the count) is compiled out on Linux. The link. |
| `moxcms` | 0.8.1 | 344 | — | — | SIMD colour-management kernels (AVX, NEON) chosen at run time, through image. Only in the confined helper; slice 4. |
| `num-traits` | 0.2.19 | 1 | build script | — | One site (a float cast); its build script probes rustc's version. Through image, in the confined helper. |
| `once_cell` | 1.21.4 | 47 | — | — | One-time initialisation with atomics and `UnsafeCell`; through rustls and others. |
| `pango` | 0.22.9 | 647 | — | — | Bindings to Pango (C): FFI calls, most generated (`src/auto`). jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `pango-sys` | 0.22.9 | 57 | build script | — | FFI declarations for Pango; its build script finds the library with pkg-config (`system-deps`) and compiles nothing. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `pin-project-lite` | 0.2.19 | 12 | — | — | Pin projections in the code its macros expand; tokio and futures. |
| `pkg-config` | 0.3.34 | 0 | — | — | â |
| `png` | 0.18.1 | 0 | — | — | â |
| `proc-macro-crate` | 3.5.0 | 0 | — | — | â |
| `proc-macro2` | 1.0.107 | 6 | build script | — | 6 sites, none FFI; its build script probes the compiler. Build time: every proc macro. |
| `pxfm` | 0.1.30 | 224 | — | — | Math routines (unchecked indexing, FMA intrinsics) behind moxcms. Only in the confined helper; slice 4. |
| `quick-error` | 2.0.1 | 0 | — | — | â |
| `quinn` | 0.11.12 | 5 | build script | — | Its 5 sites are in `src/tests.rs`, compiled only for its own tests (`#[cfg(test)]`); its build script sets cfgs. The link (owner: kept). |
| `quinn-proto` | 0.11.19 | 5 | — | — | 2 sites in the send buffer and varint code, 1 in an attribute-free spot of `lib.rs`; QUIC's state machine. The link (owner: kept). |
| `quinn-udp` | 0.5.16 | 69 | build script | — | `sendmsg`/`recvmsg` with control messages (GSO, ECN, packet info) through libc; its Windows code is compiled out; its build script sets cfgs. The link. |
| `quote` | 1.0.47 | 0 | build script | — | No `unsafe` counted; its build script probes the compiler. Build time: every proc macro. |
| `rand` | 0.10.3 | 16 | — | — | Thread-local generator and a few unchecked conversions; quinn-proto's randomness besides ring's. The link. |
| `rand_core` | 0.10.1 | 0 | — | — | â |
| `rand_pcg` | 0.10.2 | 0 | — | — | â |
| `ring` | 0.17.14 | 228 | build script | builds C or assembly, links `ring_core_0_17_14_` | C and assembly from BoringSSL for the cryptographic primitives, compiled by its build script with `cc`; the Rust side calls them (`links` names its own symbols' prefix). The link's crypto and the pairing's; owner: kept, the one C dependency. |
| `rustc-hash` | 2.1.3 | 0 | — | — | â |
| `rustc_version` | 0.4.1 | 0 | — | — | â |
| `rustix` | 1.1.6 | 1605 | build script | — | Raw system calls: inline assembly in its `linux_raw` backend (the `libc` backend is compiled out on Linux), pointer arguments; its build script picks the backend from Cargo's target variables. Reviewed upstream and kept by the family (Mainsheet's ledger lists it). Ours: poll, flock, SO_PEERCRED, memfd, rlimits, prctl, clocks; and x11rb's socket. |
| `rustls` | 0.23.46 | 0 | build script | — | No `unsafe` counted (it forbids it); its build script only sets cfgs. TLS 1.3 for the link (owner: kept). |
| `rustls-pki-types` | 1.15.1 | 1 | — | — | One unchecked string conversion for a server name already checked as ASCII. The link. |
| `rustls-webpki` | 0.103.16 | 0 | — | — | â |
| `seccompiler` | 0.5.0 | 4 | — | — | The `seccomp` system call that installs the thumbnail helper's filter (2 sites), and 2 in its condition encoding. Stays with the helper until it links no third-party code (docs/family.md). |
| `semver` | 1.0.28 | 47 | — | — | A packed identifier representation with raw pointers. Build time, through rustc_version (gtk-rs's build scripts). |
| `serde_core` | 1.0.230 | 2 | build script | — | 2 sites; its build script probes rustc's version. toml's traits. |
| `serde_spanned` | 1.1.2 | 0 | — | — | â |
| `sha2` | 0.11.1 | 39 | — | — | SHA-NI and AVX2 backends chosen at run time with cpufeatures; history blob names and entry digests. Slice 2 replaces it with our own. |
| `shlex` | 2.0.1 | 6 | — | — | Unchecked UTF-8 in its quoting. Build time, through cc. |
| `signal-hook` | 0.4.5 | 43 | build script | builds C or assembly | Registers SIGTERM and SIGINT and writes to a pipe from the handler (`low_level/pipe.rs`). Its build script compiles `extract.c` only with the feature `extended-siginfo-raw`, which is off (it has no features on); the C file is otherwise unused. Stays: rustix 1.1.6 has no safe path to signals (docs/family.md). |
| `signal-hook-registry` | 1.4.8 | 35 | — | — | Installs the process's signal handlers (`sigaction`) and a half-lock to run them. Through signal-hook. |
| `simd-adler32` | 0.3.10 | 36 | — | — | SIMD (SSE2 to AVX-512) Adler-32 chosen at run time. PNG in the confined helper; slice 4. |
| `slab` | 0.4.12 | 6 | — | — | Unchecked indexing in its storage, for quinn and tokio. The link. |
| `smallvec` | 1.16.4 | 80 | — | — | Inline-buffer vector internals (raw pointers, `MaybeUninit`); through gtk-rs and quinn's tree. |
| `socket2` | 0.6.5 | 230 | — | — | Socket options and conversions through libc (the link's dual-stack UDP socket); its Windows code is compiled out. |
| `subtle` | 2.6.1 | 2 | — | — | An optimisation barrier (`read_volatile`) for constant-time choices in rustls. The link. |
| `syn` | 3.0.9 | 77 | — | — | Unchecked buffer cursors in its token parser. Build time: every proc macro. |
| `system-deps` | 9.0.1 | 0 | build script | — | Build time: its build script reads Cargo metadata, and it runs pkg-config for the gtk-rs `-sys` crates. jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `target-lexicon` | 0.13.5 | 0 | build script | — | Build time: its build script writes the host's target triple. Through system-deps; jackstay-ui only; goes with slice 5 (paranoid-ui) |
| `thiserror` | 2.0.21 | 0 | build script | — | No `unsafe` counted; its build script probes rustc's version. Error derives for quinn. |
| `thiserror-impl` | 2.0.21 | 0 | proc macro | — | Proc macro behind `thiserror`; one site, in generated code. Build time; the link. |
| `tinyvec` | 1.13.3 | 0 | — | — | â |
| `tokio` | 1.54.1 | 1066 | — | — | The link's runtime (owner: kept): intrusive lists, task and timer cells, I/O registration. One current-thread runtime on the link thread; features `rt`, `net`, `time`, `sync`, `macros`. |
| `tokio-macros` | 2.7.2 | 0 | proc macro | — | Proc macro: tokio's `#[tokio::main]`-style attributes; no `unsafe` counted. Build time; the link. |
| `toml` | 1.1.8+spec-1.1.0 | 0 | — | — | â |
| `toml_datetime` | 1.1.2+spec-1.1.0 | 0 | — | — | â |
| `toml_edit` | 0.25.17+spec-1.1.0 | 0 | — | — | â |
| `toml_parser` | 1.1.5+spec-1.1.0 | 51 | — | — | Unchecked string slicing in its lexer and decoder, at boundaries it checked first. Reads config.toml; slice 3 replaces it at run time. |
| `tracing` | 0.1.44 | 7 | — | — | Dispatcher plumbing for quinn's log events; Jackstay installs no subscriber, so they go nowhere. The link. |
| `tracing-core` | 0.1.36 | 28 | — | — | Global dispatcher and spin locks behind `tracing`. The link. |
| `typenum` | 1.20.1 | 0 | — | — | â |
| `unicode-ident` | 1.0.27 | 2 | — | — | 2 sites of unchecked table indexing. Build time, through proc-macro2. |
| `untrusted` | 0.9.0 | 0 | — | — | â |
| `version-compare` | 0.2.1 | 0 | — | — | â |
| `weezl` | 0.1.12 | 0 | — | — | â |
| `winnow` | 1.0.4 | 44 | — | — | Unchecked slicing in its stream implementations, for toml_parser. Slice 3. |
| `x11rb` | 0.14.0 | 66 | — | — | Its sites are the libxcb binding (`xcb_ffi`), compiled only with `allow-unsafe-code`, which is off: Jackstay uses `RustConnection`, safe, over rustix's socket. Kept by the family. |
| `x11rb-protocol` | 0.14.0 | 0 | — | — | â |
| `zeroize` | 1.9.1 | 17 | — | — | Volatile writes and a compiler fence that wipe secrets (rustls's keys); x86 intrinsics. The link. |
| `zune-core` | 0.5.3 | 0 | — | — | â |
| `zune-jpeg` | 0.5.15 | 79 | — | — | SIMD (AVX2, NEON) IDCT and colour conversion chosen at run time. Only in the confined helper; slice 4 compares paranoid-jpeg. |
<!-- ledger:shipped end -->

### Tests and fuzzing only

<!-- ledger:other begin -->
| Crate | Version | Where |
|---|---|---|
| `arbitrary` | 1.5.0 | fuzz (proto), fuzz (store), fuzz (thumbnail) |
| `core_detect` | 1.0.0 | tests |
| `jobserver` | 0.1.35 | fuzz (proto), fuzz (store), fuzz (thumbnail) |
| `libfuzzer-sys` | 0.4.13 | fuzz (proto), fuzz (store), fuzz (thumbnail) |
| `proptest` | 1.12.0 | tests |
| `rand_xorshift` | 0.5.0 | tests |
| `regex-syntax` | 0.8.11 | tests |
| `unarray` | 0.1.4 | tests |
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
