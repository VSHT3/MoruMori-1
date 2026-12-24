//! A host without threads (`cfg(single)`, set by build.rs: WebAssembly, UEFI
//! or `--features single`). The search runs on the thread that asks for it:
//!
//! - `go` returns when the move is found, so nobody can say `stop`, and one
//!   without an end of its own (`go infinite`) gets `ENDLESS_MS`;
//! - the search runs on a stack of its own size (`roomy`), whatever little
//!   the host gave the caller;
//! - the time comes from `nanos` alone: a host without `std`'s clock changes
//!   that one function;
//! - modes that need several threads or write files (`datagen`, `relabel`,
//!   the journal of games) are not built.

use std::time::Duration;

/// How long a search thinks that nothing else would end.
pub const ENDLESS_MS: u64 = 10_000;

/// Nanoseconds since some fixed moment, never going back.
pub fn nanos() -> u64 {
    static FIRST: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    FIRST.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

/// The part of `std::time::Instant` that the engine uses, on `nanos`.
#[derive(Clone, Copy)]
pub struct Instant(u64);

impl Instant {
    pub fn now() -> Instant {
        Instant(nanos())
    }
    pub fn elapsed(&self) -> Duration {
        Instant::now().saturating_duration_since(*self)
    }
    pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}

/// The program around a hosted engine (`--features hosted`): retro/host.c.
#[cfg(feature = "hosted")]
pub mod host {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    #[link(wasm_import_module = "host")]
    unsafe extern "C" {
        safe fn heard() -> i32;
        fn network(at: *mut u8, room: usize) -> usize;
    }

    /// What the input says to a running search.
    pub enum News {
        Nothing,
        /// A `stop`, `quit` or the end of the input waits there.
        Stop,
        /// A `ponderhit` has been taken from it.
        PonderHit,
    }

    /// A search that prints nothing (`bench`, `play`) is not the GUI's to stop.
    static LISTENS: AtomicBool = AtomicBool::new(false);

    /// Whether to listen from now on. False if nothing can be heard.
    pub fn listen(yes: bool) -> bool {
        let hears = yes && heard() >= 0;
        LISTENS.store(hears, Relaxed);
        hears
    }

    pub fn news() -> News {
        match LISTENS.load(Relaxed).then(|| heard()) {
            Some(1) => News::Stop,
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
}

/// Runs `f` with room for the deepest search: under 4 KB a ply, so half a
/// megabyte. WebAssembly has one stack, whose size build.rs asks for;
/// elsewhere a new one is taken from the heap and given back, because the
/// caller's may be small (UEFI promises 128 KB).
pub fn roomy<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(all(any(target_arch = "x86_64", target_arch = "aarch64"), not(windows)))]
    return own_stack::run(f);
    #[cfg(not(all(any(target_arch = "x86_64", target_arch = "aarch64"), not(windows))))]
    f()
}

#[cfg(all(any(target_arch = "x86_64", target_arch = "aarch64"), not(windows)))]
mod own_stack {
    use std::alloc::{Layout, alloc, dealloc, handle_alloc_error};

    const LAYOUT: Layout = match Layout::from_size_align(8 << 20, 4096) {
        Ok(l) => l,
        Err(_) => panic!(),
    };

    /// What `f` is and where its answer goes, for the far side of the switch.
    struct Call<F, R> {
        f: Option<F>,
        answer: Option<R>,
    }

    extern "C" fn enter<F: FnOnce() -> R, R>(call: *mut Call<F, R>) {
        // SAFETY: `run` waits for the return with `call` alive and untouched.
        let call = unsafe { &mut *call };
        call.answer = call.f.take().map(|f| f());
    }

    pub fn run<R, F: FnOnce() -> R>(f: F) -> R {
        let mut call = Call { f: Some(f), answer: None };
        let (call_at, enter) = (&raw mut call, enter::<F, R> as extern "C" fn(*mut Call<F, R>));
        // SAFETY: the stack pointer moves to the end of a fresh, aligned
        // block for the length of one call and then back to where it was,
        // kept in a register that the called function must preserve. A panic
        // does not unwind through here: release builds abort.
        unsafe {
            let bottom = alloc(LAYOUT);
            if bottom.is_null() {
                handle_alloc_error(LAYOUT);
            }
            let top = bottom.add(LAYOUT.size());
            #[cfg(target_arch = "x86_64")]
            core::arch::asm!(
                "mov r12, rsp",
                "mov rsp, {top}",
                // The 32 bytes the Windows convention, which UEFI follows,
                // lets the called function write above its return address.
                "sub rsp, 32",
                "call {enter}",
                "mov rsp, r12",
                top = in(reg) top,
                enter = in(reg) enter,
                in("rdi") call_at,
                in("rcx") call_at,
                out("r12") _,
                clobber_abi("C"),
            );
            #[cfg(target_arch = "aarch64")]
            core::arch::asm!(
                "mov x20, sp",
                "mov sp, {top}",
                "blr {enter}",
                "mov sp, x20",
                top = in(reg) top,
                enter = in(reg) enter,
                in("x0") call_at,
                out("x20") _,
                clobber_abi("C"),
            );
            dealloc(bottom, LAYOUT);
        }
        call.answer.expect("the search did not return")
    }
}

#[cfg(test)]
mod tests {
    use crate::position::Position;
    use crate::search::{Limits, Shared, Worker, go};

    /// A caller with the little stack UEFI promises can still search deep.
    #[test]
    fn searches_from_a_small_stack() {
        crate::tests::init();
        let caller = std::thread::Builder::new().stack_size(128 << 10).spawn(|| {
            let mut workers = vec![Worker::new(0, Shared::new(8, 1))];
            let pos = Position::from_fen("8/k7/3p4/p2P1p2/P2P1P2/8/8/K7 w - - 0 1").unwrap();
            go(&mut workers, &pos, &Limits { movetime: Some(500), silent: true, ..Limits::default() }, |_| ())
        });
        assert!(caller.unwrap().join().unwrap().depth >= 10);
    }
}
