//! Counters of the lab build (after SixFaults'): sums, and `apart`, a function in a copy of the process.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
pub static T: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
/// What stands in the environment under this name, or 0.
pub static EVERY: std::sync::LazyLock<[u64; 2]> = std::sync::LazyLock::new(|| ["EVN", "EVL"].map(|n| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(0)));
pub fn add(i: usize, v: u64) -> u64 {
    T[i].fetch_add(v, Relaxed)
}
unsafe extern "C" {
    fn fork() -> i32;
    fn pipe(p: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut u8, n: usize) -> isize;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}
pub fn apart(f: impl FnOnce() -> [i64; 2]) -> [i64; 2] {
    unsafe {
        let mut p = [0i32; 2];
        assert!(pipe(p.as_mut_ptr()) == 0);
        let pid = fork();
        assert!(pid >= 0);
        if pid == 0 {
            let got = f();
            write(p[1], got.as_ptr().cast(), 16);
            _exit(0);
        }
        close(p[1]);
        let mut got = [i64::MIN; 2];
        read(p[0], got.as_mut_ptr().cast(), 16);
        close(p[0]);
        waitpid(pid, std::ptr::null_mut(), 0);
        got
    }
}
