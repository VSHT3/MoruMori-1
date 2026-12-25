//! The engine's side of host.c (`--features hosted`): what it asks of the
//! program around it.

use crate::single::News;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[link(wasm_import_module = "host")]
unsafe extern "C" {
    safe fn heard() -> i32;
    fn network(at: *mut u8, room: usize) -> usize;
}

/// A search that prints nothing (`bench`, `play`) is not the GUI's to stop.
static LISTENS: AtomicBool = AtomicBool::new(false);

/// `single::listen`: no if nothing can be heard before the search ends.
pub fn listen(silent: bool) -> bool {
    let hears = !silent && heard() >= 0;
    LISTENS.store(hears, Relaxed);
    hears
}

pub fn news() -> News {
    match LISTENS.load(Relaxed).then(|| heard()) {
        // A `stop`, `quit` or the end of the input waits there.
        Some(1) => News::Stop,
        // A `ponderhit` has been taken from it.
        Some(2) => News::PonderHit,
        _ => News::Nothing,
    }
}

/// The network file; empty if the host has none.
pub fn network_file() -> Vec<u8> {
    // SAFETY: with no room the host writes nothing and says how much it
    // needs; the second call may write that many bytes and returns how
    // many it wrote.
    unsafe {
        let mut bytes = vec![0; network(std::ptr::null_mut(), 0)];
        let written = network(bytes.as_mut_ptr(), bytes.len());
        bytes.truncate(written);
        bytes
    }
}
