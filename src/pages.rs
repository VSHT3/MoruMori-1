//! Memory in large pages (2 MiB instead of 4 KiB) for the two big tables
//! that a search reads at random, the hash table and the network: far fewer
//! page-table misses, and nothing else changes.
//!
//! Linux gives them for the asking. Windows wants the user to hold the right
//! "Lock pages in memory" (secpol.msc: Local Policies, User Rights
//! Assignment), which by default nobody has, and contiguous free memory at
//! that moment. Without either, everything is as it is with ordinary pages.

const LARGE: usize = 2 << 20;

/// Zeroed memory that is given back when dropped, aligned to 64 bytes at
/// least.
pub struct Pages {
    ptr: std::ptr::NonNull<u8>,
    layout: std::alloc::Layout,
    /// Allocated by `windows::large` and to be freed the same way.
    #[cfg(windows)]
    large: bool,
}

unsafe impl Send for Pages {}
unsafe impl Sync for Pages {}

impl Pages {
    pub fn zeroed(bytes: usize) -> Pages {
        let ask = bytes >= LARGE;
        #[cfg(windows)]
        if ask {
            if let Some(ptr) = windows::large(bytes) {
                return Pages { ptr, layout: std::alloc::Layout::from_size_align(bytes, LARGE).unwrap(), large: true };
            }
        }
        let huge = cfg!(target_os = "linux") && ask;
        let layout = std::alloc::Layout::from_size_align(bytes, if huge { LARGE } else { 64 }).unwrap();
        unsafe {
            let p = if huge { std::alloc::alloc(layout) } else { std::alloc::alloc_zeroed(layout) };
            let Some(ptr) = std::ptr::NonNull::new(p) else { std::alloc::handle_alloc_error(layout) };
            if huge {
                // MADV_HUGEPAGE before the first touch; a refusal only costs
                // the speed-up.
                #[cfg(target_os = "linux")]
                madvise(p.cast(), bytes, 14);
                std::ptr::write_bytes(p, 0, bytes);
            }
            Pages {
                ptr,
                layout,
                #[cfg(windows)]
                large: false,
            }
        }
    }

    pub fn as_ptr(&self) -> *mut u8 {
        self.ptr.as_ptr()
    }

    /// Windows gave large pages. (Elsewhere the system does not say.)
    pub fn large_on_windows(&self) -> bool {
        #[cfg(windows)]
        return self.large;
        #[cfg(not(windows))]
        false
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.large {
            return windows::free(self.ptr);
        }
        unsafe { std::alloc::dealloc(self.ptr.as_ptr(), self.layout) }
    }
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn madvise(addr: *mut core::ffi::c_void, len: usize, advice: i32) -> i32;
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::ptr::{NonNull, null, null_mut};

    type Handle = *mut c_void;
    /// TOKEN_PRIVILEGES with one entry: count, LUID, attributes.
    #[repr(C)]
    struct Privileges {
        count: u32,
        luid: [u32; 2],
        attributes: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLargePageMinimum() -> usize;
        fn VirtualAlloc(address: *mut c_void, bytes: usize, kind: u32, protect: u32) -> *mut c_void;
        fn VirtualFree(address: *mut c_void, bytes: usize, kind: u32) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn LookupPrivilegeValueW(system: *const u16, name: *const u16, luid: *mut [u32; 2]) -> i32;
        fn AdjustTokenPrivileges(
            token: Handle,
            disable_all: i32,
            new: *const Privileges,
            bytes: u32,
            old: *mut Privileges,
            old_bytes: *mut u32,
        ) -> i32;
    }

    /// Switches the right on for this process, if the user holds it. Whether
    /// it worked shows in the allocation that follows.
    fn claim_right() {
        const TOKEN_ADJUST_PRIVILEGES: u32 = 0x20;
        const TOKEN_QUERY: u32 = 0x8;
        const SE_PRIVILEGE_ENABLED: u32 = 2;
        let name: Vec<u16> = "SeLockMemoryPrivilege\0".encode_utf16().collect();
        unsafe {
            let mut token = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
                return;
            }
            let mut wanted = Privileges { count: 1, luid: [0; 2], attributes: SE_PRIVILEGE_ENABLED };
            if LookupPrivilegeValueW(null(), name.as_ptr(), &mut wanted.luid) != 0 {
                AdjustTokenPrivileges(token, 0, &wanted, 0, null_mut(), null_mut());
            }
            CloseHandle(token);
        }
    }

    pub fn large(bytes: usize) -> Option<NonNull<u8>> {
        const MEM_COMMIT: u32 = 0x1000;
        const MEM_RESERVE: u32 = 0x2000;
        const MEM_LARGE_PAGES: u32 = 0x2000_0000;
        const PAGE_READWRITE: u32 = 4;
        static RIGHT: std::sync::Once = std::sync::Once::new();
        RIGHT.call_once(claim_right);
        unsafe {
            let page = GetLargePageMinimum();
            if page == 0 {
                return None;
            }
            let kind = MEM_COMMIT | MEM_RESERVE | MEM_LARGE_PAGES;
            NonNull::new(VirtualAlloc(null_mut(), bytes.next_multiple_of(page), kind, PAGE_READWRITE).cast())
        }
    }

    pub fn free(ptr: NonNull<u8>) {
        const MEM_RELEASE: u32 = 0x8000;
        unsafe { VirtualFree(ptr.as_ptr().cast(), 0, MEM_RELEASE) };
    }
}
