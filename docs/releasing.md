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

A list plays one file on all its machines, so the Windows executable has two
builds of the engine in it, for AVX2 and for AVX-512, and takes the faster one
the processor can run (`scripts/both.py`, `src/both.rs`). They share the
network. The compiler flags of every
build stand in the script (`BUILDS`). On a processor without AVX2
it prints one line on its error output and exits
with code 1 (`src/cpu.rs`). The script checks every package against the size of
the network and the node count of `bench` (`NETWORK_BYTES`, `BENCH`), so a new
network or search needs its numbers there.

Two more ZIPs have one static file each: the same two builds for Linux, and
one for Android phones and 64-bit ARM Linux. They pass the same tests, the ARM
file also on two emulated phone processors, an old and a newer one. A file that
fails a step is left out. `scripts/phone_bench.sh FILE` measures the ARM file on
a phone connected by USB. `scripts/phone_race.py OLD NEW` compares versions there
in whole games.

`python3 scripts/ccrl.py publish` uploads the tested ZIPs to the signed-in
publisher's separate `MoruMori-1-releases` repository. It creates that
binary-only repository if needed and verifies the anonymous download
against the local SHA-256. One publisher per version. Never replace a
released asset; bump the version for a new build. Push the tag `v<version>`
first: the text in every ZIP links to the source there.

The script does **not** post to CCRL. After verifying the release, use
the generated title and body in a [new CCRL Public topic](https://kirill-kryukov.com/chess/discussion-board/posting.php?mode=post&f=7).
[Author checklist](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=11975)
· [Registration instructions](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=19069).
The authors are Damián and Alexander, both Slovak. Disclose AI coding assistance.
Review the strength estimate and authorship before each submission.
