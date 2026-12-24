# Releasing a version for CCRL

`python3 scripts/ccrl.py prepare` on a clean current `main` builds or retrieves
a GitHub Actions artifact and writes the Windows x64 AVX2 ZIP,
`subject.txt` and `post.txt` under `data/ccrl/`. Requires Python 3.11+ and
a current `gh` signed in with Actions access. The workflow is manual,
read-only and runs release tests, full perft, UCI clock/NNUE checks and
the benchmark on Windows. The artifact and preview link are not for
testers. If the artifact expires, prepare builds it again.

Besides the AVX2 executable, the one to hand in and to use when in doubt,
the workflow makes the same engine for processors with AVX-512, in a ZIP of
its own. Both pass the same steps on a runner that has the instructions; if
none could test the AVX-512 one, it is left out. The compiler flags of every
build stand in the script (`BUILDS`). On a processor without its
instructions an executable prints one line on its error output and exits
with code 1 (`src/cpu.rs`). The script checks every package against the size of
the network and the node count of `bench` (`NETWORK_BYTES`, `BENCH`), so a new
network or search needs its numbers there.

A ZIP of its own has one static file for Android phones and 64-bit ARM Linux,
tested alike, also as an emulated old and newer phone; if a step fails it is
left out. `scripts/phone_bench.sh FILE` measures it on a phone by USB.

`python3 scripts/ccrl.py publish` uploads the tested ZIPs to the signed-in
publisher's separate `MoruMori-1-releases` repository. It creates that
binary-only repository if needed and verifies the anonymous download
against the local SHA-256. One publisher per version. Never replace a
released asset; bump the version for a new build.

The script does **not** post to CCRL. After verifying the release, use
the generated title and body in a [new CCRL Public topic](https://kirill-kryukov.com/chess/discussion-board/posting.php?mode=post&f=7).
[Author checklist](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=11975)
· [Registration instructions](https://kirill-kryukov.com/chess/discussion-board/viewtopic.php?t=19069).
The authors are Damián and Alexander, both Slovak. Disclose AI coding assistance.
Review the strength estimate and authorship before each submission.
