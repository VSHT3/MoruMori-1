//! The engine inside another program, which talks UCI with it through three
//! C functions (apple/Door/morumori.h). Built by `--features library`.
//!
//! - Every line the engine prints goes to a function of the host; standard
//!   input and output stay the host's.
//! - `quit` ends the engine's thread, not the program.
//! - One word more than UCI has, so that the host needs no rules of chess:
//!   `board e2e4 e7e5` tells what the board looks like after these moves
//!   from the starting position (`board`).

// The text board and what else only the program uses.
#![allow(dead_code)]

/// These two take the place of the standard ones in every module below.
macro_rules! println {
    ($($text:tt)*) => { $crate::say(&format!($($text)*)) };
}
macro_rules! print {
    ($($text:tt)*) => { $crate::say(&format!($($text)*)) };
}

mod attacks;
mod bench;
mod eval;
mod journal;
mod nnue;
mod params;
#[cfg(pawn_pairs)]
mod pawn_pairs;
mod play;
mod position;
mod search;
#[cfg(threats)]
mod threats;
mod tt;
mod types;
mod uci;

use position::Position;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fmt::Write;
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, Once};
use std::thread::JoinHandle;

/// Where the lines go.
#[derive(Clone, Copy)]
struct Host {
    hear: extern "C" fn(*mut c_void, *const c_char),
    context: *mut c_void,
}
// SAFETY: the engine only hands `context` back to `hear`, and the header
// asks for a function that any thread may call.
unsafe impl Send for Host {}

struct Running {
    input: Sender<Vec<u8>>,
    thread: JoinHandle<()>,
}

static HOST: Mutex<Option<Host>> = Mutex::new(None);
static ENGINE: Mutex<Option<Running>> = Mutex::new(None);

thread_local! {
    /// What the host sends, on the engine's thread until `lines` takes it.
    static INPUT: RefCell<Option<Receiver<Vec<u8>>>> = const { RefCell::new(None) };
}

/// Where `uci::run` gets its lines.
fn lines() -> impl Iterator<Item = std::io::Result<Vec<u8>>> {
    INPUT.take().into_iter().flatten().map(Ok)
}

/// Gives the host each line of `text`.
fn say(text: &str) {
    // Copied, not held: the host may answer with `morumori_send`.
    let Some(host) = *HOST.lock().unwrap() else { return };
    for line in text.lines() {
        if let Ok(line) = CString::new(line) {
            (host.hear)(host.context, line.as_ptr());
        }
    }
}

/// `board <pieces> <w|b> <check|quiet> moves <uci>=<san> .. played <san> .. end <words>`:
/// the pieces as in a FEN, the side to move, whether it is in check, its
/// moves, the moves so far and, only if the game is over, why.
fn board(moves: &[&str]) -> Result<String, String> {
    let mut pos = Position::startpos();
    let (mut history, mut played) = (Vec::with_capacity(moves.len()), String::new());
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

/// Starts the engine; `hear` gets every line it prints. An engine that runs
/// already is stopped first.
#[unsafe(no_mangle)]
pub extern "C" fn morumori_start(hear: extern "C" fn(*mut c_void, *const c_char), context: *mut c_void) {
    static TABLES: Once = Once::new();
    morumori_stop();
    *HOST.lock().unwrap() = Some(Host { hear, context });
    TABLES.call_once(|| {
        attacks::init();
        position::init_cuckoo();
        search::init_tables();
        nnue::init();
    });
    let (input, lines) = channel();
    let thread = std::thread::spawn(move || {
        INPUT.set(Some(lines));
        uci::run();
    });
    *ENGINE.lock().unwrap() = Some(Running { input, thread });
}

/// Gives the engine one line. `board` is answered before this returns, on
/// the caller's thread, also while the engine thinks.
///
/// # Safety
/// `line` is a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn morumori_send(line: *const c_char) {
    // SAFETY: the caller's promise.
    let line = unsafe { CStr::from_ptr(line) };
    let text = line.to_string_lossy();
    let mut words = text.split_whitespace();
    if words.next() == Some("board") {
        match board(&words.collect::<Vec<_>>()) {
            Ok(answer) => say(&answer),
            Err(e) => say(&format!("board error {e}")),
        }
    } else if let Some(engine) = &*ENGINE.lock().unwrap() {
        // Fails only after `quit`: nobody listens any more.
        let _ = engine.input.send(line.to_bytes().to_vec());
    }
}

/// Ends a search and the engine, and returns when both are gone: `hear` is
/// not called again. Not to be called from `hear`.
#[unsafe(no_mangle)]
pub extern "C" fn morumori_stop() {
    let running = ENGINE.lock().unwrap().take();
    if let Some(Running { input, thread }) = running {
        drop(input);
        let _ = thread.join();
    }
    *HOST.lock().unwrap() = None;
}
