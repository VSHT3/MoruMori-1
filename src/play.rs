//! Play against the engine in a terminal: `MoruMori-1 play`.

use crate::position::{Position, START_FEN};
use crate::search::Limits;
use crate::types::*;
use crate::uci::{Engine, NAME, VERSION};
use std::io::{BufRead, IsTerminal, Write};

const PIECE_LETTERS: &[u8] = b"PNBRQK";

/// Standard algebraic notation ("Nf3", "exd5", "O-O", "e8=Q+") for a legal move.
pub fn san(pos: &Position, mv: Move) -> String {
    let mut s = String::new();
    if mv.is_castle() {
        s.push_str(if mv.flag() == KING_CASTLE { "O-O" } else { "O-O-O" });
    } else {
        let pt = pos.piece_on(mv.from()) % 6;
        if pt == PAWN {
            if mv.is_capture() {
                s.push((b'a' + file_of(mv.from()) as u8) as char);
            }
        } else {
            s.push(PIECE_LETTERS[pt] as char);
            // Name the origin when another piece of the same kind could go there too.
            let (mut clash, mut same_file, mut same_rank) = (false, false, false);
            for &other in pos.legal_moves().as_slice() {
                if other.from() != mv.from()
                    && other.to() == mv.to()
                    && pos.piece_on(other.from()) % 6 == pt
                {
                    clash = true;
                    same_file |= file_of(other.from()) == file_of(mv.from());
                    same_rank |= rank_of(other.from()) == rank_of(mv.from());
                }
            }
            if clash {
                let name = square_name(mv.from());
                if !same_file {
                    s.push_str(&name[..1]);
                } else if !same_rank {
                    s.push_str(&name[1..]);
                } else {
                    s.push_str(&name);
                }
            }
        }
        if mv.is_capture() {
            s.push('x');
        }
        s.push_str(&square_name(mv.to()));
        if mv.is_promo() {
            s.push('=');
            s.push(PIECE_LETTERS[mv.promo_type()] as char);
        }
    }
    let mut next = *pos;
    next.make(mv);
    if next.in_check() {
        s.push(if next.legal_moves().len == 0 { '#' } else { '+' });
    }
    s
}

fn simplify(s: &str) -> String {
    s.chars().filter(|c| !"+#!?x=-".contains(*c)).map(|c| if c == '0' { 'O' } else { c }).collect()
}

/// Accepts algebraic ("Nf3", "exd5", "0-0") or coordinate ("g1f3", "e7e8q") input.
pub fn parse_user_move(pos: &Position, input: &str) -> Result<Move, String> {
    let legal = pos.legal_moves();
    let legal = legal.as_slice();
    let lower = input.to_ascii_lowercase();
    if let Some(m) = pos.parse_move(&lower) {
        return Ok(m);
    }
    // A promotion typed without a piece means a queen.
    if let Some(&m) = legal.iter().find(|m| m.is_promo() && m.to_uci() == format!("{lower}q")) {
        return Ok(m);
    }
    let want = simplify(input);
    let exact: Vec<Move> =
        legal.iter().copied().filter(|&m| simplify(&san(pos, m)) == want).collect();
    let found = if exact.is_empty() {
        // Forgive wrong capitalisation ("nf3") when it is unambiguous.
        let want = want.to_ascii_lowercase();
        legal
            .iter()
            .copied()
            .filter(|&m| simplify(&san(pos, m)).to_ascii_lowercase() == want)
            .collect()
    } else {
        exact
    };
    match found.len() {
        1 => Ok(found[0]),
        0 => Err(format!("'{input}' is not a legal move here")),
        _ => Err(format!(
            "'{input}' is ambiguous: {}",
            found.iter().map(|&m| san(pos, m)).collect::<Vec<_>>().join(", ")
        )),
    }
}

fn render(pos: &Position, flipped: bool, last: Option<Move>, colour: bool) -> String {
    if !colour {
        return pos.pretty();
    }
    const GLYPHS: [&str; 6] = ["♟", "♞", "♝", "♜", "♛", "♚"];
    let mut out = String::new();
    for row in 0..8 {
        let rank = if flipped { row } else { 7 - row };
        out.push_str(&format!(" {} ", rank + 1));
        for col in 0..8 {
            let file = if flipped { 7 - col } else { col };
            let sq = rank * 8 + file;
            let light = (rank + file) % 2 == 1;
            let marked = last.is_some_and(|m| m.from() == sq || m.to() == sq);
            let (r, g, b) = match (light, marked) {
                (true, false) => (235, 217, 179),
                (false, false) => (174, 137, 100),
                (true, true) => (246, 236, 124),
                (false, true) => (218, 196, 76),
            };
            out.push_str(&format!("\x1b[48;2;{r};{g};{b}m"));
            let pc = pos.piece_on(sq);
            if pc == NO_PIECE as usize {
                out.push_str("   ");
            } else {
                let fg = if pc / 6 == WHITE { "255;255;255" } else { "20;20;20" };
                out.push_str(&format!("\x1b[38;2;{fg}m {} ", GLYPHS[pc % 6]));
            }
        }
        out.push_str("\x1b[0m\n");
    }
    out.push_str(if flipped { "    h  g  f  e  d  c  b  a\n" } else { "    a  b  c  d  e  f  g  h\n" });
    out
}

/// Why the game is over, if it is.
#[inline(always)]
pub fn game_over(engine: &Engine) -> Option<String> {
    ending(&engine.pos, &engine.history)
}

/// Why a game is over at `pos`, if it is, after positions with the hashes in
/// `history`.
pub fn ending(pos: &Position, history: &[u64]) -> Option<String> {
    if pos.legal_moves().len == 0 {
        return Some(if pos.in_check() {
            format!("Checkmate. {} wins.", if pos.stm == WHITE { "Black" } else { "White" })
        } else {
            "Stalemate. Draw.".into()
        });
    }
    if pos.halfmove >= 100 {
        return Some("Draw by the fifty-move rule.".into());
    }
    if pos.is_insufficient_material() {
        return Some("Draw: not enough material to mate.".into());
    }
    if history.iter().filter(|&&h| h == pos.hash).count() >= 2 {
        return Some("Draw by threefold repetition.".into());
    }
    None
}

pub fn describe_score(score: i32, stm: usize) -> String {
    if score.abs() >= MATE_IN_MAX {
        let moves = (MATE - score.abs() + 1) / 2;
        let winner = if (score > 0) == (stm == WHITE) { "White" } else { "Black" };
        return format!("{winner} mates in {moves}");
    }
    let white = if stm == WHITE { score } else { -score };
    format!("{:+.2}", white as f64 / 100.0)
}

const HELP: &str = "\
Type a move such as e4, Nf3, exd5, O-O or e2e4. Other commands:
  undo          take back your last move (and the reply)
  new           start a new game
  flip          turn the board around
  hint          ask the engine what it would play
  time <secs>   set the engine's thinking time per move
  fen           print the position as FEN
  quit          leave";

pub fn run(args: &[String]) {
    let mut human = WHITE;
    let mut secs = 2.0f64;
    let mut threads = (crate::uci::cores() / 2).max(1);
    let mut hash = crate::uci::DEFAULT_HASH;
    let mut start_fen = START_FEN.to_string();
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1);
        match args[i].as_str() {
            "black" => human = BLACK,
            "white" => human = WHITE,
            "time" => {
                secs = next.and_then(|s| s.parse().ok()).unwrap_or(secs);
                i += 1;
            }
            "threads" => {
                threads = next.and_then(|s| s.parse().ok()).unwrap_or(threads).max(1);
                i += 1;
            }
            "hash" => {
                hash = next.and_then(|s| s.parse().ok()).unwrap_or(hash).max(1);
                i += 1;
            }
            "fen" => {
                start_fen = args[i + 1..].join(" ");
                break;
            }
            other => {
                eprintln!("unknown option '{other}'\nusage: MoruMori-1 play [white|black] [time <secs>] [threads <n>] [hash <mb>] [fen <fen>]");
                return;
            }
        }
        i += 1;
    }

    let colour = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let mut engine = Engine::new(hash, threads);
    if let Err(e) = engine.set_position(&start_fen, &[]) {
        eprintln!("bad FEN: {e}");
        return;
    }
    let mut played: Vec<String> = Vec::new();
    let mut recorded = false;
    let mut last: Option<Move> = None;
    let mut flipped = human == BLACK;
    let stdin = std::io::stdin();
    let mut input = stdin.lock().lines();

    println!("{NAME} {VERSION}: you play {}. Type 'help' for commands.\n", if human == WHITE { "White" } else { "Black" });
    loop {
        print!("{}", render(&engine.pos, flipped, last, colour));
        if let Some(reason) = game_over(&engine) {
            if !recorded && !played.is_empty() {
                #[cfg_attr(single, allow(unused_variables))]
                let result = if !engine.pos.in_check() || engine.pos.legal_moves().len != 0 {
                    1
                } else if engine.pos.stm == WHITE { 0 } else { 2 };
                #[cfg(not(single))]
                crate::journal::record(&mut crate::journal::open("terminal"), result, 0);
                recorded = true;
            }
            println!("\n{reason}  ('new' for another game, 'undo' to go back, 'quit' to leave)");
        } else if engine.pos.stm != human {
            print!("\n{NAME} is thinking...");
            let _ = std::io::stdout().flush();
            let limits = Limits {
                movetime: Some((secs * 1000.0) as u64),
                silent: true,
                ..Limits::default()
            };
            let result = engine.go_sync(limits);
            let text = san(&engine.pos, result.best);
            let positions = match result.nodes {
                n @ ..1_000_000 => format!("{}k", n / 1000),
                n => format!("{:.1}M", n as f64 / 1e6),
            };
            println!(
                "\r{NAME} plays {text}   (depth {}, evaluation {}, {positions} positions)\n",
                result.depth,
                describe_score(result.score, engine.pos.stm),
            );
            played.push(engine.pos.uci(result.best, false));
            last = Some(result.best);
            engine.push_move(result.best);
            continue;
        }

        print!("\nyour move> ");
        let _ = std::io::stdout().flush();
        let Some(Ok(line)) = input.next() else { break };
        let line = line.trim();
        let mut words = line.split_whitespace();
        match words.next() {
            None => {}
            Some("quit") | Some("exit") => break,
            Some("help") => println!("{HELP}\n"),
            Some("flip") => flipped = !flipped,
            Some("fen") => println!("{}\n", engine.pos.fen()),
            Some("new") => {
                engine.new_game();
                played.clear();
                recorded = false;
                last = None;
                engine.set_position(&start_fen, &[]).unwrap();
            }
            Some("time") => match words.next().and_then(|s| s.parse::<f64>().ok()) {
                Some(t) if t > 0.0 => {
                    secs = t;
                    println!("Thinking time set to {secs} s per move.\n");
                }
                _ => println!("usage: time <seconds>\n"),
            },
            Some("undo") => {
                // Back to the human's previous turn.
                let first = Position::from_fen(&start_fen).unwrap().stm;
                let mut n = played.len();
                while n > 0 {
                    n -= 1;
                    if first ^ (n & 1) == human {
                        break;
                    }
                }
                played.truncate(n);
                recorded = false;
                let moves: Vec<&str> = played.iter().map(|s| s.as_str()).collect();
                engine.set_position(&start_fen, &moves).unwrap();
                last = None;
            }
            Some("hint") => {
                if game_over(&engine).is_none() {
                    let limits = Limits { movetime: Some(1000), silent: true, ..Limits::default() };
                    let result = engine.go_sync(limits);
                    println!(
                        "Hint: {}  (evaluation {})\n",
                        san(&engine.pos, result.best),
                        describe_score(result.score, engine.pos.stm)
                    );
                }
            }
            Some(text) => {
                if game_over(&engine).is_some() {
                    println!("The game is over.\n");
                    continue;
                }
                match parse_user_move(&engine.pos, text) {
                    Ok(mv) => {
                        played.push(engine.pos.uci(mv, false));
                        last = Some(mv);
                        engine.push_move(mv);
                    }
                    Err(e) => println!("{e}. Type 'help' for the input format.\n"),
                }
            }
        }
    }
}
