# MoruMori-1 without an operating system

A computer that starts from this USB stick runs nothing but the engine: the
firmware (UEFI) loads it, it draws a board, takes your moves and plays. The
hard disk is never touched. Pull the stick out and restart, and everything is
as it was.

![A game in the middle](board.png)

## Build it

```
rustup component add rust-src # once: the source of Rust's own library
boot/make_image.sh            # into target/boot; needs Rust and Python 3
```

makes the folder `EFI` and the picture of a stick with that folder in it,
`MoruMori-1-boot.img` (114 MB).

## Put it on a stick

**The safe way: copy the folder.** Take a stick that is formatted as FAT32 (most
small ones are) and copy the folder `EFI` onto it, so that the stick has
`EFI/BOOT/BOOTX64.EFI`. That is all; other files on it may stay. If the stick
already has a folder `EFI`, it starts another system: take another stick.

**The other way: write the picture.** This **erases the whole stick**, and
**with the wrong device name it erases your hard disk**. Look the name up
twice, with the stick out and with the stick in. On Windows, Rufus or
balenaEtcher writes `MoruMori-1-boot.img` and lets you pick the stick from a
list. On Linux `lsblk` shows the names, and then

```
sudo dd if=MoruMori-1-boot.img of=/dev/sdX bs=4M conv=fsync     # X: your stick!
```

On a Mac the folder is the easier way.

## Start it

1. Put the stick in and switch the computer on. Open the boot menu, usually
   with F12, F11, F10, F9, F8 or Esc right after switching on, and choose the
   stick (its entry may begin with "UEFI").
2. If the computer refuses with a word about security or a signature, Secure
   Boot is on: it starts only programs signed by those the maker trusts, and
   this one is not. It can be switched off in the firmware's settings. **If
   Windows encrypts your disk with BitLocker, have the recovery key at hand
   first**: Windows may ask for it after the change. Switch Secure Boot on
   again afterwards.

It should start on

- PCs with a 64-bit Intel or AMD processor and UEFI, about 2012 and later.
  With AVX2 (Intel from 2013, AMD from 2015) it uses that, and all cores;
- computers with a 64-bit ARM processor and UEFI, on one core;
- virtual machines with UEFI firmware (QEMU with OVMF or AAVMF).

So far it was tried in QEMU only, on no real computer: x86-64 with four cores,
with and without AVX2 and as a Core 2 of 2006, ARM64 as two processors, each
with a screen and as text over a serial line.

It does not start on Macs with Apple's own processors, phones, a Raspberry Pi
without UEFI firmware, PCs that only have the old BIOS, a few tablets whose
firmware is 32-bit, and wherever Secure Boot is on.

It needs a keyboard that the firmware knows: the built-in one or a plain USB
one. The keys lie as on an American keyboard.

## Play

Type `e4`, `Nf3`, `exd5`, `O-O` or `e2e4` and press Enter, or walk with the arrow
keys and take and drop a piece with Enter.

| Key | Word | |
| --- | --- | --- |
| F1 | `help` | |
| F2 | `hint` | what the engine would play |
| F3 | `undo` | takes your last move back |
| F4 | `new` | a new game |
| F5 | `side` | you play the other colour |
| F6 | `flip` | turns the board |
| F7, F8 | `level 1` to `level 9` | from a careless beginner to a minute a move |
| | `demo` | it plays against itself |
| | `fen`, `fen <position>` | shows or sets the position |
| | `bench` | proves that the search is right: the count of nodes is the same as `MoruMori-1 bench` prints elsewhere |
| F10 | `off`, `restart`, `quit` | `quit` goes back to the firmware |

## How it works

`start.rs` has the first instructions: the processor's wide registers are
switched on, a stack of our own is taken, and on a processor with AVX2 the
program hands over to a second build it carries inside. `cores.rs` sends the
other cores to search, `screen.rs`, `pieces.rs` and `font.txt` draw, `game.rs` is
the game, `efi.rs` lists what is asked of the firmware. All else is the engine
as it is everywhere.

`test.py` starts the picture in QEMU, hits keys, reads the screen and plays a
game; its head says how.
