//! Plays the UCI protocol against the engine's own binary, as a chess app does.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Longer than any answer below takes, also on a busy machine.
const PATIENCE: Duration = Duration::from_secs(60);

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

    /// Everything the engine says up to the first line that starts with `last`.
    fn until(&mut self, last: &str) -> Vec<String> {
        let mut heard: Vec<String> = Vec::new();
        while !heard.last().is_some_and(|l| l.starts_with(last)) {
            match self.lines.recv_timeout(PATIENCE) {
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

/// The word after `name` in a line of the engine.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(' ').skip_while(|w| *w != name).nth(1)
}

fn number(line: &str, name: &str) -> i64 {
    field(line, name).and_then(|w| w.parse().ok()).unwrap_or_else(|| panic!("no {name} in '{line}'"))
}

/// The limit is on what all threads search together, as the node counts the
/// engine reports are.
#[test]
fn node_limit_counts_all_threads() {
    let mut app = App::start();
    app.send("setoption name Threads value 4");
    let heard = app.ask("position startpos\ngo nodes 400000", "bestmove");
    let seen = number(&heard[heard.len() - 2], "nodes");
    assert!(seen < 480_000, "{seen}");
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
    let bundled = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/MoruMori-1.nnue");
    let mut bytes = std::fs::read(bundled).unwrap();
    let middle = bytes.len() / 4;
    bytes[middle..middle + 100_000].reverse();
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
    let megabytes = |app: &App| {
        let out = Command::new("ps").args(["-o", "rss=", "-p", &app.child.id().to_string()]).output().ok()?;
        String::from_utf8(out.stdout).ok()?.trim().parse::<i64>().ok().map(|kb| kb >> 10)
    };
    let before = megabytes(&app);
    for _ in 0..5 {
        load(&mut app, "<built-in>");
        assert_eq!(bare(&mut app), first);
        load(&mut app, other);
        assert_eq!(bare(&mut app), second);
    }
    load(&mut app, "no such file");
    assert!(app.rest().iter().any(|l| l.contains("cannot read")));
    assert_eq!(bare(&mut app), second);
    if let (Some(before), Some(after)) = (before, megabytes(&app)) {
        assert!(after < before + 40, "{before} MB, then {after}");
    }
    let _ = std::fs::remove_file(other);
}

/// The first move of the line in an `info`, or of `bestmove`.
fn first_move(line: &str) -> &str {
    field(line, "pv").or(field(line, "bestmove")).unwrap_or_else(|| panic!("no move in '{line}'"))
}

/// Reported lines of a finished search, a group for every report of `count`
/// lines: numbered, for different moves, best first, played by `bestmove`.
fn groups(heard: &[String], count: usize) -> Vec<&[String]> {
    let (best, lines) = heard.split_last().unwrap();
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
#[test]
fn stop_between_the_lines() {
    let mut app = App::start();
    app.send("setoption name Threads value 2\nsetoption name MultiPV value 4\nposition startpos moves e2e4 c7c5");
    for pause in [20, 33, 51, 78, 94, 120, 151, 187, 222, 260] {
        app.send("ucinewgame\nposition startpos moves e2e4 c7c5\ngo infinite");
        std::thread::sleep(Duration::from_millis(pause / 2));
        app.send("setoption name MultiPV value 2");
        std::thread::sleep(Duration::from_millis(pause / 2));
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
