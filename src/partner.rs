//! Another build of MoruMori-1 as the opponent in data generation
//! (`datagen ... partner PATH partnernodes N`): a child process per worker,
//! spoken to in UCI. It only chooses moves; nothing it says about a
//! position is recorded.

use crate::position::Position;
use crate::types::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Held while a partner starts: until told otherwise a build takes its
/// default hash, 256 MB, which every worker's at once would be too much.
static STARTING: Mutex<()> = Mutex::new(());

/// The game in the form `position` takes: the board after the last
/// irreversible move and the moves since. No earlier position can come
/// back, so repetitions are counted right, and the partner need not replay
/// the whole game at every move.
pub struct Line {
    fen: String,
    moves: String,
}

impl Line {
    pub fn new(pos: &Position) -> Line {
        Line { fen: pos.fen(), moves: String::new() }
    }

    /// `mv` was played and led to `after`.
    pub fn push(&mut self, mv: Move, after: &Position) {
        if after.halfmove == 0 {
            *self = Line::new(after);
        } else {
            self.moves.push(' ');
            self.moves.push_str(&mv.to_uci());
        }
    }
}

pub struct Partner {
    child: Child,
    input: ChildStdin,
    /// What it prints, line by line, read by a thread that ends with it.
    output: Receiver<String>,
    nodes: u64,
    /// How long one answer may take before the partner counts as stalled.
    patience: Duration,
    /// Name and version, as it gives them.
    pub name: String,
    /// Time spent waiting for its moves.
    pub waited: Duration,
}

impl Partner {
    /// Starts the binary at `path`, to search `nodes` a move.
    pub fn start(path: &str, nodes: u64) -> Result<Partner, String> {
        // Far more than any search takes, even on a machine with other work.
        Partner::start_with(path, nodes, Duration::from_millis(20_000 + nodes / 10))
    }

    fn start_with(path: &str, nodes: u64, patience: Duration) -> Result<Partner, String> {
        let _one_at_a_time = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        let mut child = Command::new(path)
            // Our own network override is not meant for another build.
            .env_remove("MORUMORI_NET")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start {path}: {e}"))?;
        let input = child.stdin.take().unwrap();
        let printed = BufReader::new(child.stdout.take().unwrap());
        let (send, output) = channel();
        std::thread::spawn(move || {
            for line in printed.lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let mut partner = Partner { child, input, output, nodes, patience, name: String::new(), waited: Duration::ZERO };
        partner.send("uci")?;
        while let Some(line) = partner.until("uciok")? {
            if let Some(name) = line.strip_prefix("id name ") {
                partner.name = name.trim().to_string();
            }
        }
        // Data comes from our own builds only.
        if !partner.name.starts_with(crate::uci::NAME) {
            return Err(format!("{path} is '{}', not a build of {}", partner.name, crate::uci::NAME));
        }
        partner.send("setoption name Hash value 8\nisready")?;
        while partner.until("readyok")?.is_some() {}
        Ok(partner)
    }

    fn send(&mut self, line: &str) -> Result<(), String> {
        writeln!(self.input, "{line}").map_err(|e| format!("the partner does not listen: {e}"))
    }

    /// The next line it prints, or `None` once that is `last`.
    fn until(&mut self, last: &str) -> Result<Option<String>, String> {
        let line = self.output.recv_timeout(self.patience).map_err(|e| format!("no {last} from the partner: {e}"))?;
        Ok((line.trim() != last).then_some(line))
    }

    pub fn new_game(&mut self) -> Result<(), String> {
        self.send("ucinewgame")
    }

    /// Its move in `pos`, which `line` leads to.
    pub fn choose(&mut self, pos: &Position, line: &Line) -> Result<Move, String> {
        let start = Instant::now();
        let moves = if line.moves.is_empty() { "" } else { " moves" };
        let ask = format!("position fen {}{moves}{}\ngo nodes {}", line.fen, line.moves, self.nodes);
        self.send(&ask)?;
        let answer = loop {
            let left = self.patience.saturating_sub(start.elapsed());
            let line = self.output.recv_timeout(left).map_err(|e| format!("no move from the partner: {e}"))?;
            if let Some(rest) = line.strip_prefix("bestmove ") {
                break rest.split_whitespace().next().unwrap_or("").to_string();
            }
        };
        self.waited += start.elapsed();
        pos.parse_move(&answer).ok_or_else(|| format!("illegal move '{answer}' from the partner in {}", pos.fen()))
    }
}

impl Drop for Partner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A partner that crashes, stalls, sends an illegal move or is another
    /// program is an error, not a hang or a wrong move; a legal move comes
    /// through. (One test, so that no other thread starts a process while a
    /// script is still open for writing.)
    #[test]
    fn a_bad_partner_is_an_error() {
        crate::attacks::init();
        let dir = std::env::temp_dir().join(format!("morumori-partner-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pos = Position::startpos();
        let try_one = |name: &str, on_go: &str| {
            let path = dir.join("partner.sh");
            let script = format!(
                "#!/bin/sh\nwhile read -r a b; do case $a in\n\
                 uci) echo 'id name {name}'; echo uciok ;;\nisready) echo readyok ;;\ngo) {on_go} ;;\nesac; done\n"
            );
            std::fs::write(&path, script).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            let mut partner = Partner::start_with(path.to_str().unwrap(), 100, Duration::from_millis(1500))?;
            partner.new_game()?;
            partner.choose(&pos, &Line::new(&pos)).map(|mv| mv.to_uci())
        };
        let ours = concat!(env!("CARGO_PKG_NAME"), " 0.0.0");
        assert_eq!(try_one(ours, "echo info depth 1; echo bestmove e2e4").as_deref(), Ok("e2e4"));
        assert!(try_one(ours, "echo bestmove e2e5").unwrap_err().contains("illegal"));
        assert!(try_one(ours, "exit 1").unwrap_err().contains("no move"));
        assert!(try_one(ours, "exec sleep 60").unwrap_err().contains("no move"));
        assert!(try_one("Another 1.0", "echo bestmove e2e4").unwrap_err().contains("not a build"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The line handed over leads to the same position with the same
    /// history of positions that could repeat.
    #[test]
    fn line_keeps_what_can_repeat() {
        crate::attacks::init();
        let mut pos = Position::startpos();
        let mut line = Line::new(&pos);
        let mut keys = Vec::new();
        for m in ["e2e4", "e7e5", "g1f3", "b8c6", "f3g1", "c6b8", "g1f3", "b8c6", "f1c4", "f8c5", "e1g1", "g8f6", "f3e5"] {
            let mv = pos.parse_move(m).unwrap();
            keys.push(pos.hash);
            pos.make(mv);
            line.push(mv, &pos);
            let mut again = Position::from_fen(&line.fen).unwrap();
            let mut seen = Vec::new();
            for m in line.moves.split_whitespace() {
                seen.push(again.hash);
                again.make(again.parse_move(m).unwrap());
            }
            assert_eq!((again.hash, again.halfmove), (pos.hash, pos.halfmove), "after {m}");
            assert!(keys.ends_with(&seen) && seen.len() == pos.halfmove as usize, "after {m}");
        }
    }
}
