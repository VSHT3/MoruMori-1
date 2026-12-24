//! Games between settings of one tune build, many settings at once
//! (`MoruMori-1 mix`): a counting tool of this branch.
use crate::position::Position;
use crate::types::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Player {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
}

impl Player {
    fn new(cmd: &str, hash: &str) -> Player {
        let mut child = Command::new(cmd).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let to = child.stdin.take().unwrap();
        let from = BufReader::new(child.stdout.take().unwrap());
        let mut p = Player { child, to, from };
        p.say(&format!("setoption name Hash value {hash}"));
        p
    }
    fn say(&mut self, s: &str) {
        writeln!(self.to, "{s}").unwrap();
        self.to.flush().unwrap();
    }
    fn set(&mut self, options: &[(String, i32)]) {
        for (n, v) in options {
            self.say(&format!("setoption name {n} value {v}"));
        }
    }
    /// Move and score.
    fn go(&mut self, position: &str, nodes: &str) -> (String, i32) {
        self.say(position);
        self.say(&format!("go nodes {nodes}"));
        let (mut line, mut score) = (String::new(), 0);
        loop {
            line.clear();
            assert!(self.from.read_line(&mut line).unwrap() > 0, "an engine died");
            let w: Vec<&str> = line.split_whitespace().collect();
            if let Some(i) = w.iter().position(|x| *x == "score") {
                let v: i32 = w[i + 2].parse().unwrap();
                score = if w[i + 1] == "mate" { if v > 0 { 30000 - v } else { -30000 - v } } else { v };
            }
            if w.first() == Some(&"bestmove") {
                return (w[1].to_string(), score);
            }
        }
    }
}

/// Half points of White.
fn game(players: &mut [Player; 2], white: usize, fen: &str, nodes: &str) -> i32 {
    let mut pos = Position::from_fen(fen).unwrap();
    let mut seen = vec![pos.hash];
    let mut line = format!("position fen {fen} moves");
    let first = pos.stm;
    let (mut lost, mut level) = ([0; 2], 0);
    for p in players.iter_mut() {
        p.say("ucinewgame");
    }
    for ply in 0..600 {
        let white_moves = pos.stm == WHITE;
        if pos.legal_moves().len == 0 {
            return if !pos.in_check() { 1 } else if white_moves { 0 } else { 2 };
        }
        if pos.halfmove >= 100 || pos.is_insufficient_material() || seen.iter().filter(|h| **h == pos.hash).count() >= 3 {
            return 1;
        }
        let side = if white_moves { white } else { 1 - white };
        let shown = if ply == 0 { line.trim_end_matches(" moves").to_string() } else { line.clone() };
        let (mv, score) = players[side].go(&shown, nodes);
        lost[side] = if score <= -600 { lost[side] + 1 } else { 0 };
        if lost[side] >= 3 {
            return if white_moves { 0 } else { 2 };
        }
        level = if score.abs() <= 20 { level + 1 } else { 0 };
        if (ply + first) / 2 >= 34 && level >= 16 {
            return 1;
        }
        let m = pos.parse_move(&mv).unwrap_or_else(|| panic!("illegal move {mv} in {}", pos.fen()));
        pos.make(m);
        if pos.halfmove == 0 {
            seen.clear();
        }
        seen.push(pos.hash);
        line.push(' ');
        line.push_str(&mv);
    }
    1
}

/// mix ENGINE BOOK LEVERS NODES THREADS PAIRS SEED HASH [ENGINE2]. LEVERS: "name=a,b[,c];...": each
/// side of a pair draws one value of each. Output: values of both sides, points of the first (0 to 4).
pub fn mix(args: &[String]) {
    let book: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().map(String::from).collect();
    let levers: Vec<(String, Vec<i32>)> = args[2]
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (n, v) = s.split_once('=').unwrap();
            (n.trim().to_string(), v.split(',').map(|x| x.parse().unwrap()).collect())
        })
        .collect();
    let nodes = &args[3];
    let (threads, pairs, seed): (usize, usize, u64) = (args[4].parse().unwrap(), args[5].parse().unwrap(), args[6].parse().unwrap());
    let next = AtomicUsize::new(0);
    let out = Mutex::new(std::io::stdout());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let second = args.get(8).unwrap_or(&args[0]);
                let mut players = [Player::new(&args[0], &args[7]), Player::new(second, &args[7])];
                loop {
                    let k = next.fetch_add(1, Relaxed);
                    if k >= pairs {
                        break;
                    }
                    let mut x = (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED03);
                    let mut draw = |n: usize| {
                        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
                        let mut z = x;
                        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
                        ((z ^ z >> 31) % n as u64) as usize
                    };
                    let fen = book[draw(book.len())].split(';').next().unwrap();
                    let fen = if fen.split_whitespace().count() < 6 { format!("{fen} 0 1") } else { fen.to_string() };
                    let sets = [0, 1].map(|_| levers.iter().map(|(n, v)| (n.clone(), v[draw(v.len())])).collect::<Vec<_>>());
                    players[0].set(&sets[0]);
                    players[1].set(&sets[1]);
                    let points = game(&mut players, 0, &fen, nodes) + 2 - game(&mut players, 1, &fen, nodes);
                    let show = |s: &Vec<(String, i32)>| s.iter().map(|x| x.1.to_string()).collect::<Vec<_>>().join(",");
                    let mut o = out.lock().unwrap();
                    writeln!(o, "{}|{}|{points}", show(&sets[0]), show(&sets[1])).unwrap();
                    o.flush().unwrap();
                }
                for p in &mut players {
                    let _ = p.child.kill();
                    let _ = p.child.wait();
                }
            });
        }
    });
}

fn many(n: usize, threads: usize, work: impl Fn(usize) -> String + Sync) {
    let next = AtomicUsize::new(0);
    let out = Mutex::new(std::io::stdout());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(scope, || {
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        if i >= n {
                            return;
                        }
                        let text = work(i);
                        out.lock().unwrap().write_all(text.as_bytes()).unwrap();
                    }
                })
                .unwrap();
        }
    });
}

/// exam-make BOOK LINES THREADS: roots of our own play, leaves of their searches, a label for each.
pub fn exam_make(args: &[String]) {
    use crate::search::{Limits, Shared, Worker};
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(String::from).collect();
    many(args[1].parse().unwrap(), args[2].parse().unwrap(), |i| {
        let mut text = String::new();
        let line = &book[(i * 7919 + 4977) % book.len()];
        let Ok(mut pos) = Position::from_fen(line.split(';').next().unwrap()) else { return text };
        let mut w = Worker::new(0, Shared::new(16, 1));
        let mut j = Worker::new(0, Shared::new(2, 1));
        for m in 0..100 {
            if pos.legal_moves().len == 0 || pos.halfmove > 80 {
                break;
            }
            w.sh.tt.new_search();
            w.lab = m % 10 == 9;
            w.leaves.clear();
            let r = w.iterate(&pos, &Limits { nodes: Some(60_000), silent: true, ..Limits::default() });
            let mut some = false;
            for (p, _) in std::mem::take(&mut w.leaves).into_iter().step_by(3) {
                if p.legal_moves().len == 0 {
                    continue;
                }
                j.sh.tt.clear();
                j.clear();
                let q = j.iterate(&p, &Limits { nodes: Some(30_000), silent: true, ..Limits::default() });
                if q.score.abs() < 800 {
                    if !some {
                        text += &format!("R {}\n", pos.fen());
                        some = true;
                    }
                    text += &format!("{} {} {}\n", q.score, q.best.is_noisy() as i32, p.fen());
                }
            }
            if r.score.abs() > 600 {
                break;
            }
            w.keys.push(pos.hash);
            pos.make(r.best);
        }
        text
    });
}

/// exam FILE THREADS [name=value ...]: the leaves of FILE searched to depth 1 to 9 with the root's histories.
pub fn exam(args: &[String]) {
    use crate::search::{Limits, Shared, Worker};
    #[cfg(feature = "tune")]
    for a in &args[2..] {
        let (n, v) = a.split_once('=').unwrap();
        assert!(crate::params::set(n, v.parse().unwrap()), "{n}");
    }
    #[cfg(feature = "tune")]
    crate::search::init_tables();
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let mut roots: Vec<(String, Vec<String>)> = Vec::new();
    for l in text.lines() {
        match l.strip_prefix("R ") {
            Some(f) => roots.push((f.to_string(), Vec::new())),
            None => roots.last_mut().unwrap().1.push(l.to_string()),
        }
    }
    many(roots.len(), args[1].parse().unwrap(), |i| {
        let (root, leaves) = &roots[i];
        let mut w = Worker::new(0, Shared::new(2, 1));
        w.iterate(&Position::from_fen(root).unwrap(), &Limits { nodes: Some(60_000), silent: true, ..Limits::default() });
        w.keep = true;
        let mut text = String::new();
        for (k, l) in leaves.iter().enumerate() {
            let mut f = l.splitn(3, ' ');
            let (label, noisy, fen) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
            let p = Position::from_fen(fen).unwrap();
            w.sh.tt.clear();
            text += &format!("{i} {k} {label} {noisy}");
            let mut total = 0;
            for d in 1..=8 {
                let q = w.iterate(&p, &Limits { depth: Some(d), silent: true, ..Limits::default() });
                total += q.nodes;
                text += &format!(" {} {total}", q.score);
            }
            text += "\n";
        }
        text
    });
}

/// deep-make BOOK LINES THREADS LABEL: positions of our own play with a long search's word on each.
pub fn deep_make(args: &[String]) {
    use crate::search::{Limits, Shared, Worker};
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(String::from).collect();
    let label: u64 = args[3].parse().unwrap();
    many(args[1].parse().unwrap(), args[2].parse().unwrap(), |i| {
        let mut text = String::new();
        let line = &book[(i * 7919 + 2977) % book.len()];
        let Ok(mut pos) = Position::from_fen(line.split(';').next().unwrap()) else { return text };
        let mut w = Worker::new(0, Shared::new(16, 1));
        for m in 0..90 {
            if pos.legal_moves().len == 0 || pos.halfmove > 60 {
                break;
            }
            w.sh.tt.new_search();
            let r = w.iterate(&pos, &Limits { nodes: Some(20_000), silent: true, ..Limits::default() });
            if r.score.abs() > 500 {
                break;
            }
            if m % 15 == 14 && pos.legal_moves().len > 1 {
                let mut j = Worker::new(0, Shared::new(64, 1));
                let q = j.iterate(&pos, &Limits { nodes: Some(label), silent: true, ..Limits::default() });
                text += &format!("{} {} {}\n", q.score, q.best.to_uci(), pos.fen());
            }
            w.keys.push(pos.hash);
            pos.make(r.best);
        }
        text
    });
}

/// deep FILE THREADS NODES [name=value ...]: each position of FILE with 1/27, 1/9, 1/3 of NODES and all of them.
pub fn deep(args: &[String]) {
    use crate::search::{Limits, Shared, Worker};
    #[cfg(feature = "tune")]
    for a in &args[3..] {
        let (n, v) = a.split_once('=').unwrap();
        assert!(crate::params::set(n, v.parse().unwrap()), "{n}");
    }
    #[cfg(feature = "tune")]
    crate::search::init_tables();
    let nodes: u64 = args[2].parse().unwrap();
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    many(lines.len(), args[1].parse().unwrap(), |i| {
        let mut f = lines[i].splitn(3, ' ');
        let (label, best, fen) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
        let p = Position::from_fen(fen).unwrap();
        let mut w = Worker::new(0, Shared::new(16, 1));
        let mut text = format!("{i} {label} {best}");
        for part in [27, 9, 3, 1] {
            // Tables stay, as if one search were read at four moments.
            w.keep = part != 27;
            let r = w.iterate(&p, &Limits { nodes: Some(nodes / part), silent: true, ..Limits::default() });
            text += &format!(" {} {} {}", r.score, r.best.to_uci(), r.depth);
        }
        text + "\n"
    });
}

/// lean BOOK LINES THREADS LABEL [name=value ...]: evaluated leaves, the window there, and a longer search's word.
pub fn lean(args: &[String]) {
    use crate::search::{Limits, Shared, Worker};
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(String::from).collect();
    let label: u64 = args[3].parse().unwrap();
    many(args[1].parse().unwrap(), args[2].parse().unwrap(), |i| {
        let mut text = String::new();
        let line = &book[(i * 7919 + 5977) % book.len()];
        let Ok(mut pos) = Position::from_fen(line.split(';').next().unwrap()) else { return text };
        let mut w = Worker::new(0, Shared::new(16, 1));
        let mut j = Worker::new(0, Shared::new(2, 1));
        for m in 0..80 {
            if pos.legal_moves().len == 0 || pos.halfmove > 80 {
                break;
            }
            w.sh.tt.new_search();
            w.lab = m % 10 == 9;
            w.leaves.clear();
            let r = w.iterate(&pos, &Limits { nodes: Some(if w.lab { 100_000 } else { 10_000 }), silent: true, ..Limits::default() });
            for (p, v) in std::mem::take(&mut w.leaves).into_iter().step_by(2) {
                if p.legal_moves().len == 0 {
                    continue;
                }
                j.sh.tt.clear();
                j.clear();
                let q = j.iterate(&p, &Limits { nodes: Some(label), silent: true, ..Limits::default() });
                let v: Vec<String> = v[..7].iter().map(|x| x.to_string()).collect();
                text += &format!("{i} {m} {} {} {}\n", q.score, q.best.is_noisy() as i32, v.join(" "));
            }
            if r.score.abs() > 600 {
                break;
            }
            w.keys.push(pos.hash);
            pos.make(r.best);
        }
        text
    });
}
