# Releasing a version for CCRL

`python3 scripts/ccrl.py prepare` on a clean current `main` builds or retrieves
a GitHub Actions artifact and writes the Windows x64 ZIP,
`subject.txt` and `post.txt` under `data/ccrl/`. Requires Python 3.11+ and
a current `gh` signed in with Actions access. The workflow is manual,
read-only and runs release tests, full perft, UCI clock/NNUE checks and
the benchmark on Windows. The artifact and preview link are not for
testers. If the artifact expires, prepare builds it again.

A number that is still to come stands in the texts as a name in capitals
between double square brackets, or as TODO with a name in round brackets behind
it. While any file has such a gap, prepare and publish refuse and list the places.
They also refuse while the strength figures of the forum text are those of another
version: write the new ones in `draft` in the script and change `FIGURES_OF` there.

A list plays one file on all its machines, so the Windows executable has two
builds of the engine in it, for AVX2 and for AVX-512, and takes the faster one
the processor can run (`scripts/both.py`, `src/both.rs`). They share the
networks. The compiler flags of every
build stand in the script (`BUILDS`). On a processor without AVX2
it prints one line on its error output and exits
with code 1 (`src/cpu.rs`). The script checks every package against the SHA-256 of
the networks and the node count of `bench` (`NETWORK_SHA256`, `HELPER_SHA256`, `BENCH`), so a
new network or search needs its numbers there, and the node count also in
`apple/Tests/EngineTests.swift`. The bench never asks the second network, so a damaged one
shows by its SHA-256 alone.

The files for PCs carry a second network for the helper threads (`HelperFile` in
[using](using.md)). That is one word in `Cargo.toml`: `default = ["helper"]`, or
`default = []` for files without. A single build leaves it out with
`--no-default-features`. With it `nets/MoruMori-1-helper.nnue` has
to be there, and the file is twice as large. What runs with one thread is the same
either way. The file for phones and ARM never has it, nor have the web page, the apps
and the builds for 32 bits or without threads (`has_helpers` in `build.rs`).

Two more ZIPs have one static file each: the same two builds for Linux, and
one for Android phones and 64-bit ARM Linux. They pass the same tests, the ARM
file also on two emulated phone processors, an old and a newer one. A file that
fails a step is left out. `scripts/phone_bench.sh FILE` measures the ARM file on
a phone connected by USB.

`python3 scripts/ccrl.py publish` adds the tested ZIPs to the release
`v<version>` of this repository, creates that release if it is missing, and
verifies the anonymous download against the local SHA-256. Push the tag
`v<version>` first. One publisher per version. Never replace a released asset;
bump the version for a new build. Versions 0.3.1 to 0.3.3 were first published in
`MoruMori-1-releases`, which stays online for the links that point to it.

The script does **not** post to CCRL. After verifying the release, use
the generated title and body in a [new CCRL Public topic](https://kirill-kryukov.com/chess/discussion-board/posting.php?mode=post&f=7).
[Author checklist](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=11975)
· [Registration instructions](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=19069).
The authors are Damián and Alexander, both Slovak. Disclose AI coding assistance.
Review the strength estimate and authorship before each submission.
