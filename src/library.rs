//! The engine inside another program, which talks UCI with it through three
//! C functions (apple/Door/morumori.h). Built by `--features library`.
//!
//! - Every line the engine prints goes to a function of the host; standard
//!   input and output stay the host's.
//! - `quit` ends the engine's thread, not the program.
//! - One word more than UCI has, `board` (src/board.rs), so that the host
//!   needs no rules of chess.

// The text board and what else only the program uses.
#![allow(dead_code)]

/// These two take the place of the standard ones in every module below.
macro_rules! println {
    ($($text:tt)*) => { $crate::say(&format!($($text)*)) };
}
macro_rules! print {
    ($($text:tt)*) => { $crate::say(&format!($($text)*)) };
}

mod answers;
mod attacks;
mod bench;
mod board;
mod eval;
mod journal;
mod machine;
mod menace;
mod nnue;
mod params;
#[cfg(pawn_pairs)]
mod pawn_pairs;
mod play;
mod position;
mod search;
mod story;
#[cfg(threats)]
mod threats;
mod tide;
mod tt;
mod types;
mod uci;

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::mpsc::{Sender, channel};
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
    let thread = std::thread::spawn(move || uci::serve(&mut uci::start(), lines.into_iter().map(Ok)));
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
        say(&board::board(words));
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
