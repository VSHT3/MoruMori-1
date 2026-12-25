//! PlayStation Portable, on the system's own calls: no library in between.
//!
//! Rust knows the processor but has no `std` for the system, so `std` is
//! built "without a system": it computes and allocates (from the heap below),
//! and everything that touches the machine is in this file.

use crate::app::button::*;
use crate::draw::Canvas;
use std::alloc::{GlobalAlloc, Layout};
use std::cell::UnsafeCell;
use std::ffi::{CStr, c_char, c_void};

const W: i32 = 480;
const H: i32 = 272;
pub const SCREENS: [(i32, i32); 1] = [(W, H)];
pub const BOARD: (usize, i32, i32, i32) = (0, 4, 4, 33);
pub const PANEL: (usize, i32, i32, i32, i32) = (0, 278, 6, 196, 262);
pub const KEYS: &[((i32, i32, i32, i32), u32)] = &[];
pub const HELP: [&str; 3] = ["Cross: choose   Circle: let go", "Triangle or Start: menu", "Square: take back"];

/// Stack for everything: the deepest search takes about half of it.
const STACK: i32 = 1 << 20;
/// Left to the system when the heap takes the rest of the memory.
const SPARE: u32 = 64 << 10;

// What a program tells the system about itself, and the calls it wants: a
// call is known by a number, the beginning of the SHA-1 of its name, and the
// loader puts the way to it into the eight bytes `import` leaves for it.
std::arch::global_asm!(
    r#"
    .set noreorder
    .macro library name, flags, count
        .section .rodata.sceResident, "a"
    9:  .asciz "\name"
        .balign 4
        .section .rodata.sceNid, "a"
    8:
        .section .sceStub.text, "ax", @progbits
    7:
        .section .lib.stub, "a", @progbits
    6:  .word 9b
        .2byte 0, \flags
        .byte 5, 0
        .2byte \count
        .word 8b, 7b
    .endm
    .macro import name, number
        .section .rodata.sceNid, "a"
        .word \number
        .section .sceStub.text, "ax", @progbits
        .globl \name
    \name:
        # Overwritten by the loader; until then this keeps the linker from
        # dropping what nothing else names.
        .word 6b, 8b
    .endm

    .section .lib.stub.top, "a", @progbits
    .globl stubs_top
stubs_top:
    .word 0
    .section .lib.stub.btm, "a", @progbits
    .globl stubs_end
stubs_end:
    .word 0
    .section .lib.ent.top, "a", @progbits
    .globl exports_top
exports_top:
    .word 0
    .section .lib.ent, "a", @progbits
    .word 0
    .2byte 0, 0x8000
    .byte 4, 1
    .2byte 1
    .word exports
    .section .lib.ent.btm, "a", @progbits
    .globl exports_end
exports_end:
    .word 0
    .section .rodata.sceResident, "a"
exports:
    .word 0xD632ACDB, 0xF01D73A7, module_start, module_info

    .section .rodata.sceModuleInfo, "a"
    .balign 16
    .globl module_info
module_info:
    .2byte 0
    .byte 0, 1
    .ascii "MoruMori-1"
    .space 18
    .word _gp, exports_top + 4, exports_end, stubs_top + 4, stubs_end

    library ThreadManForUser 0x4001 5
    import sceKernelCreateThread 0x446D8DE6
    import sceKernelStartThread 0xF475845D
    import sceKernelSleepThreadCB 0x82826F70
    import sceKernelCreateCallback 0xE81CAF8F
    import sceKernelGetSystemTimeWide 0x82BC5777
    library LoadExecForUser 0x4001 2
    import sceKernelExitGame 0x05572A5F
    import sceKernelRegisterExitCallback 0x4AC57943
    library SysMemUserForUser 0x4000 3
    import sceKernelMaxFreeMemSize 0xA291F107
    import sceKernelAllocPartitionMemory 0x237DBD4F
    import sceKernelGetBlockHeadAddr 0x9D9A5BA1
    library sceSuspendForUser 0x4000 1
    import sceKernelVolatileMemLock 0x3E0271D3
    library sceDisplay 0x4001 3
    import sceDisplaySetMode 0x0E20F177
    import sceDisplaySetFrameBuf 0x289D82FE
    import sceDisplayWaitVblankStart 0x984C27E7
    library sceCtrl 0x4001 2
    import sceCtrlSetSamplingMode 0x1F4011E6
    import sceCtrlPeekBufferPositive 0x3A622550
    library scePower 0x4001 2
    import scePowerSetClockFrequency 0x737486F2
    import scePowerTick 0xEFD3C963
    library IoFileMgrForUser 0x4001 5
    import sceIoOpen 0x109F50BC
    import sceIoRead 0x6A638D83
    import sceIoWrite 0x42EC03AC
    import sceIoLseek32 0x68963324
    import sceIoClose 0x810C4BC3

    # The system takes the fifth and sixth argument in registers, Rust passes
    # them on the stack.
    .section .text.six, "ax", @progbits
    .globl create_thread
create_thread:
    lw $t0, 16($sp)
    lw $t1, 20($sp)
    j sceKernelCreateThread
    nop
    .globl allocate
allocate:
    lw $t0, 16($sp)
    j sceKernelAllocPartitionMemory
    nop
    .set reorder
    "#
);

type Entry = extern "C" fn(usize, *mut c_void) -> i32;

unsafe extern "C" {
    fn create_thread(name: *const c_char, run: Entry, priority: i32, stack: i32, attributes: u32, option: *mut c_void) -> i32;
    fn allocate(partition: i32, name: *const c_char, kind: i32, size: u32, at: *mut c_void) -> i32;
    fn sceKernelStartThread(id: i32, len: usize, args: *mut c_void) -> i32;
    fn sceKernelSleepThreadCB() -> i32;
    fn sceKernelCreateCallback(name: *const c_char, call: extern "C" fn(i32, i32, *mut c_void) -> i32, arg: *mut c_void) -> i32;
    fn sceKernelGetSystemTimeWide() -> i64;
    fn sceKernelExitGame();
    fn sceKernelRegisterExitCallback(id: i32) -> i32;
    fn sceKernelMaxFreeMemSize() -> u32;
    fn sceKernelGetBlockHeadAddr(id: i32) -> *mut c_void;
    fn sceKernelVolatileMemLock(zero: i32, at: *mut *mut c_void, size: *mut u32) -> i32;
    fn sceDisplaySetMode(mode: i32, w: i32, h: i32) -> i32;
    fn sceDisplaySetFrameBuf(at: *mut c_void, stride: i32, format: i32, sync: i32) -> i32;
    fn sceDisplayWaitVblankStart() -> i32;
    fn sceCtrlSetSamplingMode(mode: i32) -> i32;
    fn sceCtrlPeekBufferPositive(data: *mut Controls, count: i32) -> i32;
    fn scePowerSetClockFrequency(pll: i32, cpu: i32, bus: i32) -> i32;
    fn scePowerTick(kind: i32) -> i32;
    fn sceIoOpen(path: *const c_char, flags: i32, mode: i32) -> i32;
    fn sceIoRead(file: i32, to: *mut u8, len: u32) -> i32;
    fn sceIoWrite(file: i32, from: *const u8, len: u32) -> i32;
    fn sceIoLseek32(file: i32, to: i32, from: i32) -> i32;
}

/// The logarithm and exponential `std` expects from a C library.
mod mathematics {
    #[unsafe(no_mangle)]
    extern "C" fn log(x: f64) -> f64 {
        crate::maths::log(x)
    }
    #[unsafe(no_mangle)]
    extern "C" fn exp(x: f64) -> f64 {
        crate::maths::exp(x)
    }
}

/// What is left of the borrowed system (psp/target.py): where `std` would
/// print, and what it calls when it gives up.
mod borrowed {
    #[unsafe(no_mangle)]
    extern "C" fn sys_write(_: u32, text: *const u8, len: usize) {
        // SAFETY: `std` hands over a valid piece of text.
        unsafe { super::sceIoWrite(1, text, len as u32) };
    }
    #[unsafe(no_mangle)]
    extern "C" fn sys_panic(_: *const u8, _: usize) -> ! {
        unsafe { super::sceKernelExitGame() };
        loop {}
    }
}

/// The system starts this; it starts the program with a stack of its size.
#[unsafe(no_mangle)]
extern "C" fn module_start(len: usize, args: *mut c_void) -> i32 {
    extern "C" fn program(len: usize, args: *mut c_void) -> i32 {
        // SAFETY: the first argument is the program's path, ended by a zero.
        unsafe {
            if len > 0 {
                *PATH.0.get() = CStr::from_ptr(args.cast());
            }
            HEAP.fill();
        }
        crate::main();
        unsafe { sceKernelExitGame() };
        0
    }
    // SAFETY: plain system calls; 0x8000_0000 is a user's thread.
    unsafe {
        let id = create_thread(c"MoruMori-1".as_ptr(), program, 32, STACK, 0x8000_0000, std::ptr::null_mut());
        sceKernelStartThread(id, len, args)
    };
    0
}

struct Path(UnsafeCell<&'static CStr>);
// SAFETY: written once, before anything else runs.
unsafe impl Sync for Path {}
static PATH: Path = Path(UnsafeCell::new(c"ms0:/PSP/GAME/MoruMori-1/EBOOT.PBP"));

/// All memory there is: the pieces nobody uses, in the order of their
/// addresses, each with the way to the next and its size at its beginning.
struct Heap(UnsafeCell<*mut Free>);

struct Free {
    next: *mut Free,
    size: usize,
}

#[global_allocator]
static HEAP: Heap = Heap(UnsafeCell::new(std::ptr::null_mut()));

// SAFETY: only the program's one thread takes and gives memory; the thread
// that waits for the HOME button does not.
unsafe impl Sync for Heap {}

const GRAIN: usize = 16;

impl Heap {
    /// SAFETY: once, before the first allocation.
    unsafe fn fill(&self) {
        unsafe {
            let most = sceKernelMaxFreeMemSize().saturating_sub(SPARE) & !63;
            let id = allocate(2, c"heap".as_ptr(), 0, most, std::ptr::null_mut());
            if id >= 0 {
                self.give(sceKernelGetBlockHeadAddr(id) as usize, most as usize);
            }
            // The first model has only 24 MB for programs, but it lends 4 MB
            // more to those that ask, and the screen leaves most of the
            // video memory alone.
            if most < 30 << 20 {
                let (mut at, mut size) = (std::ptr::null_mut(), 0);
                if sceKernelVolatileMemLock(0, &mut at, &mut size) == 0 {
                    self.give(at as usize, size as usize & !(GRAIN - 1));
                }
                self.give(0x0400_0000 + SCREEN, (2 << 20) - SCREEN);
            }
        }
    }

    /// SAFETY: `size` bytes at `at`, multiples of `GRAIN`, that nobody uses.
    unsafe fn give(&self, at: usize, mut size: usize) {
        unsafe {
            let mut link = self.0.get();
            let mut before: *mut Free = std::ptr::null_mut();
            while !(*link).is_null() && (*link as usize) < at {
                before = *link;
                link = &raw mut (*before).next;
            }
            let mut next = *link;
            if !next.is_null() && at + size == next as usize {
                size += (*next).size;
                next = (*next).next;
            }
            if !before.is_null() && before as usize + (*before).size == at {
                (*before).size += size;
                (*before).next = next;
            } else {
                (at as *mut Free).write(Free { next, size });
                *link = at as *mut Free;
            }
        }
    }

    fn left(&self) -> usize {
        let mut sum = 0;
        // SAFETY: the list holds valid pieces only.
        unsafe {
            let mut at = *self.0.get();
            while !at.is_null() {
                sum += (*at).size;
                at = (*at).next;
            }
        }
        sum
    }
}

// SAFETY: hands out each piece once, aligned and large enough.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size().max(1).next_multiple_of(GRAIN);
        let align = layout.align().max(GRAIN);
        unsafe {
            let mut link = self.0.get();
            while !(*link).is_null() {
                let piece = *link;
                let (from, to) = (piece as usize, piece as usize + (*piece).size);
                let at = from.next_multiple_of(align);
                if at + size <= to {
                    let mut rest = (*piece).next;
                    if at + size < to {
                        let tail = (at + size) as *mut Free;
                        tail.write(Free { next: rest, size: to - at - size });
                        rest = tail;
                    }
                    if at > from {
                        (*piece).size = at - from;
                        (*piece).next = rest;
                    } else {
                        *link = rest;
                    }
                    return at as *mut u8;
                }
                link = &raw mut (*piece).next;
            }
            std::ptr::null_mut()
        }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { self.give(at as usize, layout.size().max(1).next_multiple_of(GRAIN)) }
    }
}

pub fn room() -> usize {
    HEAP.left()
}

/// The screen's memory, past the cache.
const VIDEO: *mut u16 = 0x4400_0000 as *mut u16;
const STRIDE: usize = 512;
/// Bytes of it that the screen shows.
const SCREEN: usize = 2 * STRIDE * H as usize;

pub fn init() {
    extern "C" fn leave(_: i32, _: i32, _: *mut c_void) -> i32 {
        unsafe { sceKernelExitGame() };
        0
    }
    extern "C" fn wait_for_home(_: usize, _: *mut c_void) -> i32 {
        // SAFETY: system calls as they are meant to be made.
        unsafe {
            sceKernelRegisterExitCallback(sceKernelCreateCallback(c"home".as_ptr(), leave, std::ptr::null_mut()));
            sceKernelSleepThreadCB()
        }
    }
    // SAFETY: likewise.
    unsafe {
        scePowerSetClockFrequency(333, 333, 166);
        sceDisplaySetMode(0, W, H);
        sceDisplaySetFrameBuf(VIDEO.cast(), STRIDE as i32, 0, 1);
        sceCtrlSetSamplingMode(1);
        let id = create_thread(c"home".as_ptr(), wait_for_home, 17, 4096, 0x8000_0000, std::ptr::null_mut());
        sceKernelStartThread(id, 0, std::ptr::null_mut());
    }
}

pub fn rgb(r: i32, g: i32, b: i32) -> u16 {
    ((b >> 3) << 11 | (g >> 2) << 5 | r >> 3) as u16
}

pub fn nanos() -> u64 {
    unsafe { sceKernelGetSystemTimeWide() as u64 * 1000 }
}

#[repr(C)]
#[derive(Default)]
struct Controls {
    time: u32,
    buttons: u32,
    stick: [u8; 2],
    spare: [u8; 6],
}

pub struct Pad {
    pub held: u32,
    pub touch: Option<(i32, i32)>,
}

pub fn pad() -> Pad {
    let mut now = Controls::default();
    // SAFETY: room for the one record asked for. The tick keeps the console
    // from falling asleep over a long thought.
    unsafe {
        scePowerTick(0);
        sceCtrlPeekBufferPositive(&mut now, 1);
    }
    const NAMES: [(u32, u32); 10] = [
        (0x10, UP), (0x20, RIGHT), (0x40, DOWN), (0x80, LEFT), (0x4000, YES), (0x2000, NO), (0x1000, MENU), (8, MENU),
        (0x8000, BACK), (1, BACK),
    ];
    let mut held = NAMES.iter().filter(|n| now.buttons & n.0 != 0).fold(0, |held, n| held | n.1);
    let [x, y] = now.stick;
    held |= [(x < 48, LEFT), (x > 208, RIGHT), (y < 48, UP), (y > 208, DOWN)].iter().filter(|s| s.0).fold(0, |h, s| h | s.1);
    Pad { held, touch: None }
}

pub fn show(screens: &[Canvas]) {
    for (y, row) in screens[0].px.chunks_exact(W as usize).enumerate() {
        // SAFETY: 272 lines of 512 pixels lie in the 2 MB of video memory.
        unsafe { std::ptr::copy_nonoverlapping(row.as_ptr(), VIDEO.add(y * STRIDE), row.len()) };
    }
}

pub fn wait() {
    unsafe { sceDisplayWaitVblankStart() };
}

/// The HOME button ends the program by itself.
pub fn alive() -> bool {
    true
}

pub fn log(line: &str) {
    let line = format!("{line}\n");
    unsafe { sceIoWrite(1, line.as_ptr(), line.len() as u32) };
}

struct File(i32);

impl std::io::Read for File {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let len = to.len().min(1 << 20) as u32;
        // SAFETY: the buffer has room for `len` bytes.
        match unsafe { sceIoRead(self.0, to.as_mut_ptr(), len) } {
            n if n < 0 => Err(std::io::ErrorKind::Other.into()),
            n => Ok(n as usize),
        }
    }
}

/// The network is the last part of the program's own file (psp/pack.py), of
/// which the system loads only the program.
pub fn network() -> Result<impl std::io::Read, String> {
    use std::io::Read;
    // SAFETY: the path ends with a zero.
    let mut file = File(unsafe { sceIoOpen((*PATH.0.get()).as_ptr(), 1, 0) });
    if file.0 < 0 {
        return Err(format!("cannot open {:?}", unsafe { *PATH.0.get() }));
    }
    let mut head = [0; 40];
    file.read_exact(&mut head).map_err(|e| e.to_string())?;
    let at = u32::from_le_bytes(*head[36..].first_chunk().unwrap());
    unsafe { sceIoLseek32(file.0, at as i32, 0) };
    Ok(file)
}
