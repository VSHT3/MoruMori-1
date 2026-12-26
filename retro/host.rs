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

/// The network file from its beginning, a piece at a time: there may be no
/// room for all of it beside the network. Empty if the host has none.
pub struct NetworkFile(());

impl NetworkFile {
    pub fn open() -> NetworkFile {
        // SAFETY: with no room the host writes nothing and starts again.
        unsafe { network(std::ptr::null_mut(), 0) };
        NetworkFile(())
    }
}

impl std::io::Read for NetworkFile {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        if to.is_empty() {
            return Ok(0);
        }
        // SAFETY: the host may write that many bytes and returns how many it
        // wrote, 0 at the end.
        Ok(unsafe { network(to.as_mut_ptr(), to.len()) })
    }
}
