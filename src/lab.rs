//! Throwaway: what a node costs by its kind, in cycles, instructions and loads from memory, read from user space.
#![allow(static_mut_refs)]
use crate::params::lab_count;
use core::ffi::{c_int, c_long, c_void};
unsafe extern "C" {
    fn syscall(n: c_long, ...) -> c_long;
    fn close(fd: c_int) -> c_int;
    fn munmap(a: *mut c_void, n: usize) -> c_int;
    fn mmap(a: *mut c_void, n: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
}
const TSC: bool = option_env!("LAB_TSC").is_some();
pub const KINDS: usize = 64;
const E: usize = 3;
struct Lab {
    page: [*const u32; E],
    fd: [c_int; E],
    last: [u64; E],
    own: [[u64; E]; 512],
    stage: [u8; 512],
    top: usize,
    sum: [[u64; E]; KINDS],
    n: [u64; KINDS],
    extra: [u64; 16],
}
static mut L: Lab = Lab { page: [core::ptr::null(); E], fd: [0; E], last: [0; E], own: [[0; E]; 512], stage: [0; 512], top: 0, sum: [[0; E]; KINDS], n: [0; KINDS], extra: [0; 16] };

pub fn open() {
    if TSC { return; }
    let atom = std::env::var_os("LAB_ATOM").is_some();
    let kind: u64 = std::fs::read_to_string(if atom { "/sys/bus/event_source/devices/cpu_atom/type" } else { "/sys/bus/event_source/devices/cpu_core/type" }).unwrap().trim().parse().unwrap();
    // cycles, instructions, loads that no cache held (by the retired loads)
    for (i, (ty, config)) in [(0u32, kind << 32), (0, 1 | kind << 32), (kind as u32, if atom { 0x80d1 } else { 0x20d1 })].into_iter().enumerate() {
        let mut a = [0u64; 16];
        a[0] = ty as u64 | 128 << 32;
        a[1] = config;
        a[5] = 1 << 5 | 1 << 6;
        unsafe {
            let fd = syscall(298, a.as_ptr(), 0 as c_long, -1 as c_long, -1 as c_long, 0 as c_long);
            assert!(fd >= 0, "counter {i}");
            let p = mmap(core::ptr::null_mut(), 4096, 1, 1, fd as c_int, 0);
            assert!(p as isize != -1);
            if !L.page[i].is_null() { munmap(L.page[i] as *mut c_void, 4096); close(L.fd[i]); }
            L.page[i] = p.cast();
            L.fd[i] = fd as c_int;
        }
    }
}
#[inline(always)]
unsafe fn now() -> [u64; E] {
    unsafe {
        if TSC {
            return [core::arch::x86_64::_rdtsc(), 0, 0];
        }
        let mut r = [0; E];
        for i in 0..E {
            let p = L.page[i];
            loop {
                let seq = p.add(2).read_volatile();
                core::arch::asm!("", options(nostack, preserves_flags));
                let index = p.add(3).read_volatile();
                let offset = p.add(4).cast::<i64>().read_volatile();
                let mut v = offset;
                if index != 0 {
                    let (lo, hi): (u32, u32);
                    core::arch::asm!("rdpmc", in("ecx") index - 1, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags));
                    let raw = (hi as u64) << 32 | lo as u64;
                    v += ((raw << 16) as i64) >> 16;
                }
                core::arch::asm!("", options(nostack, preserves_flags));
                if p.add(2).read_volatile() == seq {
                    r[i] = v as u64;
                    break;
                }
            }
        }
        r
    }
}
#[inline(always)]
pub fn enter(stage: u8) {
    if lab_count() == 0 { return; }
    unsafe {
        let t = now();
        for i in 0..E { L.own[L.top][i] += t[i].wrapping_sub(L.last[i]); }
        L.top += 1;
        L.own[L.top] = [0; E];
        L.stage[L.top] = stage;
        L.last = t;
    }
}
#[inline(always)]
pub fn at(stage: u8) {
    if lab_count() == 0 { return; }
    unsafe { L.stage[L.top] = L.stage[L.top] & 32 | stage }
}
#[inline(always)]
pub fn testing() {
    if lab_count() == 0 { return; }
    unsafe { L.stage[L.top] |= 32 }
}
#[inline(always)]
pub fn leave() {
    if lab_count() == 0 { return; }
    unsafe {
        let t = now();
        let k = L.stage[L.top] as usize;
        for i in 0..E { L.sum[k][i] += (L.own[L.top][i] + t[i]).wrapping_sub(L.last[i]); }
        L.n[k] += 1;
        L.top -= 1;
        L.last = t;
    }
}
#[inline(always)]
pub fn count(i: usize) {
    if lab_count() == 0 { return; }
    unsafe { L.extra[i] += 1 }
}
pub fn print() {
    if lab_count() == 0 { return; }
    unsafe {
        for k in 0..KINDS {
            if L.n[k] != 0 { println!("lab {k} {} {} {} {}", L.n[k], L.sum[k][0], L.sum[k][1], L.sum[k][2]); }
        }
        println!("labextra {:?}", L.extra);
        println!("labend");
        L.sum = [[0; E]; KINDS]; L.n = [0; KINDS]; L.extra = [0; 16];
    }
}
/// Called by the thread that searches, before it does.
pub fn begin() {
    if lab_count() == 0 { return; }
    unsafe { open(); L.top = 0; L.last = now(); }
}

// ----- Forms in turn, within one search -----
pub struct Turns { pub forms: [u32; 16], pub n: usize, pub phase: usize, pub now: u32, last: [u64; E], took: Vec<[u64; E]> }
pub static mut T: Turns = Turns { forms: [0; 16], n: 1, phase: 0, now: 0, last: [0; E], took: Vec::new() };
/// form * 10 + ask, and 100 for a look whose answer is thrown away; 100 alone looks as today, 190 not at all
#[inline(always)]
pub fn form() -> i32 { unsafe { (T.now / 10 % 10) as i32 } }
#[inline(always)]
pub fn ask() -> i32 { unsafe { (T.now % 10) as i32 } }
#[inline(always)]
pub fn ghost() -> i32 { unsafe { (T.now / 100 % 10) as i32 } }
#[inline(always)]
pub fn door() -> i32 { unsafe { (T.now / 1000) as i32 } }
#[inline(always)]
pub fn tick(nodes: u64) {
    if nodes & 1023 == 0 { turn(nodes >> 10) }
}
#[inline(never)]
fn turn(i: u64) {
    unsafe {
        let t = now();
        let last = T.last;
        (*(&raw mut T.took)).push(std::array::from_fn(|k| t[k].wrapping_sub(last[k])));
        T.now = T.forms[((i.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as usize + T.phase) % T.n];
        T.last = now();
    }
}
pub fn begin_turns() {
    unsafe {
        open();
        (*(&raw mut T.took)).clear();
        T.now = T.forms[T.phase % T.n];
        T.last = now();
    }
}
/// `turns forms 0 10 11`, `turns phase 2`, `turns tell`
pub fn command(words: &[&str]) {
    unsafe {
        match words[1] {
            "forms" => { T.n = words.len() - 2; for (i, w) in words[2..].iter().enumerate() { T.forms[i] = w.parse().unwrap(); } T.now = T.forms[0]; }
            "phase" => T.phase = words[2].parse().unwrap(),
            _ => {
                let mut s = String::from("turns");
                for t in (*(&raw const T.took)).iter() { s += &format!(" {} {} {}", t[0], t[1], t[2]); }
                println!("{s}");
            }
        }
    }
}
