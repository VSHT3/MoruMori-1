//! A host without threads (`cfg(single)`, set by build.rs: WebAssembly, UEFI
//! or `--features single`). The search runs on the thread that asks for it:
//!
//! - `go` returns when the move is found. Where nobody can say `stop` before,
//!   a search without an end of its own (`go infinite`) gets `ENDLESS_MS`;
//! - the search runs on a stack of its own size (`roomy`), whatever little
//!   the host gave the caller;
//! - modes that need several threads or write files (`datagen`, `relabel`,
//!   the journal of games) are not built.
//!
//! What a host does its own way it brings in its own folder, and nothing else
//! in the engine knows of it: `nanos`, if `std` has no clock there (boot/,
//! consoles/); `listen` and `news`, if it hears something while the engine
//! thinks (retro/, consoles/). The network is in the program or, with the
//! feature `net-apart`, comes from the host.

use crate::position::Position;
use crate::search::{Limits, SearchResult, Shared, Worker};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// How long a search thinks that nothing else would end.
pub const ENDLESS_MS: u64 = 10_000;

/// Nanoseconds since some fixed moment, never going back.
#[cfg(not(any(target_os = "uefi", feature = "console")))]
pub fn nanos() -> u64 {
    static FIRST: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    FIRST.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

#[cfg(target_os = "uefi")]
pub use crate::boot::nanos;
#[cfg(feature = "console")]
pub use crate::console::nanos;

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

/// What a running search is told.
#[cfg_attr(not(feature = "hosted"), allow(dead_code))]
pub enum News {
    Nothing,
    Stop,
    /// The move that `go ponder` expected was played.
    PonderHit,
}

#[cfg(feature = "hosted")]
#[path = "../retro/host.rs"]
pub mod host;
#[cfg(feature = "console")]
use crate::console as host;
#[cfg(not(any(feature = "hosted", feature = "console")))]
mod host {
    /// Whether a search that begins now can be told something.
    pub fn listen(_silent: bool) -> bool {
        false
    }
    /// What there is to tell since the last call.
    pub fn news() -> super::News {
        super::News::Nothing
    }
}
use host::{listen, news};

/// The search calls this again and again.
#[inline]
pub fn hear(sh: &Shared) {
    match news() {
        News::Nothing => {}
        News::Stop => sh.stop.store(true, Relaxed),
        News::PonderHit => {
            sh.hit.lock().unwrap().get_or_insert_with(Instant::now);
        }
    }
}

/// `search::go` on this thread.
pub fn go(workers: &mut [Worker], pos: &Position, limits: &Limits, answer: impl FnOnce(&SearchResult)) -> SearchResult {
    let mut limits = limits.clone();
    let hears = listen(limits.silent);
    if !hears {
        limits.ponder = false;
        let ends = limits.depth.is_some() || limits.nodes.is_some() || limits.soft_nodes.is_some();
        if limits.infinite || !(ends || limits.movetime.is_some() || limits.time[pos.stm].is_some()) {
            limits.movetime = Some(limits.movetime.unwrap_or(ENDLESS_MS));
        }
    }
    let sh = workers[0].sh.clone();
    sh.tt.new_search();
    for n in &sh.nodes {
        n.store(0, Relaxed);
    }
    #[cfg(all(target_os = "uefi", target_arch = "x86_64"))]
    let result = crate::boot::cores::search(workers, pos, &limits);
    #[cfg(not(all(target_os = "uefi", target_arch = "x86_64")))]
    let result = roomy(|| workers[0].iterate(pos, &limits));
    // As with threads: these two wait for their word.
    while hears && (limits.infinite || limits.ponder && sh.hit.lock().unwrap().is_none()) && !sh.stop.load(Relaxed) {
        hear(&sh);
    }
    answer(&result);
    result
}

/// 64-bit numbers with the face of atomic ones, for processors that have none
/// so wide (the PlayStation Portable).
#[cfg(not(target_has_atomic = "64"))]
pub mod lone {
    use std::{cell::Cell, ops::Add, sync::atomic::Ordering};

    #[repr(transparent)]
    pub struct Lone<T>(Cell<T>);
    pub type AtomicU64 = Lone<u64>;
    pub type AtomicI64 = Lone<i64>;

    // SAFETY: a build with `cfg(single)` never starts a second thread.
    unsafe impl<T> Sync for Lone<T> {}

    impl<T: Copy + Add<Output = T>> Lone<T> {
        pub const fn new(v: T) -> Lone<T> {
            Lone(Cell::new(v))
        }
        #[inline(always)]
        pub fn load(&self, _: Ordering) -> T {
            self.0.get()
        }
        #[inline(always)]
        pub fn store(&self, v: T, _: Ordering) {
            self.0.set(v);
        }
        pub fn fetch_add(&self, v: T, _: Ordering) -> T {
            self.0.replace(self.0.get() + v)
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
