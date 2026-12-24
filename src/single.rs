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
#[cfg(feature = "console")]
pub use crate::console::nanos;

/// Nanoseconds since some fixed moment, never going back.
#[cfg(not(feature = "console"))]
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
        Duration::from_nanos(nanos().saturating_sub(self.0))
    }
    pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}

/// A 64-bit number with the face of an atomic one, for processors that have
/// none so wide (the PlayStation Portable, the Wii).
#[cfg(not(target_has_atomic = "64"))]
#[repr(transparent)]
pub struct Lone<T>(std::cell::Cell<T>);

#[cfg(not(target_has_atomic = "64"))]
pub type AtomicU64 = Lone<u64>;
#[cfg(not(target_has_atomic = "64"))]
pub type AtomicI64 = Lone<i64>;

// SAFETY: a build with `cfg(single)` never starts a second thread.
#[cfg(not(target_has_atomic = "64"))]
unsafe impl<T> Sync for Lone<T> {}

#[cfg(not(target_has_atomic = "64"))]
impl<T: Copy + std::ops::Add<Output = T>> Lone<T> {
    pub const fn new(v: T) -> Lone<T> {
        Lone(std::cell::Cell::new(v))
    }
    #[inline(always)]
    pub fn load(&self, _: std::sync::atomic::Ordering) -> T {
        self.0.get()
    }
    #[inline(always)]
    pub fn store(&self, v: T, _: std::sync::atomic::Ordering) {
        self.0.set(v);
    }
    pub fn fetch_add(&self, v: T, _: std::sync::atomic::Ordering) -> T {
        self.0.replace(self.0.get() + v)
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
