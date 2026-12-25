//! A build made for newer processors, started on one that lacks their
//! instructions, says so in one line and ends, instead of crashing at the
//! first of them.
//!
//! The standard library's own test (`is_x86_feature_detected!`) cannot be
//! asked: for a feature the build was made for it is always true. And no
//! such instruction may run before the answer is known, though the compiler
//! is free to use them anywhere, and does so even in the library's start-up
//! code before `main`. So `check` runs before that, as the C library's
//! start-up runs the initialisers it finds in a section of the executable,
//! and all here is plain integer code without any formatting. What the
//! compiler made of it is run on an emulated old processor by the release
//! workflow (.github/workflows/ccrl.yml).

use std::arch::asm;
use std::arch::x86_64::{__cpuid, __cpuid_count};

/// What processor and system offer, one register each, as CPUID gives them:
/// leaf 1 ecx, leaf 7 ebx and ecx, leaf 7.1 eax, leaf 0x80000001 ecx, and
/// the register sets the system saves (XCR0).
type Offer = [u32; 6];
const AVX_STATE: u32 = 0b110;
const AVX512_STATE: u32 = 0b1110_0110;

/// Each feature a build may be made for that not every 64-bit processor has:
/// name, whether this build was, register of `Offer`, bit.
macro_rules! features {
    ($($name:tt $register:literal $bit:literal,)*) => {
        [$(($name, cfg!(target_feature = $name), $register, $bit)),*]
    };
}
static FEATURES: [(&str, bool, usize, u32); 28] = features![
    "sse3" 0 0, "ssse3" 0 9, "sse4.1" 0 19, "sse4.2" 0 20, "popcnt" 0 23, "cmpxchg16b" 0 13,
    "avx" 0 28, "fma" 0 12, "movbe" 0 22, "f16c" 0 29,
    "bmi1" 1 3, "avx2" 1 5, "bmi2" 1 8, "lzcnt" 4 5, "avxvnni" 3 4,
    "avx512f" 1 16, "avx512dq" 1 17, "avx512ifma" 1 21, "avx512cd" 1 28, "avx512bw" 1 30, "avx512vl" 1 31,
    "avx512vbmi" 2 1, "avx512vbmi2" 2 6, "gfni" 2 8, "avx512vnni" 2 11, "avx512bitalg" 2 12,
    "avx512vpopcntdq" 2 14, "avx512bf16" 3 5,
];

fn offer() -> Offer {
    let last = __cpuid(0).eax;
    let one = __cpuid(1).ecx;
    let (mut ebx, mut ecx, mut seven_one) = (0, 0, 0);
    if last >= 7 {
        let seven = __cpuid_count(7, 0);
        (ebx, ecx) = (seven.ebx, seven.ecx);
        if seven.eax >= 1 {
            seven_one = __cpuid_count(7, 1).eax;
        }
    }
    let extended = if __cpuid(0x8000_0000).eax > 0x8000_0000 { __cpuid(0x8000_0001).ecx } else { 0 };
    let mut saved = 0;
    if one >> 27 & 1 != 0 {
        // XGETBV may be asked: the system uses XSAVE.
        unsafe { asm!("xgetbv", in("ecx") 0, out("eax") saved, out("edx") _, options(nomem, nostack)) };
    }
    [one, ebx, ecx, seven_one, extended, saved]
}

/// The first feature the build was made for and `offer` lacks.
fn missing(offer: &Offer) -> Option<&'static str> {
    for &(name, needed, register, bit) in &FEATURES {
        let state = match name.as_bytes() {
            [b'a', b'v', b'x', b'5', ..] => AVX512_STATE,
            [b'a', b'v', b'x', ..] => AVX_STATE,
            _ => 0,
        };
        if needed && (offer[register] >> bit & 1 == 0 || offer[5] & state != state) {
            return Some(name);
        }
    }
    None
}

// Not in an executable that chooses among builds (src/both.rs): the one for
// AVX-512 is then not to refuse a processor that takes the other.
#[cfg(not(passenger))]
#[used]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
#[cfg_attr(all(unix, not(target_vendor = "apple")), unsafe(link_section = ".init_array"))]
#[cfg_attr(target_vendor = "apple", unsafe(link_section = "__DATA,__mod_init_func"))]
static BEFORE_MAIN: extern "C" fn() = check;

/// Ends the program with one line if it cannot run here.
extern "C" fn check() {
    if let Some(name) = missing(&offer()) {
        refuse(name);
    }
}

unsafe extern "C" {
    #[cfg_attr(windows, link_name = "_write")]
    fn write(file: i32, bytes: *const std::ffi::c_void, count: Count) -> Written;
    fn _exit(code: i32) -> !;
}
#[cfg(windows)]
type Count = u32;
#[cfg(windows)]
type Written = i32;
#[cfg(not(windows))]
type Count = usize;
#[cfg(not(windows))]
type Written = isize;

#[cold]
#[inline(never)]
fn refuse(name: &'static str) -> ! {
    const NEWER: bool = cfg!(target_feature = "avx512f");
    let line = [
        concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"), " cannot run here: this processor or system lacks "),
        name,
        if NEWER {
            ". Please use the executable whose name ends in avx2.\n"
        } else {
            ". The engine needs a processor with AVX2 (Intel from 2013, AMD from 2015).\n"
        },
    ];
    for part in &line {
        unsafe { write(2, part.as_ptr().cast(), part.len() as Count) };
    }
    #[cfg(windows)]
    window::hold();
    unsafe { _exit(1) }
}

/// A double click opens a console window for this program alone, and it
/// closes with the program, before anybody can read the line.
#[cfg(windows)]
mod window {
    use std::ffi::c_void;
    use std::mem::MaybeUninit;

    /// INPUT_RECORD, as far as it is read: of a key event whether the key
    /// went down, and the character in the upper half of `scan_char`.
    #[repr(C)]
    struct Input {
        kind: u16,
        down: i32,
        repeat_key: u32,
        scan_char: u32,
        control: u32,
    }
    const KEY_EVENT: u16 = 1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
        fn GetConsoleWindow() -> *mut c_void;
        fn GetConsoleProcessList(list: *mut u32, room: u32) -> u32;
        fn GetTickCount64() -> u64;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn ReadConsoleInputW(handle: *mut c_void, to: *mut Input, room: u32, read: *mut u32) -> i32;
    }

    /// In such a window, waits for a key, but no longer than 30 seconds.
    /// Nowhere else: with a pipe or a file at any of the three standard
    /// handles, in a console without a window or in one shared with a shell,
    /// a program or a person has the line already and wants the end.
    pub fn hold() {
        unsafe {
            let mut unused = 0;
            // Standard input, output and error are -10, -11 and -12.
            for which in 10..=12u32 {
                if GetConsoleMode(GetStdHandle(which.wrapping_neg()), &mut unused) == 0 {
                    return;
                }
            }
            if GetConsoleWindow().is_null() || GetConsoleProcessList(&mut unused, 1) != 1 {
                return;
            }
            let text = "Press any key to close\n";
            super::write(2, text.as_ptr().cast(), text.len() as super::Count);
            let input = GetStdHandle(10u32.wrapping_neg());
            let end = GetTickCount64() + 30_000;
            loop {
                let left = end.saturating_sub(GetTickCount64());
                // Not zero: the time is over.
                if WaitForSingleObject(input, left as u32) != 0 {
                    return;
                }
                let mut event = MaybeUninit::<Input>::uninit();
                if ReadConsoleInputW(input, event.as_mut_ptr(), 1, &mut unused) == 0 {
                    return;
                }
                // The mouse, the window's focus, a key let go and Shift or
                // Alt alone come as events too.
                let event = event.assume_init_ref();
                if event.kind == KEY_EVENT && event.down != 0 && event.scan_char >> 16 != 0 {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This processor runs the build, or the tests would not be running; one
    /// without any single feature the build needs, or whose system does not
    /// save the wide registers, does not.
    #[test]
    fn every_needed_feature_is_asked_for() {
        let here = offer();
        assert_eq!(missing(&here), None);
        for &(name, needed, register, bit) in &FEATURES {
            let mut without = here;
            without[register] &= !(1 << bit);
            assert_eq!(missing(&without), needed.then_some(name));
        }
        let mut without = here;
        without[5] = 0;
        assert_eq!(missing(&without).is_some(), cfg!(target_feature = "avx"));
        without[5] = AVX_STATE;
        assert_eq!(missing(&without).is_some(), cfg!(target_feature = "avx512f"));
    }
}
