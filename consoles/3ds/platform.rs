//! Nintendo 3DS, by way of the homebrew community's libctru: the board on
//! the lower screen, where the stylus moves the pieces, the rest above.

use crate::app::button::*;
use crate::draw::Canvas;
use std::ffi::{c_char, c_int};
use std::io::Write;

pub const SCREENS: [(i32, i32); 2] = [(400, 240), (320, 240)];
pub const BOARD: (usize, i32, i32, i32) = (1, 0, 0, 30);
pub const PANEL: (usize, i32, i32, i32, i32) = (0, 14, 10, 376, 220);
pub const KEYS: &[((i32, i32, i32, i32), u32)] = &[((248, 24, 64, 44), MENU), ((248, 88, 64, 44), BACK)];
pub const HELP: [&str; 3] = ["Stylus, or arrows and A", "B: let go   X, START: menu", "Y: take back"];

/// Stack for everything: the deepest search takes about half of it.
#[unsafe(no_mangle)]
static __stacksize__: u32 = 1 << 20;
/// Memory the screens are shown from; the rest, some 60 MB on the first
/// model, is the program's.
#[unsafe(no_mangle)]
static __ctru_linear_heap_size: u32 = 2 << 20;

#[repr(C)]
#[derive(Default)]
struct Touch {
    x: u16,
    y: u16,
}

unsafe extern "C" {
    fn gfxInit(top: c_int, bottom: c_int, video_memory: bool);
    fn gfxExit();
    fn gfxGetFramebuffer(screen: c_int, side: c_int, w: *mut u16, h: *mut u16) -> *mut u16;
    fn gfxFlushBuffers();
    fn gfxSwapBuffers();
    fn gspWaitForEvent(event: c_int, next: bool);
    fn hidScanInput();
    fn hidKeysHeld() -> u32;
    fn hidTouchRead(at: *mut Touch);
    fn aptMainLoop() -> bool;
    fn osSetSpeedupEnable(on: bool);
    fn romfsMountSelf(name: *const c_char) -> i32;
    fn svcGetSystemTick() -> u64;
    fn mallinfo() -> Mallinfo;
}

/// The C library's account of its memory; `total` has been taken from the
/// system, `free` of it is not in use.
#[repr(C)]
struct Mallinfo {
    total: usize,
    others: [usize; 7],
    free: usize,
    last: usize,
}

/// 16 bits a dot (GSP_RGB565_OES).
const FORMAT: c_int = 2;

pub fn init() {
    // SAFETY: libctru, set up by the C start-up code before `main`. The
    // speed-up is the New 3DS's 804 MHz; the first model has 268.
    unsafe {
        gfxInit(FORMAT, FORMAT, false);
        osSetSpeedupEnable(true);
    }
}

pub fn rgb(r: i32, g: i32, b: i32) -> u16 {
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}

/// Nanoseconds from the system's counter, which runs at 268 MHz on every model.
pub fn nanos() -> u64 {
    const RATE: u64 = 268_111_856;
    let ticks = unsafe { svcGetSystemTick() };
    ticks / RATE * 1_000_000_000 + ticks % RATE * 1_000_000_000 / RATE
}

pub struct Pad {
    pub held: u32,
    pub touch: Option<(i32, i32)>,
}

pub fn pad() -> Pad {
    let mut at = Touch::default();
    // SAFETY: as above; `at` has room for the answer.
    let keys = unsafe {
        hidScanInput();
        hidTouchRead(&mut at);
        hidKeysHeld()
    };
    // The cross and the round pad report the same directions in two places.
    const NAMES: [(u32, u32); 9] = [
        (1 << 6 | 1 << 30, UP), (1 << 7 | 1 << 31, DOWN), (1 << 5 | 1 << 29, LEFT), (1 << 4 | 1 << 28, RIGHT),
        (1, YES), (2, NO), (1 << 10 | 1 << 3, MENU), (1 << 11, BACK), (1 << 2, BACK),
    ];
    let held = NAMES.iter().filter(|n| keys & n.0 != 0).fold(0, |held, n| held | n.1);
    let touched = keys & 1 << 20 != 0;
    Pad { held, touch: touched.then_some((at.x as i32, at.y as i32)) }
}

/// The screens stand on their sides: a column of ours is a line of theirs,
/// from the bottom up.
pub fn show(screens: &[Canvas]) {
    for (i, canvas) in screens.iter().enumerate() {
        // SAFETY: the buffer has w x h dots in the format set by `init`.
        let to = unsafe {
            let at = gfxGetFramebuffer(i as c_int, 0, std::ptr::null_mut(), std::ptr::null_mut());
            std::slice::from_raw_parts_mut(at, (canvas.w * canvas.h) as usize)
        };
        let (w, h) = (canvas.w as usize, canvas.h as usize);
        for (x, column) in to.chunks_exact_mut(h).enumerate() {
            for (y, dot) in column.iter_mut().rev().enumerate() {
                *dot = canvas.px[y * w + x];
            }
        }
    }
    unsafe {
        gfxFlushBuffers();
        gfxSwapBuffers();
    }
}

pub fn wait() {
    unsafe { gspWaitForEvent(2, true) };
}

/// False when the player closes the program from the HOME menu.
pub fn alive() -> bool {
    unsafe { aptMainLoop() }
}

pub fn room() -> usize {
    unsafe extern "C" {
        static __ctru_heap_size: u32;
    }
    unsafe {
        let used = mallinfo();
        __ctru_heap_size as usize - used.total + used.free
    }
}

/// For whoever wants to read along: into this file, if somebody made it.
pub fn log(line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open("sdmc:/3ds/MoruMori-1.txt") {
        // Nothing depends on it.
        let _ = writeln!(file, "{line}");
    }
}

/// The network travels inside the program's file (its "romfs").
pub fn network() -> Result<impl std::io::Read, String> {
    if unsafe { romfsMountSelf(c"romfs".as_ptr()) } < 0 {
        return Err("cannot open the program's own files".into());
    }
    std::fs::File::open("romfs:/MoruMori-1.nnue").map_err(|e| format!("cannot open the network: {e}"))
}
