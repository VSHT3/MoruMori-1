//! Plays the UCI protocol against the engine's own binary, as a chess app does.
//! `cfg(single)`: without threads it hears no `stop` or `ponderhit`, so what
//! needs them is left out.
#![cfg_attr(single, allow(dead_code, unused_imports))]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Longer than any answer below takes, also on a busy machine.
const PATIENCE: Duration = Duration::from_secs(60);

/// The network the program was built with (build.rs).
const BUNDLED: &str = match option_env!("MORUMORI_BUNDLED_NET") {
    Some(path) => path,
    None => concat!(env!("CARGO_MANIFEST_DIR"), "/nets/MoruMori-1.nnue"),
};

struct App {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl App {
    fn start() -> App {
        let mut child = Command::new(env!("CARGO_BIN_EXE_MoruMori-1"))
            .env_remove("MORUMORI_NET")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (tx, lines) = channel();
        std::thread::spawn(move || BufReader::new(stdout).lines().map_while(Result::ok).all(|l| tx.send(l).is_ok()));
        let mut app = App { child, stdin, lines };
        app.send("setoption name Hash value 16");
        app
    }

    fn send(&mut self, text: &str) {
        writeln!(self.stdin, "{text}").unwrap();
    }

    /// Everything the engine says up to the first line that starts with `last`,
    /// but not what only a Windows user with large pages hears (src/pages.rs).
    fn until(&mut self, last: &str) -> Vec<String> {
        let mut heard: Vec<String> = Vec::new();
        while !heard.last().is_some_and(|l| l.starts_with(last)) {
            match self.lines.recv_timeout(PATIENCE) {
                Ok(line) if line.ends_with("MB in large pages") => {}
                Ok(line) => heard.push(line),
                Err(_) => panic!("no '{last}' after {heard:#?}"),
            }
        }
        heard
    }

    fn ask(&mut self, text: &str, last: &str) -> Vec<String> {
        self.send(text);
        self.until(last)
    }

    /// What the engine still had to say.
    fn rest(&mut self) -> Vec<String> {
        let mut heard = self.ask("isready", "readyok");
        heard.pop();
        heard
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The word after `name` in a line of the engine.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(' ').skip_while(|w| *w != name).nth(1)
}

fn number(line: &str, name: &str) -> i64 {
    field(line, name).and_then(|w| w.parse().ok()).unwrap_or_else(|| panic!("no {name} in '{line}'"))
}

/// An app that is gone in the middle of a search is no crash of the engine,
/// whichever of its threads speaks next.
#[test]
fn ends_with_the_app() {
    for next in ["isready", "stop"] {
        let mut app = Command::new(env!("CARGO_BIN_EXE_MoruMori-1"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(app.stdin.as_ref().unwrap(), "setoption name Hash value 1\ngo infinite").unwrap();
        let mut heard = String::new();
        BufReader::new(app.stdout.take().unwrap()).read_line(&mut heard).unwrap();
        // The engine may have ended by itself by now.
        let _ = writeln!(app.stdin.as_ref().unwrap(), "{next}");
        let end = app.wait_with_output().unwrap();
        assert!(end.status.success() && end.stderr.is_empty(), "{next}: {end:?}");
    }
}

/// The limit is on what all threads search together, as the node counts the
/// engine reports are. It is a large one, because the first thread alone looks at
/// it: while a busy system keeps that one off its core, the others count on, and
/// a tenth of a second of theirs would be more than a fifth of a small one.
#[test]
fn node_limit_counts_all_threads() {
    let mut app = App::start();
    app.send("setoption name Threads value 4");
    let heard = app.ask("position startpos\ngo nodes 4000000", "bestmove");
    let seen = number(&heard[heard.len() - 2], "nodes");
    assert!(seen < 4_800_000, "{seen}");
}

/// One, two and four threads, with what they save each other where the build
/// can switch it on: the clock is kept, a mate is found, and a side in a
/// squeeze, whose every move loses, does not hope to pass. The clock counts the
/// nodes of all threads, and the first alone looks at it: at 100 nodes a millisecond
/// it ran over when a busy system kept that one off its core for a tenth of a
/// second, so a millisecond is ten times as many.
#[cfg(not(single))]
#[test]
fn crews_of_all_sizes() {
    let mut app = App::start();
    // Every rule on trial, where the build can switch them.
    let rules = app.ask("uci", "uciok");
    let rules = rules.iter().filter(|l| l.ends_with("type spin default 0 min 0 max 1")).filter_map(|l| field(l, "name"));
    for rule in rules.filter(|n| n.starts_with("f_")) {
        app.send(&format!("setoption name {rule} value 1"));
    }
    for threads in [1, 2, 4] {
        app.send(&format!("setoption name Threads value {threads}\nucinewgame\nsetoption name NodeTime value 1000"));
        let mut line = "position startpos moves".to_string();
        for _ in 0..12 {
            // With 1000 nodes a millisecond no move may take more than its clock.
            let heard = app.ask(&format!("{line}\ngo wtime 1500 btime 1500 winc 20 binc 20"), "bestmove");
            let spent = number(&heard[heard.len() - 2], "nodes") / 1000;
            assert!(spent < 1500, "{threads} threads, {spent} ms: {line}");
            line = format!("{line} {}", field(heard.last().unwrap(), "bestmove").unwrap());
        }
        app.send("setoption name NodeTime value 0");
        let heard = app.ask("position fen 7k/8/5K2/8/8/8/8/R7 w - - 0 1\ngo depth 12", "bestmove");
        assert_eq!(field(&heard[heard.len() - 2], "mate"), Some("2"), "{threads} threads: {heard:#?}");
        // White to move: the knight has to go or the pawn falls.
        for depth in [8, 14] {
            let heard = app.ask(&format!("position fen 8/8/6p1/6N1/5k1K/5P2/8/8 w - - 1 12\ngo depth {depth}"), "bestmove");
            let line = &heard[heard.len() - 2];
            assert!(field(line, "mate").is_none() && number(line, "cp") < 90, "{threads} threads: {line}");
        }
    }
}

/// Without pawns or captures a mate has to come before the counter is full.
#[test]
fn no_mate_after_the_fifty_moves() {
    let mut app = App::start();
    for (fen, counter) in [
        ("2Q5/8/8/1K6/8/8/8/7k b - - 80 80", 80),
        ("8/8/8/8/5K2/3R4/4k3/8 w - - 86 80", 86),
        ("8/8/6k1/8/6K1/7R/8/8 b - - 86 80", 86),
        ("8/5k2/8/Q2K4/8/8/8/8 w - - 90 80", 90),
        ("8/1k6/5K2/7R/8/8/8/8 b - - 83 80", 83),
    ] {
        for line in app.ask(&format!("ucinewgame\nposition fen {fen}\ngo nodes 60000"), "bestmove") {
            let Some(moves) = field(&line, "mate").and_then(|n| n.parse::<i64>().ok()) else { continue };
            let plies = if moves > 0 { 2 * moves - 1 } else { -2 * moves };
            assert!(counter + plies <= 100, "{fen}: {line}");
        }
    }
}

/// Networks loaded one after the other replace each other: the memory does
/// not grow, and nothing of the last one is left in the evaluation.
#[test]
fn networks_replace_each_other() {
    let mut bytes = std::fs::read(BUNDLED).unwrap();
    let size = bytes.len() as i64 >> 20;
    // In many places, as a file may hold several networks.
    for k in 0..12 {
        let at = bytes.len() * (2 * k + 1) / 24;
        bytes[at..at + 100_000].reverse();
    }
    let other = std::env::temp_dir().join(format!("MoruMori-1-test-{}.nnue", std::process::id()));
    std::fs::write(&other, bytes).unwrap();
    let other = other.to_str().unwrap();
    let think = "ucinewgame\nposition startpos\ngo depth 8";
    let bare = |app: &mut App| -> Vec<String> {
        let heard = app.ask(think, "bestmove");
        assert!(!heard.iter().any(|l| l.contains("string")), "{heard:?}");
        heard.iter().filter_map(|l| Some((field(l, "cp")?, number(l, "nodes")))).map(|n| format!("{n:?}")).collect()
    };
    let load = |app: &mut App, name: &str| app.send(&format!("setoption name EvalFile value {name}"));
    let mut app = App::start();
    let first = bare(&mut app);
    load(&mut app, other);
    let second = bare(&mut app);
    assert_ne!(first, second);
    // The address space that the engine holds. The part of it in memory (`rss`)
    // says nothing on a busy machine, where the system moves it out and in.
    let megabytes = |app: &App| {
        let out = Command::new("ps").args(["-o", "vsz=", "-p", &app.child.id().to_string()]).output().ok()?;
        String::from_utf8(out.stdout).ok()?.trim().parse::<i64>().ok().map(|kb| kb >> 10)
    };
    let mut held = vec![megabytes(&app)];
    for _ in 0..5 {
        load(&mut app, "<built-in>");
        assert_eq!(bare(&mut app), first);
        load(&mut app, other);
        assert_eq!(bare(&mut app), second);
        held.push(megabytes(&app));
    }
    load(&mut app, "no such file");
    assert!(app.rest().iter().any(|l| l.contains("cannot read")));
    assert_eq!(bare(&mut app), second);
    // An allocator takes a little more now and then; a network left behind is
    // there after every round.
    if let Some(held) = held.into_iter().collect::<Option<Vec<_>>>() {
        let mut grown: Vec<_> = held.windows(2).map(|w| w[1] - w[0]).collect();
        grown.sort();
        assert!(grown[2] < 3 + size / 2, "networks of {size} MB, and the engine holds {held:?} MB");
    }
    let _ = std::fs::remove_file(other);
}

/// Every second helper thread asks a network of its own. One thread never does,
/// nor does it keep that network in memory; what cannot be one is refused in
/// words; and it stays through other options, other sizes and a new game.
#[cfg(helper)]
#[test]
fn helpers_with_their_own_network() {
    let bytes = std::fs::read(BUNDLED).unwrap();
    let path = |what: &str| std::env::temp_dir().join(format!("MoruMori-1-helper-{what}-{}.nnue", std::process::id()));
    let (other, short, strange) = (path("other"), path("short"), path("strange"));
    let mut another = bytes.clone();
    for k in 0..12 {
        let at = another.len() * (2 * k + 1) / 24;
        another[at..at + 100_000].reverse();
    }
    std::fs::write(&other, &another).unwrap();
    std::fs::write(&short, &bytes[..bytes.len() - 1]).unwrap();
    // Twice as wide, says its header.
    another[8..12].copy_from_slice(&(2 * u32::from_le_bytes(bytes[8..12].try_into().unwrap())).to_le_bytes());
    std::fs::write(&strange, &another).unwrap();

    let mut app = App::start();
    let bare = |app: &mut App| -> Vec<(Option<String>, i64)> {
        let heard = app.ask("ucinewgame\nposition startpos moves e2e4 c7c5\ngo depth 9", "bestmove");
        heard.iter().filter(|l| l.contains(" nodes ")).map(|l| (field(l, "cp").map(str::to_string), number(l, "nodes"))).collect()
    };
    // Sets options, and returns what is said of the file.
    let set = |app: &mut App, options: &[(&str, &str)]| -> Vec<String> {
        for (name, value) in options {
            app.send(&format!("setoption name {name} value {value}"));
        }
        app.rest().into_iter().filter(|l| l.contains("HelperFile")).collect()
    };
    let mates = |app: &mut App| {
        let heard = app.ask("position fen 7k/8/5K2/8/8/8/8/R7 w - - 0 1\ngo depth 12", "bestmove");
        assert_eq!(field(&heard[heard.len() - 2], "mate"), Some("2"), "{heard:#?}");
    };
    let own = other.to_str().unwrap();
    let alone = bare(&mut app);
    assert!(set(&mut app, &[("HelperFile", own)]).is_empty());
    assert_eq!(bare(&mut app), alone);
    // A file that is only cut off is found out when it is read, for several threads.
    for (file, why, at_once) in [("/nowhere/x.nnue", "cannot read", 1), (strange.to_str().unwrap(), "does not match this build", 1), (short.to_str().unwrap(), "", 0)] {
        for (threads, lines) in [("1", at_once), ("4", 1)] {
            let said = set(&mut app, &[("Threads", threads), ("HelperFile", file)]);
            assert!(said.len() == lines && said.iter().all(|l| l.contains("refused") && l.contains(why)), "{file}: {said:?}");
        }
        mates(&mut app);
        set(&mut app, &[("Threads", "1")]);
        assert_eq!(bare(&mut app), alone, "{file}");
    }
    assert!(set(&mut app, &[("HelperFile", own), ("Threads", "4")]).is_empty());
    bare(&mut app);
    // From here on it is in memory alone.
    std::fs::remove_file(&other).unwrap();
    for options in [[("Threads", "3"), ("Hash", "8")], [("EvalFile", "<none>"), ("Threads", "2")], [("EvalFile", "<built-in>"), ("Hash", "16")]] {
        assert!(set(&mut app, &options).is_empty(), "{options:?}");
        mates(&mut app);
        bare(&mut app);
    }
    assert!(set(&mut app, &[("Threads", "1")]).is_empty());
    assert_eq!(bare(&mut app), alone);
    // One thread has let it go.
    assert!(set(&mut app, &[("Threads", "2")])[0].contains("cannot read"));
    mates(&mut app);
    // Refused once, it is not asked for again, until it is named again.
    std::fs::write(&other, &bytes).unwrap();
    assert!(set(&mut app, &[("Threads", "4")]).is_empty());
    assert!(set(&mut app, &[("HelperFile", own)]).is_empty());
    bare(&mut app);
    assert!(set(&mut app, &[("HelperFile", "<empty>"), ("Threads", "1")]).is_empty());
    assert_eq!(bare(&mut app), alone);
    for file in [other, short, strange] {
        std::fs::remove_file(file).unwrap();
    }
}

/// The engine says when it has a second network and, once, when that goes, whatever
/// sent it away; and nothing where there was none before either.
#[cfg(embedded_helper)]
#[test]
fn it_says_when_the_partner_goes() {
    const COMES: &str = "info string every second helper thread asks a second network";
    const GOES: &str = "info string the second network is no longer in use";
    let mut app = App::start();
    for (options, expected) in [
        (&["HelperFile value <none>"][..], &[][..]),
        (&["Threads value 4"], &[]),
        (&["HelperFile value <built-in>"], &[COMES]),
        (&["HelperFile value <none>"], &[GOES]),
        (&["Hash value 8"], &[]),
        (&["HelperFile value <none>"], &[]),
        (&["HelperFile value <built-in>"], &[COMES]),
        (&["EvalFile value <none>"], &[GOES]),
        (&["Threads value 3"], &[]),
        (&["EvalFile value <built-in>", "Hash value 16"], &[COMES]),
        (&["EvalFile value <built-in>"], &[]),
        // `EvalFile` is a new game, and that waits for no `isready`.
        (&["EvalFile value <none>", "EvalFile value <built-in>"], &[GOES, COMES]),
        (&["Threads value 1"], &[GOES]),
        (&["EvalFile value <none>"], &[]),
        (&["EvalFile value <built-in>", "Threads value 1"], &[]),
    ] {
        for option in options {
            app.send(&format!("setoption name {option}"));
        }
        // Not what a machine with two memories says of its threads.
        let said: Vec<String> = app.rest().into_iter().filter(|l| l.contains("network")).collect();
        assert_eq!(said, expected, "{options:?}");
        // Said once, and not again by the search.
        let heard = app.ask("position startpos\ngo depth 5", "bestmove");
        assert!(!heard.iter().any(|l| l.starts_with("info string")), "{options:?}: {heard:#?}");
    }
}

/// The second network that is built in comes with the second thread, before
/// `readyok` or the first move, and goes with it. It is the partner of the first
/// one that is built in and of no other.
#[cfg(embedded_helper)]
#[test]
fn the_built_in_partner_comes_and_goes() {
    let bytes = std::fs::read(BUNDLED).unwrap();
    let other = std::env::temp_dir().join(format!("MoruMori-1-foreign-{}.nnue", std::process::id()));
    std::fs::write(&other, &bytes).unwrap();
    let file = other.to_str().unwrap();
    let set = |app: &mut App, options: &[(&str, &str)]| {
        for (name, value) in options {
            app.send(&format!("setoption name {name} value {value}"));
        }
        said(&app.rest())
    };
    fn said(heard: &[String]) -> bool {
        heard.iter().any(|l| l.contains("asks a second network"))
    }
    let think = "position startpos\ngo depth 8";

    // Before the first `isready`, and from then on through a new game and another
    // table; back to one thread, whose search is as before; and once more.
    let mut app = App::start();
    assert!(!set(&mut app, &[]));
    let nodes = |heard: Vec<String>| heard.iter().filter(|l| l.contains(" nodes ")).map(|l| number(l, "nodes")).collect::<Vec<_>>();
    let alone = nodes(app.ask(think, "bestmove"));
    drop(app);
    let mut app = App::start();
    assert!(set(&mut app, &[("Threads", "4")]));
    app.ask(think, "bestmove");
    app.send("ucinewgame");
    app.ask(think, "bestmove");
    assert!(set(&mut app, &[("Hash", "8")]) && set(&mut app, &[("Threads", "2")]));
    assert!(!set(&mut app, &[("Threads", "1"), ("Hash", "16")]));
    assert_eq!(nodes(app.ask(&format!("ucinewgame\n{think}"), "bestmove")), alone);
    assert!(set(&mut app, &[("Threads", "4")]));

    // Without an `isready` the first `go` has to wait, on its own clock, and a
    // `stop` right behind it finds an engine that answers.
    for _ in 0..3 {
        assert!(!set(&mut app, &[("Threads", "1")]));
        let heard = app.ask("setoption name Threads value 4\nposition startpos\ngo movetime 1", "bestmove");
        assert!(said(&heard) && number(&heard[heard.len() - 2], "time") >= 5, "{heard:#?}");
        assert!(!set(&mut app, &[("Threads", "1")]));
        assert!(said(&app.ask("setoption name Threads value 4\nposition startpos\ngo infinite\nstop", "bestmove")));
    }

    // Another first network has no partner until it is given one, in any order.
    let many = ("Threads", "4");
    let (foreign, back) = (("EvalFile", file), ("EvalFile", "<built-in>"));
    let (partner, built_in, none) = (("HelperFile", file), ("HelperFile", "<built-in>"), ("HelperFile", "<none>"));
    for (options, expected) in [
        (&[many, foreign][..], false),
        (&[foreign, many], false),
        (&[foreign, built_in, many], false),
        (&[many, foreign, back], true),
        (&[many, foreign, partner], true),
        (&[partner, many, foreign], true),
        (&[partner, foreign, many], true),
        (&[partner, foreign, many, built_in], false),
        (&[none, many], false),
        (&[many, none], false),
        (&[many, none, built_in], true),
        (&[many, ("EvalFile", "<none>")], false),
        (&[many, ("EvalFile", "no such file")], true),
    ] {
        // All at once, and with an `isready` after each. A new crew says what it has.
        for each in [1, options.len()] {
            let mut app = App::start();
            for part in options.chunks(each) {
                set(&mut app, part);
            }
            assert_eq!(set(&mut app, &[("Hash", "8")]), expected, "{options:?}, {each} at a time");
            app.ask("position startpos\ngo depth 6", "bestmove");
        }
    }
    // Nobody has to ask for that new crew: it is there after the next `isready`.
    let mut app = App::start();
    assert!(set(&mut app, &[many]));
    for (option, there) in [(foreign, false), (back, true), (none, false), (built_in, true), (foreign, false), (partner, true)] {
        assert_eq!(set(&mut app, &[option]), there, "{option:?}");
    }
    std::fs::remove_file(other).unwrap();
}

/// The first move of the line in an `info`, or of `bestmove`.
fn first_move(line: &str) -> &str {
    field(line, "pv").or(field(line, "bestmove")).unwrap_or_else(|| panic!("no move in '{line}'"))
}

/// Reported lines of a finished search, a group for every report of `count`
/// lines: numbered, for different moves, best first, played by `bestmove`.
fn groups(heard: &[String], count: usize) -> Vec<&[String]> {
    let (best, lines) = heard.split_last().unwrap();
    // First a new crew may say what it is.
    let lines = &lines[lines.iter().take_while(|l| l.starts_with("info string")).count()..];
    assert!(lines.len() >= count && lines.len() % count == 0, "{heard:#?}");
    let groups: Vec<_> = lines.chunks(count).collect();
    for group in &groups {
        for (i, line) in group.iter().enumerate() {
            assert_eq!(number(line, "multipv"), i as i64 + 1, "{group:#?}");
            assert!(group[..i].iter().all(|l| first_move(l) != first_move(line)), "{group:#?}");
        }
    }
    assert_eq!(first_move(best), first_move(&groups.last().unwrap()[0]), "{heard:#?}");
    groups
}

/// The value of a score, a mate above everything else.
fn worth(line: &str) -> i64 {
    match field(line, "mate") {
        Some(_) => {
            let n = number(line, "mate");
            n.signum() * (100_000 - n.abs())
        }
        None => number(line, "cp"),
    }
}

#[test]
fn several_lines() {
    let mut app = App::start();
    app.send("setoption name MultiPV value 3");
    for threads in [1, 3] {
        let heard = app.ask(&format!("setoption name Threads value {threads}\nposition startpos\ngo depth 9"), "bestmove");
        let groups = groups(&heard, 3);
        assert_eq!(groups.len(), 9);
        for (depth, group) in groups.iter().enumerate() {
            assert!(group.iter().all(|l| number(l, "depth") == depth as i64 + 1), "{group:#?}");
            assert!(group.is_sorted_by_key(|l| -worth(l)), "{group:#?}");
        }
    }
    // Both rooks mate at once, and no third move does.
    let heard = app.ask("position fen 6k1/5ppp/8/8/8/8/5PPP/3RR1K1 w - - 0 1\ngo depth 6", "bestmove");
    let last = *groups(&heard, 3).last().unwrap();
    let mut mates = [first_move(&last[0]), first_move(&last[1])];
    mates.sort();
    assert_eq!((mates, worth(&last[0]), worth(&last[1])), (["d1d8", "e1e8"], 99_999, 99_999));
    assert!(worth(&last[2]) < 99_999);
}

/// More lines than moves, one move, none; and a number that changes from
/// one search to the next.
#[test]
fn as_many_lines_as_there_are_moves() {
    let mut app = App::start();
    app.send("setoption name MultiPV value 218");
    for (fen, moves) in [
        ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", 20),
        ("R6R/3Q4/1Q4Q1/4Q3/2Q4Q/Q4Q2/pp1Q4/kBNN1KB1 w - - 0 1", 218),
        // In check, and only one move meets it.
        ("4k3/8/8/8/8/8/4q3/r3K3 w - - 0 1", 1),
    ] {
        groups(&app.ask(&format!("position fen {fen}\ngo depth 3"), "bestmove"), moves);
    }
    let mated = app.ask("position fen R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1\ngo depth 5", "bestmove");
    assert_eq!(mated, ["info depth 0 score mate 0", "bestmove 0000"]);
    let stalemate = app.ask("position fen 7k/5Q2/6K1/8/8/8/8/8 b - - 0 1\ngo depth 5", "bestmove");
    assert_eq!(stalemate, ["info depth 0 score cp 0", "bestmove 0000"]);
    app.send("position startpos");
    for count in [2, 5, 3] {
        groups(&app.ask(&format!("setoption name MultiPV value {count}\ngo depth 5"), "bestmove"), count);
    }
    let one = app.ask("setoption name MultiPV value 1\ngo depth 5", "bestmove");
    assert!(one.iter().all(|l| field(l, "multipv").is_none()), "{one:#?}");
}

/// Wherever a stop falls, all lines are there and `bestmove` is the first of
/// them. A number of lines sent meanwhile counts from the next search on.
#[cfg(not(single))]
#[test]
fn stop_between_the_lines() {
    let mut app = App::start();
    app.send("setoption name Threads value 2\nsetoption name MultiPV value 4\nposition startpos moves e2e4 c7c5");
    for wait in [20, 33, 51, 78, 94, 120, 151, 187, 222, 260] {
        app.send("ucinewgame\nposition startpos moves e2e4 c7c5\ngo infinite");
        pause(wait / 2);
        app.send("setoption name MultiPV value 2");
        pause(wait / 2);
        groups(&app.ask("stop", "bestmove"), 4);
        app.send("setoption name MultiPV value 4");
    }
}

#[test]
fn only_the_moves_named() {
    let mut app = App::start();
    let heard = app.ask("position startpos\ngo depth 8 searchmoves a2a3 h2h4 e2e5", "bestmove");
    let played: Vec<_> = heard.iter().map(|l| first_move(l)).collect();
    assert!(heard.len() > 8 && played.iter().all(|m| ["a2a3", "h2h4"].contains(m)), "{heard:#?}");
    // Limits may follow the moves, and lines are counted among them.
    app.send("setoption name Threads value 2\nsetoption name MultiPV value 5");
    let heard = app.ask("go searchmoves g1f3 a2a3 h2h4 depth 7", "bestmove");
    for group in groups(&heard, 3) {
        assert!(group.iter().all(|l| ["g1f3", "a2a3", "h2h4"].contains(&first_move(l))), "{group:#?}");
    }
    let heard = app.ask("go depth 3 searchmoves e7e5", "bestmove");
    assert!(heard[0].starts_with("info string"), "{heard:#?}");
    groups(&heard[1..], 5);
    // A restricted search leaves nothing false for the next one.
    app.send("setoption name MultiPV value 1\nsetoption name Threads value 1");
    let fen = "position fen 6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1";
    let without = app.ask(&format!("{fen}\ngo depth 8 searchmoves g2g3 d1c1"), "bestmove");
    assert!(field(&without[without.len() - 2], "mate").is_none(), "{without:#?}");
    let with = app.ask(&format!("{fen}\ngo depth 2"), "bestmove");
    assert_eq!((first_move(&with[1]), worth(&with[1])), ("d1d8", 99_999));
}

#[test]
fn mate_in_so_many() {
    let mut app = App::start();
    for (fen, n, winning) in [
        ("7k/8/5K2/8/8/8/8/6R1 w - - 0 1", 2, true),
        ("7k/8/5K2/8/8/8/8/6R1 w - - 0 1", 20, true),
        ("8/7k/5K2/8/8/8/8/6R1 b - - 0 1", 2, false),
        ("7k/8/6K1/8/8/8/8/R7 b - - 0 1", 3, false),
    ] {
        let heard = app.ask(&format!("ucinewgame\nposition fen {fen}\ngo mate {n}"), "bestmove");
        let last = worth(&heard[heard.len() - 2]);
        assert!(last.abs() >= 100_000 - n && (last > 0) == winning, "{heard:#?}");
    }
    // None to find: other limits still hold.
    app.ask("position startpos\ngo mate 1 nodes 20000", "bestmove");
}

/// Thinks on the opponent's time for `before` ms, during which no answer may
/// come; then `word`, and the time until the answer.
#[cfg(not(single))]
fn ponder(app: &mut App, go: &str, before: u64, word: &str) -> (Vec<String>, Duration) {
    app.send(go);
    pause(before);
    let early = app.rest();
    assert!(!early.iter().any(|l| l.starts_with("bestmove")), "{go}: {early:#?}");
    let start = Instant::now();
    (app.ask(word, "bestmove"), start.elapsed())
}

#[cfg(not(single))]
#[test]
fn no_answer_before_ponderhit() {
    let mut app = App::start();
    app.send("setoption name Ponder value true\nposition startpos moves e2e4 e7e5");
    let soon = Duration::from_millis(400);
    for threads in [1, 3] {
        app.send(&format!("setoption name Threads value {threads}"));
        for go in [
            // It has thought for longer than this clock would let it.
            "go ponder wtime 1000 btime 1000",
            // Next to nothing on the clock.
            "go ponder wtime 1 btime 1",
            "go ponder wtime 0 btime 0 winc 0 binc 0 movestogo 1",
            // Ended by itself long ago.
            "go ponder depth 2",
            "go ponder nodes 3000",
            "go ponder wtime 60000 btime 60000 depth 3",
        ] {
            let (_, took) = ponder(&mut app, go, 250, "ponderhit");
            assert!(took < soon, "{go}: {took:?}");
        }
        // Another move was played, with or without a clock.
        for go in ["go ponder wtime 60000 btime 60000", "go ponder"] {
            let (_, took) = ponder(&mut app, go, 50, "stop");
            assert!(took < soon, "{go}: {took:?}");
        }
    }
    let (heard, _) = ponder(&mut app, "position fen 7k/5Q2/6K1/8/8/8/8/8 b - - 0 1\ngo ponder", 50, "ponderhit");
    // On a busy machine the score line may come this late too.
    assert_eq!(heard.last().unwrap(), "bestmove 0000");
    // A search that does not ponder has no use for the word.
    app.ask("position startpos\nponderhit\ngo depth 5\nponderhit", "bestmove");
    assert!(app.rest().is_empty());
}

/// The time before `ponderhit` is not taken from the clock.
#[cfg(not(single))]
#[test]
fn the_clock_starts_at_ponderhit() {
    let mut app = App::start();
    app.send("setoption name Move Overhead value 0\nposition startpos moves e2e4 e7e5");
    let (_, took) = ponder(&mut app, "go ponder movetime 400", 600, "ponderhit");
    assert!((350..800).contains(&took.as_millis()), "{took:?}");
    // The most this clock allows for a move is 60 %.
    let (_, took) = ponder(&mut app, "go ponder wtime 1000 btime 1000 movestogo 1", 5, "ponderhit");
    assert!((20..800).contains(&took.as_millis()), "{took:?}");
}

/// The expected reply is a legal one after every move.
#[test]
fn expected_replies_are_legal() {
    let mut app = App::start();
    let mut known = 0;
    for start in [
        "startpos moves",
        "fen r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1 moves",
        "fen 7k/8/5K2/8/8/8/8/6R1 w - - 0 1 moves",
        "fen 8/P6k/8/8/8/8/8/K7 w - - 0 1 moves",
    ] {
        let mut game = format!("position {start}");
        for n in 0..12 {
            let limit = ["nodes 1", "depth 1", "depth 6", "movetime 5"][n % 4];
            let heard = app.ask(&format!("{game}\ngo {limit}"), "bestmove");
            let (best, reply) = (first_move(heard.last().unwrap()), field(heard.last().unwrap(), "ponder"));
            if best == "0000" {
                assert!(reply.is_none());
                break;
            }
            game += &format!(" {best}");
            if let Some(reply) = reply {
                known += 1;
                game += &format!(" {reply}");
            }
            app.send(&game);
            assert!(app.rest().is_empty(), "{game}");
        }
    }
    assert!(known > 20, "{known}");
}

/// An app that asks for 16 MB never pays for the default table on the way:
/// a phone ends a program that takes too much.
#[test]
#[cfg(target_os = "linux")]
fn a_small_hash_stays_small() {
    let mut app = App::start();
    app.ask("uci\nisready\nposition startpos\ngo depth 8", "bestmove");
    let status = std::fs::read_to_string(format!("/proc/{}/status", app.child.id())).unwrap();
    let most = status.lines().find_map(|l| l.strip_prefix("VmHWM:")).unwrap().trim().trim_end_matches(" kB");
    // The network lies in the program's file and once more in memory.
    let net = std::fs::metadata(BUNDLED).unwrap().len() as i64;
    assert!(most.parse::<i64>().unwrap() < (112 << 10) + (2 * net >> 10), "{most} kB at the most");
}

/// Nothing is left of earlier searches: the same one takes the same nodes.
#[test]
fn clear_hash_forgets() {
    let mut app = App::start();
    let mut nodes = |before: &str| {
        let heard = app.ask(&format!("{before}\nposition startpos\ngo depth 9"), "bestmove");
        number(&heard[heard.len() - 2], "nodes")
    };
    let fresh = nodes("");
    assert_ne!(nodes(""), fresh);
    assert_eq!(nodes("setoption name Clear Hash"), fresh);
    assert_eq!(nodes("ucinewgame"), fresh);
}

/// Chances to win, draw and lose: always 1000 together, a mate is certain,
/// and seeing them changes no search.
#[test]
fn chances_beside_the_score() {
    let mut app = App::start();
    let think = "ucinewgame\nposition fen r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5Q2/PPPP1PPP/RNB1K1NR w KQkq - 0 1\ngo depth 9";
    let plain = app.ask(think, "bestmove");
    app.send("setoption name UCI_ShowWDL value true");
    let shown = app.ask(think, "bestmove");
    assert_eq!(plain.len(), shown.len());
    let chances = |line: &str| -> [i64; 3] {
        let words: Vec<&str> = line.split(' ').skip_while(|w| *w != "wdl").skip(1).take(3).collect();
        std::array::from_fn(|i| words[i].parse().unwrap())
    };
    for (a, b) in plain.iter().zip(&shown).filter(|(a, _)| a.starts_with("info")) {
        assert!(field(a, "wdl").is_none());
        assert_eq!((worth(a), number(a, "nodes"), first_move(a)), (worth(b), number(b, "nodes"), first_move(b)));
        assert_eq!(chances(b).iter().sum::<i64>(), 1000, "{b}");
        assert!(chances(b).iter().all(|c| (0..=1000).contains(c)), "{b}");
    }
    let mut last = |fen: &str| {
        let heard = app.ask(&format!("position fen {fen}\ngo depth 8"), "bestmove");
        chances(&heard[heard.len() - 2])
    };
    assert_eq!(last("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1"), [1000, 0, 0]);
    assert_eq!(last("7k/8/6K1/8/8/8/8/R7 b - - 0 1"), [0, 0, 1000]);
    // A queen more wins, whoever has it.
    assert!(last("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNB1KBNR b KQkq - 0 1")[0] > 950);
    assert!(last("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNB1KBNR w KQkq - 0 1")[2] > 950);
    assert!(last("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1")[1] > 500);
}

/// `AvoidDraws` and `KeepPieces` change the game while they are set, leave
/// nothing behind, and are no part of an analysis; a drawn position is still
/// shown as 0.
#[test]
fn a_will_to_win() {
    let mut app = App::start();
    let set = |avoid: i32, keep: i32| format!("setoption name AvoidDraws value {avoid}\nsetoption name KeepPieces value {keep}\n");
    let think = "ucinewgame\nposition fen r1bq1rk1/pp2bppp/2n1pn2/2pp4/3P4/2PBPN2/PP1N1PPP/R1BQ1RK1 w - - 0 8\ngo depth 9";
    let heard = |lines: Vec<String>| -> Vec<(i64, i64, String)> {
        let infos = lines.iter().filter(|l| l.starts_with("info depth"));
        infos.map(|l| (worth(l), number(l, "nodes"), first_move(l).to_string())).collect()
    };
    let plain = heard(app.ask(think, "bestmove"));
    let willing = heard(app.ask(&(set(20, 30) + think), "bestmove"));
    assert_ne!(plain, willing);
    // The analysis of the same position is the plain one.
    app.send(&think.replace("go depth 9", "go infinite depth 9"));
    pause(500);
    assert_eq!(plain, heard(app.ask("stop", "bestmove")));
    assert_eq!(plain, heard(app.ask(&(set(0, 0) + think), "bestmove")));
    let drawn = "position fen 8/8/8/8/8/4k3/8/4K1N1 w - - 0 1\ngo depth 5";
    let lines = app.ask(&(set(50, 50) + drawn), "bestmove");
    assert_eq!(worth(&lines[lines.len() - 2]), 0);
    let lines = app.ask("setoption name AvoidDraws value many\nposition startpos\ngo depth 3", "bestmove");
    assert!(lines[0].starts_with("info string unknown option or bad value"), "{lines:?}");
}

/// What an impatient app sends: a stop right after the start, a new game or
/// an option in the middle of a search. Every search is answered once, and
/// the engine goes on.
#[cfg(not(single))]
#[test]
fn interrupted_searches() {
    let mut app = App::start();
    app.send("setoption name MultiPV value 2\nposition startpos");
    for threads in [1, 4] {
        app.send(&format!("setoption name Threads value {threads}"));
        for go in ["go infinite", "go ponder wtime 1000 btime 1000", "go wtime 60000 btime 60000", "go mate 3"] {
            for wait in [0, 0, 30] {
                for then in [
                    "stop",
                    "ucinewgame",
                    "position startpos",
                    "setoption name Clear Hash",
                    "setoption name Hash value 8",
                    "setoption name EvalFile value <built-in>",
                ] {
                    app.send(go);
                    pause(wait);
                    // These wait for the end of the search or change nothing.
                    app.send("setoption name UCI_ShowWDL value true\nsetoption name MultiPV value 3\nsetoption name Ponder value true");
                    app.send(then);
                    let answers = app.rest().iter().filter(|l| l.starts_with("bestmove")).count();
                    assert_eq!(answers, 1, "{go}, {then}");
                }
            }
        }
    }
    groups(&app.ask("go depth 4", "bestmove"), 3);
}

/// A score without a bound is one that a search with all the time in the world
/// reports as well, after as many nodes: an iteration that the clock cuts short
/// says so. The move played is that of the last line.
#[test]
fn a_shortened_search_names_its_bound() {
    let mut app = App::start();
    app.send("setoption name NodeTime value 100");
    // All but the speed and the time.
    let said = |line: &str| {
        let (head, tail) = (line.find(" nps ").unwrap(), line.find(" pv ").unwrap());
        format!("{}{}", &line[..head], &line[tail..])
    };
    let first = ["", "e2e4", "e2e4 e7e5", "e2e4 c7c5", "e2e4 e7e6", "e2e4 c7c6", "d2d4", "d2d4 d7d5", "d2d4 g8f6", "c2c4", "c2c4 e7e5", "g1f3"];
    // By the rules of the search none to four of these twelve are cut short, and another clock
    // changes little, for the tree is the same: more openings until there were two.
    let more = ["e7e5", "c7c5", "e7e6", "c7c6", "d7d5", "g8f6", "d7d6", "g7g6", "b7b6", "b8c6"].into_iter().flat_map(|reply| {
        ["d2d4", "c2c4", "g1f3", "e2e4", "e2e3", "d2d3", "b2b3", "g2g3", "b1c3", "f2f4"].map(|mv| format!("{mv} {reply}"))
    });
    let mut shortened = 0;
    for (n, moves) in first.map(String::from).into_iter().chain(more).enumerate() {
        if n >= first.len() && shortened > 1 {
            break;
        }
        let position = format!("ucinewgame\nposition startpos moves {moves}\ngo ");
        let mut hurried = app.ask(&format!("{position}wtime 10000 btime 10000 winc 100 binc 100"), "bestmove");
        let best = hurried.pop().unwrap();
        let last = hurried.last().unwrap();
        assert_eq!(first_move(&best), first_move(last), "{moves}");
        let calm: Vec<_> = app.ask(&format!("{position}depth {}", number(last, "depth")), "bestmove");
        let calm: Vec<_> = calm.iter().filter(|l| l.starts_with("info depth")).map(|l| said(l)).collect();
        for line in &hurried {
            if line.contains(" lowerbound ") {
                shortened += 1;
            } else {
                assert!(calm.contains(&said(line)), "{moves}: '{line}' is not in {calm:#?}");
            }
        }
    }
    assert!(shortened > 0, "none of these searches was cut short: the test says nothing");
}

/// Castling in Chess960: written as the king taking its rook in the lines and
/// the answer, understood in either form, KQkq meaning the outermost rooks.
#[test]
fn castling_in_chess960() {
    let mut app = App::start();
    let castle = |app: &mut App, position: &str, name: &str| {
        app.send(&format!("position fen {position}"));
        let heard = app.ask(&format!("go depth 6 searchmoves {name}"), "bestmove");
        let lines = heard.iter().filter(|l| l.contains(" pv ")).map(|l| field(l, "pv").unwrap().to_string());
        let mut named: Vec<String> = lines.collect();
        named.push(field(heard.last().unwrap(), "bestmove").unwrap().into());
        named.dedup();
        assert_eq!(named.len(), 1, "{heard:#?}");
        named.pop().unwrap()
    };
    let normal = "r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1";
    assert_eq!(castle(&mut app, normal, "e1g1"), "e1g1");
    assert_eq!(castle(&mut app, normal, "e1a1"), "e1c1");
    app.send("setoption name UCI_Chess960 value true");
    assert_eq!(castle(&mut app, normal, "e1g1"), "e1h1");
    // King and rook change places; a step to c1 is no castling.
    let apart = "1rk3r1/pppppppp/8/8/8/8/PPPPPPPP/1RK3R1 w KQkq - 0 1";
    assert_eq!(castle(&mut app, apart, "c1b1"), "c1b1");
    assert_eq!(castle(&mut app, apart, "c1g1"), "c1g1");
    assert_eq!(castle(&mut app, apart, "c1d1"), "c1d1");
    app.send(&format!("position fen {apart}"));
    let board = app.ask("d", "x-fen");
    assert!(board.contains(&"fen 1rk3r1/pppppppp/8/8/8/8/PPPPPPPP/1RK3R1 w GBgb - 0 1".into()), "{board:#?}");
    assert_eq!(board.last().unwrap(), &format!("x-fen {apart}"));
    app.send(&format!("position fen {apart} moves c1b1 c8g8"));
    let board = app.ask("d", "key");
    assert!(board.contains(&"fen 1r3rk1/pppppppp/8/8/8/8/PPPPPPPP/2KR2R1 w - - 2 2".into()), "{board:#?}");
    // The option off again: the rooks' files still say it all.
    app.send("setoption name UCI_Chess960 value false");
    assert_eq!(castle(&mut app, "1rk3r1/pppppppp/8/8/8/8/PPPPPPPP/1RK3R1 w GBgb - 0 1", "c1b1"), "c1b1");
}
