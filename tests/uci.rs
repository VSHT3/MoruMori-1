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
