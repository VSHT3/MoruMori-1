# Where MoruMori-1 runs

Every line below was really run, not only compiled, with the engine of 24
December 2026. The test is always the same: `bench` searches 24 positions, and
this engine has to look at exactly 1,389,273 positions on every system (version
0.3.1 at 1,213,486, version 0.3.2 at 1,132,896, version 0.3.3 at 1,276,886). One
wrong evaluation is usually enough to change that number. After it the engine has to
answer over UCI with two threads (in a browser with its only one).

"Positions a second" is for one thread. The machines are rented by the minute
and shared, so the same file can be nearly twice as fast an hour later. In an emulator
the number only says how fast the emulator is.

The sizes of the files are of that day too, with one network inside. Version 0.3.3 has
three, which makes every file about 23 MB larger. From 0.3.4 on, programs for 64-bit
Windows, macOS and Linux have three more for searches with several threads, another 42 MB;
those for Linux built with musl (`...-musl`) have them on x86-64 only. On a small computer
leave them out: `cargo build --release --no-default-features`.

## Build it on your own machine

On a normal computer you need [Rust](https://rustup.rs) 1.94 or newer and one
command, whatever the system:

```
cargo build --release
```

That makes a program for the processor in front of you. The systems below ran
as virtual machines on a cloud server, built there this way:

| System | Rust from | Positions a second | File |
|---|---|---|---|
| FreeBSD 15.2 | `pkg install rust` | 2,046,000 | 19.0 MB |
| OpenBSD 8.0 | `pkg_add rust` | 2,049,000 | 19.0 MB |
| NetBSD 11.1 | [rustup.rs](https://rustup.rs) [1] | 1,579,000 | 19.0 MB |
| DragonFly BSD 6.4 | `pkg install rust` | 1,631,000 | 19.0 MB |
| Solaris 11.4 | [rustup.rs](https://rustup.rs) [2], and `pkg install developer/gcc` | 1,559,000 | 19.2 MB |
| OmniOS r151060 | `pkg install ooce/developer/rust developer/gcc14` [3] | 1,911,000 | 19.1 MB |
| Haiku R1 beta 6 | `pkgman install rust_bin gcc` | 1,119,000 | 19.0 MB |

All seven on x86-64 with AVX2 or AVX-512.

[1] `pkg_add rust` gives Rust 1.96 made with an older LLVM, which stops with
"Cannot select" on some of our AVX2 code.

[2] Solaris has Rust 1.87, which is too old.

[3] It lies in `/opt/ooce/bin`; put that into your `PATH`.

## Linux

These files need nothing from the system but its kernel, so one file runs on
any distribution. They can be built on another kind of computer (we did it on
a Mac and on x86-64 Linux), because the linker comes with Rust. Put the target and processor from
the table into:

```
rustup target add TARGET
RUSTFLAGS="-C target-cpu=CPU -C target-feature=+crt-static -C linker=rust-lld" cargo build --release --target TARGET
```

The file is then `target/TARGET/release/MoruMori-1`.

| Processor | TARGET | CPU | How it was run | Positions a second | File |
|---|---|---|---|---|---|
| x86-64, any | `x86_64-unknown-linux-musl` | `x86-64` | cloud server; Core 2 in an emulator | 627,000 | 19.1 MB |
| x86-64 with SSE4.2 (from 2008) | `x86_64-unknown-linux-musl` | `x86-64-v2` | cloud server; Nehalem in an emulator | 760,000 | 19.1 MB |
| x86-64 with AVX2 (from 2013) | `x86_64-unknown-linux-musl` | `x86-64-v3` | cloud server; Haswell in an emulator | 2,011,000 | 19.2 MB |
| 32-bit x86 with SSE2 (Pentium 4) | `i686-unknown-linux-musl` | `pentium4` | cloud server; Atom N270 in an emulator | 484,000 | 19.1 MB |
| 32-bit x86, any (Pentium) | `i586-unknown-linux-musl` | `pentium` | cloud server; Pentium in an emulator | 116,000 | 19.1 MB |
| ARM64 | `aarch64-unknown-linux-musl` | `generic` | cloud server | 1,042,000 | 19.1 MB |
| ARMv7 with NEON (Raspberry Pi 2) | `armv7-unknown-linux-musleabihf` | `cortex-a7` [1] | emulator | 42,000 | 19.1 MB |
| ARMv6 (first Raspberry Pi) | `arm-unknown-linux-musleabihf` | `arm1176jzf-s` | emulator | 38,000 | 19.2 MB |
| RISC-V 64 | `riscv64gc-unknown-linux-musl` | `generic-rv64` | emulator | 58,000 | 20.1 MB |
| PowerPC 64 little-endian (POWER8) | `powerpc64le-unknown-linux-musl` | `pwr8` | emulator | 46,000 | 19.2 MB |
| PowerPC 64 big-endian (970, the G5) | `powerpc64-unknown-linux-musl` | `970` | emulator | 40,000 | 19.2 MB |
| s390x (IBM mainframes, big-endian) | `s390x-unknown-linux-gnu` | `z13` [2] | emulator | 26,000 | 20.1 MB |
| LoongArch 64 | `loongarch64-unknown-linux-musl` | `generic-la64` | emulator | 42,000 | 20.3 MB |
| SPARC 64 (big-endian) | `sparc64-unknown-linux-gnu` | `v9` [3] | emulator | 38,000 | 20.2 MB |

[1] Write `-C target-feature=+crt-static,+neon` for this one. A Raspberry Pi
with a 64-bit system is better off with the ARM64 file.

[2] Needs a C compiler for that machine: `sudo apt install gcc-s390x-linux-gnu`,
and `-C linker=s390x-linux-gnu-gcc`.

[3] The same with `gcc-sparc64-linux-gnu`. Use QEMU 10 or newer: version 8.2,
which Ubuntu 24.04 has, gets some calculations for this processor wrong.

The emulator is QEMU (`qemu-user`): put its program in front, as in
`qemu-riscv64 ./MoruMori-1 bench`.

## Windows

```
rustup target add TARGET
set RUSTFLAGS=-C target-cpu=CPU -C target-feature=+crt-static
cargo build --release --target TARGET
```

| Processor | TARGET | CPU | How it was run | Positions a second | File |
|---|---|---|---|---|---|
| x86-64 with AVX2 (from 2013) | `x86_64-pc-windows-msvc` | `x86-64-v3` | Windows Server 2022, cloud | 1,227,000 | 18.8 MB |
| x86-64, any | `x86_64-pc-windows-msvc` | `x86-64` | Windows Server 2022, cloud | 879,000 | 18.8 MB |
| 32-bit x86 with SSE2 (Pentium 4) | `i686-pc-windows-msvc` | `pentium4` | Windows Server 2022, cloud | 782,000 | 18.8 MB |
| ARM64 | `aarch64-pc-windows-msvc` | `generic` | Windows 11, cloud | 955,000 | 18.7 MB |

Windows 10 or newer.

## macOS

```
rustup target add aarch64-apple-darwin x86_64-apple-darwin
sh scripts/universal.sh
```

makes one file, `target/universal/MoruMori-1`, with three programs in it: for
Apple's processors, for Intel's from 2013 on and for older ones. macOS picks the
right one. The networks are in it three times. With one network it was 57.1 MB, with the
three of 0.3.3 about 127 MB, and with the second three of 0.3.4 it is 253 MB.

| Processor | How it was run | Positions a second |
|---|---|---|
| Apple's (ARM64) | macOS 15, cloud | 1,711,000 |
| Intel with AVX2 | macOS 15 on an Intel Mac, cloud | 430,000 |
| Intel, any | the same Intel Mac | 365,000 |
| Intel, any | Rosetta on an Apple Mac | 607,000 |

## Android

The file for ARM64 Linux runs on Android too: the chess app only has to be able
to load an engine of its own. A release brings it as a ZIP of its own. It was
run on emulated phones on an Apple Mac, there also on one that manages its
memory in pages of 16 KB, as new phones may.

| Android | Pages | How it was run | Positions a second |
|---|---|---|---|
| 14 | 4 KB | its shell; whole games in DroidFish 1.90 | 1,125,000 |
| 15 | 16 KB | its shell | 723,000 |

## In a web browser

`web/build.sh` makes a page to play on (see [using.md](using.md)). The engine is
WebAssembly there and thinks on one thread; it is 0.4 MB, its three
networks together 26 MB packed.

| Browser | How it was run | Positions a second |
|---|---|---|
| Chrome 159 | Linux on x86-64, cloud | 931,000 |
| Firefox 162 | Linux on x86-64, cloud | 847,000 |
| Safari 27.2 | macOS 15 on an Apple Mac, cloud | 495,000 |

On 26 December the page was tried again in Chrome, without a window, with a file of one
network and with trial files of two and of three. The search
from the starting position and from an ending with 10 men gave the same depth, score,
moves and number of positions as the program outside the browser.

## Without threads, files or an operating system

One way for all of them: `cfg(single)`, which `build.rs` sets, takes the threads
out, and `src/single.rs` says in its head the few things that a host brings
itself. The feature `net-apart` leaves the network out of the program where the
host hands it over. Each host has its folder with a README and its scripts:

| Host | Folder | Clock | Heard while it thinks | Network |
|---|---|---|---|---|
| Web page | `web/` | the usual one | nothing | handed over |
| MS-DOS, Windows from 95 on, old Unix: the engine as C | `retro/` | the usual one | `stop`, `ponderhit` | handed over |
| PlayStation Portable, Nintendo 3DS | `consoles/` | its own | a button | read into its place |
| A PC or ARM64 computer straight from a stick (UEFI) | `boot/` | its own | nothing | in the program |

The app for iPhone, iPad and other Apple systems (`apple/`) has threads and
files. There the engine is a library (`src/library.rs`) that takes and gives the
lines of UCI.

## What does not run

- 32-bit PowerPC, ARMv5 and MIPS: the engine counts and shares its hash table
  with 64-bit atomic numbers, which these processors do not have. On one thread
  (`--features single`) it needs none, but nobody has run that there; the
  engine as C runs on PowerPC (`retro/`).
- Windows 7 and older, and what copies them: Rust's own library needs
  Windows 10. The engine as C asks for less (`retro/`).
- Redox: a program for it can be made, but in the virtual machine we saw no
  output from it, so we do not know.

## Run the whole table again

The workflow [anywhere.yml](../.github/workflows/anywhere.yml) builds and runs
every line and prints the table at the end. It is started by hand, on GitHub's
page or with `gh workflow run anywhere.yml`. To check one program on a system
of your own:

```
sh scripts/anywhere.sh 'my computer' target/release/MoruMori-1
```

If yours is not in the list, we would like to hear of it.
