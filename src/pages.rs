//! Windows: large pages, 2 MB instead of 4 KB, for what a search reads at
//! random, so that the processor looks up its page tables far less often.
//!
//! Linux gives them to whoever asks (`tt::mark_huge`). Windows wants two
//! things: a user who holds the right "Lock pages in memory" (secpol.msc:
//! Local Policies, User Rights Assignment), which nobody has until an
//! administrator gives it to them, and enough memory in one piece at that
//! moment. The engine uses what is there. A right the user has
//! is switched on for this process alone; one they lack cannot be got this
//! way, and is not asked for. Without the right, or without the memory,
//! `zeroed` gives null, and its caller takes ordinary pages, each table for
//! itself. Nothing but the speed depends on it. What was given is said under UCI
//! (`held`), so that whoever set up the right sees it at work.
//!
//! Such memory is there at once, never goes to the paging file, and is not the
//! global allocator's: only `free` can give it back (`tt::free`, `tt::Own`).

use core::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};

/// TOKEN_PRIVILEGES for one of them.
#[repr(C)]
struct Privilege {
    count: u32,
    /// A LUID: two halves of a number, aligned like one of them.
    id: [u32; 2],
    attributes: u32,
}

/// MEMORYSTATUSEX.
#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    bytes: u32,
    load: u32,
    physical: u64,
    physical_free: u64,
    others: [u64; 5],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
    fn GetLargePageMinimum() -> usize;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn VirtualAlloc(address: *mut c_void, bytes: usize, kind: u32, protection: u32) -> *mut c_void;
    fn VirtualFree(address: *mut c_void, bytes: usize, kind: u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
    fn LookupPrivilegeValueW(system: *const u16, name: *const u16, id: *mut [u32; 2]) -> i32;
    fn AdjustTokenPrivileges(
        token: isize,
        disable_all: i32,
        wanted: *const Privilege,
        bytes: u32,
        before: *mut Privilege,
        bytes_before: *mut u32,
    ) -> i32;
}

/// The large pages given out and not given back: where they begin, and how many
/// bytes they are.
static GIVEN: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// How many bytes the engine now has in large pages, all its tables together.
pub fn held() -> usize {
    GIVEN.lock().unwrap().iter().map(|&(_, bytes)| bytes).sum()
}

/// Switch the right on for this process. False if the user does not hold it.
fn allowed() -> bool {
    const ADJUST_PRIVILEGES: u32 = 0x20;
    const ENABLED: u32 = 2;
    let name: Vec<u16> = "SeLockMemoryPrivilege\0".encode_utf16().collect();
    let mut wanted = Privilege { count: 1, id: [0; 2], attributes: ENABLED };
    let mut token = 0;
    // SAFETY: the name ends with a zero, every pointer is to a variable of
    // the right type or null where that is allowed, and the token is closed
    // once.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), ADJUST_PRIVILEGES, &mut token) == 0 {
            return false;
        }
        // The call succeeds without the right too: only the error code, which
        // it sets to 0 otherwise, tells (ERROR_NOT_ALL_ASSIGNED).
        let on = LookupPrivilegeValueW(null(), name.as_ptr(), &mut wanted.id) != 0
            && AdjustTokenPrivileges(token, 0, &wanted, 0, null_mut(), null_mut()) != 0
            && GetLastError() == 0;
        CloseHandle(token);
        on
    }
}

/// Whether so much memory can be locked and an eighth of the machine's still
/// be free: nobody else can use it before the engine gives it back.
fn spare(bytes: usize) -> bool {
    let mut now = MemoryStatus { bytes: size_of::<MemoryStatus>() as u32, ..Default::default() };
    // SAFETY: the structure is the one asked for and says its own size.
    unsafe { GlobalMemoryStatusEx(&mut now) != 0 && now.physical_free >= now.physical / 8 + bytes as u64 }
}

/// Memory in large pages, full of zeros, or null if there is none to be had or
/// not even half a page is wanted.
pub fn zeroed(bytes: usize) -> *mut u8 {
    const COMMIT_RESERVE_LARGE: u32 = 0x1000 | 0x2000 | 0x2000_0000;
    const READ_WRITE: u32 = 4;
    /// Their size, 0 if this process gets none.
    static PAGE: OnceLock<usize> = OnceLock::new();
    // SAFETY: a plain question.
    let page = *PAGE.get_or_init(|| if allowed() { unsafe { GetLargePageMinimum() } } else { 0 });
    if page == 0 || bytes <= page / 2 || !spare(bytes) {
        return null_mut();
    }
    let bytes = bytes.next_multiple_of(page);
    // SAFETY: new memory, wherever the system likes.
    let p = unsafe { VirtualAlloc(null_mut(), bytes, COMMIT_RESERVE_LARGE, READ_WRITE) };
    if !p.is_null() {
        GIVEN.lock().unwrap().push((p as usize, bytes));
    }
    p.cast()
}

/// Give back what `zeroed` gave. False if `p` is not from there: then nothing
/// has happened.
///
/// # Safety
/// Nobody uses the memory any more.
pub unsafe fn free(p: *mut u8) -> bool {
    const RELEASE: u32 = 0x8000;
    let mut given = GIVEN.lock().unwrap();
    let Some(i) = given.iter().position(|&(at, _)| at == p as usize) else { return false };
    given.swap_remove(i);
    // SAFETY: the beginning of a piece of its own, as the call wants it.
    unsafe { VirtualFree(p.cast(), 0, RELEASE) };
    true
}

/// Holds with the right and without it. `cargo test large_pages -- --nocapture`
/// says which it was.
#[test]
fn large_pages() {
    let bytes = 5 << 20;
    for _ in 0..3 {
        let p = zeroed(bytes);
        println!("large pages: {}", if p.is_null() { "none" } else { "given" });
        if !p.is_null() {
            assert_eq!(p as usize % (2 << 20), 0);
            // Other tests may hold some too.
            assert!(held() >= bytes);
            // SAFETY: so many bytes were asked for, and nobody else has them.
            let memory = unsafe { std::slice::from_raw_parts_mut(p, bytes) };
            assert!(memory.iter().all(|&b| b == 0));
            memory.fill(1);
            // SAFETY: the slice is not used again.
            assert!(unsafe { free(p) });
        }
        // SAFETY: not given out (any more), so nothing happens.
        assert!(!unsafe { free(p) });
    }
    assert!(zeroed(4096).is_null() && zeroed(isize::MAX as usize).is_null());
}
