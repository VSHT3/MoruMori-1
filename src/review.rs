//! Offline review of our annotated fastchess matches. Never used during play.
use crate::play::parse_user_move;
use crate::position::Position;
use crate::search::Limits;
use crate::types::*;
use crate::uci::Engine;
use std::io::{BufRead, BufReader};

// Only the formats produced by our match scripts. Compare two reports from
// the same player, not evaluations from two different builds or networks.
fn candidate(game: &str) -> Result<Option<(Position, Vec<u64>, Move, i32)>, String> {
    let tag = |key: &str| {
        let prefix = format!("[{key} \"");
        game.lines().find_map(|l| l.strip_prefix(&prefix)?.strip_suffix("\"]"))
            .ok_or_else(|| format!("missing {key} tag"))
    };
    if !matches!(tag("Result")?, "1-0" | "0-1" | "1/2-1/2") {
        return Ok(None);
    }
    let side = match (tag("White")?, tag("Black")?) {
        ("MoruMori-1", "MoruMori-base") | ("new", "base") | ("plus", "minus") => WHITE,
        ("MoruMori-base", "MoruMori-1") | ("base", "new") | ("minus", "plus") => BLACK,
        _ => return Err("expected a MoruMori baseline, SPRT or SPSA match".into()),
    };
    let mut pos = Position::from_fen(tag("FEN")?)?;
    let (_, text) = game.split_once("\n\n").ok_or("missing movetext")?;
    let mut moves = Vec::new();
    for turn in text.split_terminator('}') {
        let Some((before, comment)) = turn.split_once('{') else { break };
        let san = before.split_whitespace().last().ok_or("missing move")?;
        // Mate distances are not centipawns. Don't mix them into swing sizes.
        let cp = comment.split_once('/').and_then(|(v, _)| v.parse::<f64>().ok())
            .map(|v| (100.0 * v).round() as i32);
        moves.push((san, cp));
    }
    if tag("PlyCount")?.parse::<usize>().ok() != Some(moves.len()) {
        return Err("expected one fastchess annotation per ply".into());
    }
    // One lead per game. Avoid spending the review budget on already lost
    // or trivially won positions. An evaluation drop alone proves nothing.
    let worst = moves.windows(3).enumerate().skip(pos.stm ^ side).step_by(2)
        .filter_map(|(i, w)| {
            let before = w[0].1?;
            let drop = before - w[2].1?;
            (before.abs() <= 300 && drop >= 100).then_some((drop, i))
        }).max();
    let Some((drop, ply)) = worst else { return Ok(None) };
    let mut history = Vec::with_capacity(ply);
    for &(san, _) in &moves[..ply] {
        let mv = parse_user_move(&pos, san)?;
        history.push(pos.hash);
        pos.make(mv);
    }
    let played = parse_user_move(&pos, moves[ply].0)?;
    Ok(Some((pos, history, played, drop)))
}

// Independent child searches, including repetition history, scored from the
// original mover's perspective. Root searches don't adjudicate terminal draws.
fn after(engine: &mut Engine, pos: Position, mv: Move, limits: &Limits) -> i32 {
    engine.new_game();
    engine.pos = pos;
    engine.push_move(mv);
    let child = &engine.pos;
    let score = if child.legal_moves().len == 0 {
        if child.in_check() { MATE - 1 } else { 0 }
    } else if child.halfmove >= 100 || child.is_insufficient_material()
        || engine.history.iter().filter(|&&key| key == child.hash).count() >= 2
    {
        0
    } else {
        -engine.go_sync(limits.clone()).score
    };
    engine.history.pop();
    score
}

fn display(score: i32) -> String {
    if score.abs() >= MATE_IN_MAX {
        return if score > 0 { "winning mate" } else { "losing mate" }.into();
    }
    score.to_string()
}

fn review(engine: &mut Engine, game: &str, id: usize, limits: &Limits) -> Result<(), String> {
    let Some((pos, history, played, drop)) = candidate(game)? else { return Ok(()) };
    engine.new_game();
    engine.pos = pos;
    engine.history = history;
    let suggested = engine.go_sync(limits.clone()).best;
    if suggested == played { return Ok(()) }
    let actual = after(engine, pos, played, limits);
    let alternative = after(engine, pos, suggested, limits);
    if alternative - actual >= 100 {
        let kind = if suggested.is_noisy() { "capture/promotion" } else { "quiet" };
        println!("{id}\t{drop}\t{}\t{}\t{}\t{}\t{kind}\t{}", played.to_uci(), display(actual),
                 suggested.to_uci(), display(alternative), pos.fen());
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let usage = "usage: MoruMori-1 review <match.pgn> [nodes per search, minimum 1000]";
    let (path, nodes) = match args {
        [path] => (path, 100_000),
        [path, n] => (path, n.parse::<u64>().ok().filter(|&v| v >= 1000).ok_or(usage)?),
        _ => return Err(usage.into()),
    };
    let input = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut engine = Engine::new(8, 1);
    let limits = Limits { nodes: Some(nodes), silent: true, ..Limits::default() };
    let mut game = String::new();
    let mut id = 0;
    println!("game\tswing_cp\tplayed\tplayed_cp\talternative\talternative_cp\tkind\tfen");
    for line in BufReader::new(input).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.starts_with("[Event ") {
            if id > 0 {
                review(&mut engine, &game, id, &limits).map_err(|e| format!("game {id}: {e}"))?;
                game.clear();
            }
            id += 1;
        }
        game.push_str(&line);
        game.push('\n');
    }
    if id == 0 { return Err("no fastchess games found".into()) }
    review(&mut engine, &game, id, &limits).map_err(|e| format!("game {id}: {e}"))
}
