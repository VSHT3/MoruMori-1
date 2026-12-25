//! One word more than UCI has, so that an app or a web page needs no rules of
//! chess: `board e2e4 e7e5` tells what the board looks like after these moves
//! from the starting position.

use crate::play;
use crate::position::Position;
use std::fmt::Write;

/// The answer to `board` and `moves`, one line.
pub fn board<'a>(moves: impl Iterator<Item = &'a str>) -> String {
    describe(moves).unwrap_or_else(|e| format!("board error {e}"))
}

/// `board <pieces> <w|b> <check|quiet> moves <uci>=<san> .. played <san> .. end <words>`:
/// the pieces as in a FEN, the side to move, whether it is in check, its
/// moves, the moves so far and, only if the game is over, why.
fn describe<'a>(moves: impl Iterator<Item = &'a str>) -> Result<String, String> {
    let mut pos = Position::startpos();
    let (mut history, mut played) = (Vec::new(), String::new());
    for m in moves {
        let mv = pos.parse_move(m).ok_or_else(|| format!("illegal move '{m}'"))?;
        let _ = write!(played, " {}", play::san(&pos, mv));
        history.push(pos.hash);
        pos.make(mv);
    }
    let fen = pos.fen();
    let mut fen = fen.split(' ');
    let (pieces, side) = (fen.next().unwrap_or_default(), fen.next().unwrap_or_default());
    let check = if pos.in_check() { "check" } else { "quiet" };
    let mut line = format!("board {pieces} {side} {check} moves");
    let end = play::ending(&pos, &history);
    if end.is_none() {
        for &mv in pos.legal_moves().as_slice() {
            let _ = write!(line, " {}={}", mv.to_uci(), play::san(&pos, mv));
        }
    }
    let _ = write!(line, " played{played}");
    if let Some(words) = end {
        let _ = write!(line, " end {words}");
    }
    Ok(line)
}
