//! What a web page calls (web/engine.js). Text goes in through `room` and comes
//! out as standard output, one line at a time. Every call returns when its
//! work is done: a search runs in a worker, or the page would stand still.

use crate::uci::{self, Engine};
use crate::{attacks, nnue, play, position, search};
use std::sync::Mutex;

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
static INBOX: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Once, before all others.
#[unsafe(no_mangle)]
extern "C" fn start() {
    attacks::init();
    position::init_cuckoo();
    search::init_tables();
    *ENGINE.lock().unwrap() = Some(uci::start());
}

/// Where the page writes `len` bytes for the next call.
#[unsafe(no_mangle)]
extern "C" fn room(len: usize) -> *mut u8 {
    let mut inbox = INBOX.lock().unwrap();
    *inbox = vec![0; len];
    inbox.as_mut_ptr()
}

/// The network file is in the room. 1 if the engine can use it.
#[unsafe(no_mangle)]
extern "C" fn network() -> i32 {
    let bytes = std::mem::take(&mut *INBOX.lock().unwrap());
    match nnue::load(&bytes) {
        Ok(()) => 1,
        Err(e) => {
            println!("info string {e}");
            0
        }
    }
}

/// UCI commands are in the room, one a line.
#[unsafe(no_mangle)]
extern "C" fn uci() {
    let text = std::mem::take(&mut *INBOX.lock().unwrap());
    let mut engine = ENGINE.lock().unwrap();
    uci::serve(engine.as_mut().unwrap(), text.split(|&b| b == b'\n').map(|line| Ok(line.to_vec())));
}

/// The rules for the position last set: `fen <fen>`, `check` if the king is
/// attacked, `over <reason>` or else `move <uci> <san>` for every legal move.
#[unsafe(no_mangle)]
extern "C" fn board() {
    let engine = ENGINE.lock().unwrap();
    let engine = engine.as_ref().unwrap();
    let pos = &engine.pos;
    println!("fen {}", pos.fen());
    if pos.in_check() {
        println!("check");
    }
    if let Some(reason) = play::game_over(engine) {
        println!("over {reason}");
        return;
    }
    for &m in pos.legal_moves().as_slice() {
        println!("move {} {}", m.to_uci(), play::san(pos, m));
    }
}
