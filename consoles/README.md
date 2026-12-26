# MoruMori-1 on game consoles

Just for fun: the whole engine, with its network, on two old handhelds. You
play on a board on the screen with the console's own buttons, or with the
stylus on the 3DS. The moves and the rules come from the engine itself.

| | builds with | file to start |
|---|---|---|
| PlayStation Portable | `psp/build.sh` | `out/psp/MoruMori-1/EBOOT.PBP` |
| Nintendo 3DS | `3ds/build.sh` | `out/3ds/MoruMori-1.3dsx` |

Each script says at its top what it needs. The files are homebrew: they start
on a console that has been opened for it, or in an emulator (PPSSPP, Azahar).

- **PSP**: copy the folder `MoruMori-1` to `PSP/GAME/` on the memory stick.
  Since 0.3.2 the engine has two networks of 18 MB, one for full boards and one
  for emptier ones. By our count a PSP-2000 or later has the room for both. The
  first model leaves 24 MB to a program and lends another 4: enough for one. Build
  for it with a file that holds one (`MORUMORI_BUNDLE`), such as that of 0.3.1:
  `git show v0.3.1:nets/MoruMori-1.nnue > one.nnue`. It looks at about 2,700
  positions a second.
- **3DS**: copy the file to `3ds/` on the SD card. By our count every model has the
  room for both networks. About 2,400 positions a second in the emulator, which does not tell
  the faster New 3DS from the old one.

Tried in the emulators only and with one network, on both models of each: a game by the buttons,
taking a move back, and `Bench` 6 with the 36348 positions it had everywhere
(in version 0.3.1 they are 31640, in 0.3.2 28224, and 34478 if it is built with the
one network of 0.3.1).
Nobody has started either file on a real console yet, and the stylus has not
been tried.

In the menu you choose your colour and how long the engine may think. While it
thinks, the cancel button makes it move at once. `Bench` counts the positions
of a fixed search: the number has to be the same as from `MoruMori-1 bench` on
a PC with the same depth.

`desk/` is the same board without a console, to try a change in seconds: it
reads button names and writes pictures.

```
RUSTFLAGS="-C target-cpu=x86-64" MORUMORI_BUNDLE=../nets/MoruMori-1.nnue cargo run --release
```

The PSP has no C library to take a logarithm from, so `src/maths.rs` has our own.
`cargo test --release maths` in the main folder compares it with your computer's.
