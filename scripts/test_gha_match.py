#!/usr/bin/env python3
"""What a match gives its two sides: python3 scripts/test_gha_match.py

The step of .github/workflows/match.yml that plays the games runs here as it
stands, with a stand-in for fastchess that writes down how it was called."""
import json
import os
import re
import subprocess
import sys
import tempfile
import textwrap
import types
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import gha_match  # noqa: E402

WORKFLOW = (ROOT / ".github/workflows/match.yml").read_text()


def step(name):
    """The shell of the step of that name."""
    text = WORKFLOW[WORKFLOW.index(f"      - name: {name}\n"):]
    lines = text[text.index("        run: |\n") + len("        run: |\n"):].splitlines(True)
    end = next((i for i, line in enumerate(lines) if line.strip() and not line.startswith(" " * 10)), len(lines))
    return textwrap.dedent("".join(lines[:end]))


def shell(name, **env):
    """Run a step beside stand-ins; what it exported, the setup and fastchess's arguments."""
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        for path in ("bin", "home/fastchess", "lane/books", "lane/scripts", "out", "temp", "new", "base"):
            (tmp / path).mkdir(parents=True)
        (tmp / "lane/books/MoruMori-v5.epd").write_text("a line\n" * 100)
        (tmp / "lane/scripts/gha_match.py").symlink_to(ROOT / "scripts/gha_match.py")
        stand_ins = {"bin/setsid": 'exec "$@"', "bin/git": "echo abc", "bin/nproc": "echo 4", "bin/sha256sum": "cat > /dev/null; echo 123 -",
                     "bin/lscpu": "printf '# head\\n0,0\\n0,0\\n1,0\\n1,0\\n'", "bin/free": ":", "bin/sed": "echo a cpu", "bin/rustc": ":", "bin/cargo": ":",
                     "home/fastchess/fastchess": 'printf "%s\\n" "$@" > "$RUNNER_TEMP/args"'}
        for path, text in stand_ins.items():
            (tmp / path).write_text(f"#!/bin/bash\n{text}\n")
            (tmp / path).chmod(0o755)
        for look in range(1, 10):  # the games of the real clock wait for each look at the log
            (tmp / f"temp/looked-{look}").touch()
        exported = tmp / "env"
        exported.touch()
        env = {"PATH": f"{tmp}/bin:{os.environ['PATH']}", "HOME": f"{tmp}/home", "OUT": f"{tmp}/out", "RUNNER_TEMP": f"{tmp}/temp",
               "GITHUB_ENV": str(exported), "GITHUB_RUN_ID": "7", "BOOK": "MoruMori-v5", "VARIANT": "standard", "SEED": "1", "NAME": "test",
               "SHARD": "0", "SHARDS": "1", "PAIRS": "10", "TC": "60+0.6", "HASH_MB": "256", "CPU": "a cpu", "NPROC": "4", "RATE": "equal",
               "GAMES_AT_ONCE": "1", "NEW_REF": "n", "BASE_REF": "b", "NEW_NET": "-", "BASE_NET": "-", "NEW_BENCH": "5", "BASE_BENCH": "5",
               "NEW_NPS": "1000000", "BASE_NPS": "1000000", "NEW_RATE": "1000", "BASE_RATE": "1000"} | env
        # The games run in the background there; here the step waits for them.
        r = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", step(name) + "\nwait\n"], cwd=tmp, env=env, text=True, capture_output=True)
        assert r.returncode == 0, r.stdout + r.stderr
        args, setup = tmp / "temp/args", tmp / "out/setup.json"
        return (dict(line.split("=", 1) for line in exported.read_text().splitlines()),
                json.loads(setup.read_text()) if setup.exists() else None, args.read_text().splitlines() if args.exists() else [])


def side(args, name):
    """The options of one engine in a call of fastchess."""
    for part in "\n".join(args).split("-engine\n")[1:]:
        own = part.split("\n-")[0].splitlines()
        if f"name={name}" in own:
            return {o.split("=")[0]: o.split("=")[1] for o in own if o.startswith("option.")}


class TwoThreadCounts(unittest.TestCase):
    def games(self, new, base, **env):
        _, setup, args = shell("Games", THREADS=str(new), BASE_THREADS=str(base), **env)
        both = "\n".join(args).split("\n-each\n")[1].split("\n-")[0].splitlines()
        self.assertIn("option.Hash=256", both)
        self.assertFalse([o for o in both if o.startswith("option.Threads")])
        return side(args, "new"), side(args, "base"), setup, next(a for a in args if a.startswith("MoruMori-1 test"))

    def test_node_clock_charges_every_thread(self):
        new, base, setup, event = self.games(4, 1, CLOCK="node")
        self.assertEqual(new, {"option.Threads": "4", "option.NodeTime": "4000"})
        self.assertEqual(base, {"option.Threads": "1", "option.NodeTime": "1000"})
        self.assertEqual(gha_match.threads_of(setup), "4v1")
        self.assertEqual((setup["new"]["node_time"], setup["base"]["node_time"]), (4000, 1000))
        self.assertIn("4 against 1 threads node clock", event)
        # What played() reads of it.
        self.assertTrue(re.search(r"node clock .* new=\S+@4000 base=\S+@1000", event))

    def test_moves_in_a_period(self):
        new, base, _, _ = self.games(2, 1, CLOCK="node", TC="40/12")
        self.assertEqual((new["option.NodeTime"], base["option.NodeTime"]), ("200", "100"))

    def test_real_clock(self):
        new, base, setup, event = self.games(4, 2, CLOCK="real", PAIRS="1")
        self.assertEqual((new, base), ({"option.Threads": "4"}, {"option.Threads": "2"}))
        self.assertIn("4 against 2 threads real clock", event)

    def test_nodes_a_move(self):
        out, setup, args = shell("Games", THREADS="1", BASE_THREADS="1", CLOCK="real", RATE="none", TC="8000000v1000000n")
        engines = ["\n".join(args).split("-engine\n")[i].split("\n-")[0].splitlines() for i in (1, 2)]
        self.assertEqual([[o for o in e if o.startswith(("name=", "nodes=", "option."))] for e in engines],
                         [["name=new", "option.Threads=1", "nodes=8000000"], ["name=base", "option.Threads=1", "nodes=1000000"]])
        self.assertFalse([a for a in args if a.startswith(("tc=", "timemargin="))])
        self.assertIn("option.Hash=256", args)
        self.assertEqual(setup["tc"], "8000000v1000000n")
        self.assertEqual(gha_match.plan_of("match a: R vs R book MoruMori-v5 8000000v1000000n real 40x12"), (40, 12, "1", "real"))
        self.assertEqual(shell("Runner", THREADS="1", BASE_THREADS="1", CLOCK="real", TC="8000000v1000000n")[0]["GAMES_AT_ONCE"], "4")

    def test_one_count_for_both_is_as_before(self):
        for n, words in ((1, "MoruMori-1 test node clock"), (4, "MoruMori-1 test 4 threads node clock")):
            new, base, setup, event = self.games(n, n, CLOCK="node")
            self.assertEqual(new, base)
            self.assertEqual(new, {"option.Threads": str(n), "option.NodeTime": str(1000 * n)})
            self.assertEqual(gha_match.threads_of(setup), str(n))
            self.assertTrue(event.startswith(words), event)

    def test_games_at_once(self):
        for new, base, clock, games in ((1, 1, "node", 4), (2, 1, "node", 2), (1, 4, "node", 1), (4, 1, "node", 1),
                                        (1, 1, "real", 2), (2, 1, "real", 1), (4, 1, "real", 1)):
            out, _, _ = shell("Runner", THREADS=str(new), BASE_THREADS=str(base), CLOCK=clock)
            self.assertEqual(out["GAMES_AT_ONCE"], str(games), (new, base, clock))

    def test_an_outside_engine_plays_itself(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "opp").mkdir()
            (Path(tmp) / "opp/engine").write_text("an engine")
            (Path(tmp) / "opp/engine.json").write_text('{"sha256": "f00"}')
            out = Path(tmp) / "env"
            subprocess.run(["bash", "-e", "-o", "pipefail", "-c", step("The outside engine")], cwd=tmp, check=True, env=os.environ | {"GITHUB_ENV": str(out)})
            env = dict(line.split("=", 1) for line in out.read_text().splitlines())
            for side_ in ("new", "base"):
                binary = Path(tmp) / side_ / "target/release/MoruMori-1"
                self.assertEqual(binary.read_text(), "an engine")
                self.assertTrue(os.access(binary, os.X_OK))
        self.assertEqual(env["ENGINE_SHA"], "f00")
        new, base, setup, _ = self.games(4, 1, **env, CLOCK="real", NEW_REF="Reckless-0.9.0", BASE_REF="Reckless-0.9.0")
        self.assertEqual((new, base), ({"option.Threads": "4"}, {"option.Threads": "1"}))
        self.assertEqual((setup["new"]["ref"], setup["new"]["sha"], setup["base"]["sha"]), ("Reckless-0.9.0", "f00", "f00"))

    def test_titles(self):
        for title, plan in (("match a: x vs y 10+0.1 20x100", (20, 100, "1", "node")), ("match a: x vs y 10+0.1 4T real 20x100", (20, 100, "4", "real")),
                            ("match a: x vs y book MoruMori-v5 60+0.6 4v1T 40x12", (40, 12, "4v1", "node"))):
            self.assertEqual(gha_match.plan_of(title), plan)
        self.assertEqual(gha_match.threads_of({}), "1")  # shards from before there was a choice
        self.assertEqual(gha_match.threads_of({"threads": 4}), "4")
        self.assertEqual(gha_match.kind("4", "real", "b"), "4 threads, real clock, book b")
        self.assertEqual(gha_match.kind("1", "node", "b"), "1 thread, node clock, book b")

    def test_dispatch(self):
        asked = []

        def gh(*args, capture=True):
            asked.append(args)
            return json.dumps([{"displayTitle": "match m: ", "createdAt": "2999-01-01T00:00:00Z", "url": "", "databaseId": 1}])

        real = gha_match.gh, gha_match.pin, gha_match.time.sleep
        gha_match.gh, gha_match.pin, gha_match.time = gh, str, types.SimpleNamespace(sleep=lambda s: None)
        try:
            for base, there in ((None, False), (4, False), (1, True)):
                asked.clear()
                gha_match.dispatch(types.SimpleNamespace(
                    name="m", new="n", base="b", new_net="-", base_net="-", new_bench=1, base_bench=1, tc="60+0.6", hash=256, shards=1, pairs=1,
                    seed="", ref="", equal_nodes=True, threads=4, base_threads=base, real_clock=False, rate="games", variant="standard", book=None, engine=None))
                self.assertIn("threads=4", asked[0])
                self.assertEqual("base_threads=1" in asked[0], there)
                self.assertFalse([field for field in asked[0] if field.startswith("engine=")])
            asked.clear()
            gha_match.dispatch(types.SimpleNamespace(
                name="m", new=None, base=None, new_net="-", base_net="-", new_bench=None, base_bench=None, tc="60+0.6", hash=256, shards=1, pairs=1,
                seed="", ref="", equal_nodes=False, threads=4, base_threads=1, real_clock=True, rate="games", variant="standard", book=None,
                engine="Reckless-0.9.0"))
            for field in ("engine=Reckless-0.9.0", "new_ref=Reckless-0.9.0", "base_ref=Reckless-0.9.0", "new_bench=3652336", "base_threads=1", "clock=real"):
                self.assertIn(field, asked[0])
        finally:
            import time
            gha_match.gh, gha_match.pin, gha_match.time = real[0], real[1], time


if __name__ == "__main__":
    unittest.main()
