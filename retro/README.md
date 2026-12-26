# MoruMori-1 where there is no Rust

MS-DOS, Windows 95, old Unix machines: the engine is compiled to WebAssembly
and that is translated to plain C, so that any GCC or Clang can make a program
of it. Just for fun; it plays the same chess (`bench` gives the same number of
nodes), many times slower.

| Script | Makes |
|---|---|
| `dos.sh` | `MORUMORI.EXE` for MS-DOS: a 486 with an arithmetic unit or better, 80 MB of memory (with 64 it plays only by a swap file and may hardly move; with a file of one network 48 are enough, of two 64) |
| `windows.sh` | `MoruMori-1-win95.exe` for 32-bit Windows from 95 on: only `KERNEL32.DLL` |
| `cc.sh` | a program for any system with POSIX, big-endian ones too (`CC=...` for a cross compiler) |
| `translate.sh` | the C alone, for a compiler elsewhere; the others start it |

Each goes from this repository to one file with the network in it, in
`target/retro/`. They download nothing. You need Rust with
`rustup target add wasm32-wasip1`, the compiler named in the script, and

| Tool | For | Unpack it and name its folder in |
|---|---|---|
| [wabt](https://github.com/WebAssembly/wabt/releases) 1.0.39 (`wasm2c`, Apache License 2.0) | all | `WABT` |
| [DJGPP](https://github.com/andrewwutw/build-djgpp/releases) (GCC for DOS, GPL) | `dos.sh` | `DJGPP` |
| [CWSDPMI](https://www.delorie.com/pub/djgpp/current/v2misc/csdpmi7b.zip), a DOS extender (C. W. Sandmann, free to pass on) | `dos.sh` | `CWSDPMI` |

If one is missing, the script says so and stops.

`MORUMORI play` is a board to play on; without a word after it the program
speaks UCI. There is one thread, and the hash table has 16 MB, or as much of
that as there is room for, unless you say otherwise. `host.c` is all that
stands between the engine and the system, and `wasm-rt.h` the few definitions
that the translated C wants.

Tried so far, each with the full `bench` and its number the same as everywhere:

| System | On | Positions a second |
|---|---|---|
| FreeDOS | a virtual PC, with `play` and UCI typed in | 56,000 |
| ReactOS 0.4.16, a free Windows of the 2003 kind | a virtual Pentium III, the same | 127,000 |
| Windows programs under Wine | a PC | 66,000 to 125,000 |
| Linux on PowerPC and on the Motorola 68000 family, both big-endian | emulated processors | 16,000 to 23,000 |

An emulated 486 agrees at depth 3. Nobody has started it on a real Windows 95
or on an old machine yet; the program for Windows only calls functions that
95 has.
