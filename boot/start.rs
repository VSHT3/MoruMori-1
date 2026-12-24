//! MoruMori-1 as the only program of a computer: the firmware (UEFI) starts
//! it from a stick, and no operating system is ever loaded. What an engine
//! gets from a system elsewhere is prepared here:
//!
//! - the first instructions switch the processor's wide registers on, which
//!   the firmware leaves off, and move to a stack of the program's own;
//! - on an x86-64 processor with AVX2 the program hands over to its twin
//!   built for that, which it carries inside (make_image.sh);
//! - the clock is the processor's counter, measured against the firmware's;
//! - the other processor cores search too (cores.rs).

#[cfg(target_arch = "x86_64")]
pub mod cores;
mod efi;
mod font;
mod game;
mod pieces;
mod screen;

use std::arch::global_asm;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The firmware promises 128 KB of stack, a deep search needs about 600.
const STACK: usize = 16 << 20;

// The program's first instructions (build.rs names them to the linker). They
// end in `efi_main`, which the compiler makes and which starts the standard
// library and then `main`.
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".globl morumori_start",
    "morumori_start:",
    "push rbx",
    "push rsi",
    "push rdi",
    "mov rsi, rcx",
    "mov rdi, rdx",
    // No processor with AVX and XSAVE: nothing to switch on.
    "mov eax, 1",
    "xor ecx, ecx",
    "cpuid",
    "and ecx, 0x14000000",
    "cmp ecx, 0x14000000",
    "jne 2f",
    "mov rax, cr4",
    "or eax, 0x40000",
    "mov cr4, rax",
    "xor ecx, ecx",
    "xgetbv",
    "or eax, 7",
    "xsetbv",
    "2:",
    "mov rcx, rsi",
    "mov rdx, rdi",
    "sub rsp, 32",
    "call {stack}",
    "add rsp, 32",
    "mov rbx, rsp",
    "test rax, rax",
    "cmovnz rsp, rax",
    "sub rsp, 32",
    "mov rcx, rsi",
    "mov rdx, rdi",
    "and rsp, -16",
    "call efi_main",
    "mov rsp, rbx",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "ret",
    stack = sym first,
);
#[cfg(target_arch = "aarch64")]
global_asm!(
    ".globl morumori_start",
    "morumori_start:",
    "stp x29, x30, [sp, #-48]!",
    "stp x19, x20, [sp, #16]",
    "str x21, [sp, #32]",
    "mov x19, x0",
    "mov x20, x1",
    "bl {stack}",
    "mov x21, sp",
    "cbz x0, 2f",
    "mov sp, x0",
    "2:",
    "mov x0, x19",
    "mov x1, x20",
    "bl efi_main",
    "mov sp, x21",
    "ldr x21, [sp, #32]",
    "ldp x19, x20, [sp, #16]",
    "ldp x29, x30, [sp], #48",
    "ret",
    stack = sym first,
);

/// Before the standard library starts: the end of a new stack, or null.
extern "efiapi" fn first(image: efi::Handle, table: *mut efi::SystemTable) -> *mut u8 {
    efi::remember(image, table);
    match efi::pages(STACK) {
        Some(bottom) => bottom.wrapping_add(STACK),
        None => std::ptr::null_mut(),
    }
}

/// The processor's counter, which runs at one rate from the start.
fn ticks() -> u64 {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: every 64-bit processor has it, and nobody forbids it here.
    return unsafe { std::arch::x86_64::_rdtsc() };
    #[cfg(target_arch = "aarch64")]
    {
        let t: u64;
        // SAFETY: reads a register that is there for everybody.
        unsafe { std::arch::asm!("isb", "mrs {}, cntvct_el0", out(reg) t, options(nomem, nostack)) };
        t
    }
}

/// Ticks a second.
static RATE: AtomicU64 = AtomicU64::new(0);

/// Ticks a second as the processor states them, else measured during a tenth
/// of a second by the firmware's clock.
fn measure() -> u64 {
    #[cfg(target_arch = "aarch64")]
    {
        let hz: u64;
        // SAFETY: as in `ticks`.
        unsafe { std::arch::asm!("mrs {}, cntfrq_el0", out(reg) hz, options(nomem, nostack)) };
        if hz >= 1_000_000 {
            return hz;
        }
    }
    let start = ticks();
    (efi::boot().stall)(100_000);
    ((ticks() - start) * 10).max(1_000_000)
}

/// Nanoseconds since the counter began: the clock of the whole program.
pub fn nanos() -> u64 {
    let rate = RATE.load(Relaxed).max(1);
    (ticks() as u128 * 1_000_000_000 / rate as u128) as u64
}

/// The twin built for AVX2 (x86-64-v3), inside the one for every processor.
#[cfg(morumori_twin)]
static TWIN: &[u8] = include_bytes!(env!("MORUMORI_BOOT_TWIN"));

/// Runs the twin if this processor can; comes back if it cannot.
#[cfg(morumori_twin)]
fn hand_over() {
    use std::arch::is_x86_feature_detected as has;
    if !(has!("avx2") && has!("bmi1") && has!("bmi2") && has!("fma") && has!("lzcnt") && has!("movbe") && has!("f16c")) {
        return;
    }
    let mut twin: efi::Handle = std::ptr::null_mut();
    let boot = efi::boot();
    if (boot.load_image)(false, efi::image(), std::ptr::null(), TWIN.as_ptr(), TWIN.len(), &mut twin) == 0 {
        (boot.start_image)(twin, std::ptr::null_mut(), std::ptr::null_mut());
        // The player left for the firmware's menu.
        std::process::exit(0);
    }
}

pub fn main() {
    // Else the firmware restarts the machine after five minutes.
    (efi::boot().watchdog)(0, 0, 0, std::ptr::null());
    #[cfg(morumori_twin)]
    hand_over();
    RATE.store(measure(), Relaxed);
    std::panic::set_hook(Box::new(|info| {
        efi::print(&format!("\n\n{info}\n\nThis should not happen. Any key restarts the computer."));
        efi::drop_keys();
        efi::key();
        efi::restart();
    }));
    game::run();
    #[cfg(target_arch = "x86_64")]
    cores::leave();
}
